//! Inference runs dependency-first. Recursion shares a signature until a whole
//! component is checked; subsequent pure calls receive fresh type and row ids.
use crate::{
    ast::*,
    span::{Result, Span},
    types::*,
};
use std::collections::{HashMap, HashSet};
mod effects;
mod solve;
use solve::{list, optional, Solver};
#[cfg(test)]
mod tests;

#[derive(Default, Clone)]
struct Env {
    locals: HashMap<String, Type>,
    // A known write can narrow reads without changing the slot's declared type.
    narrowed: HashMap<String, Type>,
    current: Option<Type>,
    in_loop: bool,
}
impl Env {
    fn forget_writes(&mut self, statement: &Stmt) {
        self.narrowed
            .retain(|name, _| !statement.writes_outer(name));
    }
}
struct Checker<'a> {
    solver: Solver,
    schemas: HashMap<&'a str, &'a TypeDecl>,
    functions: HashMap<String, Signature>,
    effects: effects::Effects,
    at: Span,
    ret: Option<Type>,
    returns: Vec<(Type, Span)>,
    pending: Vec<(Constraint, Type, Span)>,
    #[cfg(feature = "native")]
    operand_types: Vec<Type>,
    statements: Vec<TypedStmt>,
    boundaries: Vec<TypedExpr>,
    warnings: Vec<String>,
}
#[cfg(feature = "native")]
fn c_param(p: &CParam) -> Type {
    match p {
        CParam::Number => Type::Num,
        CParam::Bytes => list(Type::Num),
    }
}
pub fn typecheck_program(program: &Program) -> Result<TypedProgram> {
    let (groups, effects) = effects::components(program);
    let mut ctx = Checker {
        solver: Solver::default(),
        schemas: program.types.iter().map(|t| (t.name.as_str(), t)).collect(),
        functions: HashMap::new(),
        effects,
        at: Span {
            file: String::new(),
            line: 1,
            column: 1,
        },
        ret: None,
        returns: vec![],
        pending: vec![],
        #[cfg(feature = "native")]
        operand_types: vec![],
        statements: vec![],
        boundaries: vec![],
        warnings: vec![],
    };
    #[cfg(feature = "native")]
    for d in program.c_decls.iter().filter(|d| d.header.is_some()) {
        ctx.functions.insert(
            d.name.clone(),
            Signature {
                args: d.params.iter().map(c_param).collect(),
                ret: Type::Num,
                constraints: vec![],
                generic: false,
            },
        );
    }
    for decl in &program.types {
        ctx.at = decl.span.clone();
        if matches!(decl.name.as_str(), "数" | "文" | "布尔") {
            return Err(decl.span.error("类型名与内置类型重名"));
        }
        let fields = decl
            .fields
            .iter()
            .map(|(k, t)| Ok((k.clone(), ctx.schema(t)?)))
            .collect::<Result<Fields>>()?;
        ctx.solver.schemas.insert(decl.name.clone(), fields);
    }
    let mut complete = HashSet::new();
    for decl in &program.types {
        ctx.check_required_fields(&decl.name, &mut HashSet::new(), &mut complete)?;
    }
    let mut checked: Vec<Option<TypedFn>> = vec![None; program.fns.len()];
    for group in groups {
        for &i in &group {
            let f = &program.fns[i];
            let args = f.params.iter().map(|_| ctx.solver.fresh()).collect();
            let ret = ctx.solver.fresh();
            ctx.functions.insert(
                f.name.clone(),
                Signature {
                    args,
                    ret,
                    constraints: vec![],
                    generic: false,
                },
            );
        }
        for &i in &group {
            let f = &program.fns[i];
            let sig = ctx.functions[&f.name].clone();
            let params = f.params.iter().cloned().zip(sig.args).collect();
            ctx.at = f.span.clone();
            ctx.ret = Some(sig.ret);
            checked[i] =
                Some(ctx.function(&f.name, f.exported, params, &f.body, ctx.effects[&f.name])?);
        }
        let requirements = ctx.solver.solve(std::mem::take(&mut ctx.pending))?;
        for &i in &group {
            let f = checked[i].as_mut().unwrap();
            f.constraints = requirements.clone();
            ctx.resolve_fn(f);
            ctx.functions.insert(
                f.name.clone(),
                Signature {
                    args: f.params.iter().map(|(_, t)| t.clone()).collect(),
                    ret: f.ret_type.clone(),
                    constraints: f.constraints.clone(),
                    generic: f.effect.purity == Purity::Pure,
                },
            );
        }
    }
    // A concrete export instantiates a pure function just like a call site.
    #[cfg(feature = "native")]
    for d in program.c_decls.iter().filter(|d| d.header.is_none()) {
        ctx.at = d.span.clone();
        let sig = ctx
            .functions
            .get(&d.name)
            .ok_or_else(|| d.span.error("未定义的出C 函数"))?
            .clone();
        if ctx.effects[&d.name].is_async {
            return Err(d.span.error("出C 不支持异步函数"));
        }
        if d.result == CParam::Bytes && ctx.effects[&d.name].purity != Purity::Pure {
            return Err(d.span.error("--export-bytes 只接受同步纯函数"));
        }
        let (params, result) = ctx.instantiate(sig);
        if params.len() != d.params.len() {
            return Err(d.span.error(format!("出C {} 参数数量与定义不符", d.name)));
        }
        for (ty, p) in params.iter().zip(&d.params) {
            ctx.eq(ty, &c_param(p))?;
        }
        ctx.eq(&result, &c_param(&d.result))?;
        ctx.solver.solve(std::mem::take(&mut ctx.pending))?;
    }
    let mut entry = if program.is_library {
        None
    } else {
        ctx.ret = None;
        let mut top = ctx.function(
            "",
            false,
            vec![],
            &program.body,
            effects::block(&program.body, &ctx.effects),
        )?;
        top.constraints = ctx.solver.solve(std::mem::take(&mut ctx.pending))?;
        Some(top)
    };
    let mut fns = checked.into_iter().flatten().collect::<Vec<_>>();
    // A caller can still constrain an impure function's result, extending the
    // record required at a fetch site. Close only the final decoder copy.
    let requirements: Vec<_> = fns
        .iter()
        .chain(&entry)
        .flat_map(|f| &f.constraints)
        .map(|(c, t)| (c.clone(), ctx.solver.resolve(t)))
        .collect();
    for f in fns.iter_mut().chain(&mut entry) {
        ctx.resolve_fn(f);
        ctx.resolve_boundaries(f, &requirements)?;
    }
    crate::mir::resources::check(&fns, entry.as_ref())?;
    Ok(TypedProgram {
        #[cfg(feature = "native")]
        c_decls: program.c_decls.clone(),
        schemas: ctx.solver.schemas,
        fns,
        entry,
        warnings: ctx.warnings,
    })
}
fn unresolved(t: &Type, path: &str, constraints: &[(Constraint, Type)], issues: &mut Vec<String>) {
    match t {
        Type::Record(fs, _) => {
            for (key, t) in fs {
                unresolved(t, &format!("{path}.{key}"), constraints, issues)
            }
        }
        Type::Dict(k, v) => {
            unresolved(k, &format!("{path}.键"), constraints, issues);
            unresolved(v, &format!("{path}.值"), constraints, issues);
        }
        Type::Optional(t) => unresolved(t, path, constraints, issues),
        Type::Set(t) | Type::List(t) => unresolved(t, &format!("{path}[]"), constraints, issues),
        Type::Var(_) => {
            let req = constraints
                .iter()
                .filter(|(_, v)| v == t)
                .map(|(c, _)| format!("{c:?}"))
                .collect::<Vec<_>>();
            issues.push(format!("{path} 类型未定 {}", req.join(" ")))
        }
        Type::Unit | Type::File | Type::Fn(..) => issues.push(format!("{path} 不可解码")),
        _ => (),
    }
}
fn closed_schema(t: &Type) -> Type {
    match t {
        Type::Record(fields, _) => Type::Record(
            fields
                .iter()
                .map(|(k, t)| (k.clone(), closed_schema(t)))
                .collect(),
            None,
        ),
        Type::List(elem) => list(closed_schema(elem)),
        Type::Dict(k, v) => Type::Dict(k.clone(), Box::new(closed_schema(v))),
        Type::Optional(elem) => optional(closed_schema(elem)),
        _ => t.clone(),
    }
}
impl Checker<'_> {
    fn resolve_fn(&self, f: &mut TypedFn) {
        f.ret_type = self.solver.resolve(&f.ret_type);
        for (_, t) in &mut f.params {
            *t = self.solver.resolve(t);
        }
        for item in &mut f.statements {
            item.ty = self.solver.resolve(&item.ty);
            #[cfg(feature = "native")]
            for t in &mut item.operand_types {
                *t = self.solver.resolve(t);
            }
        }
    }
    fn resolve_boundaries(
        &self,
        f: &mut TypedFn,
        requirements: &[(Constraint, Type)],
    ) -> Result<()> {
        for b in &mut f.boundaries {
            b.ty = self.solver.resolve(&b.ty);
            let mut issues = vec![];
            unresolved(&b.ty, "$", requirements, &mut issues);
            if !issues.is_empty() {
                let kind = if b.is_decode {
                    "外部数据（索或求外）"
                } else {
                    "空列"
                };
                return Err(b
                    .span
                    .error(format!("{kind} {}，请用定补充具体类型", issues.join("、"))));
            }
            if b.is_decode {
                b.ty = closed_schema(&b.ty);
            }
        }
        Ok(())
    }
    fn function(
        &mut self,
        name: &str,
        exported: bool,
        params: Vec<(String, Type)>,
        body: &Block,
        effect: Effect,
    ) -> Result<TypedFn> {
        let mut env = Env {
            locals: params.iter().cloned().collect(),
            narrowed: HashMap::new(),
            current: params.first().map(|(_, t)| t.clone()),
            in_loop: false,
        };
        let live = self.block(body, &mut env, self.ret.is_some())?;
        let ret_type = if let Some(r) = self.ret.clone() {
            if live {
                self.returns
                    .push((env.current.unwrap_or(Type::Unit), self.at.clone()));
            }
            // Merge only exits that survive intervening cleanup blocks.
            // Direct recursion contributes no new result to this join.
            let mut exits = std::mem::take(&mut self.returns)
                .into_iter()
                .filter(|(ty, _)| *ty != r);
            if let Some((mut result, at)) = exits.next() {
                self.at = at;
                for (next, at) in exits {
                    self.at = at;
                    result = self.merge_values(result, next)?;
                }
                self.eq(&r, &result)?;
            }
            r
        } else {
            Type::Unit
        };
        Ok(TypedFn {
            exported,
            name: name.into(),
            params,
            ret_type,
            effect,
            body: body.clone(),
            constraints: vec![],
            boundaries: std::mem::take(&mut self.boundaries),
            statements: std::mem::take(&mut self.statements),
        })
    }
    // Every cycle needs a finite base case (an empty container or null).
    // A cycle made entirely of required record fields has none.
    fn check_required_fields<'a>(
        &'a self,
        name: &'a str,
        path: &mut HashSet<&'a str>,
        done: &mut HashSet<&'a str>,
    ) -> Result<()> {
        if done.contains(name) {
            return Ok(());
        }
        if !path.insert(name) {
            return Err(self.schemas[name]
                .span
                .error("类型声明循环引用，请以列、典或可空隔开"));
        }
        for field in self.solver.schemas[name].values() {
            if let Type::Named(child) = field {
                self.check_required_fields(child, path, done)?;
            }
        }
        path.remove(name);
        done.insert(name);
        Ok(())
    }
    fn schema(&self, t: &TypeRef) -> Result<Type> {
        match t {
            TypeRef::List(elem) => Ok(list(self.schema(elem)?)),
            TypeRef::Set(elem) => {
                let item = self.schema(elem)?;
                if !matches!(item, Type::Num | Type::Str | Type::Bool) {
                    return Err(self.at.error("集的元素须为数、文或布尔"));
                }
                Ok(Type::Set(Box::new(item)))
            }
            TypeRef::Dict(key, elem) => Ok(Type::Dict(
                Box::new(self.schema(&TypeRef::Named(key.clone()))?),
                Box::new(self.schema(elem)?),
            )),
            TypeRef::Optional(elem) => Ok(optional(self.schema(elem)?)),
            TypeRef::Named(n) => match n.as_str() {
                "数" => Ok(Type::Num),
                "文" => Ok(Type::Str),
                "布尔" => Ok(Type::Bool),
                _ if self.schemas.contains_key(n.as_str()) => Ok(Type::Named(n.clone())),
                _ => Err(self.at.error(format!("未知类型 {n}"))),
            },
        }
    }
    fn eq(&mut self, a: &Type, b: &Type) -> Result<()> {
        self.solver.unify(a, b, &self.at)
    }
    // A join widens only at value-producing boundaries. Ordinary operators
    // still unify strictly and cannot silently strip an optional type.
    fn merge_values(&mut self, a: Type, b: Type) -> Result<Type> {
        use Type::*;
        // Preserve the entire alternative for a recursive call, including
        // its optionality. Never drop the equality inside containers.
        if self.ret.as_ref().is_some_and(|r| *r == a || *r == b) && a != b {
            self.eq(&a, &b)?;
            return Ok(self.solver.resolve(&a));
        }
        match (self.solver.resolve(&a), self.solver.resolve(&b)) {
            (Optional(x), Optional(y)) => Ok(optional(self.merge_values(*x, *y)?)),
            (Optional(x), y) | (y, Optional(x)) => Ok(optional(self.merge_values(*x, y)?)),
            (List(x), List(y)) => Ok(list(self.merge_values(*x, *y)?)),
            (Record(xs, None), Record(mut ys, None)) if xs.keys().eq(ys.keys()) => {
                let mut fields = Fields::new();
                for (k, v) in xs {
                    let other = ys.remove(&k).unwrap();
                    fields.insert(k, self.merge_values(v, other)?);
                }
                Ok(Record(fields, None))
            }
            (x, y) => {
                self.eq(&x, &y)?;
                Ok(x)
            }
        }
    }
    // Supplying a concrete value to an optional slot is safe. The opposite
    // direction must still fail before code generation.
    fn assign(&mut self, expected: &Type, actual: &Type) -> Result<()> {
        let expected = self.solver.resolve(expected);
        let actual = self.solver.resolve(actual);
        let value = self.lift(&expected, actual);
        self.eq(&expected, &value)
    }
    fn lift(&self, expected: &Type, actual: Type) -> Type {
        use Type::*;
        match (expected, actual) {
            (_, ty @ Var(_)) => ty,
            (Optional(e), Optional(v)) => optional(self.lift(e, *v)),
            (Optional(e), v) => optional(self.lift(e, v)),
            (Record(..), named @ Named(_)) => self.lift(expected, self.solver.shape(&named)),
            (Named(_), record @ Record(..)) => self.lift(&self.solver.shape(expected), record),
            (List(e), List(v)) => list(self.lift(e, *v)),
            (Dict(_, e), Dict(k, v)) => Dict(k, Box::new(self.lift(e, *v))),
            (Record(want, _), Record(mut fields, row)) => {
                for (key, expect) in want {
                    if let Some(v) = fields.remove(key) {
                        fields.insert(key.clone(), self.lift(expect, v));
                    } else if row.is_none() && matches!(expect, Optional(_)) {
                        fields.insert(key.clone(), expect.clone());
                    }
                }
                Record(fields, row)
            }
            (_, v) => v,
        }
    }
    fn require(&mut self, c: Constraint, t: &Type) {
        self.pending.push((c, t.clone(), self.at.clone()));
    }
    fn current(&self, env: &Env) -> Result<Type> {
        env.current
            .clone()
            .ok_or_else(|| self.at.error("尚无当前值其"))
    }
    fn field(&mut self, t: &Type, key: &str) -> Result<Type> {
        if key == "长" {
            let ty = self.solver.fresh();
            self.require(Constraint::Length(ty.clone()), t);
            return Ok(ty);
        }
        self.solver.field(t, key, &self.at)
    }
    fn boundary(&mut self, ty: Type, is_decode: bool) -> Type {
        self.boundaries.push(TypedExpr {
            span: self.at.clone(),
            ty: ty.clone(),
            is_decode,
        });
        ty
    }
    fn host(&mut self, name: &str, args: &[Expr], env: &Env) -> Result<Type> {
        let spec =
            crate::stdlib::lookup(name).ok_or_else(|| self.at.error(format!("未知函数 {name}")))?;
        if spec.module == crate::stdlib::Module::External {
            let [Expr::Str(module), Expr::Str(export), ..] = args else {
                return Err(self
                    .at
                    .error("求外需要模块和导出名两个字符串字面量，后接实参"));
            };
            if module.is_empty() || export.is_empty() {
                return Err(self.at.error("求外的模块和导出名不能为空"));
            }
        }
        let result = self.apply(name, (spec.signature)(args.len()), args, env)?;
        if spec.module.decodes() {
            return Ok(self.boundary(result, true));
        }
        // A missing key and a stored null give the same result. Keep the
        // underlying slot open until the caller supplies its dictionary.
        Ok(match result {
            Type::Optional(inner) => optional(self.solver.safe_input(&inner, &self.at)),
            other => other,
        })
    }
    fn apply(&mut self, name: &str, sig: Signature, args: &[Expr], env: &Env) -> Result<Type> {
        if args.len() != sig.args.len() {
            return Err(self
                .at
                .error(format!("函数 {name} 需要 {} 个参数", sig.args.len())));
        }
        let (params, ret) = self.instantiate(sig);
        for (e, t) in args.iter().zip(params) {
            let actual = self.expr(e, env)?;
            self.assign(&t, &actual)?;
        }
        Ok(ret)
    }
    fn instantiate(&mut self, sig: Signature) -> (Vec<Type>, Type) {
        let mut names = HashMap::new();
        let mut fresh = |t: &Type| {
            if sig.generic {
                self.solver.instantiate(t, &mut names)
            } else {
                t.clone()
            }
        };
        let params = sig.args.iter().map(&mut fresh).collect::<Vec<_>>();
        let ret = fresh(&sig.ret);
        for (c, t) in sig.constraints {
            let c = c.map_type(&mut fresh);
            self.pending.push((c, fresh(&t), self.at.clone()));
        }
        (params, ret)
    }
    fn expr(&mut self, e: &Expr, env: &Env) -> Result<Type> {
        #[cfg(feature = "native")]
        let slot = self.operand_types.len();
        #[cfg(feature = "native")]
        self.operand_types.push(Type::Unit);
        let ty = self.expr_type(e, env)?;
        #[cfg(feature = "native")]
        {
            self.operand_types[slot] = ty.clone();
        }
        Ok(ty)
    }
    fn expr_type(&mut self, e: &Expr, env: &Env) -> Result<Type> {
        use Type::*;
        Ok(match e {
            Expr::Int(_) | Expr::Num(_) => Num,
            Expr::Str(_) => Str,
            Expr::Bool(_) => Bool,
            Expr::Null => optional(self.solver.fresh()),
            Expr::Current => self.current(env)?,
            Expr::Var(n) => env
                .narrowed
                .get(n)
                .or_else(|| env.locals.get(n))
                .ok_or_else(|| self.at.error(format!("未知变量 {n}")))?
                .clone(),
            Expr::SafeField(rec, key) => {
                let ty = self.expr(rec, env)?;
                let base = self.solver.safe_input(&ty, &self.at);
                let base = self.solver.shape(&base);
                let known = matches!(&base, Record(fs,_) if fs.contains_key(key));
                if !known && matches!(&base, Record(_, None)) {
                    return Ok(optional(self.solver.fresh()));
                }
                if key == "长" && !matches!(base, Record(..)) {
                    let out = optional(self.solver.fresh());
                    self.require(Constraint::Length(out.clone()), &base);
                    out
                } else {
                    let field = self.solver.field(&base, key, &self.at)?;
                    optional(self.solver.safe_input(&field, &self.at))
                }
            }
            Expr::Index(a, b) | Expr::SafeIndex(a, b) => {
                let safe = matches!(e, Expr::SafeIndex(..));
                let ty = self.expr(a, env)?;
                let base = if safe {
                    self.solver.safe_input(&ty, &self.at)
                } else {
                    ty
                };
                let idx = self.expr(b, env)?;
                match self.solver.resolve(&base) {
                    Dict(key, value) => {
                        self.eq(&key, &idx)?;
                        optional(*value)
                    }
                    List(elem) => {
                        self.eq(&idx, &Num)?;
                        if safe {
                            optional(self.solver.safe_input(&elem, &self.at))
                        } else {
                            *elem
                        }
                    }
                    Var(_) => {
                        // A generic receiver can become a list or a dictionary.
                        // Keep the projection until we know which result can be null.
                        let value = self.solver.fresh();
                        let out = if safe { optional(value) } else { value };
                        self.require(Constraint::Eq, &idx);
                        self.require(Constraint::Index(idx, out.clone()), &base);
                        out
                    }
                    _ => return Err(self.at.error("第需要列表或字典")),
                }
            }
            Expr::Field(rec, key) => {
                let t = self.expr(rec, env)?;
                self.field(&t, key)?
            }
            Expr::Record(fields) => {
                let mut fs = Fields::new();
                for (k, v) in fields {
                    fs.insert(k.clone(), self.expr(v, env)?);
                }
                Record(fs, None)
            }
            Expr::Range(start, end, step) => {
                for (part, bound) in [("起点", start), ("终点", end), ("步长", step)] {
                    let ty = self.expr(bound, env)?;
                    self.eq(&ty, &Num)
                        .map_err(|_| self.at.error(format!("区间{part}需要数值")))?;
                    let valid = match **bound {
                        Expr::Int(n) => n.abs() <= 9_007_199_254_740_991,
                        Expr::Num(n) => n.fract() == 0.0 && n.abs() <= 9_007_199_254_740_991.0,
                        _ => true,
                    };
                    if !valid {
                        return Err(self.at.error(format!("区间{part}需要安全整数")));
                    }
                }
                if matches!(**step, Expr::Int(0) | Expr::Num(0.0)) {
                    return Err(self.at.error("区间步长不能为0"));
                }
                list(Num)
            }
            Expr::List(items) => {
                if let Some((first, rest)) = items.split_first() {
                    let mut elem = self.expr(first, env)?;
                    for e in rest {
                        let ty = self.expr(e, env)?;
                        elem = self.merge_values(elem, ty)?;
                    }
                    list(elem)
                } else {
                    let elem = self.solver.fresh();
                    self.boundary(list(elem), false)
                }
            }
            Expr::Call(n, args) => {
                let sig = self
                    .functions
                    .get(n)
                    .cloned()
                    .ok_or_else(|| self.at.error(format!("未知函数 {n}")))?;
                self.apply(n, sig, args, env)?
            }
            Expr::Host(n, args) => self.host(n, args, env)?,
            Expr::Unary(u, e) => {
                let expected = match u {
                    UnaryOp::Neg => Num,
                    UnaryOp::Not => Bool,
                };
                let t = self.expr(e, env)?;
                self.eq(&t, &expected)?;
                expected
            }
            Expr::Binary(op, l, r) => {
                use BinOp::*;
                let left = self.expr(l, env)?;
                let right = self.expr(r, env)?;
                if *op == Coalesce {
                    let inner = self.solver.safe_input(&left, &self.at);
                    let fallback = self.solver.resolve(&right);
                    if let Optional(t) = &fallback {
                        self.eq(&inner, t)?;
                        return Ok(fallback);
                    }
                    self.eq(&inner, &right)?;
                    return Ok(inner);
                }
                if matches!(op, Eq | Ne) && (matches!(**l, Expr::Null) || matches!(**r, Expr::Null))
                {
                    return Ok(Bool);
                }
                self.eq(&left, &right)?;
                match op {
                    Add | Sub | Mul | Div | Mod | Pow => {
                        self.eq(&left, &Num)?;
                        Num
                    }
                    Concat => {
                        self.eq(&left, &Str)?;
                        Str
                    }
                    And | Or => {
                        self.eq(&left, &Bool)?;
                        Bool
                    }
                    Eq | Ne => {
                        self.require(Constraint::Eq, &left);
                        Bool
                    }
                    _ => {
                        self.require(Constraint::Ord, &left);
                        Bool
                    }
                }
            }
        })
    }
    fn pipe(&mut self, p: &PipeOp, env: &Env) -> Result<Type> {
        use PipeOp::*;
        use Type::*;
        let source = self.current(env)?;
        if let As(ty) = p {
            let t = self.schema(ty)?;
            self.assign(&t, &source)?;
            return Ok(t);
        }
        let elem = self.solver.element(&source, &self.at)?;
        let item = Env {
            current: Some(elem.clone()),
            in_loop: false,
            ..env.clone()
        };
        if effects::expression(p.operand().unwrap(), &self.effects) != Effect::default() {
            return Err(self.at.error("逐项表达式必须同步纯计算，请用遍执行副作用"));
        }
        Ok(match p {
            Filter(e) => {
                let t = self.expr(e, &item)?;
                self.eq(&t, &Bool)?;
                source
            }
            Map(e) => list(self.expr(e, &item)?),
            Sort(key, _) => {
                let t = self.expr(key, &item)?;
                self.require(Constraint::Ord, &t);
                source
            }
            Group(key) => {
                let k = self.expr(key, &item)?;
                self.require(Constraint::Eq, &k);
                list(Record(
                    [("键".into(), k), ("组".into(), list(elem))].into(),
                    None,
                ))
            }
            As(_) => unreachable!(),
        })
    }
    // A false result means control cannot reach the successor (返 or 崩).
    fn block(&mut self, body: &Block, env: &mut Env, tail: bool) -> Result<bool> {
        let mut live = true;
        let mut run = 0;
        for (i, l) in body.iter().enumerate() {
            self.at = l.span.clone();
            if !live {
                return Err(self.at.error("控制流已终止，语句不可达"));
            }
            // Repetition can be intentional. Keep the program intact and flag
            // a run only once, even when a model fills its entire step budget.
            run = if i > 0 && l == &body[i - 1] {
                run + 1
            } else {
                1
            };
            if run == 3
                && effects::block(std::slice::from_ref(l), &self.effects) == Effect::default()
            {
                self.warnings.push(
                    l.span
                        .error("相同语句连续重复三次，请检查是否需要循环")
                        .to_string(),
                );
            }
            if let Stmt::Bind(name, rhs) = &l.stmt {
                if run == 1 && matches!(&**rhs, Stmt::Eval(Expr::Var(v)) if v == name) {
                    self.warnings.push(
                        l.span
                            .error(format!("自赋值 {name}乃{name} 不改变绑定，只更新其"))
                            .to_string(),
                    );
                }
            }
            #[cfg(feature = "native")]
            let parent = std::mem::take(&mut self.operand_types);
            live = self.stmt(&l.stmt, env, tail && i + 1 == body.len())?;
            self.statements.push(TypedStmt {
                #[cfg(feature = "native")]
                operand_types: std::mem::replace(&mut self.operand_types, parent),
                span: l.span.clone(),
                ty: env.current.clone().unwrap_or(Type::Unit),
            });
        }
        Ok(live)
    }
    fn branch(&mut self, body: &Block, mut env: Env, tail: bool) -> Result<Option<Env>> {
        Ok(self.block(body, &mut env, tail)?.then_some(env))
    }
    // A reachable branch with no current value differs from both an early
    // exit and a branch whose last operation produced Unit.
    fn join(&mut self, env: &mut Env, a: Option<Env>, b: Option<Env>, tail: bool) -> Result<bool> {
        env.current = match (a, b) {
            (None, None) => return Ok(false),
            (Some(path), None) | (None, Some(path)) => path.current,
            (Some(x), Some(y)) => match (x.current, y.current) {
                // In tail position the function result is the join of ALL
                // exits. A recursive result adds no constraint to that join.
                (Some(a), Some(b)) if tail && self.ret.as_ref() == Some(&a) => Some(b),
                (Some(a), Some(b)) if tail && self.ret.as_ref() == Some(&b) => Some(a),
                (Some(a), Some(b)) => Some(self.merge_values(a, b)?),
                (None, None) => None,
                _ => return Err(self.at.error("分支未全部产生当前值其")),
            },
        };
        Ok(true)
    }
    fn stmt(&mut self, s: &Stmt, env: &mut Env, tail: bool) -> Result<bool> {
        use Stmt::*;
        let span = self.at.clone();
        let value = match s {
            Eval(e) => self.expr(e, env)?,
            Pipe(p) => self.pipe(p, env)?,
            Bind(n, s) => {
                if !self.stmt(s, env, false)? {
                    return Err(span.error("终止语句不能绑定"));
                }
                let ty = self.current(env)?;
                if let Some(old) = env.locals.get(n) {
                    self.assign(old, &ty)?;
                    if matches!(self.solver.resolve(old), Type::Optional(_)) {
                        env.narrowed.insert(n.clone(), ty.clone());
                    }
                } else {
                    env.locals.insert(n.clone(), ty.clone());
                }
                ty
            }
            Break | Continue => {
                if !env.in_loop {
                    return Err(span.error("止、续只能在复或遍的循环体内使用"));
                }
                return Ok(false);
            }
            Return(e) => {
                if self.ret.is_none() {
                    return Err(span.error("返只能在函数中使用"));
                }
                let t = self.expr(e, env)?;
                self.returns.push((t, span));
                return Ok(false);
            }
            Raise(e) => {
                self.expr(e, env)?;
                return Ok(false);
            }
            If(test, yes, no) => {
                let t = self.expr(test, env)?;
                self.eq(&t, &Type::Bool)?;
                let entry = env.clone();
                env.forget_writes(s);
                let a = self.branch(yes, entry.clone(), tail && no.is_some())?;
                if let Some(no) = no {
                    let b = self.branch(no, entry, tail)?;
                    self.at = span;
                    return self.join(env, a, b, tail);
                } else {
                    if a.is_some()
                        && matches!(yes.last().map(|l| &l.stmt), Some(Eval(_) | Pipe(_)))
                        && effects::block(yes, &self.effects) == Effect::default()
                    {
                        self.warnings.push(
                            span.error("单分支丢弃了纯计算结果，请补否其或用乃重绑")
                                .to_string(),
                        );
                    }
                    return Ok(true);
                }
            }
            Finally(body, cleanup) => {
                let start = self.returns.len();
                let normal = self.branch(body, env.clone(), tail)?;
                let end = self.returns.len();
                env.forget_writes(s);
                let clean = self.branch(cleanup, env.clone(), false)?;
                if clean.is_none() {
                    self.returns.drain(start..end);
                }
                if let (Some(path), Some(_)) = (normal, clean) {
                    env.current = path.current;
                    return Ok(true);
                }
                return Ok(false);
            }
            Try(ok, n, fail) => {
                let a = self.branch(ok, env.clone(), tail)?;
                env.forget_writes(s);
                let mut local = env.clone();
                local.narrowed.remove(n);
                local.locals.insert(
                    n.clone(),
                    Type::Record(
                        [("路径".into(), Type::Str), ("消息".into(), Type::Str)].into(),
                        None,
                    ),
                );
                let b = self.branch(fail, local, tail)?;
                self.at = span;
                return self.join(env, a, b, tail);
            }
            While(e, body) => {
                env.forget_writes(s);
                let t = self.expr(e, env)?;
                self.eq(&t, &Type::Bool)?;
                self.block(
                    body,
                    &mut Env {
                        in_loop: true,
                        ..env.clone()
                    },
                    false,
                )?;
                return Ok(true);
            }
            Each(e, n, body) => {
                let t = self.expr(e, env)?;
                env.forget_writes(s);
                let mut inner = env.clone();
                inner.narrowed.remove(n);
                inner.in_loop = true;
                inner
                    .locals
                    .insert(n.clone(), self.solver.element(&t, &self.at)?);
                self.block(body, &mut inner, false)?;
                return Ok(true);
            }
        };
        env.current = Some(value);
        Ok(true)
    }
}
