//! Parse each file before linking. A source file's neighbours can provide
//! definitions in project mode, but can never participate in tokenization.
use crate::{
    ast::*,
    parser::parse_file,
    span::{MaError, Result, Span},
};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

pub fn load_single_source(source: &str, file_name: &str) -> Result<Program> {
    link(
        vec![(true, parse_file(source, file_name)?)],
        Roots::Entry(false),
    )
}
fn collect(dir: &Path, files: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for item in fs::read_dir(dir)? {
        let item = item?;
        let ty = item.file_type()?;
        if ty.is_dir() {
            collect(&item.path(), files)?;
        } else if ty.is_file()
            && matches!(
                item.path().extension().and_then(|s| s.to_str()),
                Some("ma" | "码")
            )
        {
            files.push(item.path());
        }
    }
    Ok(())
}
pub fn source_files(path: &Path) -> Result<Vec<PathBuf>> {
    let mut files = vec![];
    if path.is_dir() {
        collect(path, &mut files).map_err(|e| MaError::new(format!("{} {e}", path.display())))?;
        files.sort();
        if files.is_empty() {
            return Err(MaError::new("目录中找不到 .ma 或 .码 文件"));
        }
    } else {
        files.push(path.to_owned());
    }
    Ok(files)
}
pub fn load_project(path: &Path, entry: Option<&Path>) -> Result<Program> {
    link(project_units(path, entry)?, Roots::Entry(entry.is_some()))
}

enum Roots {
    Entry(bool),
    All,
    #[cfg(feature = "native")]
    Native {
        explicit_library: bool,
    },
}

#[cfg(feature = "native")]
pub(crate) fn load_native(
    path: &Path,
    explicit_library: bool,
    entry: Option<&Path>,
    export_bytes: &[String],
) -> Result<(Program, Vec<String>)> {
    let mut units = project_units(path, entry)?;
    // Attach the build-time declaration before linking, so reachability,
    // symbol conflicts and diagnostics follow the same path as 出C.
    for mapping in export_bytes {
        let (name, symbol) = mapping
            .split_once('=')
            .filter(|(name, symbol)| !name.is_empty() && crate::parser::valid_c_symbol(symbol))
            .ok_or_else(|| {
                MaError::new(format!(
                    "--export-bytes 需要 函数=合法的C符号，得到 {mapping}"
                ))
            })?;
        let (unit, span) = units
            .iter_mut()
            .find_map(|(_, unit)| {
                let span = unit.fns.iter().find(|f| f.name == name)?.span.clone();
                Some((unit, span))
            })
            .ok_or_else(|| MaError::new(format!("--export-bytes 找不到函数 {name}")))?;
        unit.c_decls.push(CDecl {
            span,
            name: name.to_owned(),
            symbol: symbol.to_owned(),
            params: vec![CParam::Bytes],
            result: CParam::Bytes,
            header: None,
        });
    }
    if entry.is_some() && !units.iter().any(|(yes, _)| *yes) {
        return Err(MaError::new("指定入口不属于当前项目"));
    }
    let headers = units
        .iter()
        .flat_map(|(_, u)| &u.c_decls)
        .filter_map(|d| d.header.clone())
        .collect();
    Ok((link(units, Roots::Native { explicit_library })?, headers))
}

// Check each top-level body with a fresh environment. Parse all files once
// and keep even declarations that none of the entry points reference.
pub fn load_all(path: &Path) -> Result<impl Iterator<Item = Result<Program>>> {
    let mut units = project_units(path, None)?;
    let mut bodies = Vec::new();
    for (selected, file) in &mut units {
        *selected = false;
        if !file.body.is_empty() {
            bodies.push(std::mem::take(&mut file.body));
        }
    }
    if bodies.is_empty() {
        bodies.push(vec![]);
    }
    Ok(bodies.into_iter().map(move |body| {
        let mut project = units.clone();
        project.push((
            true,
            FileUnit {
                body,
                ..FileUnit::default()
            },
        ));
        link(project, Roots::All)
    }))
}

