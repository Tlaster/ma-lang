//! The ABI fixes a layout at the boundary. It never changes the meaning of 数.
use super::{compiler, tool, Options};
use crate::{
    ast::{CDecl, CParam},
    span::{MaError, Result},
};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Scalar {
    F64,
    U64,
    I64,
    U32,
    I32,
    Bytes,
}
impl Scalar {
    pub fn c(self) -> &'static str {
        match self {
            Self::Bytes => "const uint8_t *",
            Self::F64 => "double",
            Self::U64 => "uint64_t",
            Self::I64 => "int64_t",
            Self::U32 => "uint32_t",
            Self::I32 => "int32_t",
        }
    }
    fn parse(text: &str) -> Option<Self> {
        [Self::F64, Self::U64, Self::I64, Self::U32, Self::I32]
            .into_iter()
            .find(|s| s.c() == text)
    }
}
#[derive(Clone, Debug)]
pub(super) struct Abi {
    pub args: Vec<Scalar>,
    pub result: Scalar,
    pub checked: bool,
}
impl Abi {
    fn default_for(decl: &CDecl) -> Self {
        let checked = decl.result == CParam::Bytes || decl.params.contains(&CParam::Bytes);
        let args = decl
            .params
            .iter()
            .map(|p| match p {
                CParam::Bytes => Scalar::Bytes,
                CParam::Number => Scalar::F64,
            })
            .collect();
        Self {
            args,
            checked,
            result: match decl.result {
                CParam::Bytes => Scalar::Bytes,
                CParam::Number if checked => Scalar::U64,
                CParam::Number => Scalar::F64,
            },
        }
    }
    pub fn result_c(&self) -> &'static str {
        if self.checked {
            "int32_t"
        } else {
            self.result.c()
        }
    }
    pub fn params(&self, names: bool) -> String {
        let mut args: Vec<_> = self
            .args
            .iter()
            .enumerate()
            .map(|(i, k)| {
                if *k == Scalar::Bytes {
                    if names {
                        format!("const uint8_t *mp_p{i}, size_t mp_len{i}")
                    } else {
                        "const uint8_t *, size_t".to_owned()
                    }
                } else if names {
                    format!("{} mp_p{i}", k.c())
                } else {
                    k.c().to_string()
                }
            })
            .collect();
        if self.result == Scalar::Bytes {
            args.push(if names {
                "uint8_t *mp_dst, size_t mp_capacity, size_t *mp_needed".into()
            } else {
                "uint8_t *, size_t, size_t *".into()
            });
        } else if self.checked {
            args.push(format!(
                "{} *{}",
                self.result.c(),
                if names { "mp_out" } else { "" }
            ));
        }
        if args.is_empty() {
            "void".into()
        } else {
            args.join(", ")
        }
    }
    pub fn import_check(&self, name: &str) -> String {
        let expected = self.params(false);
        let other = if expected == "void" { "double" } else { "void" };
        let ret = self.result_c();
        format!("#ifdef {name}\n#error \"macro instead of function: {name}\"\n#endif\n_Static_assert(_Generic(&{name}, {ret} (*)({expected}): 1, {ret} (*)({other}): 0, default: 0), \"prototype mismatch: {name}\");\n")
    }
    // Only the documented status + last output pointer convention is inferred.
    fn from_c(ty: &str, declared: &[CParam], import: bool) -> Option<Self> {
        let (ret, params) = ty.strip_suffix(')')?.split_once(" (")?;
        let mut params = if params == "void" {
            vec![]
        } else {
            params.split(", ").collect::<Vec<_>>()
        };
        let n = declared.len() + declared.iter().filter(|p| **p == CParam::Bytes).count();
        let checked = params.len() == n + 1 && ret == "int32_t";
        let result = Scalar::parse(if checked {
            params.pop()?.strip_suffix(" *")?
        } else {
            ret
        })?;
        let mut params = params.into_iter();
        let mut args = Vec::new();
        for p in declared {
            args.push(match p {
                CParam::Number => Scalar::parse(params.next()?)?,
                CParam::Bytes
                    if (checked || import)
                        && params.next()? == "const uint8_t *"
                        && params.next()? == "size_t" =>
                {
                    Scalar::Bytes
                }
                _ => return None,
            });
        }
        (params.next().is_none() && (checked || import || result == Scalar::F64)).then_some(Self {
            args,
            result,
            checked,
        })
    }
}
pub(super) type Interfaces = HashMap<String, Abi>;
pub(super) fn resolve(decls: &[CDecl], opts: &Options) -> Result<Interfaces> {
    let mut protos = HashMap::new();
    if let Some(header) = &opts.abi_header {
        let path = header.canonicalize().map_err(super::io_error)?;
        let raw = tool(
            "C 接口声明",
            compiler(opts)
                .args([
                    "-std=c11",
                    "-x",
                    "c",
                    "-fsyntax-only",
                    "-Xclang",
                    "-ast-dump=json",
                ])
                .arg(path),
        )?;
        let ast: serde_json::Value =
            serde_json::from_slice(&raw).map_err(|_| MaError::new("--abi-header 需要 Clang"))?;
        for node in ast["inner"]
            .as_array()
            .ok_or_else(|| MaError::new("无效的 C 接口头文件"))?
        {
            if node["kind"] == "FunctionDecl" {
                if let (Some(name), Some(ty)) =
                    (node["name"].as_str(), node["type"]["qualType"].as_str())
                {
                    protos.insert(name.to_owned(), ty.to_owned());
                }
            }
        }
    }
    decls
        .iter()
        .map(|d| {
            let mut abi = Abi::default_for(d);
            if let Some(ty) = protos.get(&d.symbol) {
                let unsupported = || d.span.error(format!("不支持的 C 原型 {} {ty}", d.symbol));
                if abi.result == Scalar::Bytes {
                    if *ty != format!("{} ({})", abi.result_c(), abi.params(false)) {
                        return Err(unsupported());
                    }
                } else {
                    abi = Abi::from_c(ty, &d.params, d.header.is_some()).ok_or_else(unsupported)?;
                }
            } else if opts.abi_header.is_some() && d.header.is_none() {
                return Err(d.span.error(format!("接口头文件缺少 {}", d.symbol)));
            }
            Ok((d.name.clone(), abi))
        })
        .collect()
}
