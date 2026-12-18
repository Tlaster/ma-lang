//! Native C11 libraries and executables use the same checked front end.
mod abi;
mod display;
mod emit;
mod ir;
mod layout;
mod lower;
mod publish;
mod symbols;

use crate::{
    loader,
    span::{MaError, Result},
    typecheck,
};
use std::{
    collections::{HashMap, HashSet},
    env,
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum LibraryKind {
    Bin,
    Staticlib,
    Dylib,
    Obj,
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    #[default]
    Default,
    Release,
    Debug,
}
#[derive(Default, Clone)]
pub struct Options {
    pub profile: Profile,
    pub entry: Option<PathBuf>,
    pub link: Vec<PathBuf>,
    pub abi_header: Option<PathBuf>,
    pub export_bytes: Vec<String>,
    pub kind: Option<LibraryKind>,
    pub output: Option<PathBuf>,
    pub header: Option<PathBuf>,
    pub include: Vec<PathBuf>,
    pub cc: Option<OsString>,
    pub ar: Option<OsString>,
    pub dump_mir: bool,
    pub no_alloc: bool,
    pub with_allocator: bool,
}

pub struct Checked {
    ir: ir::Program,
    interfaces: abi::Interfaces,
    pub headers: Vec<String>,
    pub warnings: Vec<String>,
}
pub struct CUnit {
    text: bool,
    pub executable: bool,
    memory: bool,
    with_allocator: bool,
    headers: Vec<String>,
    declarations: Vec<crate::ast::CDecl>,
    interfaces: abi::Interfaces,
    pub warnings: Vec<String>,
    pub source: String,
    pub header: String,
    pub dump: Option<String>,
}
pub struct Artifacts {
    pub output: PathBuf,
    pub header: Option<PathBuf>,
    pub dump: Option<String>,
    pub warnings: Vec<String>,
}

pub(crate) fn bindings(
    c_decls: &[crate::ast::CDecl],
    fi: &HashMap<String, usize>,
) -> Result<(HashSet<String>, HashSet<String>)> {
    let mut imports = HashSet::new();
    let mut symbols = HashSet::new();
    let mut exports = HashSet::new();
    if c_decls
        .iter()
        .any(|d| d.result == crate::ast::CParam::Bytes)
    {
        symbols.insert("MA_BUFFER_TOO_SMALL".to_owned());
    }
    for d in c_decls {
        if !symbols.insert(d.symbol.clone()) {
            return Err(d.span.error(format!("重复的 C 符号 {}", d.symbol)));
        }
        if d.header.is_some() {
            if fi.contains_key(&d.name) || !imports.insert(d.name.clone()) {
                return Err(d.span.error(format!("重复定义 {}", d.name)));
            }
        } else if !fi.contains_key(&d.name) {
            return Err(d.span.error(format!("找不到出C 函数 {}", d.name)));
        } else if !exports.insert(d.name.clone()) {
            return Err(d.span.error(format!("重复出C {}", d.name)));
        }
    }
    Ok((imports, exports))
}

pub fn check_native(project: &Path, options: &Options) -> Result<Checked> {
    if !options.export_bytes.is_empty() && options.kind == Some(LibraryKind::Bin) {
        return Err(MaError::new("--export-bytes 只适用于原生库"));
    }
    let library = !options.export_bytes.is_empty()
        || matches!(
            options.kind,
            Some(LibraryKind::Staticlib | LibraryKind::Obj | LibraryKind::Dylib)
        );
    if library && options.entry.is_some() {
        return Err(MaError::new("库模式不接受 --entry"));
    }
    let (program, headers) = loader::load_native(
        project,
        library,
        options.entry.as_deref(),
        &options.export_bytes,
    )?;
    if program.is_library {
        if options.kind == Some(LibraryKind::Bin) || options.entry.is_some() {
            return Err(MaError::new("纯库没有可运行的入口"));
        }
        if !options.link.is_empty() && options.kind != Some(LibraryKind::Dylib) {
            return Err(MaError::new("--link 只适用于可执行文件和动态库"));
        }
    } else if options.ar.is_some() || options.header.is_some() {
        return Err(MaError::new("可执行文件不接受 --header 或 --ar"));
    }
    let mut typed = typecheck::typecheck_program(&program)?;
    let warnings = std::mem::take(&mut typed.warnings);
    let allocation = ir::allocation(&typed, options.no_alloc);
    if options.no_alloc {
        if let Some(reason) = allocation {
            return Err(reason);
        }
    }
    let interfaces = abi::resolve(&typed.c_decls, options)?;
    if options.with_allocator {
        if options.no_alloc
            || !program.is_library
            || !typed
                .c_decls
                .iter()
                .any(|d| d.header.is_none() && interfaces[&d.name].checked)
        {
            return Err(MaError::new(
                "--with-allocator 需要受检的原生库导出，不能同时指定 --no-alloc",
            ));
        }
        for decl in &typed.c_decls {
            if decl.header.is_none() && interfaces[&decl.name].checked {
                let symbol = format!("{}_with_allocator", decl.symbol);
                if typed.c_decls.iter().any(|d| d.symbol == symbol) {
                    return Err(decl.span.error(format!("重复的 C 符号 {symbol}")));
                }
            }
        }
    }
    let ir = ir::lower(
        typed,
        &interfaces,
        options.abi_header.is_some(),
        allocation.is_some() || options.with_allocator,
        options.with_allocator,
        options.profile == Profile::Debug,
    )?;
    Ok(Checked {
        ir,
        interfaces,
        headers,
        warnings,
    })
}

pub fn emit_c(program: &Checked, dump: bool) -> CUnit {
    let (source, header) = emit::emit(&program.ir);
    CUnit {
        executable: program.ir.entry.is_some(),
        text: program.ir.modules.contains(&crate::stdlib::Module::Text),
        memory: program.ir.memory,
        with_allocator: program.ir.with_allocator,
        source,
        header,
        headers: program.headers.clone(),
        declarations: program.ir.declarations.clone(),
        interfaces: program.interfaces.clone(),
        warnings: program.warnings.clone(),
        dump: dump.then(|| program.ir.dump()),
    }
}

fn io_error(e: io::Error) -> MaError {
    MaError::new(format!("原生构建 {e}"))
}
fn tool(stage: &str, cmd: &mut Command) -> Result<Vec<u8>> {
    let out = cmd
        .output()
        .map_err(|e| MaError::new(format!("{stage} 无法启动 {:?} {e}", cmd.get_program())))?;
    if !out.status.success() {
        return Err(MaError::new(format!(
            "{stage} {:?} ({})\n{}",
            cmd.get_program(),
            out.status,
            String::from_utf8_lossy(&out.stderr)
        )));
    }
    Ok(out.stdout)
}

fn compiler(opts: &Options) -> Command {
    let mut cmd = Command::new(
        opts.cc
            .clone()
            .or_else(|| env::var_os("CC"))
            // On Linux cc often selects GCC. Header inspection needs Clang's
            // AST and must agree with preprocessing and object generation.
            .unwrap_or_else(|| {
                if cfg!(target_os = "linux") {
                    "clang".into()
                } else {
                    "cc".into()
                }
            }),
    );
    cmd.args([
        "-std=c11",
        "-Werror=strict-prototypes",
        "-fno-builtin",
        "-fno-fast-math",
        "-ffp-contract=off",
    ]);
    match opts.profile {
        Profile::Default => (),
        Profile::Release => {
            cmd.arg("-O2");
        }
        Profile::Debug => {
            cmd.args(["-O0", "-g"]);
        }
    }
    for dir in &opts.include {
        cmd.arg("-I").arg(dir);
    }
    cmd
}

fn paths(project: &Path, opts: &Options) -> Result<(PathBuf, PathBuf)> {
    if let Some(path) = &opts.output {
        return Ok((
            path.clone(),
            opts.header
                .clone()
                .unwrap_or_else(|| path.with_extension("h")),
        ));
    }
    let full = project.canonicalize().map_err(io_error)?;
    let name = if project.is_dir() {
        full.file_name()
    } else {
        project.file_stem()
    }
    .and_then(|s| s.to_str())
    .ok_or_else(|| MaError::new("无法取得项目名，请用 -o 指定输出"))?;
    let dir = Path::new("target/native");
    let file = match opts.kind {
        Some(LibraryKind::Bin) => name.to_owned(),
        Some(LibraryKind::Obj) => format!("{name}.o"),
        Some(LibraryKind::Dylib) => format!("lib{name}.{}", env::consts::DLL_EXTENSION),
        _ => format!("lib{name}.a"),
    };
    Ok((
        dir.join(file),
        opts.header
            .clone()
            .unwrap_or_else(|| dir.join(format!("{name}.h"))),
    ))
}

pub struct Validated {
    tmp: tempfile::TempDir,
    object: PathBuf,
    scans: Vec<PathBuf>,
}
pub fn validate_c(unit: &CUnit, opts: &Options) -> Result<Validated> {
    let tmp = tempfile::tempdir().map_err(io_error)?;
    for d in &unit.declarations {
        if let Some(header) = &d.header {
            symbols::probe(tmp.path(), d, header, &unit.interfaces[&d.name], opts)?;
        }
    }
    let source = tmp.path().join("unit.c");
    let object = tmp.path().join("unit.o");
    fs::write(&source, &unit.source).map_err(io_error)?;
    let mut cc = compiler(opts);
    if opts.kind == Some(LibraryKind::Dylib) {
        cc.arg("-fPIC");
    }
    if let Some(contract) = &opts.abi_header {
        cc.arg("-include")
            .arg(contract.canonicalize().map_err(io_error)?);
    }
    tool("C11 编译", cc.arg("-c").arg(&source).arg("-o").arg(&object))?;
    symbols::verify(&object, unit)?;
    // Preprocess unit.c directly: including it from a second C file changes
    // __INCLUDE_LEVEL__ and can hide dependencies of conditional headers.
    let mut scans = vec![source];
    let mut includes = String::new();
    for header in &unit.headers {
        if !unit
            .declarations
            .iter()
            .any(|d| d.header.as_ref() == Some(header))
        {
            includes.push_str(&format!("#include <{header}>\n"));
        }
    }
    if !includes.is_empty() {
        let unused = tmp.path().join("unused.c");
        fs::write(&unused, includes).map_err(io_error)?;
        scans.push(unused);
    }
    Ok(Validated { tmp, object, scans })
}
pub fn compile_native(project: &Path, opts: &Options) -> Result<CUnit> {
    if matches!(opts.kind, Some(LibraryKind::Obj | LibraryKind::Dylib))
        || opts.ar.is_some()
        || !opts.link.is_empty()
    {
        return Err(MaError::new(
            "生成 C 源码不支持 --kind obj/dylib、--ar 或 --link",
        ));
    }
    let program = check_native(project, opts)?;
    let unit = emit_c(&program, opts.dump_mir);
    let validated = validate_c(&unit, opts)?;
    let mut outputs = Vec::new();
    if let Some(output) = &opts.output {
        outputs.push((output.as_path(), unit.source.as_bytes()));
    }
    if let Some(header) = &opts.header {
        outputs.push((header.as_path(), unit.header.as_bytes()));
    }
    publish::publish(project, opts, &validated.scans, &outputs, false)?;
    Ok(unit)
}
pub fn build_native(project: &Path, opts: &Options) -> Result<Artifacts> {
    if matches!(opts.kind, Some(LibraryKind::Obj | LibraryKind::Dylib)) && opts.ar.is_some() {
        return Err(MaError::new("目标文件和动态库不支持 --ar"));
    }
    let program = check_native(project, opts)?;
    let unit = emit_c(&program, opts.dump_mir);
    let effective = Options {
        kind: if unit.executable {
            Some(LibraryKind::Bin)
        } else {
            opts.kind
        },
        ..opts.clone()
    };
    let opts = &effective;
    let (output, header) = paths(project, opts)?;
    let Validated { tmp, object, scans } = validate_c(&unit, opts)?;
    let dynamic = opts.kind == Some(LibraryKind::Dylib);
    let artifact = if unit.executable || dynamic {
        let file = tmp.path().join(if dynamic { "library" } else { "program" });
        let mut cc = compiler(opts);
        if dynamic {
            symbols::dynamic_link(&mut cc, &unit, &output, tmp.path())?;
        }
        cc.arg(&object);
        for link in &opts.link {
            cc.arg(link.canonicalize().map_err(io_error)?);
        }
        tool(
            if dynamic {
                "链接动态库"
            } else {
                "链接可执行文件"
            },
            cc.arg("-lm").arg("-o").arg(&file),
        )?;
        if dynamic {
            symbols::verify_exports(&file, &unit)?;
        }
        file
    } else if opts.kind == Some(LibraryKind::Obj) {
        object
    } else {
        let archive = tmp.path().join("lib.a");
        let ar = opts
            .ar
            .clone()
            .or_else(|| env::var_os("AR"))
            .unwrap_or_else(|| "ar".into());
        tool(
            "静态库归档",
            Command::new(ar).arg("rcs").arg(&archive).arg(&object),
        )?;
        archive
    };
    // Darwin executables only contain a debug map referring to the temporary
    // object. Materialize its DWARF before the directory is dropped.
    let debug = if cfg!(target_os = "macos")
        && opts.profile == Profile::Debug
        && (dynamic || unit.executable)
    {
        let flat = tmp.path().join("symbols");
        tool(
            "生成调试信息",
            Command::new("dsymutil")
                .arg("-flat")
                .arg(&artifact)
                .arg("-o")
                .arg(&flat),
        )?;
        let mut path = output.as_os_str().to_owned();
        path.push(".dwarf");
        Some((PathBuf::from(path), fs::read(flat).map_err(io_error)?))
    } else {
        None
    };
    let bytes = fs::read(artifact).map_err(io_error)?;
    let mut outputs = vec![(output.as_path(), bytes.as_slice())];
    let header = (!unit.executable).then_some(header);
    if let Some(h) = &header {
        outputs.push((h.as_path(), unit.header.as_bytes()));
    }
    if let Some((file, data)) = &debug {
        outputs.push((file.as_path(), data));
    }
    publish::publish(project, opts, &scans, &outputs, unit.executable)?;
    Ok(Artifacts {
        output,
        header,
        dump: unit.dump,
        warnings: program.warnings,
    })
}
