use crate::{ast::Block, span::Span};
use std::collections::BTreeMap;
pub type TypeVarId = usize;
pub type RowVarId = usize;
pub type Fields = BTreeMap<String, Type>;
pub type Schemas = BTreeMap<String, Fields>;
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Type {
    Num,
    Str,
    Bool,
    Unit,
    // Inferred from the standard library. No source-level type name.
    File,
    Var(TypeVarId),
    List(Box<Type>),
    Dict(Box<Type>, Box<Type>),
    Set(Box<Type>),
    Optional(Box<Type>),
    Record(Fields, Option<RowVarId>),
    Named(String),
    Fn(Vec<Type>, Box<Type>, Effect),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Purity {
    #[default]
    Pure,
    Impure,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Effect {
    pub is_async: bool,
    pub purity: Purity,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Constraint {
    Eq,
    Ord,
    Length(Type),
    Index(Type, Type),
    Key(Type),
    Value(Type),
    ToStr,
}
impl Constraint {
    pub(crate) fn map_type(&self, mut f: impl FnMut(&Type) -> Type) -> Self {
        match self {
            Self::Length(t) => Self::Length(f(t)),
            Self::Index(key, out) => Self::Index(f(key), f(out)),
            Self::Key(t) => Self::Key(f(t)),
            Self::Value(t) => Self::Value(f(t)),
            other => other.clone(),
        }
    }
}
#[derive(Debug, Clone)]
pub struct TypedExpr {
    pub span: Span,
    pub ty: Type,
    pub is_decode: bool,
}
#[derive(Debug, Clone)]
pub struct TypedStmt {
    /// Types in preorder of the statement's operand (nested blocks own theirs).
    #[cfg(feature = "native")]
    pub operand_types: Vec<Type>,
    pub span: Span,
    pub ty: Type,
}
#[derive(Debug, Clone)]
pub struct TypedFn {
    pub exported: bool,
    pub name: String,
    pub params: Vec<(String, Type)>,
    pub body: Block,
    pub ret_type: Type,
    pub constraints: Vec<(Constraint, Type)>,
    pub effect: Effect,
    pub statements: Vec<TypedStmt>,
    pub boundaries: Vec<TypedExpr>,
}
#[derive(Debug, Clone)]
pub struct TypedProgram {
    #[cfg(feature = "native")]
    pub c_decls: Vec<crate::ast::CDecl>,
    pub schemas: Schemas,
    pub fns: Vec<TypedFn>,
    pub entry: Option<TypedFn>,
    pub warnings: Vec<String>,
}

#[derive(Clone)]
pub(crate) struct Signature {
    pub args: Vec<Type>,
    pub ret: Type,
    pub constraints: Vec<(Constraint, Type)>,
    pub generic: bool,
}
