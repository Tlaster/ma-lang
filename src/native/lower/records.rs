use super::*;

impl Lower<'_, '_> {
    // Coercions are driven by the destination layout, never by a runtime tag.
    pub(super) fn aggregate(&mut self, v: Value, to: Kind) -> Result<Value> {
        let shapes = &self.plan.output.layouts;
        let source = shapes.shape(v.ty).cloned();
        let dest = shapes.shape(to).cloned();
        let x = &v.expr;
        match (source, dest) {
            (Some(Shape::Optional(old, boxed)), Some(Shape::Optional(k, _))) => {
                let out = self.slot(to);
                if old != Kind::Unit || k == Kind::Unit {
                    self.line(format!("if(({x}).some){{"));
                    let inner = payload(&v, old, boxed);
                    self.assign(&out, inner)?;
                    self.line("}");
                }
                Ok(out)
            }
            (_, Some(Shape::Optional(k, boxed))) => {
                let value = self.convert(v, k)?;
                let out = self.slot(to);
                let dst = &out.expr;
                if boxed {
                    self.line(format!(
                        "{dst}.value=({0}*)mp_alloc(mp,sizeof({0}));",
                        k.c()
                    ));
                    self.check();
                }
                let deref = if boxed { "*" } else { "" };
                self.line(format!("{deref}{dst}.value={};{dst}.some=1;", value.expr));
                Ok(out)
            }
            (Some(Shape::Optional(old, boxed)), _) => {
                // Checked reads of a narrowed slot following a non-null write.
                self.convert(payload(&v, old, boxed), to)
            }
            (Some(Shape::Record(fields)), Some(Shape::Record(want))) => {
                let out = self.slot(to);
                for (idx, (name, k)) in want.iter().enumerate() {
                    if let Some((i, (_, old))) =
                        fields.iter().enumerate().find(|(_, f)| f.0 == *name)
                    {
                        let item = self.convert(Value::new(*old, format!("({x}).f{i}")), *k)?;
                        self.line(format!(
                            "{0}.f{idx}={1};{0}.order[{idx}]=({x}).order[{i}];",
                            out.expr, item.expr
                        ));
                    }
                }
                Ok(out)
            }
            (Some(Shape::Table(key, Some(old))), Some(Shape::Table(_, Some(k)))) => {
                let tag = super::collections::key_type(key)?;
                let out = self.capture(
                    to,
                    format!("mp_table_new(mp,{tag},sizeof({}),({x}).len)", k.c()),
                    true,
                );
                let j = self.fresh();
                self.line(format!("for(size_t {j}=0;{j}<({x}).len;{j}++){{"));
                let v = self.convert(
                    Value::new(old, format!("(({}*)({x}).values)[{j}]", old.c())),
                    k,
                )?;
                self.line(format!(
                    "mp_insert(&{0},{tag},mp_key_at({x},{tag},{j}));(({1}*){0}.values)[{j}]={2};}}",
                    out.expr,
                    k.c(),
                    v.expr
                ));
                Ok(out)
            }
            (Some(Shape::List(old)), Some(Shape::List(k))) => {
                let c = k.c();
                let out = self.capture(to, format!("mp_list_new(mp,({x}).len,sizeof({c}))"), true);
                let j = self.fresh();
                self.line(format!("for(size_t {j}=0;{j}<({x}).len;{j}++){{"));
                let elem = Self::read_item(&v, &j, old);
                let item = self.convert(elem, k)?;
                self.line(format!("(({c}*){}.data)[{j}]={};}}", out.expr, item.expr));
                Ok(out)
            }
            _ => Err(MaError::new(format!("原生值无法从 {:?} 转为 {to:?}", v.ty))),
        }
    }

