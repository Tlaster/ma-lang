use clap::{Args, Parser, Subcommand};
use ma::{
    check_path, compile_with_options,
    layout::{render, Style},
    mir::lower_to_mir,
    span::{MaError, Result},
    types::TypedProgram,
};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

mod cli {
    #[cfg(feature = "agent-tools")]
    pub mod agents;
    #[cfg(feature = "native")]
    pub mod native;
}

#[derive(Parser)]
#[command(name = "ma", version, about = "码语言编译器")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// 检查语法、类型、效果及所有权
    #[cfg_attr(
        feature = "native",
        command(group(clap::ArgGroup::new("native_check")
            .args(["no_alloc", "export_bytes"])
            .multiple(true)))
    )]
    Check {
        #[command(flatten)]
        project: Project,
        /// 检查全部定义和每份文件的顶层语句，无需指定入口
        #[arg(long, conflicts_with = "entry")]
        all: bool,
        /// 按原生入口检查是否可能分配堆内存
        #[cfg(feature = "native")]
        #[arg(long, conflicts_with = "all")]
        no_alloc: bool,
        #[cfg(feature = "native")]
        #[arg(long, requires = "native_check", value_enum)]
        kind: Option<ma::native::LibraryKind>,
        /// 按字节导出检查原生函数，可重复传入
        #[cfg(feature = "native")]
        #[arg(long, conflicts_with = "all", value_name = "函数=符号")]
        export_bytes: Vec<String>,
    },
    /// 编译源码，默认把 JavaScript 模块写到标准输出
    Compile {
        #[command(flatten)]
        project: Project,
        // Keep explicit --target js usable in scripts built with either configuration.
        #[cfg(not(feature = "native"))]
        #[arg(long, hide = true, value_parser = ["js"])]
        target: Option<String>,
        #[cfg(feature = "native")]
        #[command(flatten)]
        native: cli::native::Target,
        /// 输出源码文件
        #[arg(short = 'o', value_name = "FILE")]
        output: Option<PathBuf>,
        /// 将中间表示写到标准错误
        #[arg(long)]
        dump_mir: bool,
        /// 在 ESM 导出边界校验参数数量和数据类型
        #[arg(long)]
        checked_exports: bool,
    },
    /// 构建原生可执行文件、静态库、动态库或目标文件
    #[cfg(feature = "native")]
    Build(cli::native::Build),
    /// 运行程序，默认使用本机 Node.js
    Run {
        #[command(flatten)]
        project: Project,
        #[cfg(feature = "native")]
        #[command(flatten)]
        options: cli::native::RunOptions,
        /// 原样传给程序的参数
        #[arg(last = true)]
        args: Vec<std::ffi::OsString>,
    },
    /// 按块缩进并写到标准输出
    Fmt { file: PathBuf },
    /// 去掉行首缩进并写到标准输出
    Compact { file: PathBuf },
    #[cfg(feature = "agent-tools")]
    #[command(flatten)]
    Agent(cli::agents::Command),
}

#[derive(Args)]
struct Project {
    /// 单个文件或项目目录
    path: PathBuf,
    /// 显式选择入口文件
    #[arg(long)]
    entry: Option<PathBuf>,
}
impl Project {
    fn check(&self) -> Result<TypedProgram> {
        let program = check_path(&self.path, self.entry.as_deref())?;
        for msg in &program.warnings {
            eprintln!("警告 {msg}");
        }
        Ok(program)
    }
}

