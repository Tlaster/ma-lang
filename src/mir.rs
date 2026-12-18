pub(crate) mod resources;
use crate::{
    ast::{Block, Expr, PipeOp, Stmt},
    span::{Result, Span},
    stdlib::{self, Storage},
    types::*,
};
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum OwnershipUse {
    Move,
    Clone,
}
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Uniqueness {
    Unique,
    Unknown,
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    Current,
    Local(String),
}
#[derive(Debug)]
pub struct MirVarRead {
    pub place: Place,
    pub usage: OwnershipUse,
}
#[derive(Debug)]
pub enum MirRvalue {
    Eval(Expr),
    Pipe(PipeOp),
    Return(Expr),
    /// Transfer to this function's entry with simultaneously replaced parameters.
    Recur(Vec<Expr>),
    Raise(Expr),
    Break,
    Continue,
    If(Expr, MirBlock, Option<MirBlock>),
    While(Expr, MirBlock),
    Each(Expr, String, MirBlock),
    Try(MirBlock, String, MirBlock),
    Finally(MirBlock, MirBlock),
}
#[derive(Debug)]
pub struct MirInstr {
    #[cfg(feature = "native")]
    pub operand_types: Vec<Type>,
    pub span: Span,
    pub ty: Type,
    pub value: MirRvalue,
    pub bind: Option<String>,
    pub reads: Vec<MirVarRead>,
    pub write: Option<(OwnershipUse, Uniqueness)>,
}
#[derive(Debug, Default)]
pub struct MirBlock {
    pub code: Vec<MirInstr>,
}
#[derive(Debug)]
pub struct MirFn {
    pub exported: bool,
    pub name: String,
    pub params: Vec<(String, Type)>,
    pub tail_recursive: bool,
    pub body: MirBlock,
    pub ret_type: Type,
    pub effect: Effect,
    pub decoders: Vec<Type>,
}
#[derive(Debug, Default)]
pub struct MirProgram {
    #[cfg(feature = "native")]
    pub c_imports: Vec<crate::ast::CDecl>,
    pub schemas: Schemas,
    pub fns: Vec<MirFn>,
    pub entry: Option<MirFn>,
}
pub trait Backend {
    fn emit(&self, mir: &MirProgram) -> Result<String>;
}
use std::{collections::HashSet, fmt::Write};
type Live = HashSet<Place>;

pub fn can_update_in_place(usage: OwnershipUse, target: Uniqueness) -> bool {
    usage == OwnershipUse::Move && target == Uniqueness::Unique
}
pub fn lower_to_mir(typed: &TypedProgram) -> MirProgram {
    MirProgram {
        #[cfg(feature = "native")]
        c_imports: typed
            .c_decls
            .iter()
            .filter(|d| d.header.is_some())
            .cloned()
            .collect(),
        schemas: typed.schemas.clone(),
        fns: typed.fns.iter().map(lower_fn).collect(),
        entry: typed.entry.as_ref().map(lower_fn),
    }
}
fn lower_fn(f: &TypedFn) -> MirFn {
    let mut types = f.statements.iter();
    let mut body = lower_block(&f.body, &mut types);
    debug_assert!(types.next().is_none());
    // A recursive call may borrow a file owned by this activation. Reusing
    // the frame would close the argument before its first use in the callee.
    let lends_file = f.params.iter().any(|(_, ty)| *ty == Type::File)
        && f.statements.iter().any(|s| s.ty == Type::File);
    let tail_recursive = !f.name.is_empty()
        && !f.effect.is_async
        && !lends_file
        && lower_tail_calls(&mut body, &f.name, true);
    analyze(
        &mut body,
        Live::from([Place::Current]),
        &Live::new(),
        &Live::new(),
    );
    MirFn {
        exported: f.exported,
        name: f.name.clone(),
        params: f.params.clone(),
        tail_recursive,
        ret_type: f.ret_type.clone(),
        body,
        effect: f.effect,
        decoders: f
            .boundaries
            .iter()
            .filter(|b| b.is_decode)
            .map(|b| b.ty.clone())
            .collect(),
    }
}