    pub(super) fn present(&self, x: &Value, unit_missing: bool) -> String {
        match self.plan.output.layouts.shape(x.ty) {
            Some(Shape::Optional(Kind::Unit, _)) if unit_missing => "0".into(),
            Some(Shape::Optional(..)) => format!("({}).some", x.expr),
            _ if unit_missing && x.ty == Kind::Unit => "0".into(),
            _ => "1".into(),
        }
    }
    fn unpack(&self, x: &Value) -> Value {
        match self.plan.output.layouts.shape(x.ty) {
            Some(Shape::Optional(k, b)) => payload(x, *k, *b),
            _ => x.clone(),
        }
    }
    pub(super) fn fallback(
        &mut self,
        v: Value,
        rhs: &Expr,
        env: &Env,
        at: &Span,
        kind: Kind,
    ) -> Result<Value> {
        let out = self.slot(kind);
        self.line(format!("if({}){{", self.present(&v, true)));
        let inner = self.unpack(&v);
        if inner.ty != Kind::Unit {
            self.assign(&out, inner)?;
        }
        self.line("}else{");
        let alternative = self.expr(rhs, env, at, None)?;
        self.assign(&out, alternative)?;
        self.line("}");
        Ok(out)
    }
    pub(super) fn field(&self, x: &Value, key: &str) -> Option<Value> {
        if let Some((idx, k)) = self.plan.output.layouts.field(x.ty, key) {
            return Some(Value::new(k, format!("({}).f{idx}", x.expr)));
        }
        if key != "长" {
            return None;
        }
        match (x.ty, self.plan.output.layouts.shape(x.ty)) {
            (Kind::Text, _) => Some(Value::new(Kind::U64, format!("mp_length({})", x.expr))),
            (Kind::Bytes, _) | (_, Some(Shape::List(_) | Shape::Table(..))) => {
                Some(Value::new(Kind::U64, format!("({}).len", x.expr)))
            }
            _ => None,
        }
    }
    fn project(&mut self, x: Value, e: &Expr, env: &Env, at: &Span) -> Result<Option<Value>> {
        let i = match e {
            Expr::Field(_, key) | Expr::SafeField(_, key) => return Ok(self.field(&x, key)),
            Expr::Index(_, i) | Expr::SafeIndex(_, i) => self.expr(i, env, at, None)?,
            _ => unreachable!(),
        };
        if matches!(self.plan.output.layouts.shape(x.ty), Some(Shape::Table(..))) {
            return self.lookup(&x, i, false).map(Some);
        }
        if x.ty == Kind::Bytes {
            let code = format!("mp_index(mp,{},{})", x.expr, i.number()?);
            return Ok(Some(
                self.capture(Kind::U64, code, true).bounded(u8::MAX.into()),
            ));
        }
        let j = self.capture(
            Kind::U64,
            format!("mp_bound(mp,{},({}).len,1)", i.number()?, x.expr),
            true,
        );
        self.element(&x, &j.expr, at).map(Some)
    }
    pub(super) fn access(&mut self, e: &Expr, kind: Kind, env: &Env, at: &Span) -> Result<Value> {
        let base = match e {
            Expr::Field(r, _)
            | Expr::SafeField(r, _)
            | Expr::Index(r, _)
            | Expr::SafeIndex(r, _) => r,
            _ => unreachable!(),
        };
        let x = self.expr(base, env, at, None)?;
        if matches!(e, Expr::Field(..) | Expr::Index(..)) {
            return self
                .project(x, e, env, at)?
                .ok_or_else(|| at.error("未知原生字段"));
        }
        let out = self.slot(kind);
        let value = self.unpack(&x);
        if value.ty != Kind::Unit {
            self.line(format!("if({}){{", self.present(&x, true)));
            if let Some(item) = self.project(value, e, env, at)? {
                self.assign(&out, item)?;
            }
            self.line("}");
        }
        Ok(out)
    }
}
fn payload(x: &Value, k: Kind, boxed: bool) -> Value {
    let prefix = if boxed { "*" } else { "" };
    Value::new(k, format!("({prefix}({}).value)", x.expr))
}
