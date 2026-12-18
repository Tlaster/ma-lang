//! Lower MIR into sequenced C statements. Call arguments are materialized
//! left-to-right before the C call. Never depend on C argument evaluation order.
mod collections;
mod lists;
mod numbers;
mod pipeline;
mod records;
use super::{
    abi::{Abi, Scalar},
    display::show,
    ir::{Instance, Kind, Planner},
    layout::{keep, Shape},
};
use crate::{
    ast::{BinOp, Expr, PipeOp, UnaryOp},
    mir::{MirBlock, MirFn, MirInstr, MirRvalue},
    span::{MaError, Result, Span},
    types::{Type, TypeVarId},
};
use std::{collections::HashMap, fmt::Write};

#[derive(Clone)]
struct Value {
    ty: Kind,
    expr: String,
    // Inclusive bound for U64. MAX means that the full domain is possible.
    upper: u64,
}
impl Value {
    fn new(ty: Kind, expr: impl Into<String>) -> Self {
        Self {
            ty,
            expr: expr.into(),
            upper: u64::MAX,
        }
    }
    fn bounded(mut self, upper: u64) -> Self {
        self.upper = upper;
        self
    }
    fn number(&self) -> Result<String> {
        let f = match self.ty {
            Kind::U64 => "mp_u",
            Kind::I64 => "mp_i",
            Kind::F64 => "mp_f",
            Kind::Num => return Ok(self.expr.clone()),
            _ => return Err(MaError::new("原生算术需要数值")),
        };
        Ok(format!("{f}({})", self.expr))
    }
}
#[derive(Clone, Default)]
struct Env {
    vars: HashMap<String, Value>,
    current: Option<Value>,
}
// An abrupt exit runs the nearest enclosing cleanup before resuming.
// A loop nested inside a protected body installs its own local jumps.
#[derive(Clone)]
struct Edges {
    fail: String,
    ret: String,
    jumps: Option<[String; 2]>,
}
struct Lower<'p, 'a> {
    plan: &'p mut Planner<'a>,
    ret: Kind,
    next: usize,
    code: String,
    location: String,
    edges: Edges,
    drops: Vec<String>,
    params: Vec<Value>,
    type_args: HashMap<TypeVarId, Kind>,
    reuse: Option<*const Expr>,
    expr_types: HashMap<*const Expr, Type>,
}
impl Lower<'_, '_> {
    fn fresh(&mut self) -> String {
        let id = self.next;
        self.next += 1;
        format!("t{id}")
    }
    fn line(&mut self, s: impl std::fmt::Display) {
        self.code.push_str(&self.location);
        writeln!(self.code, "  {s}").unwrap();
    }
    fn check(&mut self) {
        self.line(format!("if (mp->error.code) {}", self.edges.fail));
    }
    fn capture(&mut self, ty: Kind, expr: String, fallible: bool) -> Value {
        let id = self.fresh();
        self.line(format!("{} {id} = {expr}; (void){id};", ty.c()));
        if fallible {
            self.check();
        }
        Value::new(ty, id)
    }
    fn convert(&mut self, v: Value, k: Kind) -> Result<Value> {
        if k == v.ty {
            return Ok(v);
        }
        if v.ty == Kind::Bytes && self.plan.output.layouts.element(k) == Some(Kind::Num) {
            return Ok(Value::new(k, self.sequence(&v)));
        }
        if k == Kind::Bytes && self.plan.output.layouts.element(v.ty) == Some(Kind::Num) {
            return Ok(self.capture(k, format!("mp_pack(mp,{})", v.expr), true));
        }
        if matches!(k, Kind::Data(_)) || matches!(v.ty, Kind::Data(_)) {
            return self.aggregate(v, k);
        }
        let x = v.number()?;
        let expr = match k {
            Kind::Num => return Ok(Value::new(k, x)),
            Kind::U64 => format!("mp_uint(mp,{x},UINT64_MAX)"),
            Kind::I64 => format!("mp_int(mp,{x},INT64_MAX)"),
            Kind::F64 => format!("mp_float(mp,{x})"),
            _ => return Err(MaError::new("原生值的类型不兼容")),
        };
        Ok(self.capture(k, expr, true))
    }
    fn foreign(&mut self, symbol: &str, abi: &Abi, values: Vec<Value>) -> Result<Value> {
        let mut args = Vec::new();
        for (value, kind) in values.into_iter().zip(&abi.args) {
            let arg = match kind {
                Scalar::Bytes => {
                    let value = self.convert(value, Kind::Bytes)?;
                    args.push(format!("{}.data", value.expr));
                    args.push(format!("{}.len", value.expr));
                    continue;
                }
                Scalar::U32 => self.capture(
                    Kind::U64,
                    format!("mp_uint(mp,{},UINT32_MAX)", value.number()?),
                    true,
                ),
                Scalar::I32 => self.capture(
                    Kind::I64,
                    format!("mp_int(mp,{},INT32_MAX)", value.number()?),
                    true,
                ),
                _ => self.convert(value, Kind::scalar(*kind))?,
            };
            args.push(arg.expr);
        }
        let ty = Kind::scalar(abi.result);
        if !abi.checked {
            return Ok(self.capture(ty, format!("{symbol}({})", args.join(", ")), false));
        }
        let out = self.fresh();
        self.line(format!("{} {out};", abi.result.c()));
        args.push(format!("&{out}"));
        let status = self.fresh();
        self.line(format!("int32_t {status} = {symbol}({});", args.join(", ")));
        let report = if self.plan.output.entry.is_some() {
            "mp_host_error"
        } else {
            "mp_fail"
        };
        self.line(format!(
            "if ({status}) {report}(mp, {status}, MP_TEXT(\"{symbol}\"));"
        ));
        self.check();
        Ok(Value::new(ty, out))
    }
    fn inferred(&mut self, e: &Expr) -> Kind {
        let ty = &self.expr_types[&std::ptr::from_ref(e)];
        self.plan.output.layouts.resolve(ty, &self.type_args)
    }
    fn expr(&mut self, e: &Expr, env: &Env, at: &Span, expected: Option<Kind>) -> Result<Value> {
        // ABI narrowing is an explicit check. Reject provably invalid results
        // before C emission; dynamic values go through the same checked casts.
        if self.plan.explicit_abi {
            match (expected, e) {
                (Some(Kind::F64), Expr::Int(n)) if (*n as f64) as i128 != *n => {
                    return Err(at.error("整数不能无损转浮点"))
                }
                (Some(Kind::U64 | Kind::I64), Expr::Num(_) | Expr::Binary(BinOp::Div, ..)) => {
                    return Err(at.error("浮点结果传给整数接口需要显式的数值检查"))
                }
                (Some(Kind::U64), Expr::Int(n)) if *n < 0 => {
                    return Err(at.error("整数超出无符号接口范围"))
                }
                (Some(Kind::I64), Expr::Int(n)) if *n > i64::MAX as i128 => {
                    return Err(at.error("整数超出有符号接口范围"))
                }
                _ => (),
            }
        } else if expected == Some(Kind::F64) && self.plan.output.entry.is_none() {
            if let Expr::Int(n) = e {
                return Ok(Value::new(Kind::F64, format!("({:?})", *n as f64)));
            }
        }
        let inferred = self.inferred(e);
        let child = |this: &mut Self, e: &Expr| this.expr(e, env, at, None);
        Ok(match e {
            Expr::Record(fields) => {
                let row = self.slot(inferred);
                for (pos, (name, expr)) in fields.iter().enumerate() {
                    let (index, k) = self
                        .plan
                        .output
                        .layouts
                        .field(inferred, name)
                        .ok_or_else(|| at.error(format!("记录缺少字段 {name}")))?;
                    let v = child(self, expr)?;
                    let v = self.convert(v, k)?;
                    self.line(format!(
                        "{0}.f{index}={1};{0}.order[{index}]={2};",
                        row.expr,
                        v.expr,
                        pos + 1
                    ));
                }
                row
            }
            Expr::List(items) => self.list(items, inferred, env, at)?,
            Expr::Range(a, b, s) => {
                let [a, b, s] = self.range([a, b, s], env, at)?;
                self.capture(inferred, format!("mp_range(mp,{a},{b},{s})"), true)
            }
            Expr::Bool(v) => Value::new(Kind::Bool, if *v { "1" } else { "0" }),
            Expr::Str(s) => Value::new(Kind::Text, super::layout::literal(s)),
            Expr::Null => self.slot(inferred),
            Expr::Index(..) | Expr::Field(..) | Expr::SafeField(..) | Expr::SafeIndex(..) => {
                self.access(e, inferred, env, at)?
            }
            Expr::Unary(UnaryOp::Not, x) => {
                let v = child(self, x)?;
                self.capture(Kind::Bool, format!("!({})", v.expr), false)
            }
            Expr::Current => env.current.clone().ok_or_else(|| at.error("缺少其"))?,
            Expr::Var(name) => {
                let v = env
                    .vars
                    .get(name)
                    .cloned()
                    .ok_or_else(|| at.error(format!("找不到变量 {name}")))?;
                if matches!(
                    self.plan.output.layouts.shape(v.ty),
                    Some(Shape::Optional(..))
                ) && !matches!(
                    self.plan.output.layouts.shape(inferred),
                    Some(Shape::Optional(..))
                ) {
                    self.convert(v, inferred)?
                } else {
                    v
                }
            }
            Expr::Int(n) if *n < 0 => Value::new(
                Kind::I64,
                if *n == i64::MIN as i128 {
                    "INT64_MIN".to_string()
                } else {
                    format!("(-INT64_C({}))", -n)
                },
            ),
            Expr::Int(n) => Value::new(Kind::U64, format!("UINT64_C({n})")).bounded(*n as u64),
            Expr::Num(n) => Value::new(Kind::F64, format!("({n:?})")),
            Expr::Unary(UnaryOp::Neg, x) => {
                let v = child(self, x)?;
                self.capture(Kind::Num, format!("mp_neg(mp,{})", v.number()?), true)
            }
            Expr::Binary(op, a, b) => {
                let left = child(self, a)?;
                if *op == BinOp::Coalesce {
                    return self.fallback(left, b, env, at, inferred);
                }
                if matches!(op, BinOp::Eq | BinOp::Ne)
                    && (matches!(**a, Expr::Null) || matches!(**b, Expr::Null))
                {
                    let right = child(self, b)?;
                    let other = if matches!(**a, Expr::Null) {
                        right
                    } else {
                        left
                    };
                    let present = self.present(&other, false);
                    return Ok(Value::new(
                        Kind::Bool,
                        if *op == BinOp::Eq {
                            format!("!({present})")
                        } else {
                            present
                        },
                    ));
                }
                if matches!(op, BinOp::And | BinOp::Or) {
                    let result = self.capture(Kind::Bool, left.expr, false);
                    self.line(format!(
                        "if ({}{}) {{",
                        if *op == BinOp::Or { "!" } else { "" },
                        result.expr
                    ));
                    let rhs = child(self, b)?;
                    self.line(format!("{} = {}; }}", result.expr, rhs.expr));
                    return Ok(result);
                }
                let right = child(self, b)?;
                if *op == BinOp::Concat {
                    self.plan.output.modules.insert(crate::stdlib::Module::Text);
                    return Ok(self.capture(
                        Kind::Text,
                        format!("mp_concat(mp,{},{})", left.expr, right.expr),
                        true,
                    ));
                }
                if matches!(
                    op,
                    BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge
                ) {
                    return self.compare(*op, &left, &right, at);
                }
                if left.ty == Kind::U64
                    && right.ty == Kind::U64
                    && matches!(op, BinOp::Add | BinOp::Mul | BinOp::Mod)
                {
                    return Ok(self.unsigned(*op, &left, &right));
                }
                if left.ty.local() != Kind::Num || right.ty.local() != Kind::Num {
                    return Err(at.error("原生目标不支持该运算"));
                }
                let pair = format!("mp,{},{}", left.number()?, right.number()?);
                let code = match op {
                    BinOp::Add => format!("mp_add({pair},0)"),
                    BinOp::Sub => format!("mp_add({pair},1)"),
                    BinOp::Mul => format!("mp_mul({pair})"),
                    BinOp::Div => format!("mp_divide({pair})"),
                    BinOp::Mod => format!("mp_rem({pair})"),
                    BinOp::Pow => format!("mp_pow({pair})"),
                    _ => return Err(at.error("该运算尚不支持原生目标")),
                };
                self.capture(Kind::Num, code, true)
            }
            Expr::Call(name, args) => {
                let values = args
                    .iter()
                    .map(|e| child(self, e))
                    .collect::<Result<Vec<_>>>()?;
                if let Some((symbol, abi)) = self.plan.output.imports.get(name).cloned() {
                    return self.foreign(&symbol, &abi, values);
                }
                let (id, ty) = self.plan.request(
                    name,
                    values.iter().map(|v| v.ty).collect(),
                    numbers::argument_limit(&values),
                    expected
                        .filter(|k| !matches!(k, Kind::Data(_)))
                        .unwrap_or(inferred),
                    at,
                )?;
                let mut args = vec!["mp".to_string()];
                args.extend(values.into_iter().map(|v| v.expr));
                self.capture(ty, format!("mp_fn{id}({})", args.join(", ")), true)
            }
            Expr::Host(name, args) => {
                let args = args
                    .iter()
                    .map(|e| child(self, e))
                    .collect::<Result<Vec<_>>>()?;
                if let Some(v) = self.collection(name, &args, inferred, self.reuse == Some(e))? {
                    return Ok(v);
                }
                if let Some(v) = self.list_call(name, &args, inferred, at)? {
                    return Ok(v);
                }
                self.host(name, &args, at)?
            }
        })
    }
    fn text(&mut self, v: &Value, display: bool, at: &Span) -> Result<Value> {
        Ok(match v.ty {
            Kind::Text => v.clone(),
            Kind::Bool => Value::new(
                Kind::Text,
                format!("({}?MP_TEXT(\"true\"):MP_TEXT(\"false\"))", v.expr),
            ),
            Kind::Unit => Value::new(Kind::Text, "MP_TEXT(\"undefined\")"),
            Kind::Error | Kind::Bytes => return Err(at.error("请先选取具体的数值或文本")),
            _ => self.capture(
                Kind::Text,
                format!("mp_format(mp,{}, {})", v.number()?, i32::from(display)),
                true,
            ),
        })
    }
    // Each exit unwinds only the scopes it leaves. An explicit close
    // disarms this fallback even if the close itself reports an error.
    fn on_exit(&mut self, drop: String) {
        let wrap = |edge: &mut String| *edge = format!("{{ {drop} {edge} }}");
        wrap(&mut self.edges.fail);
        wrap(&mut self.edges.ret);
        if let Some(jumps) = &mut self.edges.jumps {
            for edge in jumps {
                wrap(edge)
            }
        }
        self.drops.push(drop);
    }
    fn host(&mut self, name: &str, args: &[Value], at: &Span) -> Result<Value> {
        if let Some(host) = crate::stdlib::lookup(name) {
            self.plan.output.modules.insert(host.module);
        }
        if let ("长", [x]) = (name, args) {
            return self
                .field(x, "长")
                .ok_or_else(|| at.error("长需要容器、文本或同名字段"));
        }
        match (name, args) {
            ("位与" | "位或" | "异或" | "左移" | "右移", [a, b]) => {
                let op = match name {
                    "位与" => "MP_AND",
                    "位或" => "MP_OR",
                    "异或" => "MP_XOR",
                    "左移" => "MP_SHL",
                    _ => "MP_SHR",
                };
                let code = format!("mp_bits(mp,{},{},{op})", a.number()?, b.number()?);
                return Ok(self.capture(Kind::U64, code, true));
            }
            ("读小端" | "读大端" | "写小端" | "写大端", [src, n, width]) => {
                let list = self.plan.output.layouts.intern(Shape::List(Kind::Num));
                let (ty, op) = if name.starts_with('写') {
                    self.plan
                        .output
                        .modules
                        .insert(crate::stdlib::Module::Buffers);
                    (list, "mp_write_word")
                } else {
                    (Kind::U64, "mp_read_word")
                };
                let big = i32::from(name.ends_with("大端"));
                let code = format!(
                    "{op}(mp,{},{},{},{big})",
                    self.sequence(src),
                    n.number()?,
                    width.number()?
                );
                return Ok(self.capture(ty, code, true));
            }
            ("空册", []) => return Ok(Value::new(Kind::Bytes, "(mp_view){0}")),
            ("添字节", [bytes, n]) => {
                if matches!(bytes.ty, Kind::Data(_)) {
                    return Ok(self.capture(
                        bytes.ty,
                        format!("mp_push_byte(mp,{},{})", bytes.expr, n.number()?),
                        true,
                    ));
                }
                let bytes = self.convert(bytes.clone(), Kind::Bytes)?;
                return Ok(self.capture(
                    Kind::Bytes,
                    format!("mp_append(mp,{}, {})", bytes.expr, n.number()?),
                    true,
                ));
            }
            _ => (),
        }
        if self.plan.output.entry.is_none() && !matches!(name, "化文" | "化数") {
            return Err(at.error(format!(
                "原生纯库不支持标准库函数 {name}，请在命令行入口中调用"
            )));
        }
        let (kind, code) = match (name, args) {
            ("开卷" | "开写卷", [path]) => {
                let slot = self.fresh();
                let write = i32::from(name == "开写卷");
                self.line(format!(
                    "mp_file {slot}={{mp_open(mp,{},{write},1),{write}}};",
                    path.expr
                ));
                self.check();
                self.on_exit(format!("mp_close(NULL,&{slot});"));
                return Ok(Value::new(Kind::File, format!("&{slot}")));
            }
            ("读块", [file, n]) => (
                Kind::Bytes,
                format!("mp_read_chunk(mp,{},{})", file.expr, n.number()?),
            ),
            ("写块", [file, bytes]) => (
                Kind::Unit,
                format!(
                    "mp_write_chunk(mp,{},{})",
                    file.expr,
                    self.convert(bytes.clone(), Kind::Bytes)?.expr
                ),
            ),
            ("合卷", [file]) => (Kind::Unit, format!("mp_close(mp,{})", file.expr)),
            ("读字节", [path, limit]) => (
                Kind::Bytes,
                format!("mp_read(mp,{},1,{})", path.expr, limit.number()?),
            ),
            ("读字节", [path]) => (
                Kind::Bytes,
                format!("mp_read(mp,{},1,mp_u(SIZE_MAX))", path.expr),
            ),
            ("读", [path]) => (
                Kind::Text,
                format!("mp_read(mp,{},0,mp_u(SIZE_MAX))", path.expr),
            ),
            ("写" | "写字节", [path, data]) => (
                Kind::Unit,
                format!(
                    "mp_write(mp,{},{},{})",
                    path.expr,
                    i32::from(name == "写字节"),
                    if name == "写字节" {
                        self.convert(data.clone(), Kind::Bytes)?.expr
                    } else {
                        data.expr.clone()
                    }
                ),
            ),
            ("印", [v]) => {
                if matches!(v.ty, Kind::Data(_) | Kind::Bytes) {
                    if v.ty == Kind::Bytes {
                        self.plan
                            .output
                            .layouts
                            .intern(super::layout::Shape::List(Kind::Num));
                    }
                    self.plan.output.layouts.display = true;
                    self.line(show(v.ty, &v.expr, "0", "NULL"));
                    self.line("if(putchar('\\n')==EOF || ferror(stdout))mp_fail(mp,3,MP_TEXT(\"写入失败\"));");
                } else if v.ty.local() == Kind::Num {
                    self.line(format!("mp_print_number(mp,{});", v.number()?));
                } else {
                    let text = self.text(v, true, at)?;
                    self.line(format!("mp_print(mp,{});", text.expr));
                }
                self.check();
                return Ok(v.clone());
            }
            ("化文", [v]) => return self.text(v, false, at),
            ("化数", [v]) => (Kind::Num, format!("mp_parse(mp,{})", v.expr)),
            ("参数", [n]) => (Kind::Text, format!("mp_arg(mp,{})", n.number()?)),
            ("参数个数", []) => (Kind::U64, "(uint64_t)mp->argc".to_string()),
            ("退出", [n]) => (Kind::Unit, format!("mp_exit(mp,{})", n.number()?)),
            _ => return Err(at.error(format!("原生目标不支持标准库函数 {name}"))),
        };
        Ok(self.capture(kind, code, true))
    }
    fn assign(&mut self, dest: &Value, v: Value) -> Result<()> {
        let v = self.convert(v, dest.ty)?;
        self.line(format!("{} = {};", dest.expr, v.expr));
        Ok(())
    }
    fn local_kind(&mut self, name: &str, slot: &Value) {
        if slot.ty.local() == Kind::Num {
            writeln!(self.plan.output.trace, "  local {name} {:?}", slot.ty).unwrap();
        }
    }
    fn binding(&mut self, v: Value) -> Result<Value> {
        if v.ty == Kind::Bytes {
            let list = self.plan.output.layouts.intern(Shape::List(Kind::Num));
            return Ok(self.capture(list, self.sequence(&v), false));
        }
        self.local(v)
    }
    fn local(&mut self, v: Value) -> Result<Value> {
        let ty = v.ty.local();
        let v = self.convert(v, ty)?;
        Ok(self.capture(ty, v.expr, false))
    }
    fn slot(&mut self, ty: Kind) -> Value {
        self.capture(ty, format!("({}){{0}}", ty.c()), false)
    }
    fn done(&mut self, v: Value) -> Result<()> {
        // A return unconditionally replaced by 终 need not have the
        // function's result type. Its expression has already been evaluated.
        if v.ty.local() == self.ret.local() || matches!(self.ret, Kind::Data(_)) {
            let v = self.convert(v, self.ret)?;
            self.line(format!("mp_result = {};", v.expr));
        }
        self.line(self.edges.ret.clone());
        Ok(())
    }
    fn branch(
        &mut self,
        b: &MirBlock,
        mut env: Env,
        tail: bool,
        dest: Option<&Value>,
    ) -> Result<bool> {
        let live = self.block(b, &mut env, tail)?;
        if live {
            if let (Some(dst), Some(value)) = (dest, env.current) {
                self.assign(dst, value)?;
            }
        }
        Ok(live)
    }
    fn range(&mut self, operands: [&Expr; 3], env: &Env, at: &Span) -> Result<[String; 3]> {
        let mut values = Vec::new();
        for e in operands {
            values.push(self.expr(e, env, at, None)?);
        }
        let mut result = [String::new(), String::new(), String::new()];
        for ((slot, v), part) in result.iter_mut().zip(values).zip(["起点", "终点", "步长"]) {
            *slot = self
                .capture(
                    Kind::I64,
                    format!(
                        "mp_range_int(mp,{},MP_TEXT(\"区间.{part}\"),MP_TEXT(\"区间.{part} 需要安全整数\"))",
                        v.number()?
                    ),
                    true,
                )
                .expr;
        }
        self.line(format!(
            "if (!{}) mp_fail_at(mp,6,MP_TEXT(\"区间.步长\"),MP_TEXT(\"区间.步长 不能为0\"));",
            result[2]
        ));
        self.check();
        Ok(result)
    }
    fn scope(&mut self, env: &Env, inst: &MirInstr) -> String {
        if !self.plan.loop_needs_cleanup(inst) {
            return String::new();
        }
        let mark = self.fresh();
        self.line(format!("struct mp_block *{mark}=mp->blocks;"));
        rewind(&mark, env.vars.values())
    }
    fn loop_body(&mut self, body: &MirBlock, env: Env, release: &str) -> Result<()> {
        let outer = self
            .edges
            .jumps
            .replace(["break;".into(), format!("{{ {release} continue; }}")]);
        if self.branch(body, env, false, None)? && !release.is_empty() {
            self.line(release);
        }
        self.edges.jumps = outer;
        self.line("}");
        if !release.is_empty() {
            self.line(release);
        }
        Ok(())
    }

