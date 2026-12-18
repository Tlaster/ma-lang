use super::*;
impl Lower<'_, '_> {
    pub(super) fn sequence(&self, x: &Value) -> String {
        if x.ty == Kind::Bytes {
            format!("((mp_list){{({0}).data,({0}).len,1}})", x.expr)
        } else {
            x.expr.clone()
        }
    }
    pub(super) fn element(&self, x: &Value, j: &str, at: &Span) -> Result<Value> {
        let k = self
            .plan
            .output
            .layouts
            .element(x.ty)
            .ok_or_else(|| at.error("遍需要列表"))?;
        Ok(Self::read_item(x, j, k))
    }
    pub(super) fn read_item(x: &Value, j: &str, k: Kind) -> Value {
        let seq = &x.expr;
        if x.ty == Kind::Bytes {
            Value::new(Kind::U64, format!("({seq}).data[{j}]")).bounded(u8::MAX.into())
        } else if k == Kind::Num {
            Value::new(k, format!("mp_item({seq},{j})"))
        } else {
            Value::new(k, format!("(({}*)({seq}).data)[{j}]", k.c()))
        }
    }
    pub(super) fn list(&mut self, items: &[Expr], ty: Kind, env: &Env, at: &Span) -> Result<Value> {
        let elem = self
            .plan
            .output
            .layouts
            .element(ty)
            .ok_or_else(|| at.error("列表缺少具体元素类型"))?;
        let c = elem.c();
        let out = self.capture(
            ty,
            format!("mp_list_new(mp,{},sizeof({c}))", items.len()),
            true,
        );
        for (i, e) in items.iter().enumerate() {
            let item = self.expr(e, env, at, None)?;
            let item = self.convert(item, elem)?;
            self.line(format!("(({c}*){}.data)[{i}]={};", out.expr, item.expr));
        }
        Ok(out)
    }
    pub(super) fn list_call(
        &mut self,
        name: &str,
        args: &[Value],
        ret: Kind,
        at: &Span,
    ) -> Result<Option<Value>> {
        let Some(first) = args.first() else {
            return Ok(None);
        };
        let Some(elem) = self.plan.output.layouts.element(first.ty) else {
            return Ok(None);
        };
        let src = self.sequence(first);
        let width = format!("sizeof({})", elem.c());
        let code = match (name, args) {
            ("升排" | "降排", [_]) => {
                return self.sort(first, first, ret, name == "降排", at).map(Some)
            }
            ("连", [_, sep]) => {
                self.plan.output.layouts.strings = true;
                format!("mp_join(mp,{src},{})", sep.expr)
            }
            ("留" | "弃", [_, n]) => format!(
                "mp_slice(mp,{src},{},{width},{})",
                n.number()?,
                i32::from(name == "弃")
            ),
            ("推", [_, v]) => {
                let item = self.convert(v.clone(), elem)?;
                let slot = self.capture(elem, item.expr, false);
                format!("mp_push(mp,{src},&{},{width})", slot.expr)
            }
            _ => return Ok(None),
        };
        Ok(Some(self.capture(ret, code, true)))
    }
}