fn layout(file: &Path, style: Style) -> Result<String> {
    if file.is_dir() {
        return Err(MaError::new(format!("{} 需要单个源文件", file.display())));
    }
    let src =
        fs::read_to_string(file).map_err(|e| MaError::new(format!("{} {e}", file.display())))?;
    render(&src, &file.to_string_lossy(), style)
}
fn write_module(input: &Path, output: &Path, js: &str) -> Result<()> {
    let io = |e| MaError::new(format!("{} {e}", output.display()));
    // Keep the checked file open through truncation. A path comparison alone
    // misses symlinks and hard links to an input, including unused modules.
    let mut file = match fs::File::create_new(output) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            let file = fs::OpenOptions::new()
                .write(true)
                .open(output)
                .map_err(io)?;
            let id = same_file::Handle::from_file(file.try_clone().map_err(io)?).map_err(io)?;
            for source in ma::loader::source_files(input)? {
                if id == same_file::Handle::from_path(&source).map_err(io)? {
                    return Err(MaError::new(format!(
                        "{} 不能覆盖源文件 {}",
                        output.display(),
                        source.display()
                    )));
                }
            }
            if file.metadata().map_err(io)?.is_file() {
                file.set_len(0).map_err(io)?;
            }
            file
        }
        Err(e) => return Err(io(e)),
    };
    file.write_all(js.as_bytes()).map_err(io)
}
fn execute(cmd: Command) -> Result<String> {
    match cmd {
        Command::Check {
            project,
            all,
            #[cfg(feature = "native")]
            no_alloc,
            #[cfg(feature = "native")]
            kind,
            #[cfg(feature = "native")]
            export_bytes,
        } => {
            #[cfg(feature = "native")]
            if no_alloc || !export_bytes.is_empty() {
                let checked = ma::native::check_native(
                    &project.path,
                    &ma::native::Options {
                        no_alloc,
                        export_bytes,
                        kind,
                        entry: project.entry,
                        ..Default::default()
                    },
                )?;
                for msg in checked.warnings {
                    eprintln!("警告 {msg}");
                }
                return Ok(String::new());
            }
            if all {
                for unit in ma::loader::load_all(&project.path)? {
                    let typed = ma::typecheck::typecheck_program(&unit?)?;
                    for msg in &typed.warnings {
                        eprintln!("警告 {msg}");
                    }
                    lower_to_mir(&typed);
                }
            } else {
                lower_to_mir(&project.check()?);
            }
            Ok(String::new())
        }
        Command::Compile {
            project,
            #[cfg(not(feature = "native"))]
                target: _,
            #[cfg(feature = "native")]
            native,
            output,
            dump_mir,
            checked_exports,
        } => {
            #[cfg(feature = "native")]
            if let Some(source) = native.compile(&project, &output, dump_mir, checked_exports)? {
                return Ok(source);
            }
            let (js, mir) = compile_with_options(&project.check()?, dump_mir, checked_exports)?;
            if let Some(mir) = mir {
                eprint!("{mir}");
            }
            if let Some(file) = output {
                write_module(&project.path, &file, &js)?;
                Ok(String::new())
            } else {
                Ok(js)
            }
        }
        #[cfg(feature = "native")]
        Command::Build(cmd) => cli::native::build(cmd),
        Command::Run { .. } => unreachable!("runner forwards process status"),
        Command::Fmt { file } => layout(&file, Style::Pretty),
        Command::Compact { file } => layout(&file, Style::Compact),
        #[cfg(feature = "agent-tools")]
        Command::Agent(cmd) => cli::agents::execute(cmd),
    }
}
fn run(cmd: &Command) -> Result<ExitCode> {
    let Command::Run {
        project,
        args,
        #[cfg(feature = "native")]
        options,
    } = cmd
    else {
        unreachable!()
    };
    #[cfg(feature = "native")]
    if options.native {
        return cli::native::run(project, options, args);
    } else if options.profile.profile() != ma::native::Profile::Default {
        return Err(MaError::new("原生构建模式需要 --native"));
    }
    // Keep stdin for the program, and avoid the system argument size limit.
    let js = ma::codegen_js::JsBackend.emit_runner(&lower_to_mir(&project.check()?))?;
    let dir = tempfile::tempdir().map_err(|e| MaError::new(e.to_string()))?;
    let module = dir.path().join("main.mjs");
    fs::write(&module, js).map_err(|e| MaError::new(e.to_string()))?;
    let launch = r#"import {pathToFileURL} from 'node:url'
const app = await import(pathToFileURL(process.argv[1]))
await app.default(specifier => import(specifier))"#;
    let status = std::process::Command::new("node")
        .args(["--input-type=module", "--eval", launch, "--"])
        .arg(module)
        .args(args)
        .status()
        .map_err(|e| MaError::new(format!("无法启动 Node.js，请安装 Node.js 20+。{e}")))?;
    Ok(exit_code(status))
}

fn exit_code(status: std::process::ExitStatus) -> ExitCode {
    let mut code = status.code();
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        code = code.or_else(|| status.signal().map(|s| 128 + s));
    }
    ExitCode::from(code.unwrap_or(1) as u8)
}

fn main() -> ExitCode {
    let cmd = Cli::parse().command;
    if matches!(&cmd, Command::Run { .. }) {
        return run(&cmd).unwrap_or_else(|e| {
            eprintln!("{e}");
            ExitCode::FAILURE
        });
    }
    match execute(cmd) {
        Ok(out) => match io::stdout().lock().write_all(out.as_bytes()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) if e.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("写入失败 {e}");
                ExitCode::FAILURE
            }
        },
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cli_options() {
        for cmd in ["check", "compile", "run"] {
            assert!(Cli::try_parse_from(["ma", cmd, "demo", "--entry", "主.码"]).is_ok());
            assert!(Cli::try_parse_from(["ma", cmd]).is_err());
        }
        assert!(
            Cli::try_parse_from(["ma", "compile", "demo.ma", "-o", "demo.mjs", "--dump-mir"])
                .is_ok()
        );
        #[cfg(feature = "agent-tools")]
        for cmd in ["prompt", "bench"] {
            assert!(Cli::try_parse_from(["ma", cmd]).is_ok());
            assert!(Cli::try_parse_from(["ma", cmd, "a"]).is_err());
        }
        for cmd in ["fmt", "compact"] {
            assert!(Cli::try_parse_from(["ma", cmd, "a.ma"]).is_ok());
            assert!(Cli::try_parse_from(["ma", cmd]).is_err());
            assert!(Cli::try_parse_from(["ma", cmd, "a.ma", "b.码"]).is_err());
            assert!(Cli::try_parse_from(["ma", cmd, "a.ma", "--entry", "主.码"]).is_err());
        }
    }
}