fn project_units(path: &Path, entry: Option<&Path>) -> Result<Vec<(bool, FileUnit)>> {
    let directory = path.is_dir();
    let files = source_files(path)?;
    let io = |e| MaError::new(format!("{} {e}", path.display()));
    let explicit = entry
        .map(|a| {
            let full = if directory && a.is_relative() {
                path.join(a)
            } else if !directory && a.components().count() == 1 {
                path.with_file_name(a)
            } else {
                a.to_path_buf()
            };
            full.canonicalize()
                .map_err(|e| MaError::new(format!("入口 {} {e}", full.display())))
        })
        .transpose()?;
    let mut units = Vec::new();
    for file in files {
        let preferred = match &explicit {
            Some(sel) => file.canonicalize().map_err(io)? == *sel,
            None => !directory || file == path.join("主.码") || file == path.join("main.ma"),
        };
        let src = fs::read_to_string(&file)
            .map_err(|e| MaError::new(format!("{} {e}", file.display())))?;
        units.push((preferred, parse_file(&src, &file.to_string_lossy())?));
    }
    Ok(units)
}
fn register(map: &mut HashMap<String, usize>, name: &str, pos: &Span, index: usize) -> Result<()> {
    if map.insert(name.to_owned(), index).is_some() {
        return Err(pos.error(format!("重复定义 {name}")));
    }
    Ok(())
}
fn link(units: Vec<(bool, FileUnit)>, mode: Roots) -> Result<Program> {
    let all = matches!(mode, Roots::All);
    #[cfg(feature = "native")]
    let library = matches!(
        mode,
        Roots::Native {
            explicit_library: true
        }
    );
    #[cfg(not(feature = "native"))]
    let library = false;
    #[cfg(feature = "native")]
    let mut c_decls = vec![];
    let (mut fns, mut types) = (Vec::new(), Vec::new());
    let (mut fi, mut ti) = (HashMap::new(), HashMap::new());
    let (mut preferred, mut candidates) = (vec![], vec![]);
    for (selected, u) in units {
        #[cfg(feature = "native")]
        c_decls.extend(u.c_decls);
        for f in u.fns {
            register(&mut fi, &f.name, &f.span, fns.len())?;
            fns.push(f);
        }
        for t in u.types {
            register(&mut ti, &t.name, &t.span, types.len())?;
            types.push(t);
        }
        if library {
            continue;
        } else if selected {
            preferred.push(u.body)
        } else if !u.body.is_empty() {
            candidates.push(u.body)
        }
    }
    #[cfg(feature = "native")]
    let (imports, exports) = crate::native::bindings(&c_decls, &fi)?;
    #[cfg(not(feature = "native"))]
    let imports = HashSet::<String>::new();
    if matches!(mode, Roots::Entry(true)) && preferred.is_empty() {
        return Err(MaError::new("指定入口不属于当前项目"));
    }
    let mut roots = if preferred.is_empty() {
        candidates
    } else {
        preferred
    };
    if roots.len() > 1 {
        return Err(MaError::new("存在多个入口，请使用 --entry 指定入口文件"));
    }
    let mut body = roots.pop().unwrap_or_default();
    if body.is_empty() && !library {
        if let Some(main) = fns.iter().find(|f| f.name == "主" && f.params.is_empty()) {
            body.push(Line {
                span: main.span.clone(),
                stmt: Stmt::Eval(Expr::Call("主".into(), vec![])),
            });
        }
    }
    let is_library = body.is_empty();
    let mut live = Refs::default();
    if all {
        live.types.extend(ti.keys().cloned());
    }
    if is_library || all {
        live.functions.extend(fi.keys().cloned());
    }
    #[cfg(feature = "native")]
    if is_library && matches!(mode, Roots::Native { .. }) {
        if exports.is_empty() {
            return Err(MaError::new("原生库至少需要一个出C 声明或 --export-bytes"));
        }
        live.functions = exports.into_iter().collect();
    }
    // Project definitions shadow the prelude. Only referenced helpers survive
    // reachability, and none become roots or exports of the user's module.
    for mut f in parse_file(crate::stdlib::PRELUDE, "<基础库>")?.fns {
        if !fi.contains_key(&f.name) && !imports.contains(&f.name) {
            f.exported = false;
            fi.insert(f.name.clone(), fns.len());
            fns.push(f);
        }
    }
    // Bind once, after all project names (including imports) are known. Later
    // stages need not guess whether a call names a host or project function.
    let declared = |name: &str| fi.contains_key(name) || imports.contains(name);
    live.bind(&mut body, &declared);
    let mut visited = HashSet::new();
    let mut used_imports = HashSet::new();
    while let Some(name) = live.functions.pop() {
        if imports.contains(&name) {
            used_imports.insert(name);
        } else if let Some(&i) = fi.get(&name) {
            if visited.insert(i) {
                live.bind(&mut fns[i].body, &declared);
            }
        }
    }
    let mut schemas = HashSet::new();
    while let Some(name) = live.types.pop() {
        if let Some(&i) = ti.get(&name) {
            if schemas.insert(i) {
                for (_, ty) in &types[i].fields {
                    live.add_type(ty)
                }
            }
        }
    }
    #[cfg(feature = "native")]
    c_decls.retain(|d| {
        if d.header.is_some() {
            all || used_imports.contains(&d.name)
        } else {
            (is_library || !matches!(mode, Roots::Native { .. })) && visited.contains(&fi[&d.name])
        }
    });
    fns.retain(|f| visited.contains(&fi[&f.name]));
    types.retain(|t| schemas.contains(&ti[&t.name]));
    Ok(Program {
        #[cfg(feature = "native")]
        c_decls,
        fns,
        types,
        body,
        is_library,
    })
}
#[derive(Default)]
struct Refs {
    functions: Vec<String>,
    types: Vec<String>,
}
impl Refs {
    fn add_type(&mut self, ty: &TypeRef) {
        match ty {
            TypeRef::Named(n) => self.types.push(n.clone()),
            TypeRef::List(item)
            | TypeRef::Optional(item)
            | TypeRef::Dict(_, item)
            | TypeRef::Set(item) => self.add_type(item),
        }
    }
    fn bind(&mut self, body: &mut Block, declared: &impl Fn(&str) -> bool) {
        for line in body {
            self.statement(&mut line.stmt, declared);
        }
    }
    fn statement(&mut self, stmt: &mut Stmt, declared: &impl Fn(&str) -> bool) {
        use Stmt::*;
        match stmt {
            Bind(_, inner) => self.statement(inner, declared),
            Eval(e) | Return(e) | Raise(e) => self.expression(e, declared),
            Pipe(PipeOp::As(ty)) => self.add_type(ty),
            Pipe(PipeOp::Filter(e) | PipeOp::Map(e) | PipeOp::Sort(e, _) | PipeOp::Group(e)) => {
                self.expression(e, declared)
            }
            If(test, yes, no) => {
                self.expression(test, declared);
                self.bind(yes, declared);
                if let Some(no) = no {
                    self.bind(no, declared);
                }
            }
            While(e, b) | Each(e, _, b) => {
                self.expression(e, declared);
                self.bind(b, declared);
            }
            Try(a, _, b) | Finally(a, b) => {
                self.bind(a, declared);
                self.bind(b, declared);
            }
            Break | Continue => (),
        }
    }
    fn expression(&mut self, expr: &mut Expr, declared: &impl Fn(&str) -> bool) {
        use Expr::*;
        if let Call(name, args) = expr {
            if declared(name) {
                self.functions.push(name.clone());
            } else if crate::stdlib::lookup(name).is_some() {
                *expr = Host(std::mem::take(name), std::mem::take(args));
            }
        }
        let mut bind = |e: &mut Expr| self.expression(e, declared);
        match expr {
            Binary(_, a, b) | Index(a, b) | SafeIndex(a, b) => {
                bind(a);
                bind(b);
            }
            Unary(_, e) | Field(e, _) | SafeField(e, _) => bind(e),
            Range(a, b, step) => {
                bind(a);
                bind(b);
                bind(step);
            }
            Call(_, args) | Host(_, args) | List(args) => args.iter_mut().for_each(bind),
            Record(fields) => fields.iter_mut().for_each(|(_, e)| bind(e)),
            Int(_) | Num(_) | Str(_) | Bool(_) | Null | Current | Var(_) => (),
        }
    }
}
#[cfg(test)]
mod tests;