    fn protected(
        &mut self,
        body: &MirBlock,
        cleanup: &MirBlock,
        env: &Env,
        dst: &Value,
    ) -> Result<bool> {
        let outer = self.edges.clone();
        let label = self.fresh();
        let action = self.capture(Kind::Unit, "0".into(), false).expr;
        let jump = |code| format!("{{ {action}={code}; goto {label}; }}");
        self.edges = Edges {
            fail: jump(1),
            ret: jump(2),
            jumps: outer.jumps.as_ref().map(|_| [jump(3), jump(4)]),
        };
        self.line("{");
        let normal = self.branch(body, env.clone(), false, Some(dst))?;
        if normal {
            self.check();
        }
        self.line(format!("}} {label}: ;"));
        self.edges = outer;
        let error = self
            .capture(Kind::Error, "mp->error".to_string(), false)
            .expr;
        self.line("mp->error=(mp_error){0};");
        let exiting = if self.plan.output.entry.is_some() {
            let v = self.capture(Kind::Bool, "mp->exiting".into(), false);
            self.line("mp->exiting=0;");
            format!("mp->exiting={};", v.expr)
        } else {
            String::new()
        };
        self.line("{");
        let clean = self.branch(cleanup, env.clone(), false, None)?;
        self.line("}");
        if clean {
            self.line(format!(
                "if ({action}==1) {{ mp->error={error}; {exiting} {} }}",
                self.edges.fail
            ));
            if let Some([stop, more]) = self.edges.jumps.clone() {
                self.line(format!("if ({action}==3) {stop}"));
                self.line(format!("if ({action}==4) {more}"));
            }
            // If the protected body has no fallthrough, the only action
            // left after errors and loop transfers is a pending return.
            if normal {
                self.line(format!("if ({action}==2) {}", self.edges.ret));
            } else {
                self.line(self.edges.ret.clone());
            }
        }
        Ok(normal && clean)
    }
    fn block(&mut self, b: &MirBlock, env: &mut Env, tail: bool) -> Result<bool> {
        let edges = self.edges.clone();
        let depth = self.drops.len();
        let location = self.location.clone();
        let normal = self.statements(b, env, tail)?;
        self.location = location;
        if normal {
            self.drop_since(depth);
        }
        self.drops.truncate(depth);
        self.edges = edges;
        Ok(normal)
    }
    fn drop_since(&mut self, depth: usize) {
        for i in (depth..self.drops.len()).rev() {
            self.line(self.drops[i].clone());
        }
    }
    fn statements(&mut self, b: &MirBlock, env: &mut Env, tail: bool) -> Result<bool> {
        use MirRvalue::*;
        for (i, inst) in b.code.iter().enumerate() {
            let at = &inst.span;
            if self.plan.output.debug {
                let path = serde_json::to_string(&at.file).unwrap().replace('?', "\\?");
                self.location = format!("#line {} {path}\n", at.line.max(1));
            }
            let last = tail && i + 1 == b.code.len();
            let kind = self.plan.output.layouts.resolve(&inst.ty, &self.type_args);
            // Each operand belongs to this immutable MIR body. Index its nodes
            // once, including operands of a tail call rewritten to Recur.
            let mut types = inst.operand_types.iter();
            let mut register = |e: &Expr, types: &mut std::slice::Iter<Type>| {
                e.visit(&mut |node| {
                    if let Some(t) = types.next() {
                        self.expr_types.insert(node, t.clone());
                    }
                });
            };
            match &inst.value {
                Eval(e) | Return(e) | Raise(e) | If(e, ..) | While(e, ..) | Each(e, ..) => {
                    register(e, &mut types)
                }
                Pipe(p) => {
                    if let Some(e) = p.operand() {
                        register(e, &mut types)
                    }
                }
                Recur(es) => {
                    types.next();
                    for e in es {
                        register(e, &mut types);
                    }
                }
                _ => (),
            }
            debug_assert!(types.next().is_none());
            let value = match &inst.value {
                Eval(e) | Return(e) => {
                    let returns = matches!(inst.value, Return(_));
                    // A function that only raises has no concrete result of its
                    // own. Use the surviving branch's type at this call site.
                    let expected = if last || returns {
                        Some(self.ret)
                    } else if matches!(e, Expr::Call(..)) {
                        Some(kind)
                    } else {
                        None
                    };
                    self.reuse = inst
                        .write
                        .filter(|(u, t)| crate::mir::can_update_in_place(*u, *t))
                        .map(|_| std::ptr::from_ref(e));
                    let v = self.expr(e, env, at, expected)?;
                    if returns {
                        self.done(v)?;
                        return Ok(false);
                    }
                    v
                }
                Pipe(p) => self.pipeline(p, env, kind, at)?,
                If(cond, a, b) => {
                    let test = self.expr(cond, env, at, None)?;
                    let dst = b.as_ref().map(|_| self.slot(kind));
                    self.line(format!("if ({}) {{", test.expr));
                    let yes = self.branch(a, env.clone(), last && b.is_some(), dst.as_ref())?;
                    if let Some(b) = b {
                        self.line("} else {");
                        let no = self.branch(b, env.clone(), last, dst.as_ref())?;
                        self.line("}");
                        if !yes && !no {
                            return Ok(false);
                        }
                        dst.unwrap()
                    } else {
                        self.line("}");
                        continue;
                    }
                }
                While(test, body) => {
                    let release = self.scope(env, inst);
                    let mut inner = env.clone();
                    if let Some(init) = b.code[..i].last() {
                        numbers::bound_induction(&mut inner, init, test, body);
                    }
                    self.line("for (;;) {");
                    let cond = self.expr(test, &inner, at, None)?;
                    self.line(format!("if (!{}) break;", cond.expr));
                    self.loop_body(body, inner, &release)?;
                    continue;
                }
                Each(Expr::Range(start, end, step), item, body) => {
                    let [a, b, s] = self.range([start, end, step], env, at)?;
                    let release = self.scope(env, inst);
                    let j = self.fresh();
                    self.line(format!(
                        "for (int64_t {j}={a}; {s}>0 ? {j}<={b} : {j}>={b}; {j}+={s}) {{"
                    ));
                    let mut inner = env.clone();
                    // Keep the signed induction variable, including for descending
                    // ranges that step through zero. Only the exposed item narrows.
                    let slot = if writes(body, item) {
                        self.local(Value::new(Kind::I64, j))?
                    } else if let Some(limit) = numbers::range_limit(start, end, step) {
                        self.capture(Kind::U64, format!("(uint64_t){j}"), false)
                            .bounded(limit)
                    } else {
                        Value::new(Kind::I64, j)
                    };
                    self.local_kind(item, &slot);
                    inner.vars.insert(item.clone(), slot);
                    self.loop_body(body, inner, &release)?;
                    continue;
                }
                Each(sequence, item, body) => {
                    let sequence = self.expr(sequence, env, at, None)?;

                    // Rebinding the original name in the loop cannot replace this view.
                    let seq = self.local(sequence)?;
                    let view = &seq.expr;
                    let release = self.scope(env, inst);
                    let j = self.fresh();
                    self.line(format!("for (size_t {j}=0; {j}<{view}.len; ++{j}) {{"));
                    let mut inner = env.clone();
                    let element = self.element(&seq, &j, at)?;
                    let slot = if element.ty == Kind::U64 && !writes(body, item) {
                        self.capture(element.ty, element.expr, false)
                            .bounded(element.upper)
                    } else {
                        self.local(element)?
                    };
                    self.local_kind(item, &slot);
                    inner.vars.insert(item.clone(), slot);
                    self.loop_body(body, inner, &release)?;
                    continue;
                }
                Break | Continue => {
                    let jumps = self
                        .edges
                        .jumps
                        .as_ref()
                        .ok_or_else(|| at.error("跳转需要循环"))?;
                    self.line(jumps[usize::from(matches!(inst.value, Continue))].clone());
                    return Ok(false);
                }
                Raise(e) => {
                    let v = self.expr(e, env, at, None)?;
                    match v.ty {
                        Kind::Text => self.line(format!("mp_fail(mp,6,{});", v.expr)),
                        Kind::Bool => self.line(format!(
                            "mp_fail(mp,6,{}?MP_TEXT(\"true\"):MP_TEXT(\"false\"));",
                            v.expr
                        )),
                        _ if matches!(e, Expr::Null) => {
                            self.line("mp_fail(mp,6,MP_TEXT(\"null\"));")
                        }
                        _ if matches!(e,Expr::Int(n) if *n>=0&&*n<=i32::MAX as i128) => {
                            let Expr::Int(n) = e else { unreachable!() };
                            let code = if *n == 0 { 6 } else { *n };
                            self.line(format!("mp_fail(mp,{code},MP_TEXT(\"{n}\"));"));
                        }
                        Kind::Num | Kind::U64 | Kind::I64 | Kind::F64 => {
                            let code = self.capture(
                                Kind::U64,
                                format!("mp_uint(mp,{},INT32_MAX)", v.number()?),
                                true,
                            );
                            self.line(format!(
                                "mp_fail(mp,{} ? (int32_t){} : 6,{} == 2 ? MP_TEXT(\"短输入\") : MP_TEXT(\"程序报错\"));",
                                code.expr, code.expr, code.expr
                            ));
                        }
                        _ => return Err(at.error("原生崩需要消息或错误码")),
                    }
                    self.line(self.edges.fail.clone());
                    return Ok(false);
                }
                Finally(body, cleanup) => {
                    let dst = self.slot(kind);
                    if !self.protected(body, cleanup, env, &dst)? {
                        return Ok(false);
                    }
                    dst
                }
                Try(body, error, handler) => {
                    let dst = self.slot(kind);
                    let catch = self.fresh();
                    let end = self.fresh();
                    let parent = std::mem::replace(&mut self.edges.fail, format!("goto {catch};"));
                    self.line("{");
                    let yes = self.branch(body, env.clone(), last, Some(&dst))?;
                    if yes {
                        self.check();
                    }
                    self.edges.fail = parent;
                    self.line(format!("}} goto {end};\n{catch}: {{"));
                    if self.plan.output.entry.is_some() {
                        self.line(format!("if (mp->exiting) {}", self.edges.fail));
                    }
                    let record = self.plan.output.layouts.intern(Shape::Record(vec![
                        ("消息".into(), Kind::Text),
                        ("路径".into(), Kind::Text),
                    ]));
                    let caught = self.capture(
                        record,
                        format!(
                            "({}){{.order={{2,1}},.f0=mp->error.message,.f1=mp->error.path}}",
                            record.c()
                        ),
                        false,
                    );
                    self.line("mp->error = (mp_error){0};");
                    let mut inner = env.clone();
                    inner.vars.insert(error.clone(), caught);
                    let no = self.branch(handler, inner, last, Some(&dst))?;
                    self.line(format!("}} {end}: ;"));
                    if !yes && !no {
                        return Ok(false);
                    }
                    dst
                }
                Recur(args) => {
                    let mut values = Vec::new();
                    for e in args {
                        let v = self.expr(e, env, at, None)?;
                        values.push(self.local(v)?);
                    }
                    for (dest, v) in self.params.clone().iter().zip(values) {
                        self.assign(dest, v)?;
                    }
                    self.drop_since(0);
                    if self.plan.output.memory {
                        self.line(rewind("mp_frame", &self.params));
                    }
                    self.line("goto mp_tail;");
                    return Ok(false);
                }
            };
            // A rebind changes the local slot, never an older snapshot of 其.
            let value = if matches!(inst.value, Eval(Expr::Var(_))) {
                self.capture(value.ty, value.expr, false)
                    .bounded(value.upper)
            } else {
                value
            };
            if let Some(name) = &inst.bind {
                if let Some(slot) = env.vars.get(name) {
                    self.assign(slot, value.clone())?;
                } else {
                    let slot = if matches!(value.ty, Kind::U64 | Kind::I64)
                        && !incompatible(&b.code[i + 1..], name, Some(value.ty))
                    {
                        let slot = self.capture(value.ty, value.expr.clone(), false);
                        // Even a representation-preserving write can widen the value.
                        if value.upper != u64::MAX && !incompatible(&b.code[i + 1..], name, None) {
                            slot.bounded(value.upper)
                        } else {
                            slot
                        }
                    } else {
                        self.binding(value.clone())?
                    };
                    self.local_kind(name, &slot);
                    env.vars.insert(name.clone(), slot);
                }
            }
            env.current = Some(value);
        }
        Ok(true)
    }
}
// Preserve the backing storage of live views and the values nested in
// aggregates. The generated keep functions follow the concrete layout.
fn rewind<'a>(mark: &str, values: impl IntoIterator<Item = &'a Value>) -> String {
    let values = values.into_iter().collect::<Vec<_>>();
    let mut retained = values
        .iter()
        .filter(|v| matches!(v.ty, Kind::Data(_)))
        .map(|v| keep(v.ty, &v.expr, mark))
        .collect::<Vec<_>>();
    retained.sort_unstable();
    retained.dedup();
    let mut views = values
        .into_iter()
        .filter(|v| matches!(v.ty, Kind::Text | Kind::Bytes))
        .map(|v| v.expr.as_str())
        .collect::<Vec<_>>();
    views.sort_unstable();
    views.dedup();
    let release = if views.is_empty() {
        format!("mp_rewind(mp,{mark},NULL,0);")
    } else {
        format!(
            "mp_rewind(mp,{mark},(mp_view[]){{{}}},{});",
            views.join(","),
            views.len()
        )
    };
    format!("{}{release}", retained.concat())
}