// A block's implicit result can reach the caller only through a chain of
// final, value-producing statements. An explicit return can exit a loop too.
fn lower_tail_calls(block: &mut MirBlock, name: &str, returns_value: bool) -> bool {
    use MirRvalue::*;
    let mut changed = false;
    let len = block.code.len();
    for (index, inst) in block.code.iter_mut().enumerate() {
        let tail = returns_value && index + 1 == len && inst.bind.is_none();
        let returns_call = tail || matches!(inst.value, Return(_));
        match &mut inst.value {
            Return(Expr::Call(callee, args)) | Eval(Expr::Call(callee, args))
                if returns_call && callee == name =>
            {
                inst.value = Recur(std::mem::take(args));
                changed = true;
            }
            If(_, yes, no) => {
                changed |= lower_tail_calls(yes, name, tail && no.is_some());
                if let Some(no) = no {
                    changed |= lower_tail_calls(no, name, tail);
                }
            }
            While(_, body) | Each(_, _, body) => {
                changed |= lower_tail_calls(body, name, false);
            }
            // A call in the protected body must retain its catch handler, even
            // for an explicit return. Only the handler itself can exit directly.
            Try(_, _, catch) => changed |= lower_tail_calls(catch, name, tail),
            // Keep this frame intact until its cleanup has run.
            Finally(..) => {}
            _ => {}
        }
    }
    changed
}

