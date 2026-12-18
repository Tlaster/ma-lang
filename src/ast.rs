use crate::span::Span;
#[derive(Debug, Clone, Default)]
pub struct FileUnit {
    #[cfg(feature = "native")]
    pub c_decls: Vec<CDecl>,
    pub fns: Vec<FnDecl>,
    pub types: Vec<TypeDecl>,
    pub body: Block,
}
#[cfg(feature = "native")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CParam {
    Number,
    Bytes,
}
#[cfg(feature = "native")]
/// Borrowed parameters name a view, valid only for the duration of a call.
#[derive(Debug, Clone)]
pub struct CDecl {
    pub span: Span,
    pub name: String,
    pub symbol: String,
    pub params: Vec<CParam>,
    pub result: CParam,
    pub header: Option<String>,
}
#[derive(Debug, Clone)]
pub struct FnDecl {
    pub exported: bool,
    pub span: Span,
    pub name: String,
    pub params: Vec<String>,
    pub body: Block,
}
#[derive(Debug, Clone)]
pub struct TypeDecl {
    pub span: Span,
    pub name: String,
    pub fields: Vec<(String, TypeRef)>,
}
#[derive(Debug, Clone, PartialEq)]
pub enum TypeRef {
    Named(String),
    List(Box<TypeRef>),
    Dict(String, Box<TypeRef>),
    Set(Box<TypeRef>),
    Optional(Box<TypeRef>),
}
pub type Block = Vec<Line>;
#[derive(Debug, Clone)]
pub struct Line {
    pub span: Span,
    pub stmt: Stmt,
}
// Source locations are diagnostic metadata, not part of structural equality.
impl PartialEq for Line {
    fn eq(&self, other: &Self) -> bool {
        self.stmt == other.stmt
    }
}
#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    Eval(Expr),
    Pipe(PipeOp),
    Bind(String, Box<Stmt>),
    Return(Expr),
    Raise(Expr),
    Break,
    Continue,
    If(Expr, Block, Option<Block>),
    While(Expr, Block),
    Each(Expr, String, Block),
    Try(Block, String, Block),
    Finally(Block, Block),
}
#[derive(Debug, Clone, PartialEq)]
pub enum PipeOp {
    Filter(Expr),
    Map(Expr),
    Sort(Expr, bool),
    Group(Expr),
    As(TypeRef),
}
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    // A literal keeps its exact value until the target chooses its representation.
    Int(i128),
    Num(f64),
    Str(String),
    Bool(bool),
    Null,
    Current,
    Var(String),
    Field(Box<Expr>, String),
    Index(Box<Expr>, Box<Expr>),
    SafeField(Box<Expr>, String),
    SafeIndex(Box<Expr>, Box<Expr>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    Unary(UnaryOp, Box<Expr>),
    Call(String, Vec<Expr>),
    // Established short forms keep their meaning even if the project defines
    // a same-named function. Explicit 求 calls still prefer that function.
    Host(String, Vec<Expr>),
    List(Vec<Expr>),
    // Inclusive start, end and signed step. An omitted step is lowered to 1.
    Range(Box<Expr>, Box<Expr>, Box<Expr>),
    Record(Vec<(String, Expr)>),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Pow,
    Coalesce,
    Concat,
    Eq,
    Ne,
    Ge,
    Gt,
    Le,
    Lt,
    And,
    Or,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Neg,
    Not,
}
#[derive(Debug)]
pub struct Program {
    #[cfg(feature = "native")]
    pub c_decls: Vec<CDecl>,
    pub is_library: bool,
    pub fns: Vec<FnDecl>,
    pub types: Vec<TypeDecl>,
    pub body: Block,
}

impl Expr {
    pub fn children(&self) -> Vec<&Expr> {
        match self {
            Expr::Binary(_, a, b) | Expr::Index(a, b) | Expr::SafeIndex(a, b) => vec![a, b],
            Expr::Unary(_, e) | Expr::Field(e, _) | Expr::SafeField(e, _) => vec![e],
            Expr::Range(start, end, step) => vec![start, end, step],
            Expr::Call(_, args) | Expr::Host(_, args) | Expr::List(args) => args.iter().collect(),
            Expr::Record(fields) => fields.iter().map(|(_, v)| v).collect(),
            _ => vec![],
        }
    }
    pub fn visit(&self, f: &mut impl FnMut(&Expr)) {
        f(self);
        for e in self.children() {
            e.visit(f)
        }
    }
}
impl PipeOp {
    pub fn operand(&self) -> Option<&Expr> {
        use PipeOp::*;
        match self {
            Filter(e) | Map(e) | Sort(e, _) | Group(e) => Some(e),
            As(_) => None,
        }
    }
}
impl Stmt {
    /// Whether this statement can rebind a name visible on entry. Each and
    /// catch introduce new bindings even when they reuse an outer name.
    pub fn writes_outer(&self, name: &str) -> bool {
        let writes = |b: &Block| b.iter().any(|l| l.stmt.writes_outer(name));
        match self {
            Self::Bind(n, rhs) => n == name || rhs.writes_outer(name),
            Self::If(_, a, b) => writes(a) || b.as_ref().is_some_and(writes),
            Self::While(_, b) => writes(b),
            Self::Each(_, n, b) => n != name && writes(b),
            Self::Try(a, n, b) => writes(a) || (n != name && writes(b)),
            Self::Finally(a, b) => writes(a) || writes(b),
            _ => false,
        }
    }
    pub fn operand(&self) -> Option<&Expr> {
        use Stmt::*;
        match self {
            Eval(e) | Raise(e) | Return(e) | If(e, ..) | While(e, _) | Each(e, ..) => Some(e),
            Pipe(p) => p.operand(),
            Try(..) | Finally(..) | Bind(..) | Break | Continue => None,
        }
    }
    pub fn visit(&self, f: &mut impl FnMut(&Stmt)) {
        f(self);
        let mut block = |v: &Block| {
            for l in v {
                l.stmt.visit(f)
            }
        };
        match self {
            Self::Bind(_, s) => s.visit(f),
            Self::If(_, a, b) => {
                block(a);
                if let Some(b) = b {
                    block(b)
                }
            }
            Self::Try(a, _, b) | Self::Finally(a, b) => {
                block(a);
                block(b)
            }
            Self::While(_, a) | Self::Each(_, _, a) => block(a),
            _ => (),
        }
    }
}
