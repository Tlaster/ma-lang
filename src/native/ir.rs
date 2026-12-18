//! Specialize the checked, structured MIR from ABI roots. Source types stay
//! independent of call-site representations. Register before lowering a body
//! so recursion uses the same concrete instance.
use super::{
    abi::{Abi, Interfaces, Scalar},
    layout::Layouts,
    lower,
};
use crate::{
    ast::{BinOp, CDecl, Expr},
    mir::{lower_to_mir, MirBlock, MirFn, MirInstr, MirRvalue},
    span::{MaError, Result, Span},
    types::{Type, TypedProgram},
};
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub(super) enum Kind {
    U64,
    I64,
    F64,
    Num,
    Bool,
    Text,
    File,
    Bytes,
    Error,
    Data(usize),
    Unit,
}
impl Kind {
    pub fn c(self) -> String {
        match self {
            Self::U64 => "uint64_t",
            Self::I64 => "int64_t",
            Self::F64 => "double",
            Self::Num => "mp_num",
            Self::Bool | Self::Unit => "int",
            Self::File => "mp_file *",
            Self::Text | Self::Bytes => "mp_view",
            Self::Error => "mp_error",
            Self::Data(id) => return format!("mp_t{id}"),
        }
        .to_string()
    }
    pub fn local(self) -> Self {
        match self {
            Self::I64 | Self::U64 | Self::F64 => Self::Num,
            _ => self,
        }
    }
    pub fn from_type(ty: &Type) -> Option<Self> {
        match ty {
            Type::Num => Some(Self::Num),
            Type::File => Some(Self::File),
            Type::Str => Some(Self::Text),
            Type::Bool => Some(Self::Bool),
            Type::Unit => Some(Self::Unit),
            _ => None,
        }
    }
    pub fn scalar(k: Scalar) -> Self {
        match k {
            Scalar::Bytes => Self::Bytes,
            Scalar::F64 => Self::F64,
            Scalar::U64 | Scalar::U32 => Self::U64,
            Scalar::I64 | Scalar::I32 => Self::I64,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Instance {
    pub name: String,
    pub args: Vec<Kind>,
    pub unsigned_limit: u64,
    pub ret: Kind,
}
pub(super) struct Function {
    pub key: Instance,
    pub body: String,
}
pub(super) struct Export {
    pub decl: CDecl,
    pub abi: Abi,
    pub target: usize,
}
pub(super) struct Program {
    pub debug: bool,
    pub layouts: Layouts,
    pub functions: Vec<Function>,
    pub exports: Vec<Export>,
    pub entry: Option<usize>,
    pub memory: bool,
    pub modules: std::collections::BTreeSet<crate::stdlib::Module>,
    pub with_allocator: bool,
    pub declarations: Vec<CDecl>,
    pub imports: HashMap<String, (String, Abi)>,
    pub trace: String,
}
impl Program {
    pub(super) fn dump(&self) -> String {
        self.trace.clone()
    }
}
pub(super) struct Planner<'a> {
    pub output: Program,
    pub explicit_abi: bool,
    scalar_leaves: HashSet<&'a str>,
    definitions: HashMap<String, &'a MirFn>,
    instances: HashMap<Instance, usize>,
}
impl Planner<'_> {
    pub fn needs_frame(&self, f: &MirFn) -> bool {
        self.output.memory && !self.scalar_leaves.contains(f.name.as_str())
    }

    pub fn loop_needs_cleanup(&self, inst: &MirInstr) -> bool {
        // 遍 evaluates the source before the mark. 复 repeats the condition
        // inside the scope, including the final unsuccessful test.
        self.output.memory
            && match &inst.value {
                MirRvalue::Each(_, _, body) => !scalar_block(body, &self.scalar_leaves),
                _ => !scalar_instruction(inst, &self.scalar_leaves),
            }
    }

    pub fn request(
        &mut self,
        name: &str,
        args: Vec<Kind>,
        unsigned_limit: u64,
        ret: Kind,
        at: &Span,
    ) -> Result<(usize, Kind)> {
        let f = *self
            .definitions
            .get(name)
            .ok_or_else(|| at.error(format!("未知原生函数 {name}")))?;
        let key = Instance {
            name: name.into(),
            args,
            unsigned_limit: if f.tail_recursive {
                u64::MAX
            } else {
                unsigned_limit
            },
            ret,
        };
        if let Some(i) = self.instances.get(&key) {
            return Ok((*i, ret));
        }
        let id = self.output.functions.len();
        writeln!(
            self.output.trace,
            "fn {name}({}) -> {:?} {:?} mp_fn{id} {:?} -> {ret:?}",
            f.params
                .iter()
                .map(|(_, ty)| format!("{ty:?}"))
                .collect::<Vec<_>>()
                .join(", "),
            f.ret_type,
            f.effect.purity,
            key.args
        )
        .unwrap();
        self.instances.insert(key.clone(), id);
        self.output.functions.push(Function {
            key,
            body: String::new(),
        });
        Ok((id, ret))
    }
}

// Purity alone is insufficient: a pure function can allocate lists or
// strings. Only admit scalar operations, including across a leaf call.
fn scalar_expr(expr: &Expr, leaves: &HashSet<&str>) -> bool {
    let mut safe = true;
    expr.visit(&mut |node| {
        safe &= match node {
            Expr::Call(name, _) => leaves.contains(name.as_str()),
            Expr::Host(name, _) => crate::stdlib::lookup(name).is_some_and(|h| !h.may_allocate),
            Expr::Binary(op, ..) => !matches!(op, BinOp::Concat | BinOp::Coalesce),
            Expr::Int(_)
            | Expr::Num(_)
            | Expr::Bool(_)
            | Expr::Current
            | Expr::Var(_)
            | Expr::Unary(..) => true,
            _ => false,
        }
    });
    safe
}
fn scalar_block(block: &MirBlock, leaves: &HashSet<&str>) -> bool {
    block
        .code
        .iter()
        .all(|inst| scalar_instruction(inst, leaves))
}
fn scalar_instruction(inst: &MirInstr, leaves: &HashSet<&str>) -> bool {
    use MirRvalue::*;
    let safe = |b| scalar_block(b, leaves);
    inst.operand_types
        .iter()
        .all(|t| matches!(t, Type::Num | Type::Bool | Type::Unit))
        && match &inst.value {
            Eval(e) | Return(e) => scalar_expr(e, leaves),
            If(e, a, b) => scalar_expr(e, leaves) && safe(a) && b.as_ref().is_none_or(safe),
            While(e, b) => scalar_expr(e, leaves) && safe(b),
            Break | Continue => true,
            _ => false,
        }
}
fn scalar_leaves(fns: &[MirFn]) -> HashSet<&str> {
    let none = HashSet::new();
    fns.iter()
        .filter(|f| {
            !f.tail_recursive
                && matches!(f.ret_type, Type::Num | Type::Bool | Type::Unit)
                && f.params
                    .iter()
                    .all(|(_, t)| matches!(t, Type::Num | Type::Bool))
                && scalar_block(&f.body, &none)
        })
        .map(|f| f.name.as_str())
        .collect()
}

// The loader has already computed the transitive closure from the selected
// roots. Inspect the resolved calls, including temporaries and error paths.
pub(super) fn allocation(typed: &TypedProgram, strict: bool) -> Option<MaError> {
    let cli = typed.entry.is_some();
    let boxes = typed.schemas.values().flat_map(|s| s.values()).any(
        |t| matches!(t,Type::Optional(v) if super::layout::recursive_target(&typed.schemas,v)),
    );
    for f in typed.fns.iter().chain(typed.entry.iter()) {
        for line in &f.body {
            let mut issue = None;
            line.stmt.visit(&mut |stmt| {
                if matches!(stmt,crate::ast::Stmt::Pipe(p) if p.operand().is_some()) {
                    issue=Some(line.span.error("--no-alloc 无法保证流水线不分配内存"));
                }
                if let Some(e) = stmt.operand() {
                    e.visit(&mut |expr| {
                        if issue.is_some() {
                            return;
                        }
                        let op = match expr {
                            Expr::Host(name, _)
                                if crate::stdlib::lookup(name)
                                    .is_some_and(|host| host.may_allocate) =>
                            {
                                name.as_str()
                            }
                            Expr::Call(name, _)
                                if (cli || strict)
                                    && typed
                                        .c_decls
                                        .iter()
                                        .any(|d| d.header.is_some() && &d.name == name) =>
                            {
                                name.as_str()
                            }
                            Expr::Record(_) if boxes=>"可空记录",
                            Expr::List(_) => "列",
                            Expr::Range(..) if !matches!(stmt,crate::ast::Stmt::Each(src,..) if std::ptr::eq(src,expr)) => "区间列表",
                            Expr::Binary(BinOp::Concat, ..) => "拼",
                            Expr::Index(..)|Expr::SafeIndex(..) if cli => "下标错误路径",
                            _ => return,
                        };
                        let caller = if f.name.is_empty() { "入口" } else { &f.name };
                        issue = Some(line.span.error(format!(
                            "--no-alloc 无法保证 {caller} 调用 {op} 时不分配内存"
                        )));
                    })
                }
            });
            if issue.is_some() {
                return issue;
            }
        }
    }
    None
}
pub(super) fn lower(
    typed: TypedProgram,
    interfaces: &Interfaces,
    explicit_abi: bool,
    memory: bool,
    with_allocator: bool,
    debug: bool,
) -> Result<Program> {
    let mir = lower_to_mir(&typed);
    let mut p = Planner {
        explicit_abi,
        scalar_leaves: if memory {
            scalar_leaves(&mir.fns)
        } else {
            HashSet::new()
        },
        output: Program {
            debug,
            layouts: Layouts::new(mir.schemas),
            functions: vec![],
            exports: vec![],
            entry: None,
            memory,
            modules: Default::default(),
            with_allocator,
            imports: HashMap::new(),
            declarations: typed.c_decls,
            trace: String::new(),
        },
        definitions: mir.fns.iter().map(|f| (f.name.clone(), f)).collect(),
        instances: HashMap::new(),
    };
    for d in p.output.declarations.clone() {
        let abi = interfaces[&d.name].clone();
        if d.header.is_some() {
            writeln!(p.output.trace, "import {} {}", d.name, d.symbol).unwrap();
            p.output.imports.insert(d.name, (d.symbol, abi));
        } else {
            let args = abi.args.iter().map(|k| Kind::scalar(*k)).collect();
            let result = if abi.result == Scalar::Bytes {
                p.output
                    .layouts
                    .intern(super::layout::Shape::List(Kind::Num))
            } else {
                Kind::scalar(abi.result)
            };
            let (target, _) = p.request(&d.name, args, u64::MAX, result, &d.span)?;
            writeln!(p.output.trace, "export {} {}", d.name, d.symbol).unwrap();
            p.output.exports.push(Export {
                decl: d,
                abi,
                target,
            });
        }
    }
    if let Some(entry) = &mir.entry {
        p.definitions.insert(String::new(), entry);
        let span = &entry
            .body
            .code
            .first()
            .ok_or_else(|| MaError::new("空入口"))?
            .span;
        p.output.entry = Some(p.request("", vec![], u64::MAX, Kind::Unit, span)?.0);
    }
    let mut i = 0;
    while i < p.output.functions.len() {
        let key = p.output.functions[i].key.clone();
        let f = p.definitions[&key.name];
        let body = lower::function(&mut p, &key, f)?;
        p.output.functions[i].body = body;
        i += 1;
    }
    if i == 0 {
        return Err(MaError::new("没有原生入口"));
    }
    Ok(p.output)
}
