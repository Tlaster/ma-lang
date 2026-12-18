//! GBNF for sampling a single, pure Ma function. Each blockN can read
//! the parameters and the first N temporary names. A new binding advances
//! the rest of that block; child blocks cannot extend their parent scope.
use super::{expr::OPS, parse_file};
use crate::{
    ast::{Expr, Stmt},
    span::{MaError, Result},
};
use std::fmt::Write;
mod typed;
pub use typed::typed_grammar;

#[derive(Clone, Copy, Debug, clap::ValueEnum)]
pub enum Naming {
    Zh,
    En,
}

fn literal(value: &str) -> String {
    serde_json::to_string(value).unwrap()
}

fn alternatives<'a>(values: impl Iterator<Item = &'a str>) -> String {
    values.map(literal).collect::<Vec<_>>().join(" | ")
}

fn local_names(naming: Naming, visible: &[String]) -> Vec<String> {
    let pool = match naming {
        Naming::Zh => "甲乙丙丁戊己庚辛壬癸子丑寅卯辰巳午未申酉戌亥",
        Naming::En => "abcdefghijklmnopqrstuvwxyz",
    };
    pool.chars()
        .map(|c| c.to_string())
        .filter(|s| !visible.contains(s))
        .take(6)
        .collect()
}

fn header_names(header: &str) -> Result<(String, Vec<String>)> {
    let invalid = || MaError::new("需要单行函数头和至少一个普通参数，例如 立合受x与y");
    if !header.starts_with('立') || header.contains(['\n', '\r', '「', '」']) {
        return Err(invalid());
    }
    let unit = parse_file(&format!("{header}\n0\n也"), "<signature>")?;
    let f = unit.fns.into_iter().next().ok_or_else(invalid)?;
    if f.params.is_empty() || header != format!("立{}受{}", f.name, f.params.join("与")) {
        return Err(invalid());
    }
    // Some legal declarations (e.g. 止) are instructions at statement start.
    // Don't emit a variable rule that the actual parser reads differently.
    for name in &f.params {
        let src = format!("{header}\n{name}\n也");
        let parsed = parse_file(&src, "<signature>")?;
        if !matches!(parsed.fns[0].body.first().map(|line| &line.stmt), Some(Stmt::Eval(Expr::Var(n))) if n == name)
        {
            return Err(invalid());
        }
    }
    Ok((f.name, f.params))
}

fn field_names(fields: &[String]) -> Result<Vec<&str>> {
    let mut names = vec!["长", "键", "组"];
    for name in fields {
        if name.contains(['\n', '\r', '「', '」']) || name.is_empty() {
            return Err(MaError::new("需要普通字段名"));
        }
        let src = format!("立例受x\nx之{name}\n也");
        let unit = parse_file(&src, "<field>")?;
        if !matches!(unit.fns[0].body.first().map(|line| &line.stmt), Some(Stmt::Eval(Expr::Field(_, key))) if key == name)
        {
            return Err(MaError::new(format!("无法直接读取字段 {name}")));
        }
        if !names.contains(&name.as_str()) {
            names.push(name);
        }
    }
    Ok(names)
}

// Arithmetic words can split a bare call target. A parameter named 求 may
// also shadow the call prefix. Keep only a spelling the parser can call.
fn self_call(header: &str, function: &str, arity: usize) -> Option<String> {
    let args = vec!["0"; arity].join("与");
    for prefix in [format!("求{function}以"), format!("求「{function}」以")] {
        let src = format!("{header}\n{prefix}{args}\n也");
        if let Ok(unit) = parse_file(&src, "<signature>") {
            if matches!(&unit.fns[0].body[0].stmt, Stmt::Eval(Expr::Call(name, values))
                if name == function && values.len() == arity)
            {
                return Some(literal(&prefix));
            }
        }
    }
    None
}

