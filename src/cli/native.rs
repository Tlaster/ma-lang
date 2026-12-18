use super::super::Project;
use clap::Args;
use ma::span::{MaError, Result};
use std::path::PathBuf;

#[derive(Args)]
pub struct Target {
    /// 目标语言，默认 js
    #[arg(long, default_value = "js", value_parser = ["js","c"])]
    target: String,
    #[command(flatten)]
    native: NativeArgs,
}

impl Target {
    pub fn compile(
        self,
        project: &Project,
        output: &Option<PathBuf>,
        dump_mir: bool,
        checked_exports: bool,
    ) -> Result<Option<String>> {
        let Self { target, native } = self;
        if target == "c" {
            if checked_exports {
                return Err(MaError::new("C 目标不支持 --checked-exports"));
            }
            let mut options = native.options(output.clone(), dump_mir, None);
            options.entry = project.entry.clone();
            let unit = ma::native::compile_native(&project.path, &options)?;
            for w in unit.warnings {
                eprintln!("警告 {w}");
            }
            if let Some(dump) = unit.dump {
                eprint!("{dump}");
            }
            return Ok(Some(if options.output.is_some() {
                String::new()
            } else {
                unit.source
            }));
        }
        if native.profile.release
            || native.profile.debug
            || native.with_allocator
            || native.no_alloc
            || native.kind.is_some()
            || native.header.is_some()
            || native.abi_header.is_some()
            || !native.export_bytes.is_empty()
            || native.cc.is_some()
            || !native.include.is_empty()
        {
            return Err(MaError::new("原生选项需要 --target c"));
        }

        Ok(None)
    }
}

#[derive(Args)]
pub struct ProfileOptions {
    /// 启用原生优化，保留数值和边界检查
    #[arg(long, conflicts_with = "debug")]
    release: bool,
    /// 生成调试信息，映射到原始码文件
    #[arg(long)]
    debug: bool,
}
impl ProfileOptions {
    pub fn profile(&self) -> ma::native::Profile {
        use ma::native::Profile;
        if self.release {
            Profile::Release
        } else if self.debug {
            Profile::Debug
        } else {
            Profile::Default
        }
    }
}

#[derive(Args)]
struct NativeArgs {
    #[command(flatten)]
    profile: ProfileOptions,
    /// 为受检库函数额外生成接受宿主分配器的 C 接口
    #[arg(long, conflicts_with = "no_alloc")]
    with_allocator: bool,
    /// 拒绝可能分配堆内存的操作和未经验证的外部调用
    #[arg(long)]
    no_alloc: bool,
    /// 产物种类，obj 和 dylib 仅适用于 build
    #[arg(long, value_enum)]
    kind: Option<ma::native::LibraryKind>,
    /// 公开 C 头文件的输出路径
    #[arg(long, value_name = "FILE")]
    header: Option<PathBuf>,
    /// 由 Clang 读取的外部 C 接口约定
    #[arg(long)]
    abi_header: Option<PathBuf>,
    /// 把同步纯函数导出为 C 字节转换接口，可重复传入
    #[arg(long, value_name = "函数=符号")]
    export_bytes: Vec<String>,
    /// C 编译器，优先使用 CC，Linux 默认 clang，其余平台默认 cc
    #[arg(long, value_name = "COMPILER")]
    cc: Option<std::ffi::OsString>,
    /// 供应方头文件目录，可重复传入
    #[arg(long, value_name = "DIR")]
    include: Vec<PathBuf>,
}
impl NativeArgs {
    fn options(
        self,
        output: Option<PathBuf>,
        dump_mir: bool,
        ar: Option<std::ffi::OsString>,
    ) -> ma::native::Options {
        ma::native::Options {
            kind: self.kind,
            profile: self.profile.profile(),
            no_alloc: self.no_alloc,
            with_allocator: self.with_allocator,
            header: self.header,
            abi_header: self.abi_header,
            export_bytes: self.export_bytes,
            cc: self.cc,
            include: self.include,
            output,
            dump_mir,
            ar,
            ..Default::default()
        }
    }
}

#[derive(Args)]
pub struct Build {
    #[command(flatten)]
    project: Project,
    /// 可执行文件或动态库链接的目标文件或静态库
    #[arg(long)]
    link: Vec<PathBuf>,
    #[command(flatten)]
    native: NativeArgs,
    /// 主产物的路径，默认位于 target/native
    #[arg(short = 'o', value_name = "FILE")]
    output: Option<PathBuf>,
    /// 将原生中间表示写到标准错误
    #[arg(long)]
    dump_mir: bool,
    /// 静态库归档器，默认使用 AR 或 ar
    #[arg(long)]
    ar: Option<std::ffi::OsString>,
}

pub fn build(cmd: Build) -> Result<String> {
    let Build {
        project,
        link,
        native,
        output,
        dump_mir,
        ar,
    } = cmd;
    let mut options = native.options(output, dump_mir, ar);
    options.entry = project.entry;
    options.link = link;
    let artifacts = ma::native::build_native(&project.path, &options)?;
    for w in artifacts.warnings {
        eprintln!("警告 {w}");
    }
    if let Some(dump) = artifacts.dump {
        eprint!("{dump}");
    }
    Ok(String::new())
}

#[derive(Args)]
pub struct RunOptions {
    /// 编译为临时可执行文件后运行
    #[arg(long)]
    pub native: bool,
    #[command(flatten)]
    pub profile: ProfileOptions,
    #[arg(long, requires = "native")]
    no_alloc: bool,
    #[arg(long, requires = "native")]
    cc: Option<std::ffi::OsString>,
    #[arg(long, requires = "native")]
    include: Vec<PathBuf>,
    #[arg(long, requires = "native")]
    link: Vec<PathBuf>,
    #[arg(long, requires = "native")]
    abi_header: Option<PathBuf>,
}
pub fn run(
    project: &Project,
    run: &RunOptions,
    args: &[std::ffi::OsString],
) -> Result<std::process::ExitCode> {
    let dir = tempfile::tempdir().map_err(|e| MaError::new(e.to_string()))?;
    let artifacts = ma::native::build_native(
        &project.path,
        &ma::native::Options {
            kind: Some(ma::native::LibraryKind::Bin),
            profile: run.profile.profile(),
            no_alloc: run.no_alloc,
            output: Some(dir.path().join("app")),
            cc: run.cc.clone(),
            include: run.include.clone(),
            link: run.link.clone(),
            abi_header: run.abi_header.clone(),
            entry: project.entry.clone(),
            ..Default::default()
        },
    )?;
    for w in artifacts.warnings {
        eprintln!("警告 {w}");
    }
    let status = std::process::Command::new(artifacts.output)
        .args(args)
        .status()
        .map_err(|e| MaError::new(format!("运行原生程序 {e}")))?;
    Ok(super::super::exit_code(status))
}