pub(super) fn function(p: &mut Planner<'_>, key: &Instance, f: &MirFn) -> Result<String> {
    let mut type_args = HashMap::new();
    for ((_, t), k) in f.params.iter().zip(&key.args) {
        p.output.layouts.bind(t, *k, &mut type_args);
    }
    p.output.layouts.bind(&f.ret_type, key.ret, &mut type_args);
    let mut lower = Lower {
        plan: p,
        ret: key.ret,
        next: 0,
        code: String::new(),
        location: String::new(),
        edges: Edges {
            fail: format!("return ({}){{0}};", key.ret.c()),
            ret: "return mp_result;".into(),
            jumps: None,
        },
        params: vec![],
        drops: vec![],
        type_args,
        reuse: None,
        expr_types: HashMap::new(),
    };
    lower.line(format!(
        "(void)mp; {} mp_result={{0}}; (void)mp_result;",
        key.ret.c()
    ));
    if lower.plan.needs_frame(f) {
        lower.line("struct mp_block *mp_frame=mp->blocks;");
        let output = Value::new(key.ret, "mp_result");
        let success = rewind("mp_frame", [&output]);
        lower.edges.ret = format!("{{ {success} return mp_result; }}");
        lower.edges.fail = format!(
            "{{ mp_rewind(mp,mp_frame,NULL,0); return ({}){{0}}; }}",
            key.ret.c()
        );
    }
    let mut env = Env::default();
    for (i, ((name, _), ty)) in f.params.iter().zip(&key.args).enumerate() {
        let mut v = Value::new(*ty, format!("p{i}"));
        lower.line(format!("(void)p{i};"));
        if f.tail_recursive || writes(&f.body, name) {
            v = lower.binding(v)?;
        } else if *ty == Kind::U64 {
            v = v.bounded(key.unsigned_limit);
        }
        lower.params.push(v.clone());
        env.vars.insert(name.clone(), v);
    }
    if f.tail_recursive {
        lower.line("mp_tail: ;");
    }
    if let Some(v) = lower.params.first().cloned() {
        env.current = Some(lower.capture(v.ty, v.expr, false).bounded(v.upper));
    }
    if lower.block(&f.body, &mut env, !f.name.is_empty())? {
        if f.name.is_empty() || key.ret == Kind::Unit {
            lower.line(lower.edges.ret.clone());
            return Ok(lower.code);
        }
        let v = env
            .current
            .ok_or_else(|| MaError::new(format!("{} 缺少返回值", f.name)))?;
        lower.done(v)?;
    }
    Ok(lower.code)
}

