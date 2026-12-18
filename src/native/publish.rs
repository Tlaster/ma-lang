//! Stage files on the destination volume. Keep the old inode available until
//! every rename has succeeded, and let the filesystem decide name equivalence.
use super::{compiler, io_error, tool, Options};
use crate::span::{MaError, Result};
use same_file::Handle;
use std::{
    fs, io,
    path::{Path, PathBuf},
};
use tempfile::TempDir;

fn identity(path: &Path) -> Result<Handle> {
    Handle::from_path(path).map_err(|e| MaError::new(format!("检查 {} 失败 {e}", path.display())))
}

// Parse a single rule with a fixed target. Clang escapes whitespace and '#'
// with backslashes, '$' by doubling, and wraps long lines with a continuation.
fn dependencies(file: &Path, opts: &Options) -> Result<Vec<PathBuf>> {
    let mut cc = compiler(opts);
    if let Some(header) = &opts.abi_header {
        cc.arg("-include")
            .arg(header.canonicalize().map_err(io_error)?);
    }
    let bytes = tool("C 头文件依赖", cc.args(["-M", "-MT", "ma"]).arg(file))?;
    let text = std::str::from_utf8(&bytes).map_err(|_| MaError::new("C 依赖路径不是 UTF-8"))?;
    let rule = text
        .strip_prefix("ma:")
        .ok_or_else(|| MaError::new("无法解析 C 依赖清单"))?;
    let mut chars = rule.chars().peekable();
    let mut word = String::new();
    let mut paths = Vec::new();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' if chars.peek() == Some(&'\n') => {
                chars.next();
            }
            '\\' if matches!(chars.peek(), Some(' ' | '\t' | '#')) => {
                word.push(chars.next().unwrap())
            }
            '$' if chars.peek() == Some(&'$') => {
                chars.next();
                word.push('$');
            }
            c if c.is_whitespace() => {
                if !word.is_empty() {
                    paths.push(PathBuf::from(std::mem::take(&mut word)));
                }
            }
            _ => word.push(ch),
        }
    }
    if !word.is_empty() {
        paths.push(word.into());
    }
    if !paths.iter().any(|p| p == file) {
        return Err(MaError::new("C 依赖清单不完整"));
    }
    Ok(paths)
}

struct Slot {
    path: PathBuf,
    original: Handle,
    created: bool,
    staging: TempDir,
}
impl Slot {
    fn reserve(path: &Path, data: &[u8]) -> Result<Self> {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(parent).map_err(io_error)?;
        let staging = tempfile::tempdir_in(parent).map_err(io_error)?;
        fs::write(staging.path().join("new"), data).map_err(io_error)?;
        let (original, created) = match fs::File::create_new(path) {
            Ok(file) => (Handle::from_file(file).map_err(io_error)?, true),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                if !fs::symlink_metadata(path)
                    .map_err(io_error)?
                    .file_type()
                    .is_file()
                {
                    return Err(MaError::new(format!(
                        "输出不能是目录、符号链接或特殊文件 {}",
                        path.display()
                    )));
                }
                (identity(path)?, false)
            }
            Err(e) => return Err(io_error(e)),
        };
        Ok(Self {
            path: path.into(),
            original,
            created,
            staging,
        })
    }

    fn verify(&self) -> Result<()> {
        if identity(&self.path)? != self.original
            || !fs::symlink_metadata(&self.path)
                .map_err(io_error)?
                .file_type()
                .is_file()
        {
            return Err(MaError::new(format!(
                "发布时输出已改变 {}",
                self.path.display()
            )));
        }
        Ok(())
    }

    fn commit(&self) -> Result<()> {
        self.verify()?;
        if !self.created {
            fs::hard_link(&self.path, self.staging.path().join("old")).map_err(io_error)?;
        }
        fs::rename(self.staging.path().join("new"), &self.path).map_err(io_error)
    }

    fn rollback(&mut self) -> Result<()> {
        let backup = self.staging.path().join("old");
        let restored = if self.created {
            fs::remove_file(&self.path)
        } else {
            fs::rename(&backup, &self.path)
        };
        restored.map_err(|e| {
            self.staging.disable_cleanup(true);
            MaError::new(format!(
                "恢复 {} 失败，暂存目录 {} {e}",
                self.path.display(),
                self.staging.path().display()
            ))
        })
    }
}
impl Drop for Slot {
    fn drop(&mut self) {
        if self.created && self.verify().is_ok() {
            // Only remove our own placeholder, never the published inode.
            let _ = fs::remove_file(&self.path);
        }
    }
}

pub(super) fn publish(
    project: &Path,
    opts: &Options,
    scans: &[PathBuf],
    outputs: &[(&Path, &[u8])],
    executable: bool,
) -> Result<()> {
    if outputs.is_empty() {
        return Ok(());
    }
    let scan_headers = || {
        let mut headers = Vec::new();
        for source in scans {
            headers.extend(dependencies(source, opts)?);
        }
        Ok::<_, MaError>(headers)
    };
    let headers = scan_headers()?;
    let sources = crate::loader::source_files(project)?;
    let inputs = sources
        .iter()
        .chain(&headers)
        .chain(&opts.link)
        .chain(&opts.abi_header)
        .map(|path| Ok((path, identity(path)?)))
        .collect::<Result<Vec<_>>>()?;
    let mut slots: Vec<Slot> = Vec::new();
    for &(path, data) in outputs {
        let slot = Slot::reserve(path, data)?;
        #[cfg(unix)]
        if executable && slots.is_empty() {
            use std::os::unix::fs::PermissionsExt;
            // Only linked programs get execute permission. C source publication
            // receives a separate non-executable mode.
            fs::set_permissions(
                slot.staging.path().join("new"),
                fs::Permissions::from_mode(0o755),
            )
            .map_err(io_error)?;
        }
        if slots.iter().any(|other| other.original == slot.original) {
            return Err(MaError::new(format!("原生输出路径冲突 {}", path.display())));
        }
        if let Some((input, _)) = inputs.iter().find(|(_, id)| *id == slot.original) {
            return Err(MaError::new(format!(
                "{} 不能覆盖输入 {}",
                path.display(),
                input.display()
            )));
        }
        slots.push(slot);
    }
    // Reserving a previously absent path may shadow a header later in -I order.
    if slots.iter().any(|s| s.created) && scan_headers()? != headers {
        return Err(MaError::new("输出会改变 C 头文件搜索结果"));
    }
    for (path, id) in inputs {
        if identity(path)? != id {
            return Err(MaError::new(format!("发布时输入已改变 {}", path.display())));
        }
    }
    for i in 0..slots.len() {
        if let Err(err) = slots[i].commit() {
            for previous in slots[..i].iter_mut().rev() {
                previous.rollback()?;
            }
            return Err(err);
        }
    }
    Ok(())
}
