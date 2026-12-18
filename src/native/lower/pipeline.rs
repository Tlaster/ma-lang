use super::*;
impl Lower<'_, '_> {
    pub(super) fn pipeline(
        &mut self,
        p: &PipeOp,
        env: &Env,
        kind: Kind,
        at: &Span,
    ) -> Result<Value> {
        let src = env.current.as_ref().ok_or_else(|| at.error("缺少其"))?;
        let Some(expr) = p.operand() else {
            return self.convert(src.clone(), kind);
        };
        let result = match p {
            PipeOp::Map(_) | PipeOp::Filter(_) => kind,
            PipeOp::Sort(..) | PipeOp::Group(_) => {
                let key = self.inferred(expr);
                self.plan.output.layouts.intern(Shape::List(key))
            }
            PipeOp::As(_) => unreachable!(),
        };
        let elem = self
            .plan
            .output
            .layouts
            .element(result)
            .ok_or_else(|| at.error("流水线需要列表"))?;
        let width = elem.c();
        let dst = self.capture(
            result,
            format!("mp_list_new(mp,({}).len,sizeof({width}))", src.expr),
            true,
        );
        self.line(format!("{}.len=0;", dst.expr));
        let j = self.fresh();
        self.line(format!("for(size_t {j}=0;{j}<({}).len;++{j}){{", src.expr));
        let item = self.element(src, &j, at)?;
        let mut inner = env.clone();
        inner.current = Some(item.clone());
        let v = self.expr(expr, &inner, at, None)?;
        let v = if matches!(p, PipeOp::Filter(_)) {
            self.line(format!("if(!({}))continue;", v.expr));
            item
        } else {
            v
        };
        let v = self.convert(v, elem)?;
        self.line(format!(
            "(({width}*){0}.data)[{0}.len++]={1};}}",
            dst.expr, v.expr
        ));
        match p {
            PipeOp::Sort(_, desc) => self.sort(src, &dst, kind, *desc, at),
            PipeOp::Group(_) => self.group(src, &dst, kind, at),
            _ => Ok(dst),
        }
    }
    pub(super) fn sort(
        &mut self,
        src: &Value,
        keys: &Value,
        ret: Kind,
        desc: bool,
        at: &Span,
    ) -> Result<Value> {
        let layouts = &mut self.plan.output.layouts;
        layouts.sort = true;
        let cmp = match layouts.element(keys.ty) {
            Some(Kind::Num) => "mp_cmp_num",
            Some(Kind::Text) => "mp_cmp_text",
            _ => return Err(at.error("排序需要数或文")),
        };
        let width = layouts
            .element(src.ty)
            .ok_or_else(|| at.error("排序需要列表"))?
            .c();
        Ok(self.capture(
            ret,
            format!(
                "mp_sort(mp,{},sizeof({width}),{},{cmp},{})",
                self.sequence(src),
                self.sequence(keys),
                i32::from(desc)
            ),
            true,
        ))
    }
}
