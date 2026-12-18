pub mod ast;
pub mod loader;
pub mod parser;
pub mod span;
mod stdlib;
pub mod typecheck;
pub mod types;
use span::Result;
use std::path::Path;
pub fn check_path(path: &Path, entry: Option<&Path>) -> Result<types::TypedProgram> {
    typecheck::typecheck_program(&loader::load_project(path, entry)?)
}
pub mod codegen_js;
pub mod mir;
#[cfg(feature = "native")]
pub mod native;

use span::MaError;
use std::io::Write;
use std::process::{Command, Stdio};

pub fn compile_path_to_js(
    path: &Path,
    entry: Option<&Path>,
    dump_mir: bool,
) -> Result<(String, Option<String>)> {
    let typed = check_path(path, entry)?;
    compile_checked(&typed, dump_mir)
}
pub fn compile_checked(
    typed: &types::TypedProgram,
    dump_mir: bool,
) -> Result<(String, Option<String>)> {
    compile_with_options(typed, dump_mir, false)
}
pub fn compile_with_options(
    typed: &types::TypedProgram,
    dump_mir: bool,
    checked_exports: bool,
) -> Result<(String, Option<String>)> {
    let program = mir::lower_to_mir(typed);
    let js = codegen_js::JsBackend.emit_module(&program, checked_exports)?;
    Ok((js, dump_mir.then(|| mir::format_mir(&program))))
}

pub fn run_js_with_node(js_code: &str) -> Result<String> {
    let mut child = Command::new("node")
        .args(["--input-type=module", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| MaError::new(format!("无法启动 Node.js，请安装 Node.js 20+。{e}")))?;
    let sent = child.stdin.take().unwrap().write_all(js_code.as_bytes());
    let output = child
        .wait_with_output()
        .map_err(|e| MaError::new(format!("无法读取 Node.js 输出。{e}")))?;
    if !output.status.success() {
        return Err(MaError::new(format!(
            "Node.js 执行失败 ({})\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        )));
    }
    sent.map_err(|e| MaError::new(format!("无法写入 Node.js 输入。{e}")))?;
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}
pub fn run_path(path: &Path, entry: Option<&Path>) -> Result<String> {
    let typed = check_path(path, entry)?;
    run_checked(&typed)
}
pub fn run_checked(typed: &types::TypedProgram) -> Result<String> {
    if typed.entry.is_none() {
        return Err(MaError::new("纯库没有可运行的入口，请提供顶层代码或立主"));
    }
    run_js_with_node(&compile_checked(typed, false)?.0)
}
#[cfg(feature = "agent-tools")]
pub mod bench;
pub mod layout;
#[cfg(feature = "agent-tools")]
pub mod prompt;