// Prove the representation is closed over every future assignment, including
// loop back edges. A different binding inside 遍 or 败得 cannot affect it.
fn writes(block: &MirBlock, name: &str) -> bool {
    incompatible(&block.code, name, None)
}
fn incompatible(code: &[MirInstr], name: &str, kind: Option<Kind>) -> bool {
    use MirRvalue::*;
    let invalid = |b: &MirBlock| incompatible(&b.code, name, kind);
    code.iter().any(|s| {
        if s.bind.as_deref() == Some(name) {
            match (&s.value, kind) {
                (Eval(e), Some(k)) if preserves(e, name, k) => (),
                _ => return true,
            }
        }
        match &s.value {
            If(_, a, b) => invalid(a) || b.as_ref().is_some_and(invalid),
            While(_, a) => invalid(a),
            Each(_, n, a) => n != name && invalid(a),
            Try(a, n, b) => invalid(a) || (n != name && invalid(b)),
            Finally(a, b) => invalid(a) || invalid(b),
            _ => false,
        }
    })
}
fn preserves(expr: &Expr, name: &str, kind: Kind) -> bool {
    match expr {
        Expr::Var(n) => n == name,
        Expr::Int(n) => match kind {
            Kind::U64 => u64::try_from(*n).is_ok(),
            Kind::I64 => i64::try_from(*n).is_ok(),
            _ => false,
        },
        Expr::Host(n, _) if kind == Kind::U64 => matches!(
            n.as_str(),
            "读小端" | "读大端" | "位与" | "位或" | "异或" | "左移" | "右移" | "参数个数"
        ),
        Expr::Binary(BinOp::Add | BinOp::Mul | BinOp::Mod, a, b) if kind == Kind::U64 => {
            preserves(a, name, kind) && preserves(b, name, kind)
        }
        _ => false,
    }
}
