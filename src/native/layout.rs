//! Types describe language values. Layouts also describe their storage.
//! Shared by every concrete call site, including the inferred result type.
use super::ir::Kind;
use crate::types::{Schemas, Type, TypeVarId};
use std::{collections::HashMap, fmt::Write};

pub(super) type Args = HashMap<TypeVarId, Kind>;
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Shape {
    List(Kind),
    Optional(Kind, bool),
    Table(Kind, Option<Kind>),
    Record(Vec<(String, Kind)>),
}
pub(super) struct Layouts {
    schemas: Schemas,
    names: HashMap<String, Kind>,
    pub display: bool,
    pub sort: bool,
    pub collections: bool,
    pub strings: bool,
    pub shapes: Vec<Shape>,
}
impl Layouts {
    pub fn new(schemas: Schemas) -> Self {
        Self {
            schemas,
            names: HashMap::new(),
            shapes: vec![],
            display: false,
            sort: false,
            collections: false,
            strings: false,
        }
    }
    pub fn intern(&mut self, shape: Shape) -> Kind {
        if let Some(i) = self.shapes.iter().position(|s| *s == shape) {
            return Kind::Data(i);
        }
        let i = self.shapes.len();
        self.shapes.push(shape);
        Kind::Data(i)
    }
    pub fn shape(&self, k: Kind) -> Option<&Shape> {
        if let Kind::Data(i) = k {
            Some(&self.shapes[i])
        } else {
            None
        }
    }
    pub fn element(&self, k: Kind) -> Option<Kind> {
        match self.shape(k) {
            Some(Shape::List(x)) => Some(*x),
            _ if k == Kind::Bytes => Some(Kind::Num),
            _ => None,
        }
    }
    pub fn field(&self, k: Kind, name: &str) -> Option<(usize, Kind)> {
        let Shape::Record(fields) = self.shape(k)? else {
            return None;
        };
        fields
            .iter()
            .enumerate()
            .find(|(_, x)| x.0 == name)
            .map(|(i, x)| (i, x.1))
    }
    pub fn resolve(&mut self, t: &Type, args: &Args) -> Kind {
        match t {
            Type::Dict(key, value) => {
                let k = self.resolve(key, args);
                let v = self.resolve(value, args);
                self.intern(Shape::Table(
                    if k == Kind::Unit { Kind::Num } else { k },
                    Some(v),
                ))
            }
            Type::Set(e) => {
                let k = self.resolve(e, args);
                self.intern(Shape::Table(
                    if k == Kind::Unit { Kind::Num } else { k },
                    None,
                ))
            }
            Type::Named(name) => {
                if let Some(k) = self.names.get(name) {
                    return *k;
                }
                let id = self.shapes.len();
                self.names.insert(name.clone(), Kind::Data(id));
                self.shapes.push(Shape::Record(vec![]));
                let fields = self.schemas[name]
                    .clone()
                    .into_iter()
                    .map(|(n, t)| (n, self.resolve(&t, args)))
                    .collect();
                self.shapes[id] = Shape::Record(fields);
                Kind::Data(id)
            }
            Type::Optional(t) => {
                let k = self.resolve(t, args);
                if matches!(self.shape(k), Some(Shape::Optional(..))) {
                    return k;
                }
                self.intern(Shape::Optional(k, recursive_target(&self.schemas, t)))
            }
            Type::Record(fs, row) => {
                if let Some(k) = row.and_then(|n| args.get(&n)) {
                    return *k;
                }
                let fields = fs
                    .iter()
                    .map(|(name, t)| (name.clone(), self.resolve(t, args)))
                    .collect();
                self.intern(Shape::Record(fields))
            }
            Type::Var(n) => args.get(n).copied().unwrap_or(Kind::Unit),
            Type::List(e) => {
                let k = self.resolve(e, args);
                self.intern(Shape::List(k))
            }
            _ => Kind::from_type(t).unwrap_or(Kind::Unit),
        }
    }
    pub fn bind(&self, t: &Type, k: Kind, args: &mut Args) {
        match t {
            Type::Record(fs, row) => {
                if let Some(n) = row {
                    args.insert(*n, k);
                }
                for (name, ty) in fs {
                    if let Some((_, v)) = self.field(k, name) {
                        self.bind(ty, v, args);
                    }
                }
            }
            Type::Dict(key, value) => {
                if let Some(Shape::Table(k, Some(v))) = self.shape(k) {
                    self.bind(key, *k, args);
                    self.bind(value, *v, args)
                }
            }
            Type::Set(t) => {
                if let Some(Shape::Table(x, None)) = self.shape(k) {
                    self.bind(t, *x, args)
                }
            }
            Type::Optional(t) => {
                if let Some(Shape::Optional(child, _)) = self.shape(k) {
                    self.bind(t, *child, args)
                }
            }
            Type::Var(n) => {
                args.insert(*n, k.local());
            }
            Type::List(t) => {
                if let Some(x) = self.element(k) {
                    self.bind(t, x, args)
                }
            }
            _ => (),
        }
    }
    // A list needs only the name of its element type. Required fields and
    // inline optionals must be complete before they occur in a C structure.
    fn define(&self, i: usize, defined: &mut [bool], out: &mut String) {
        if defined[i] {
            return;
        }
        defined[i] = true;
        let mut dependency = |k: Kind| {
            if let Kind::Data(id) = k {
                self.define(id, defined, out)
            }
        };
        match &self.shapes[i] {
            Shape::List(_) | Shape::Table(..) => (),
            Shape::Optional(k, boxed) => {
                if !boxed {
                    dependency(*k);
                }
                let ptr = if *boxed { "*" } else { "" };
                writeln!(out, "struct mp_t{i} {{int some;{} {ptr}value;}};", k.c()).unwrap();
            }
            Shape::Record(fields) => {
                for (_, k) in fields {
                    dependency(*k);
                }
                write!(
                    out,
                    "struct mp_t{i} {{size_t order[{}];",
                    fields.len().max(1)
                )
                .unwrap();
                for (j, (_, k)) in fields.iter().enumerate() {
                    write!(out, "{} f{j};", k.c()).unwrap();
                }
                writeln!(out, "}};").unwrap();
            }
        }
    }
    pub fn nested(&self) -> bool {
        self.shapes.iter().any(|s| {
            matches!(
                s,
                Shape::Optional(_, true)
                    | Shape::List(Kind::Data(_))
                    | Shape::Table(_, Some(Kind::Data(_)))
            )
        })
    }
    pub fn emit(&self, out: &mut String, memory: bool) {
        if self.shapes.is_empty() {
            return;
        }
        out.push_str(include_str!("../stdlib/native/lists.h"));
        if self.collections || self.shapes.iter().any(|s| matches!(s, Shape::Table(..))) {
            out.push_str(include_str!("../stdlib/native/collections.h"));
        }
        if self.sort {
            out.push_str(include_str!("../stdlib/native/sort.h"));
        }
        if self.strings {
            out.push_str(include_str!("../stdlib/native/strings.h"));
        }
        for (i, shape) in self.shapes.iter().enumerate() {
            match shape {
                Shape::Table(..) => writeln!(out, "typedef mp_table mp_t{i};").unwrap(),
                Shape::List(_) => writeln!(out, "typedef mp_list mp_t{i};").unwrap(),
                _ => writeln!(out, "typedef struct mp_t{i} mp_t{i};").unwrap(),
            }
        }
        let mut defined = vec![false; self.shapes.len()];
        for i in 0..self.shapes.len() {
            self.define(i, &mut defined, out);
        }
        if self.display {
            super::display::emit(out, &self.shapes);
        }
        if !memory {
            return;
        }
        for i in 0..self.shapes.len() {
            writeln!(
                out,
                "MP_INLINE void mp_keep{i}(mp_ctx*,struct mp_block*,mp_t{i});"
            )
            .unwrap();
        }
        if self.nested() {
            for i in 0..self.shapes.len() {
                writeln!(out,"MP_INLINE void mp_visit{i}(mp_ctx *mp,struct mp_block *mark,const void *data,size_t len){{for(size_t j=0;j<len;j++)mp_keep{i}(mp,mark,((const mp_t{i}*)data)[j]);}}").unwrap();
            }
        }
        for (i, shape) in self.shapes.iter().enumerate() {
            writeln!(out,"MP_INLINE void mp_keep{i}(mp_ctx *mp,struct mp_block *mark,mp_t{i} x){{if(mp->blocks==mark)return;").unwrap();
            match shape {
                Shape::Table(k, value) => {
                    out.push_str("mp_hold(mp,mark,x.keys);mp_hold(mp,mark,x.values);mp_hold(mp,mark,x.slots);");
                    for (name, t) in [("keys", Some(*k)), ("values", *value)] {
                        if let Some(ty) = t {
                            if let Kind::Data(id) = ty {
                                writeln!(out, "mp_enqueue(mp,x.{name},x.len,mp_visit{id});")
                                    .unwrap();
                                continue;
                            }
                            let action = keep(ty, &format!("(({}*)x.{name})[j]", ty.c()), "mark");
                            if !action.is_empty() {
                                writeln!(out, "for(size_t j=0;j<x.len;j++){{{action}}}").unwrap();
                            }
                        }
                    }
                }
                Shape::Optional(k, boxed) => {
                    out.push_str("(void)mp;(void)mark;if(x.some){");
                    if let (Kind::Data(id), true) = (k, *boxed) {
                        writeln!(out, "mp_enqueue(mp,x.value,1,mp_visit{id});").unwrap();
                    } else {
                        out.push_str(&keep(*k, "x.value", "mark"));
                    }
                    out.push('}');
                }
                Shape::Record(fields) => {
                    out.push_str("(void)mp;(void)mark;(void)x;");
                    for (j, (_, k)) in fields.iter().enumerate() {
                        out.push_str(&keep(*k, &format!("x.f{j}"), "mark"));
                    }
                }
                Shape::List(Kind::Data(id)) => {
                    writeln!(out, "mp_enqueue(mp,x.data,x.len,mp_visit{id});").unwrap()
                }
                Shape::List(k) => {
                    writeln!(out, "mp_hold(mp,mark,x.data);").unwrap();
                    let keep = keep(*k, &format!("(({}*)x.data)[j]", k.c()), "mark");
                    if !keep.is_empty() {
                        writeln!(out, "for(size_t j=0;j<x.len;j++){{{keep}}}").unwrap();
                    }
                }
            }
            out.push_str("}\n");
        }
    }
}
pub(super) fn keep(k: Kind, value: &str, mark: &str) -> String {
    match k {
        Kind::Text | Kind::Bytes => format!("mp_hold(mp,{mark},({value}).data);"),
        Kind::Data(i) => format!("mp_keep{i}(mp,{mark},{value});"),
        _ => String::new(),
    }
}
pub(super) fn literal(s: &str) -> String {
    format!(
        "MP_TEXT(\"{}\")",
        s.bytes().map(|b| format!("\\{b:03o}")).collect::<String>()
    )
}

// The frontend has ruled out cycles of required fields. Lists and tables
// already introduce indirection, so only inline cycles need an extra pointer.
pub(super) fn recursive_target(schemas: &Schemas, ty: &Type) -> bool {
    let Type::Named(start) = ty else { return false };
    let mut seen = std::collections::HashSet::new();
    let mut visit = vec![start];
    while let Some(name) = visit.pop() {
        if !seen.insert(name) {
            continue;
        }
        for field in schemas[name].values() {
            let t = if let Type::Optional(inner) = field {
                inner.as_ref()
            } else {
                field
            };
            if let Type::Named(child) = t {
                if child == start {
                    return true;
                }
                visit.push(child);
            }
        }
    }
    false
}
