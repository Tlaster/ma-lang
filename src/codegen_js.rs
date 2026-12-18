use crate::{
    ast::{BinOp, Expr, PipeOp, UnaryOp},
    mir::{can_update_in_place, Backend, MirBlock, MirFn, MirProgram, MirRvalue},
    span::{MaError, Result},
    stdlib::{self, Module},
    types::Type,
};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};

pub struct JsBackend;

#[derive(Clone, Default)]
struct Env {
    vars: HashMap<String, String>,
    current: String,
}

#[derive(Default)]
struct Emitter<'a> {
    output: String,
    indent: usize,
    next: usize,
    // Entry slots are distinct from bindings shadowed by 遍 or 败得.
    params: Vec<String>,
    names: HashMap<&'a str, (String, bool)>,
    decoders: std::slice::Iter<'a, Type>,
    modules: BTreeSet<Module>,
    decode: bool,
    checked_exports: bool,
}

fn js_name(name: &str, index: usize) -> String {
    // $ is reserved for temporaries. Also avoid shadowing globals used by the runtime.
    const RESERVED:&str="await break case catch class const continue debugger default delete do else enum export extends false finally for function if implements import in instanceof interface let new null package private protected public return static super switch this throw true try typeof var void while with yield arguments eval undefined Object Number BigInt String Math Error Set Map Array Uint8Array Int32Array SharedArrayBuffer Atomics console fetch structuredClone NaN Infinity";
    if name.starts_with(|c| c == '_' || unicode_ident::is_xid_start(c))
        && name.chars().all(unicode_ident::is_xid_continue)
        && !RESERVED.split_whitespace().any(|s| s == name)
    {
        name.into()
    } else {
        format!("$fn{index}")
    }
}

impl Backend for JsBackend {
    fn emit(&self, mir: &MirProgram) -> Result<String> {
        self.emit_module(mir, false)
    }
}
impl JsBackend {
    pub fn emit_module(&self, mir: &MirProgram, checked_exports: bool) -> Result<String> {
        self.emit_js(mir, checked_exports, false)
    }
    // The CLI loads the temporary module with a resolver rooted at its own cwd.
    // Keep compiled ESM and the in-memory library runner independent of this.
    pub fn emit_runner(&self, mir: &MirProgram) -> Result<String> {
        if mir.entry.is_none() {
            return Err(MaError::new("纯库没有可运行的入口，请提供顶层代码或立主"));
        }
        self.emit_js(mir, false, true)
    }
    fn emit_js(&self, mir: &MirProgram, checked_exports: bool, runner: bool) -> Result<String> {
        #[cfg(feature = "native")]
        if let Some(import) = mir.c_imports.first() {
            return Err(import.span.error(format!(
                "JavaScript 目标不支持引C {}，请使用原生库",
                import.name
            )));
        }
        let mut out = Emitter {
            checked_exports,
            ..Default::default()
        };
        for (i, f) in mir.fns.iter().enumerate() {
            out.names
                .insert(&f.name, (js_name(&f.name, i), f.effect.is_async));
        }
        for f in &mir.fns {
            out.function(f, false)?;
        }
        if let Some(entry) = &mir.entry {
            if runner {
                out.line("export default async function($resolve) {");
            }
            let start = out.output.len();
            out.function(entry, true)?;
            if out.modules.contains(&Module::Process) {
                out.output.insert_str(
                    start, "try {
",
                );
                out.line("} catch ($e) { if ($e instanceof $Exit) $exit($e.code); throw $e; }");
            }
            if runner {
                if out.modules.contains(&Module::External) {
                    out.output.insert_str(start, "$loadModule = $resolve;\n");
                }
                out.line("}");
            }
        }
        let mut module = String::new();
        module.push_str(include_str!("codegen_js/runtime.mjs"));
        for part in out.modules {
            module.push_str(part.source());
        }
        if out.decode {
            let mut declarations = Vec::new();
            for (name, fields) in &mir.schemas {
                declarations.push(json!([name, schema(&Type::Record(fields.clone(), None))?]));
            }
            module.push_str(&format!(
                "const $types = new Map({})\n",
                json!(declarations)
            ));
            module.push_str(include_str!("codegen_js/decode.mjs"));
        }
        module.push_str(&out.output);
        Ok(module)
    }
}