// Preserve the structured control edges. Both branches consume the same
// current slot; a normal exit of a two-way branch assigns its merged result.
fn lower_block(body: &Block, types: &mut std::slice::Iter<TypedStmt>) -> MirBlock {
    let mut code = vec![];
    for line in body {
        let (bind, s) = match &line.stmt {
            Stmt::Bind(n, s) => (Some(n.clone()), s.as_ref()),
            s => (None, s),
        };
        use MirRvalue as R;
        let value = match s {
            Stmt::Eval(e) => R::Eval(e.clone()),
            Stmt::Pipe(p) => R::Pipe(p.clone()),
            Stmt::Return(e) => R::Return(e.clone()),
            Stmt::Raise(e) => R::Raise(e.clone()),
            Stmt::Break => R::Break,
            Stmt::Continue => R::Continue,
            Stmt::If(c, a, b) => R::If(
                c.clone(),
                lower_block(a, types),
                b.as_ref().map(|v| lower_block(v, types)),
            ),
            Stmt::While(c, b) => R::While(c.clone(), lower_block(b, types)),
            Stmt::Each(seq, k, b) => R::Each(seq.clone(), k.clone(), lower_block(b, types)),
            Stmt::Finally(a, b) => R::Finally(lower_block(a, types), lower_block(b, types)),
            Stmt::Try(a, k, b) => R::Try(lower_block(a, types), k.clone(), lower_block(b, types)),
            Stmt::Bind(..) => unreachable!("only one binding suffix"),
        };
        let mut reads = vec![];
        let mut read = |place| {
            reads.push(MirVarRead {
                place,
                usage: OwnershipUse::Move,
            })
        };
        if matches!(s, Stmt::Pipe(_)) {
            read(Place::Current)
        }
        let element = matches!(s, Stmt::Pipe(_));
        if let Some(expr) = s.operand() {
            expr.visit(&mut |e| match e {
                Expr::Var(n) => read(Place::Local(n.clone())),
                Expr::Current if !element => read(Place::Current),
                _ => (),
            })
        }
        let fact = types.next().expect("checked statement");
        debug_assert_eq!(fact.span, line.span);
        code.push(MirInstr {
            span: line.span.clone(),
            ty: fact.ty.clone(),
            #[cfg(feature = "native")]
            operand_types: fact.operand_types.clone(),
            value,
            bind,
            reads,
            write: None,
        });
    }
    MirBlock { code }
}
// Facts propagate backwards. An exceptional edge bypasses the definition
// made by this instruction, including an explicit rebinding of an old name.
fn analyze(block: &mut MirBlock, mut live: Live, handler: &Live, jumps: &Live) -> Live {
    use MirRvalue::*;
    let mut exposed = Vec::new();
    for index in (0..block.code.len()).rev() {
        let (before, rest) = block.code.split_at_mut(index);
        let inst = &mut rest[0];
        inst.write = None;
        exposed.push(
            inst.bind
                .as_ref()
                .is_some_and(|n| live.contains(&Place::Local(n.clone()))),
        );
        if let Some(n) = &inst.bind {
            live.remove(&Place::Local(n.clone()));
        }
        match &mut inst.value {
            // Recur reads its arguments in this frame, then starts a fresh
            // one. No old binding or current slot survives that transfer.
            Return(_) | Recur(_) | Raise(_) => live.clear(),
            Break | Continue => live.clone_from(jumps),
            Eval(_) | Pipe(_) => {
                live.remove(&Place::Current);
            }
            If(_, a, b) => {
                let mut yes_out = live.clone();
                if b.is_none() {
                    yes_out.remove(&Place::Current);
                }
                let yes = analyze(a, yes_out, handler, jumps);
                if let Some(no) = b {
                    live = analyze(no, live, handler, jumps)
                }
                live.extend(yes);
            }
            Finally(body, cleanup) => {
                // Every exit (including a jump or return) observes the outer
                // bindings through cleanup. Its own result is discarded.
                let mut after = live.clone();
                after.remove(&Place::Current);
                after.extend(jumps.iter().cloned());
                let mut on_exit = analyze(cleanup, after, handler, jumps);
                on_exit.extend(handler.iter().cloned());
                live = analyze(body, live, &on_exit, jumps);
                live.extend(on_exit);
            }
            Try(a, name, b) => {
                // The catch binding shadows its namesake only inside b. A
                // successor can still observe the value held by the outer name.
                let caught = Place::Local(name.clone());
                let mut after_catch = live.clone();
                let outer_live = after_catch.remove(&caught);
                let mut fail = analyze(b, after_catch, handler, jumps);
                fail.remove(&caught);
                if outer_live {
                    fail.insert(caught);
                }
                fail.extend(handler.iter().cloned());
                live = analyze(a, live, &fail, jumps);
                live.extend(fail);
            }
            While(_, _) | Each(..) => {
                let (inner, item) = match &mut inst.value {
                    Each(_, n, b) => (b, Some(n)),
                    While(_, b) => (b, None),
                    _ => unreachable!(),
                };
                // The loop test runs on every back edge. Each iteration starts
                // with a copy of the outer current slot; the body result is lost.
                if item.is_none() {
                    live.extend(inst.reads.iter().map(|r| r.place.clone()));
                }
                loop {
                    let size = live.len();
                    let mut out = live.clone();
                    out.remove(&Place::Current);
                    let mut head = analyze(inner, out, handler, &live);
                    if let Some(n) = item.as_deref() {
                        head.remove(&Place::Local(n.clone()));
                    }
                    live.extend(head);
                    if live.len() == size {
                        break;
                    }
                }
            }
        }
        live.extend(handler.iter().cloned());
        for read in inst.reads.iter_mut().rev() {
            read.usage = if live.insert(read.place.clone()) {
                OwnershipUse::Move
            } else {
                OwnershipUse::Clone
            };
        }
        // The outer current slot also names the initial accumulator. It must
        // be dead both after the loop and on every back/exceptional edge.
        if !live.contains(&Place::Current) && matches!(inst.value, While(..) | Each(..)) {
            reuse_accumulator(before, inst);
        }
    }
    // Only a fresh outer container can be reused. Projections, function
    // boundaries, phi values and loop entries conservatively lose uniqueness.
    let mut origin = Uniqueness::Unknown;
    use PipeOp as P;
    for (inst, escaped) in block.code.iter_mut().zip(exposed.into_iter().rev()) {
        let call = library_call(&inst.value);
        if matches!(inst.value, Pipe(P::Sort(..)))
            || matches!(call, Some((Storage::Update, [Expr::Current, ..])))
        {
            inst.write = Some((inst.reads[0].usage, origin));
        }
        origin = if escaped {
            Uniqueness::Unknown
        } else if matches!(call, Some((Storage::Fresh | Storage::Update, _))) {
            Uniqueness::Unique
        } else {
            match &inst.value {
                Eval(Expr::Current) | Pipe(P::As(_)) => origin,
                Eval(Expr::List(_) | Expr::Range(..)) | Pipe(_) => Uniqueness::Unique,
                _ => Uniqueness::Unknown,
            }
        };
    }
    live
}
fn library_call(value: &MirRvalue) -> Option<(Storage, &[Expr])> {
    let MirRvalue::Eval(Expr::Host(name, args)) = value else {
        return None;
    };
    Some((stdlib::lookup(name)?.storage, args))
}
// A fresh container remains private by induction if the only use inside
// the loop moves it into an update and immediately rebinds the same name.
// A project function shadowing a library name has no such guarantee.
fn reuse_accumulator(before: &[MirInstr], inst: &mut MirInstr) {
    use MirRvalue::*;
    let (body, item) = match &mut inst.value {
        Each(_, item, body) => (body, Some(item.as_str())),
        While(_, body) => (body, None),
        _ => return,
    };
    let Some(index) = body.code.iter().rposition(|i| {
        i.bind.is_some() && matches!(library_call(&i.value), Some((Storage::Update, _)))
    }) else {
        return;
    };
    let (prefix, rest) = body.code.split_at_mut(index);
    let (update, suffix) = rest.split_first_mut().unwrap();
    let Some(name) = &update.bind else { return };
    let local = Place::Local(name.clone());
    let reads_local = |i: &MirInstr| i.reads.iter().any(|r| r.place == local);
    if item == Some(name) || inst.reads.iter().any(|r| r.place == local) {
        return;
    }
    // Skip independent steps such as setting and advancing the offset.
    // Reading 其 here could leak the initial buffer or an intermediate prefix.
    let independent = |i: &MirInstr| {
        matches!(i.value, Eval(_))
            && i.bind.as_ref() != Some(name)
            && i.reads
                .iter()
                .all(|r| r.place != Place::Current && r.place != local)
    };
    if !suffix.iter().all(independent) {
        return;
    }
    let Some(start) = before.iter().rposition(|i| !independent(i)) else {
        return;
    };
    let init = &before[start];
    if init.bind.as_ref() != Some(name) {
        return;
    }
    let source = match &init.value {
        Pipe(PipeOp::As(_)) => match before[..start].last() {
            Some(i) if i.bind.is_none() => &i.value,
            _ => return,
        },
        other => other,
    };
    let fresh = matches!(source, Eval(Expr::List(_) | Expr::Range(..)))
        || matches!(library_call(source), Some((Storage::Fresh, _)));
    if !fresh {
        return;
    }
    let Some((Storage::Update, args)) = library_call(&update.value) else {
        return;
    };
    let prefix = match args.first() {
        Some(Expr::Current) if !reads_local(update) => {
            let Some((load, earlier)) = prefix.split_last() else {
                return;
            };
            if !matches!(&load.value, Eval(Expr::Var(n)) if n == name)
                || load.bind.is_some()
                || load.reads[0].usage != OwnershipUse::Move
            {
                return;
            }
            earlier
        }
        Some(Expr::Var(n)) if n == name => prefix,
        _ => return,
    };
    if prefix.iter().all(|i| {
        matches!(i.value, Eval(_) | Pipe(_)) && i.bind.as_ref() != Some(name) && !reads_local(i)
    }) {
        update.write = Some((update.reads[0].usage, Uniqueness::Unique));
    }
}

