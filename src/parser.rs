//! Line structure and expression parsing share one lexical scope. No project symbols
//! or inferred types are consulted while deciding where a name ends.
use crate::{
    ast::*,
    span::{Result, Span},
};
use std::collections::HashSet;
mod expr;
#[cfg(feature = "native")]
mod foreign;
#[cfg(feature = "native")]
pub(crate) use foreign::valid_c_symbol;
#[cfg(feature = "agent-tools")]
pub mod grammar;
use expr::Cursor;
#[cfg(test)]
mod tests;

pub fn parse_file(source: &str, file_name: &str) -> Result<FileUnit> {
    parse_with_layout(source, file_name).map(|p| p.0)
}
pub fn parse_with_layout(source: &str, file_name: &str) -> Result<(FileUnit, Vec<usize>)> {
    let mut lines = Lines {
        file: file_name,
        iter: source.split_inclusive('\n'),
        depths: vec![],
    };
    let mut file = FileUnit::default();
    let mut names = HashSet::new();
    while let Some(mut c) = lines.next(0) {
        #[cfg(feature = "native")]
        if let Some(decl) = foreign::declaration(&mut c)? {
            file.c_decls.push(decl);
            continue;
        }
        if c.eat("立") {
            file.fns.push(lines.function(c)?);
        } else if !c.local_action(&names) && c.eat("型") {
            file.types.push(lines.schema(c)?);
        } else {
            file.body.extend(lines.statement(c, 0, &mut names)?);
        }
    }
    Ok((file, lines.depths))
}
struct Lines<'a> {
    file: &'a str,
    iter: std::str::SplitInclusive<'a, char>,
    depths: Vec<usize>,
}
type Scope = HashSet<String>;
impl<'a> Lines<'a> {
    fn next(&mut self, depth: usize) -> Option<Cursor<'a>> {
        for raw in self.iter.by_ref() {
            let raw = raw.trim_end();
            let rest = raw.trim_start_matches([' ', '\t']);
            self.depths.push(if rest.is_empty() { 0 } else { depth });
            if rest.is_empty() || rest.starts_with('注') {
                continue;
            }
            let start = Span {
                file: self.file.into(),
                line: self.depths.len(),
                column: raw.len() - rest.len() + 1,
            };
            return Some(Cursor::new(start, rest));
        }
        None
    }
    fn function(&mut self, mut c: Cursor<'a>) -> Result<FnDecl> {
        let span = c.start.clone();
        let name = c.declared()?;
        let mut params = vec![];
        let mut names = Scope::new();
        if c.eat("受") {
            loop {
                let param = c.declared()?;
                if !names.insert(param.clone()) {
                    return Err(c.error("参数重名"));
                }
                params.push(param);
                if !c.eat("与") {
                    break;
                }
            }
        }
        let body = if c.eat("则") {
            c.actions(&names)?
        } else {
            c.end()?;
            self.closed(&span, 1, &names)?
        };
        Ok(FnDecl {
            exported: true,
            span,
            name,
            params,
            body,
        })
    }
    fn schema(&mut self, mut c: Cursor) -> Result<TypeDecl> {
        let span = c.start.clone();
        let name = c.declared()?;
        c.end()?;
        let mut fields = vec![];
        loop {
            let mut row = self.next(1).ok_or_else(|| span.error("型缺少也"))?;
            if row.rest == "也" {
                self.close_depth();
                break;
            }
            let field = row.declared()?;
            if fields.iter().any(|(f, _)| f == &field) {
                return Err(row.error("字段重名"));
            }
            row.need("乃")?;
            fields.push((field, row.type_ref()?));
            row.end()?;
        }
        Ok(TypeDecl { span, name, fields })
    }
    fn close_depth(&mut self) {
        *self.depths.last_mut().unwrap() -= 1;
    }
    fn block(
        &mut self,
        head: &Span,
        depth: usize,
        mut names: Scope,
    ) -> Result<(Block, Cursor<'a>)> {
        let mut body = vec![];
        loop {
            let c = self
                .next(depth)
                .ok_or_else(|| head.error("未闭合的块，缺少也。每个多行块都要用单独一行也结束"))?;
            if matches!(c.rest, "也" | "否" | "终") || c.rest.starts_with("败得") {
                self.close_depth();
                return Ok((body, c));
            }
            body.extend(self.statement(c, depth, &mut names)?);
        }
    }
    fn closed(&mut self, head: &Span, depth: usize, names: &Scope) -> Result<Block> {
        let (body, mut tail) = self.block(head, depth, names.clone())?;
        tail.need("也")?;
        Ok(body)
    }
    fn statement(&mut self, mut c: Cursor<'a>, depth: usize, names: &mut Scope) -> Result<Block> {
        let span = c.start.clone();
        let d = depth + 1;
        let local = c.local_action(names);
        let stmt = if !local && c.eat("复") {
            let cond = c.expression(names)?;
            c.end()?;
            Stmt::While(cond, self.closed(&span, d, names)?)
        } else if !local && c.eat("遍") {
            let seq = c.until(names, 0, &["得"])?;
            c.need("得")?;
            let item = c.declared()?;
            c.end()?;
            let mut local = names.clone();
            local.insert(item.clone());
            Stmt::Each(seq, item, self.closed(&span, d, &local)?)
        } else if !local && c.eat("试") {
            c.end()?;
            let (ok, mut tail) = self.block(&span, d, names.clone())?;
            if tail.eat("终") {
                Stmt::Finally(ok, self.closed(&span, d, names)?)
            } else if tail.eat("败得") {
                let error = tail.declared()?;
                tail.end()?;
                let mut local = names.clone();
                local.insert(error.clone());
                let (catch, end) = self.block(&span, d, local)?;
                let stmt = Stmt::Try(ok, error, catch);
                match end.rest {
                    "也" => stmt,
                    // A protected catch is inside the same cleanup region.
                    "终" => Stmt::Finally(
                        vec![Line {
                            span: span.clone(),
                            stmt,
                        }],
                        self.closed(&span, d, names)?,
                    ),
                    _ => return Err(end.error("败得后需要终或也")),
                }
            } else {
                return Err(tail.error("试需要败得或终"));
            }
        } else if c.eat("若") {
            let cond = c.expression(names)?;
            if c.eat("则") {
                c.inline_if(cond, names)?
            } else {
                c.end()?;
                let (yes, tail) = self.block(&span, d, names.clone())?;
                let no = match tail.rest {
                    "也" => None,
                    "否" => Some(self.closed(&span, d, names)?),
                    _ => return Err(tail.error("若需要否或也")),
                };
                Stmt::If(cond, yes, no)
            }
        } else {
            if c.rest.starts_with('立') {
                return Err(c.nested_function(names));
            }
            if c.rest == "终"
                || c.rest.starts_with("败得")
                || (!local && c.rest.starts_with(['也', '型']))
                || (c.rest.starts_with('否') && !c.rest.starts_with("否则"))
            {
                return Err(c.error("未匹配的块边界或嵌套声明"));
            }
            let block = c.actions(names)?;
            if let Some(Line {
                stmt: Stmt::Bind(n, _),
                ..
            }) = block.last()
            {
                names.insert(n.clone());
            }
            return Ok(block);
        };
        if let Stmt::Bind(n, _) = &stmt {
            names.insert(n.clone());
        }
        Ok(vec![Line { span, stmt }])
    }
}