fn schema(ty: &Type) -> Result<Value> {
    Ok(match ty {
        Type::Num => json!("number"),
        Type::Str => json!("string"),
        Type::Bool => json!("boolean"),
        Type::List(t) => json!(["list", schema(t)?]),
        Type::Named(n) => json!(["ref", n]),
        Type::Set(t) => json!(["set", schema(t)?]),
        Type::Dict(k, v) => json!(["dict", schema(k)?, schema(v)?]),
        Type::Optional(t) => json!(["optional", schema(t)?]),
        Type::Record(fields, _) => {
            let mut row = Vec::new();
            for (key, t) in fields {
                row.push(json!([key, schema(t)?]));
            }
            json!(["record", row])
        }
        _ => return Err(MaError::new("索需要具体的 JSON 类型")),
    })
}

impl<'a> Emitter<'a> {
    fn fresh(&mut self) -> String {
        self.next += 1;
        format!("$v{}", self.next)
    }
    fn line(&mut self, s: impl AsRef<str>) {
        self.output.push_str(&"  ".repeat(self.indent));
        self.output.push_str(s.as_ref());
        self.output.push('\n');
    }
    fn capture(&mut self, expr: &Expr, env: &Env) -> Result<String> {
        let value = self.expr(expr, env, &env.current)?;
        let slot = self.fresh();
        self.line(format!("const {slot} = {value};"));
        Ok(slot)
    }
    fn function(&mut self, f: &'a MirFn, entry: bool) -> Result<()> {
        self.decoders = f.decoders.iter();
        let mut env = Env {
            current: self.fresh(),
            ..Env::default()
        };
        let mut args = vec![];
        for (param, _) in &f.params {
            let id = self.fresh();
            env.vars.insert(param.clone(), id.clone());
            args.push(id);
        }
        if !entry {
            let (id, is_async) = &self.names[f.name.as_str()];
            let prefix = if *is_async { "async " } else { "" };
            let export = if !self.checked_exports && f.exported && id == &f.name {
                "export "
            } else {
                ""
            };
            self.line(format!(
                "{export}{prefix}function {id}({}) {{",
                args.join(", ")
            ));
            self.indent += 1;
        }
        if f.tail_recursive {
            self.line("$tail: while (true) {");
            self.indent += 1;
        }
        self.line(format!(
            "let {} = {};",
            env.current,
            args.first().map_or("undefined", String::as_str)
        ));
        self.params = args;
        let falls_through = self.block(&f.body, &mut env)?;
        if !entry {
            if falls_through {
                self.line(format!("return {};", env.current));
            }
            if f.tail_recursive {
                self.indent -= 1;
                self.line("}");
            }
            self.indent -= 1;
            self.line("}");
            let id = &self.names[f.name.as_str()].0;
            if f.exported && self.checked_exports {
                self.export_wrapper(f)?;
            } else if f.exported && id != &f.name {
                self.line(format!("export {{ {id} as {} }};", json!(f.name)))
            }
        }
        debug_assert_eq!(self.decoders.len(), 0);
        Ok(())
    }
    // Only JS callers take this path. Internal calls, including recursion,
    // use the already checked implementation directly.
    fn export_wrapper(&mut self, f: &MirFn) -> Result<()> {
        self.decode = true;
        let wrapper = self.fresh();
        let (id, is_async) = self.names[f.name.as_str()].clone();
        let prefix = if is_async { "async " } else { "" };
        self.line(format!("{prefix}function {wrapper}(...$args) {{"));
        self.indent += 1;
        let count = f.params.len();
        self.line(format!(
            "if ($args.length !== {count}) $fail({}, '需要 {count} 个参数');",
            json!(f.name)
        ));
        let mut args = Vec::new();
        for (i, (name, ty)) in f.params.iter().enumerate() {
            let path = format!("{}.{name}", f.name);
            let shape = schema(ty).map_err(|_| {
                MaError::new(format!("{path} 无法校验泛型参数，请用定补充具体类型"))
            })?;
            args.push(format!("$decode($args[{i}], {shape}, {})", json!(path)));
        }
        self.line(format!("return {id}({});", args.join(", ")));
        self.indent -= 1;
        self.line("}");
        self.line(format!("export {{ {wrapper} as {} }};", json!(f.name)));
        Ok(())
    }
    // Each body gets its own current slot, but keeps outer binding identities.
    fn branch(&mut self, b: &MirBlock, env: &Env, merge: bool) -> Result<bool> {
        self.indent += 1;
        let mut inner = env.clone();
        inner.current = self.fresh();
        self.line(format!("let {} = {};", inner.current, env.current));
        let falls_through = self.block(b, &mut inner)?;
        if merge && falls_through {
            self.line(format!("{} = {};", env.current, inner.current));
        }
        self.indent -= 1;
        Ok(falls_through)
    }
    // Only normal exits need an implicit return or a branch-result assignment.
    fn block(&mut self, b: &MirBlock, env: &mut Env) -> Result<bool> {
        let files = b
            .code
            .iter()
            .any(|i| i.value.opens_file())
            .then(|| self.fresh());
        if let Some(id) = &files {
            self.line(format!("const {id} = [];"));
            self.line("try {");
            self.indent += 1;
        }
        let normal = self.statements(b, env, files.as_deref())?;
        if let Some(id) = files {
            self.indent -= 1;
            self.line(format!("}} finally {{ $dropFiles({id}); }}"));
        }
        Ok(normal)
    }
    fn statements(&mut self, b: &MirBlock, env: &mut Env, files: Option<&str>) -> Result<bool> {
        use MirRvalue::*;
        for i in &b.code {
            let current = &env.current;
            let in_place = i.write.is_some_and(|(u, t)| can_update_in_place(u, t));
            match &i.value {
                Eval(e) | Return(e) | Raise(e) => {
                    let v = self.value(e, env, current, in_place)?;
                    self.line(match i.value {
                        Return(_) => format!("return {v};"),
                        Raise(_) => format!("throw new Error(String({v}));"),
                        _ => format!("{current} = {v};"),
                    });
                    if matches!(i.value, Return(_) | Raise(_)) {
                        return Ok(false);
                    }
                }
                Break | Continue => {
                    self.line(if matches!(i.value, Break) {
                        "break;"
                    } else {
                        "continue;"
                    });
                    return Ok(false);
                }
                Recur(args) => {
                    // Evaluate once, left to right, before overwriting any slot.
                    let values = args
                        .iter()
                        .map(|e| self.capture(e, env))
                        .collect::<Result<Vec<_>>>()?;
                    debug_assert_eq!(values.len(), self.params.len());
                    for (i, value) in values.iter().enumerate() {
                        self.line(format!("{} = {value};", self.params[i]));
                    }
                    self.line("continue $tail;");
                    return Ok(false);
                }
                Pipe(p) => {
                    let v = self.pipe(p, env, in_place)?;
                    self.line(format!("{current} = {v};"));
                }
                If(test, a, b) => {
                    let condition = self.expr(test, env, current)?;
                    self.line(format!("if ({condition}) {{"));
                    let yes = self.branch(a, env, b.is_some())?;
                    let no = if let Some(other) = b {
                        self.line("} else {");
                        self.branch(other, env, true)?
                    } else {
                        true
                    };
                    self.line("}");
                    if !yes && !no {
                        return Ok(false);
                    }
                }
                While(test, body) => {
                    let condition = self.expr(test, env, current)?;
                    self.line(format!("while ({condition}) {{"));
                    self.branch(body, env, false)?;
                    self.line("}");
                }
                Each(items, name, body) => {
                    let id = self.fresh();
                    if let Expr::Range(start, end, step) = items {
                        self.modules.insert(Module::Ranges);
                        // Capture operands once in the outer scope. Assigning
                        // to the item must never change the loop's cursor.
                        let first = self.capture(start, env)?;
                        let last = self.capture(end, env)?;
                        let stride = self.capture(step, env)?;
                        let i = self.fresh();
                        self.line(format!("$checkRange({first}, {last}, {stride});"));
                        self.line(format!("for (let {i} = {first}; {stride} > 0 ? {i} <= {last} : {i} >= {last}; {i} += {stride}) {{"));
                        self.line(format!("  let {id} = {i};"));
                    } else {
                        let source = self.expr(items, env, current)?;
                        self.line(format!("for (let {id} of {source}) {{"));
                    }
                    let mut inner = env.clone();
                    inner.vars.insert(name.clone(), id);
                    self.branch(body, &inner, false)?;
                    self.line("}");
                }
                Finally(body, cleanup) => {
                    let mut saved = env.clone();
                    saved.current = self.fresh();
                    self.line(format!("const {} = {current};", saved.current));
                    self.line("try {");
                    let normal = self.branch(body, env, true)?;
                    self.line("} finally {");
                    let clean = self.branch(cleanup, &saved, false)?;
                    self.line("}");
                    if !normal || !clean {
                        return Ok(false);
                    }
                }
                Try(a, name, b) => {
                    self.line("try {");
                    let normal = self.branch(a, env, true)?;
                    self.line("} catch ($error) {");
                    self.line("  if (typeof $Exit !== 'undefined' && $error instanceof $Exit) throw $error;");
                    let id = self.fresh();
                    self.line(format!("  let {id} = {{路径: $error.path ?? '', 消息: $error.message ?? String($error)}};"));
                    let mut inner = env.clone();
                    inner.vars.insert(name.clone(), id);
                    let caught = self.branch(b, &inner, true)?;
                    self.line("}");
                    if !normal && !caught {
                        return Ok(false);
                    }
                }
            }
            if let Some(id) = files {
                if i.value.opens_file() {
                    self.line(format!("{id}.push({current});"));
                }
            }
            if let Some(name) = &i.bind {
                if let Some(id) = env.vars.get(name) {
                    self.line(format!("{id} = {current};"))
                } else {
                    let id = self.fresh();
                    self.line(format!("let {id} = {current};"));
                    env.vars.insert(name.clone(), id);
                }
            }
        }
        Ok(true)
    }
    fn pipe(&mut self, p: &PipeOp, env: &Env, in_place: bool) -> Result<String> {
        use PipeOp::*;
        let c = &env.current;
        let Some(key) = p.operand() else {
            return Ok(c.clone());
        };
        let arg = self.expr(key, env, "$item")?;
        Ok(match p {
            Filter(_) => format!("{c}.filter($item => {arg})"),
            Map(_) => format!("{c}.map($item => {arg})"),
            Sort(_, desc) => {
                self.modules.insert(Module::Lists);
                let direction = if *desc { -1 } else { 1 };
                format!("$sort({c}, $item => {arg}, {direction}, {in_place})")
            }
            Group(_) => {
                self.modules.insert(Module::Lists);
                format!("$group({c}, $item => {arg})")
            }
            As(_) => unreachable!(),
        })
    }
    fn host(&mut self, name: &str, args: &str, in_place: bool) -> Result<String> {
        let spec =
            stdlib::lookup(name).ok_or_else(|| MaError::new(format!("未知标准库函数 {name}")))?;
        self.modules.insert(spec.module);
        if spec.module.decodes() {
            self.decode = true;
            let ty = self
                .decoders
                .next()
                .ok_or_else(|| MaError::new(format!("{name}缺少解码类型")))?;
            return Ok(format!(
                "$decode(await ${name}({args}), {}, '$')",
                schema(ty)?
            ));
        }
        let own = if in_place { ", true" } else { "" };
        Ok(format!("${name}({args}{own})"))
    }
    fn expr(&mut self, e: &Expr, env: &Env, current: &str) -> Result<String> {
        self.value(e, env, current, false)
    }
    fn value(&mut self, e: &Expr, env: &Env, current: &str, in_place: bool) -> Result<String> {
        use Expr::*;
        let mut child = |v: &Expr| self.expr(v, env, current);
        Ok(match e {
            Current => current.into(),
            Var(n) => env.vars[n].clone(),
            Int(n) if n.abs() > 9_007_199_254_740_991 => format!("{n}n"),
            Int(n) => n.to_string(),
            Num(n) => n.to_string(),
            Str(s) => json!(s).to_string(),
            Bool(b) => b.to_string(),
            Null => "null".into(),
            Field(x, key) => field_read(&child(x)?, key),
            SafeField(x, key) => format!("$safeField({}, {})", child(x)?, json!(key)),
            SafeIndex(x, i) => {
                let receiver = child(x)?;
                let index = child(i)?;
                // Keep the subscript in the selected arm, even if it awaits.
                let tmp = self.fresh();
                self.line(format!("let {tmp};"));
                format!("(({tmp} = {receiver}) == null ? null : $index({tmp}, {index}))")
            }
            Index(x, i) => format!("$index({}, {})", child(x)?, child(i)?),
            Binary(op, l, r) => {
                let left = child(l)?;
                let right = child(r)?;
                if matches!(
                    op,
                    BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Mod | BinOp::Pow
                ) {
                    self.modules.insert(Module::Numbers);
                    format!("{}({left}, {right})", operator(*op))
                } else if matches!(op, BinOp::Eq | BinOp::Ne) {
                    let invert = if *op == BinOp::Ne { "!" } else { "" };
                    format!("{invert}$equal({left}, {right})")
                } else {
                    format!("({left} {} {right})", operator(*op))
                }
            }
            Range(start, end, step) => {
                let args = format!("{}, {}, {}", child(start)?, child(end)?, child(step)?);
                self.modules.insert(Module::Ranges);
                format!("$range({args})")
            }
            List(items) => format!(
                "[{}]",
                items
                    .iter()
                    .map(child)
                    .collect::<Result<Vec<_>>>()?
                    .join(", ")
            ),
            Record(fields) => {
                let mut row = vec![];
                for (k, v) in fields {
                    row.push(format!("[{}]: {}", json!(k), child(v)?))
                }
                format!("({{{}}})", row.join(", "))
            }
            Host(name, args) => {
                let args = args
                    .iter()
                    .map(child)
                    .collect::<Result<Vec<_>>>()?
                    .join(", ");
                self.host(name, &args, in_place)?
            }
            Call(name, args) => {
                let args = args
                    .iter()
                    .map(child)
                    .collect::<Result<Vec<_>>>()?
                    .join(", ");
                let (id, is_async) = &self.names[name.as_str()];
                if *is_async {
                    format!("(await {id}({args}))")
                } else {
                    format!("{id}({args})")
                }
            }
            Unary(op, x) => {
                let v = child(x)?;
                match op {
                    UnaryOp::Neg => format!("$neg({v})"),
                    UnaryOp::Not => format!("(!{v})"),
                }
            }
        })
    }
}
fn field_read(value: &str, key: &str) -> String {
    if key == "长" {
        format!("$length({value})")
    } else {
        format!("$field({value}, {})", json!(key))
    }
}
fn operator(b: BinOp) -> &'static str {
    use BinOp::*;
    match b {
        Add => "$add",
        Sub => "$sub",
        Mul => "$mul",
        Div => "$div",
        Mod => "$rem",
        Pow => "$pow",
        Concat => "+",
        Coalesce => "??",
        Eq => "===",
        Ne => "!==",
        Ge => ">=",
        Gt => ">",
        Le => "<=",
        Lt => "<",
        And => "&&",
        Or => "||",
    }
}

#[cfg(test)]
mod tests;