pub fn format_mir(mir: &MirProgram) -> String {
    let mut out = String::new();
    for f in mir.fns.iter().chain(&mir.entry) {
        let name = if f.name.is_empty() {
            "<入口>"
        } else {
            &f.name
        };
        writeln!(
            out,
            "fn {name} {:?} -> {:?} async={} {:?}",
            f.params, f.ret_type, f.effect.is_async, f.effect.purity
        )
        .unwrap();
        dump(&mut out, &f.body, 1);
    }
    out
}
fn dump(out: &mut String, b: &MirBlock, level: usize) {
    use MirRvalue::*;
    for ins in &b.code {
        let desc = match &ins.value {
            Eval(e) => format!("eval {e:?}"),
            Pipe(p) => format!("pipe {p:?}"),
            If(e, ..) => format!("if {e:?}"),
            Each(e, n, _) => format!("each {e:?} {n}"),
            While(e, _) => format!("while {e:?}"),
            Try(_, n, _) => format!("try {n}"),
            Finally(..) => "try-finally".into(),
            Raise(e) => format!("raise {e:?}"),
            Break => "break".into(),
            Continue => "continue".into(),
            Return(e) => format!("return {e:?}"),
            Recur(args) => format!("recur {args:?}"),
        };
        write!(
            out,
            "{}{} {} -> {:?}",
            "  ".repeat(level),
            ins.span.line,
            desc,
            ins.ty
        )
        .unwrap();
        if let Some(n) = &ins.bind {
            write!(out, " bind={n}").unwrap();
        }
        for r in &ins.reads {
            write!(out, " {:?}:{:?}", r.place, r.usage).unwrap();
        }
        if let Some((u, t)) = ins.write {
            write!(out, " {t:?} in_place={}", can_update_in_place(u, t)).unwrap();
        }
        out.push('\n');
        match &ins.value {
            If(_, a, b) => {
                dump(out, a, level + 1);
                if let Some(b) = b {
                    dump(out, b, level + 1);
                }
            }
            Finally(a, b) => {
                dump(out, a, level + 1);
                writeln!(out, "{}finally", "  ".repeat(level)).unwrap();
                dump(out, b, level + 1);
            }
            Try(a, _, b) => {
                dump(out, a, level + 1);
                dump(out, b, level + 1);
            }
            While(_, a) | Each(_, _, a) => dump(out, a, level + 1),
            _ => (),
        }
    }
}
#[cfg(test)]
mod tests;
