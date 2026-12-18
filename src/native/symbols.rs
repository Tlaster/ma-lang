//! A compatible C prototype alone does not establish external linkage.
use super::{abi::Abi, compiler, io_error, tool, Options};
use crate::{
    ast::CDecl,
    span::{MaError, Result},
};
use std::{collections::BTreeSet, fs, path::Path, process::Command};

fn global_symbols(object: &Path, dynamic: bool) -> Result<BTreeSet<(String, String)>> {
    let mut nm = Command::new("nm");
    if dynamic && cfg!(target_os = "linux") {
        nm.arg("-D");
    }
    let bytes = tool("检查 C 符号", nm.args(["-g", "-P"]).arg(object))?;
    let mut symbols = BTreeSet::new();
    for line in String::from_utf8_lossy(&bytes).lines() {
        let mut fields = line.split_whitespace();
        if let (Some(name), Some(kind)) = (fields.next(), fields.next()) {
            #[cfg(target_vendor = "apple")]
            let name = name.strip_prefix('_').unwrap_or(name);
            symbols.insert((name.to_owned(), kind.to_owned()));
        }
    }
    Ok(symbols)
}

/// Probe each header on its own, so another header cannot supply a missing
/// declaration or hide a redirection by also referencing the expected symbol.
pub(super) fn probe(dir: &Path, d: &CDecl, header: &str, abi: &Abi, opts: &Options) -> Result<()> {
    let source = dir.join("import.c");
    let object = dir.join("import.o");
    let name = &d.symbol;
    let check = abi.import_check(name);
    let params = abi.params(false);
    let ret = abi.result_c();
    fs::write(
        &source,
        format!("#include <stdint.h>\n#include <stddef.h>\n#include <{header}>\n{check}{ret} (*ma_priv_probe)({params}) = &{name};\n"),
    )
    .map_err(io_error)?;
    tool(
        "C 原型检查",
        compiler(opts).arg("-c").arg(&source).arg("-o").arg(&object),
    )
    .map_err(|e| d.span.error(format!("引C {name} {e}")))?;
    let symbols = global_symbols(&object, false)?;
    if !symbols.contains(&(name.clone(), "U".into())) {
        return Err(d.span.error(format!(
            "引C {name} 必须直接引用同名外部符号，不能使用内部定义或符号重定向"
        )));
    }
    Ok(())
}

pub(super) fn verify(object: &Path, unit: &super::CUnit) -> Result<()> {
    let mut symbols = global_symbols(object, false)?;
    for d in &unit.declarations {
        if unit.with_allocator && d.header.is_none() && unit.interfaces[&d.name].checked {
            let name = format!("{}_with_allocator", d.symbol);
            if !symbols.remove(&(name.clone(), "T".into())) {
                return Err(d.span.error(format!("C 目标文件缺少声明的符号 {name}")));
            }
        }
        let kind = if d.header.is_some() { "U" } else { "T" };
        if !symbols.remove(&(d.symbol.clone(), kind.into())) {
            return Err(d
                .span
                .error(format!("C 目标文件缺少声明的符号 {}", d.symbol)));
        }
    }
    if unit.memory {
        symbols.retain(|(name, kind)| {
            kind != "U" || !matches!(name.as_str(), "malloc" | "free" | "__memset_chk" | "memcmp")
        });
    }
    if unit.text {
        symbols.retain(|(name, kind)| {
            kind != "U"
                || !matches!(
                    name.as_str(),
                    "__snprintf_chk"
                        | "snprintf"
                        | "strtod"
                        | "strchr"
                        | "atoi"
                        | "memmove"
                        | "__memmove_chk"
                        | "ldexp"
                )
        });
    }
    if unit.executable {
        if !symbols.remove(&("main".into(), "T".into())) {
            return Err(MaError::new("可执行程序缺少 main"));
        }
        symbols.retain(|(_, kind)| kind != "U");
    }
    // C aggregate copies and the numerical runtime can reference these system functions.
    symbols.retain(|(name, kind)| {
        kind != "U"
            || !matches!(
                name.as_str(),
                "memcpy"
                    | "__memcpy_chk"
                    | "memset"
                    | "bzero"
                    | "fmod"
                    | "pow"
                    | "fabs"
                    | "__stack_chk_fail"
                    | "__stack_chk_guard"
            )
    });
    if let Some((name, _)) = symbols.first() {
        return Err(MaError::new(format!("C 目标文件含未声明的符号 {name}")));
    }
    Ok(())
}

// A linked provider may add public symbols of its own. Apply the allowlist at
// link time, then check the actual library independently of the object probe.
fn exports(unit: &super::CUnit) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for d in unit.declarations.iter().filter(|d| d.header.is_none()) {
        names.insert(d.symbol.clone());
        if unit.with_allocator && unit.interfaces[&d.name].checked {
            names.insert(format!("{}_with_allocator", d.symbol));
        }
    }
    names
}

pub(super) fn dynamic_link(
    cc: &mut Command,
    unit: &super::CUnit,
    output: &Path,
    tmp: &Path,
) -> Result<()> {
    let name = output
        .file_name()
        .ok_or_else(|| MaError::new("动态库缺少文件名"))?;
    let symbols = exports(unit);
    let list = tmp.join("exports");
    if cfg!(target_os = "macos") {
        fs::write(
            &list,
            symbols
                .iter()
                .map(|n| format!("_{n}\n"))
                .collect::<String>(),
        )
        .map_err(io_error)?;
        cc.args(["-dynamiclib", "-install_name"])
            .arg(Path::new("@rpath").join(name))
            .args(["-Xlinker", "-exported_symbols_list", "-Xlinker"])
            .arg(list);
    } else if cfg!(target_os = "linux") {
        let names = symbols
            .iter()
            .map(|n| format!("{n};\n"))
            .collect::<String>();
        fs::write(&list, format!("{{global:\n{names}local: *;}};")).map_err(io_error)?;
        cc.args(["-shared", "-Wl,-z,defs", "-Xlinker", "-soname", "-Xlinker"])
            .arg(name)
            .args(["-Xlinker", "--version-script", "-Xlinker"])
            .arg(list);
    } else {
        return Err(MaError::new("此平台尚不支持动态库"));
    }
    Ok(())
}

pub(super) fn verify_exports(path: &Path, unit: &super::CUnit) -> Result<()> {
    let actual = global_symbols(path, true)?
        .into_iter()
        .filter(|(_, k)| !matches!(k.as_str(), "U" | "w" | "v"))
        .collect::<BTreeSet<_>>();
    let expected = exports(unit).into_iter().map(|n| (n, "T".into())).collect();
    if actual != expected {
        return Err(MaError::new(format!("动态库公开符号不符合声明 {actual:?}")));
    }
    Ok(())
}
