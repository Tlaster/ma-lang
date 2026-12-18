//! The compiler only needs the signatures and observable properties of host
//! functions. Ordinary Ma helpers are linked and inferred like user functions.
use crate::types::{Constraint, Effect, Purity, Signature, Type, Type::*};

pub const PRELUDE: &str = include_str!("stdlib/prelude.码");

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Module {
    Files,
    Buffers,
    Binary,
    Console,
    Process,
    Http,
    External,
    Numbers,
    Ranges,
    Lists,
    Text,
    Collections,
}

impl Module {
    pub fn decodes(self) -> bool {
        matches!(self, Self::Http | Self::External)
    }

    pub fn effect(self) -> Effect {
        if self.decodes() || matches!(self, Self::Files | Self::Console | Self::Process) {
            Effect {
                is_async: self.decodes(),
                purity: Purity::Impure,
            }
        } else {
            Effect::default()
        }
    }

    pub fn source(self) -> &'static str {
        match self {
            Self::Files => include_str!("stdlib/files.mjs"),
            Self::Binary => include_str!("stdlib/binary.mjs"),
            Self::Buffers => include_str!("stdlib/buffers.mjs"),
            Self::Process => include_str!("stdlib/process.mjs"),
            Self::Console => include_str!("stdlib/console.mjs"),
            Self::Http => include_str!("stdlib/http.mjs"),
            Self::External => include_str!("stdlib/external.mjs"),
            Self::Numbers => include_str!("stdlib/numbers.mjs"),
            Self::Ranges => include_str!("stdlib/range.mjs"),
            Self::Lists => include_str!("stdlib/lists.mjs"),
            Self::Text => include_str!("stdlib/text.mjs"),
            Self::Collections => include_str!("stdlib/collections.mjs"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Storage {
    Value,
    // The result is a new outer container.
    Fresh,
    // As above, but the implementation can reuse an exclusive first argument.
    Update,
}

// Host ownership is a property of the resolved standard-library function.
// User functions with the same spelling never acquire these privileges.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Resource {
    None,
    Open,
    Borrow,
    Close,
}
pub struct Function {
    pub resource: Resource,
    // Includes temporary storage on error paths, e.g. numeric parsing.
    #[cfg(feature = "native")]
    pub may_allocate: bool,
    pub module: Module,
    pub storage: Storage,
    pub signature: fn(usize) -> Signature,
}

fn list(t: Type) -> Type {
    List(Box::new(t))
}
fn set(t: Type) -> Type {
    Set(Box::new(t))
}
fn dict(k: Type, v: Type) -> Type {
    Dict(Box::new(k), Box::new(v))
}

fn sig(
    args: impl Into<Vec<Type>>,
    ret: Type,
    constraints: impl Into<Vec<(Constraint, Type)>>,
) -> Signature {
    Signature {
        args: args.into(),
        ret,
        constraints: constraints.into(),
        generic: true,
    }
}

// Type variables in each signature are freshly instantiated at every call.
pub fn lookup(name: &str) -> Option<Function> {
    use Constraint::{Eq, Key, Length, Ord};
    use Module::*;
    use Storage::*;
    const T: Type = Var(0);
    const V: Type = Var(1);
    let (module, storage, signature): (_, _, fn(usize) -> Signature) = match name {
        "开卷" | "开写卷" => (Files, Value, |_| sig([Str], File, [])),
        "读块" => (Files, Fresh, |_| sig([File, Num], list(Num), [])),
        "写块" => (Files, Value, |_| sig([File, list(Num)], Unit, [])),
        "合卷" => (Files, Value, |_| sig([File], Unit, [])),
        "位与" | "位或" | "异或" | "左移" | "右移" => {
            (Binary, Value, |_| sig([Num, Num], Num, []))
        }
        "读小端" | "读大端" => (Binary, Value, |_| sig([list(Num), Num, Num], Num, [])),
        "写小端" | "写大端" => (Binary, Update, |_| {
            sig([list(Num), Num, Num], list(Num), [])
        }),
        "空册" => (Buffers, Fresh, |_| sig([], list(Num), [])),
        "添字节" => (Buffers, Update, |_| sig([list(Num), Num], list(Num), [])),
        "参数" => (Process, Value, |_| sig([Num], Str, [])),
        "参数个数" => (Process, Value, |_| sig([], Num, [])),
        "退出" => (Process, Value, |_| sig([Num], Unit, [])),
        "印" => (Console, Value, |_| sig([T], T, [])),
        "读字节" => (Files, Fresh, |n| {
            if n == 2 {
                sig([Str, Num], list(Num), [])
            } else {
                sig([Str], list(Num), [])
            }
        }),
        "写字节" => (Files, Value, |_| sig([Str, list(Num)], Unit, [])),
        "读" => (Files, Value, |_| sig([Str], Str, [])),
        "写" => (Files, Value, |_| sig([Str, Str], Unit, [])),
        "索" => (Http, Value, |_| sig([Str], T, [])),
        "外" => (External, Value, |n| {
            sig((0..n).map(Var).collect::<Vec<_>>(), Var(n), [])
        }),
        "化数" => (Text, Value, |_| sig([Str], Num, [])),
        "化文" => (Text, Value, |_| sig([T], Str, [(Constraint::ToStr, T)])),
        "留" | "弃" => (Lists, Fresh, |_| sig([list(T), Num], list(T), [])),
        "推" => (Lists, Update, |_| sig([list(T), T], list(T), [])),
        "去重" => (Lists, Fresh, |_| sig([list(T)], list(T), [(Eq, T)])),
        "升排" | "降排" => (Lists, Update, |_| sig([list(T)], list(T), [(Ord, T)])),
        "长" => (Lists, Value, |_| sig([T], Num, [(Length(Num), T)])),
        "拆" => (Text, Fresh, |_| sig([Str, Str], list(Str), [])),
        "连" => (Text, Value, |_| sig([list(Str), Str], Str, [])),
        "频数" => (Collections, Fresh, |_| {
            sig([list(T)], dict(T, Num), [(Eq, T)])
        }),
        "典" => (Collections, Fresh, |_| sig([], dict(T, V), [(Eq, T)])),
        "置" => (Collections, Update, |_| {
            sig([dict(T, V), T, V], dict(T, V), [(Eq, T)])
        }),
        "查" => (Collections, Value, |_| {
            sig([dict(T, V), T], Optional(Box::new(V)), [(Eq, T)])
        }),
        "含" => (Collections, Value, |_| {
            sig([T, V], Bool, [(Key(V), T), (Eq, V)])
        }),
        "删" => (Collections, Update, |_| {
            sig([T, V], T, [(Key(V), T), (Eq, V)])
        }),
        "键" => (Collections, Fresh, |_| {
            sig([dict(T, V)], list(T), [(Eq, T)])
        }),
        "值" => (Collections, Fresh, |_| {
            sig([T], list(V), [(Constraint::Value(V), T)])
        }),
        "集" => (Collections, Fresh, |n| {
            if n == 0 {
                sig([], set(T), [(Eq, T)])
            } else {
                sig([list(T)], set(T), [(Eq, T)])
            }
        }),
        "入" => (Collections, Update, |_| sig([set(T), T], set(T), [(Eq, T)])),
        "并" | "交" | "差" => (Collections, Fresh, |_| {
            sig([set(T), set(T)], set(T), [(Eq, T)])
        }),
        _ => return None,
    };
    Some(Function {
        #[cfg(feature = "native")]
        may_allocate: matches!(
            name,
            "留" | "弃"
                | "推"
                | "升排"
                | "降排"
                | "去重"
                | "拆"
                | "连"
                | "频数"
                | "置"
                | "删"
                | "键"
                | "值"
                | "入"
                | "并"
                | "交"
                | "差"
                | "集"
                | "典"
                | "写小端"
                | "写大端"
                | "添字节"
                | "读字节"
                | "写字节"
                | "读"
                | "写"
                | "开卷"
                | "开写卷"
                | "读块"
                | "写块"
                | "化数"
                | "化文"
        ),
        resource: match name {
            "开卷" | "开写卷" => Resource::Open,
            "读块" | "写块" => Resource::Borrow,
            "合卷" => Resource::Close,
            _ => Resource::None,
        },
        module,
        storage,
        signature,
    })
}