/// Constrain syntax and lexical scope, leaving types and results to the compiler.
/// Fields are supplied by the caller's public interface, never by test data.
pub fn function_grammar(
    header: &str,
    naming: Naming,
    fields: &[String],
    max_steps: Option<u8>,
) -> Result<String> {
    if matches!(max_steps, Some(0 | 33..)) {
        return Err(MaError::new("每块语句上限应为 1 到 32"));
    }
    let (function, mut visible) = header_names(header)?;
    let arity = visible.len();
    let mut out = format!(
        r#"root ::= {} "\n" block0 "也" "\n"?
op ::= {}
field ::= {}
literal ::= "真" | "假" | "空" | "空列" | "-"? [0-9]+ ("." [0-9]+)? | "\"" ([^"\\\n\r] | "\\" ["\\n])* "\""
unary ::= "负" | "非" | "化文" | "化数"
pipe ::= "筛" | "映" | "组" | "留" | "弃" | "推" | "拆" | "连"
simple ::= "长" | "和" | "去重" | "升排" | "降排" | "取" field
"#,
        literal(header),
        alternatives(OPS.iter().map(|x| x.0)),
        alternatives(field_names(fields)?.into_iter()),
    );
    // Bound the size of the grammar, not the length of a block or loop.
    let locals = local_names(naming, &visible);
    let prefix = self_call(header, &function, arity);
    for n in 0..=locals.len() {
        let vars = alternatives(visible.iter().map(String::as_str));
        let call = prefix
            .as_ref()
            .map(|prefix| {
                let args = format!(r#" "与" expr{n}"#).repeat(arity - 1);
                format!(" | {prefix} expr{n}{args}")
            })
            .unwrap_or_default();
        writeln!(out, r#"var{n} ::= {vars}
atom{n} ::= var{n} | literal | "其" | ("之" | "?之") field | "(" value{n} ")"
term{n} ::= unary* atom{n} (("之" | "?之") field | ("第" | "?第") atom{n})*
chain{n} ::= term{n} (op term{n})*
expr{n} ::= op? chain{n} ("至" chain{n} ("步" chain{n})?)?
value{n} ::= expr{n} | "列" expr{n} ("与" expr{n})*{call}
action{n} ::= value{n} | simple | pipe expr{n} | "依" expr{n} ("升排" | "降排")
branch{n} ::= "返" value{n} | action{n}
if{n} ::= "若" expr{n} ("则" branch{n} ("否" branch{n})? ("乃" var{n})? | "\n" block{n} ("否\n" block{n})? "也")"#).unwrap();
        let local = locals.get(n);
        if let Some(limit) = max_steps {
            writeln!(out, "block{n} ::= block{n}-{limit}").unwrap();
        }
        for left in 1..=max_steps.unwrap_or(1) {
            block(&mut out, n, local, max_steps.map(|_| left));
        }
        if let Some(name) = local {
            visible.push(name.clone());
        }
    }
    Ok(out)
}

// A continuation spends one statement even if it defines a local. Children
// restart at the full budget; returning to the parent restores its own scope.
fn block(out: &mut String, n: usize, local: Option<&String>, left: Option<u8>) {
    let suffix = left.map(|k| format!("-{k}")).unwrap_or_default();
    let more = match left {
        Some(1) => String::new(),
        Some(k) => format!(" block{n}-{}?", k - 1),
        None => format!(" block{n}?"),
    };
    let mut bind = format!(r#"("乃" var{n})? again{n}{suffix}"#);
    let mut each = String::new();
    if let Some(local) = local {
        let child = n + 1;
        let name = literal(local);
        write!(bind, r#" | "乃" {name} again{child}{suffix}"#).unwrap();
        write!(
            each,
            r#" | "遍" expr{n} "得" {name} "\n" block{child} "也" again{n}{suffix}"#
        )
        .unwrap();
    }
    writeln!(out,r#"again{n}{suffix} ::= "\n"{more}
bind{n}{suffix} ::= {bind}
block{n}{suffix} ::= action{n} bind{n}{suffix} | "返" value{n} "\n" | if{n} again{n}{suffix} | "复" expr{n} "\n" block{n} "也" again{n}{suffix}{each}"#).unwrap();
}
