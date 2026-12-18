//! A file has exactly one lexical owner. Its name and 其 refer to the same
//! identity. Ordinary function arguments borrow for the duration of a call.
use super::{lower_block, MirBlock, MirRvalue};
use crate::{
    ast::Expr,
    span::{Result, Span},
    stdlib::{self, Resource},
    types::{Type, TypedFn},
};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
struct File {
    id: usize,
    // None means a borrowed parameter.
    owner_loop: Option<usize>,
}

#[derive(Default, Clone)]
struct State {
    names: HashMap<String, File>,
    current: Option<File>,
    closed: HashSet<File>,
}

struct Check<'a> {
    functions: &'a HashMap<&'a str, &'a TypedFn>,
    next: usize,
    // A close can itself fail, after ownership was consumed. Handlers and
    // cleanups must account for closes on paths that never reach the join.
    closes: Vec<File>,
}
impl MirRvalue {
    pub(crate) fn opens_file(&self) -> bool {
        matches!(self, Self::Eval(Expr::Host(name, _))
            if stdlib::lookup(name).is_some_and(|h| h.resource == Resource::Open))
    }
}
fn contains_file(t: &Type) -> bool {
    match t {
        Type::File => true,
        Type::List(t) | Type::Optional(t) | Type::Set(t) => contains_file(t),
        Type::Record(fields, _) => fields.values().any(contains_file),
        Type::Dict(k, v) => contains_file(k) || contains_file(v),
        _ => false,
    }
}
pub(crate) fn check(fns: &[TypedFn], entry: Option<&TypedFn>) -> Result<()> {
    let functions = fns.iter().map(|f| (f.name.as_str(), f)).collect();
    for f in fns.iter().chain(entry) {
        if f.body.is_empty() {
            continue;
        }
        let at = &f.body[0].span;
        if contains_file(&f.ret_type)
            || f.params
                .iter()
                .any(|(_, ty)| *ty != Type::File && contains_file(ty))
        {
            return Err(at.error("卷不能通过返回值或容器逃逸"));
        }
        let mut state = State::default();
        for (id, (name, t)) in f.params.iter().enumerate() {
            if *t == Type::File {
                let file = File {
                    id,
                    owner_loop: None,
                };
                state.names.insert(name.clone(), file);
                if id == 0 {
                    state.current = Some(file);
                }
            }
        }
        if state.names.is_empty() && f.effect.purity == crate::types::Purity::Pure {
            continue;
        }
        let mut check = Check {
            functions: &functions,
            next: f.params.len(),
            closes: vec![],
        };
        let block = lower_block(&f.body, &mut f.statements.iter());
        check.block(&block, &mut state, 0)?;
    }
    Ok(())
}
impl Check<'_> {
    fn expr(
        &mut self,
        e: &Expr,
        s: &mut State,
        depth: usize,
        at: &Span,
        access: Resource,
    ) -> Result<()> {
        let file = match e {
            Expr::Var(n) => s.names.get(n).copied(),
            Expr::Current => s.current,
            _ => None,
        };
        if let Some(file) = file {
            if s.closed.contains(&file) {
                return Err(at.error("卷已关闭或可能已关闭"));
            }
            match access {
                Resource::Borrow => (),
                Resource::Close => {
                    let owner = file
                        .owner_loop
                        .ok_or_else(|| at.error("不能关闭借用的卷"))?;
                    if owner != depth {
                        return Err(at.error("不能在循环中重复关闭外层卷"));
                    }
                    s.closed.insert(file);
                    self.closes.push(file);
                }
                _ => return Err(at.error("卷不能复制或逃逸，请用读块或写块借用")),
            }
            return Ok(());
        }
        let host = match e {
            Expr::Host(n, _) => stdlib::lookup(n).map_or(Resource::None, |h| h.resource),
            _ => Resource::None,
        };
        if host == Resource::Open && access != Resource::Open {
            return Err(at.error("开卷或开写卷需要独立一行，可用乃绑定卷"));
        }
        let mut borrowed = vec![];
        for (i, arg) in e.children().into_iter().enumerate() {
            let mode = match e {
                Expr::Call(n, _)
                    if self
                        .functions
                        .get(n.as_str())
                        .and_then(|f| f.params.get(i))
                        .is_some_and(|(_, ty)| *ty == Type::File) =>
                {
                    Resource::Borrow
                }
                Expr::Host(..) if i == 0 && matches!(host, Resource::Borrow | Resource::Close) => {
                    host
                }
                _ => Resource::None,
            };
            self.expr(arg, s, depth, at, mode)?;
            if mode == Resource::Borrow {
                match arg {
                    Expr::Var(n) => borrowed.extend(s.names.get(n).copied()),
                    Expr::Current => borrowed.extend(s.current),
                    _ => (),
                }
            }
        }
        if borrowed.iter().any(|v| s.closed.contains(v)) {
            return Err(at.error("不能在同一次调用中关闭仍被借用的卷"));
        }
        Ok(())
    }

    fn block(&mut self, b: &MirBlock, s: &mut State, depth: usize) -> Result<bool> {
        use MirRvalue::*;
        for i in &b.code {
            let at = &i.span;
            let mut current = None;
            match &i.value {
                Eval(e) => {
                    self.expr(e, s, depth, at, Resource::Open)?;
                    if i.value.opens_file() {
                        let file = File {
                            id: self.next,
                            owner_loop: Some(depth),
                        };
                        self.next += 1;
                        if let Some(name) = &i.bind {
                            if s.names.insert(name.clone(), file).is_some() {
                                return Err(at.error("卷不能重绑，请使用新名字"));
                            }
                        }
                        current = Some(file);
                    }
                }
                Return(e) | Raise(e) => {
                    self.expr(e, s, depth, at, Resource::None)?;
                    return Ok(false);
                }
                Break | Continue => return Ok(false),
                Pipe(p) => {
                    if let Some(e) = p.operand() {
                        s.current = None;
                        self.expr(e, s, depth, at, Resource::None)?;
                    }
                }
                If(test, yes, no) => {
                    self.expr(test, s, depth, at, Resource::None)?;
                    let mut left = s.clone();
                    let a = self.block(yes, &mut left, depth)?;
                    if let Some(no) = no {
                        let mut right = s.clone();
                        let b = self.block(no, &mut right, depth)?;
                        if !a && !b {
                            return Ok(false);
                        }
                        if a {
                            s.closed.extend(left.closed)
                        }
                        if b {
                            s.closed.extend(right.closed)
                        }
                    } else {
                        if a {
                            s.closed.extend(left.closed)
                        }
                        continue;
                    }
                }
                While(test, body) | Each(test, _, body) => {
                    self.expr(test, s, depth + 1, at, Resource::None)?;
                    let mut local = s.clone();
                    if let Each(_, item, _) = &i.value {
                        local.names.remove(item);
                    }
                    self.block(body, &mut local, depth + 1)?;
                    continue;
                }
                Try(body, _, other) | Finally(body, other) => {
                    let start = self.closes.len();
                    let mut normal = s.clone();
                    let a = self.block(body, &mut normal, depth)?;
                    let mut alternate = s.clone();
                    alternate
                        .closed
                        .extend(self.closes[start..].iter().copied());
                    if let Try(_, err, _) = &i.value {
                        alternate.names.remove(err);
                    }
                    let b = self.block(other, &mut alternate, depth)?;
                    if matches!(i.value, Finally(..)) && !(a && b) || !a && !b {
                        return Ok(false);
                    }
                    if a {
                        s.closed.extend(normal.closed)
                    }
                    if b {
                        s.closed.extend(alternate.closed)
                    }
                }
                Recur(_) => unreachable!("validated before tail call lowering"),
            }
            if i.ty == Type::File && current.is_none() {
                return Err(at.error("卷不能从分支逃逸"));
            }
            s.current = current;
        }
        Ok(true)
    }
}
