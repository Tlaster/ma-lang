use super::*;

pub(super) fn key_type(k: Kind) -> Result<&'static str> {
    Ok(match k {
        Kind::Num => "MP_NUMBER_KEY",
        Kind::Text => "MP_TEXT_KEY",
        Kind::Bool => "MP_BOOL_KEY",
        _ => return Err(MaError::new("集合需要数、文或布尔键")),
    })
}
impl Lower<'_, '_> {
    fn address(&mut self, value: Value, k: Kind) -> Result<String> {
        let v = self.convert(value, k)?;
        let slot = self.capture(k, v.expr, false);
        Ok(format!("&{}", slot.expr))
    }
    pub(super) fn lookup(&mut self, t: &Value, key: Value, contains: bool) -> Result<Value> {
        let Some(Shape::Table(k, v)) = self.plan.output.layouts.shape(t.ty).cloned() else {
            return Err(MaError::new("查需要字典"));
        };
        let x = &t.expr;
        let addr = self.address(key, k)?;
        let j = self.fresh();
        self.line(format!(
            "size_t {j}=mp_lookup({x},{},{addr});",
            key_type(k)?
        ));
        if contains {
            return Ok(Value::new(Kind::Bool, format!("({j}!=SIZE_MAX)")));
        }
        let k = v.ok_or_else(|| MaError::new("集合不能按键取值"))?;
        let optional = if matches!(self.plan.output.layouts.shape(k), Some(Shape::Optional(..))) {
            k
        } else {
            self.plan.output.layouts.intern(Shape::Optional(k, false))
        };
        let out = self.slot(optional);
        if k != Kind::Unit {
            self.line(format!("if({j}!=SIZE_MAX){{"));
            let value = Value::new(k, format!("(({}*)({x}).values)[{j}]", k.c()));
            if self.present(&value, true) != "0" {
                self.assign(&out, value)?;
            }
            self.line("}");
        } else {
            self.line(format!("(void){j};"));
        }
        Ok(out)
    }
    pub(super) fn collection(
        &mut self,
        name: &str,
        args: &[Value],
        ret: Kind,
        own: bool,
    ) -> Result<Option<Value>> {
        let code = match (name, args) {
            ("典" | "集", []) => return Ok(Some(self.slot(ret))),
            ("拆", [s, sep]) => {
                self.plan.output.layouts.strings = true;
                format!("mp_split(mp,{},{})", s.expr, sep.expr)
            }
            ("集" | "频数" | "去重", [src]) => {
                self.plan.output.layouts.collections = true;
                let key = key_type(
                    self.plan
                        .output
                        .layouts
                        .element(src.ty)
                        .ok_or_else(|| MaError::new("需要列表"))?,
                )?;
                let items = self.sequence(src);
                if name == "去重" {
                    format!("mp_unique(mp,{items},{key})")
                } else {
                    format!("mp_collect(mp,{items},{key},{})", i32::from(name == "频数"))
                }
            }
            ("含" | "查", [t, key]) => {
                return self.lookup(t, key.clone(), name == "含").map(Some)
            }
            ("置" | "删" | "入" | "键" | "值" | "并" | "交" | "差", [t, ..]) => {
                let Some(Shape::Table(key, value)) = self.plan.output.layouts.shape(t.ty).cloned()
                else {
                    return Err(MaError::new("需要字典或集合"));
                };
                let tag = key_type(key)?;
                let table = &t.expr;
                match name {
                    "键" | "值" => {
                        let values = name == "值" && value.is_some();
                        let k = if values { value.unwrap() } else { key };
                        format!(
                            "mp_column(mp,{table},sizeof({}),{})",
                            k.c(),
                            i32::from(values)
                        )
                    }
                    "并" | "交" | "差" => {
                        let op = match name {
                            "并" => "MP_UNION",
                            "交" => "MP_INTERSECT",
                            _ => "MP_DIFF",
                        };
                        format!("mp_combine(mp,{table},{},{tag},{op})", args[1].expr)
                    }
                    _ => {
                        let addr = self.address(args[1].clone(), key)?;
                        let width =
                            value.map_or_else(|| "0".into(), |k| format!("sizeof({})", k.c()));
                        let item = if let (Some(v), Some(k)) = (args.get(2), value) {
                            self.address(v.clone(), k)?
                        } else {
                            "NULL".into()
                        };
                        format!(
                            "mp_update(mp,{table},{tag},{width},{addr},{item},{},{})",
                            i32::from(name == "删"),
                            i32::from(own)
                        )
                    }
                }
            }
            _ => return Ok(None),
        };
        Ok(Some(self.capture(ret, code, true)))
    }
    pub(super) fn group(
        &mut self,
        src: &Value,
        keys: &Value,
        ret: Kind,
        at: &Span,
    ) -> Result<Value> {
        let layouts = &mut self.plan.output.layouts;
        layouts.collections = true;
        let Some(row) = layouts.element(ret) else {
            return Err(at.error("分组需要列表"));
        };
        let (key, key_kind) = layouts
            .field(row, "键")
            .ok_or_else(|| at.error("分组缺少键"))?;
        let (items, _) = layouts
            .field(row, "组")
            .ok_or_else(|| at.error("分组缺少组"))?;
        let width = layouts
            .element(src.ty)
            .ok_or_else(|| at.error("分组需要列表"))?
            .c();
        let groups = self.fresh();
        self.line(format!(
            "mp_table {groups}=mp_groups(mp,{},sizeof({width}),{},{});",
            self.sequence(src),
            keys.expr,
            key_type(key_kind)?
        ));
        self.check();
        let c = row.c();
        let out = self.capture(
            ret,
            format!("mp_list_new(mp,{groups}.len,sizeof({c}))"),
            true,
        );
        let j = self.fresh();
        self.line(format!("for(size_t {j}=0;{j}<{groups}.len;{j}++){{mp_group g=((mp_group*){groups}.values)[{j}];"));
        let input = self.element(keys, "g.first", at)?;
        self.line(format!("(({c}*){}.data)[{j}]=({c}){{.order={{[{key}]=1,[{items}]=2}},.f{key}={},.f{items}=g.items}};}}",out.expr,input.expr));
        Ok(out)
    }
}
