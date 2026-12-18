//! Offline measurements. Each matrix cell is built and run before it can be counted.
use crate::{
    layout::{render, Style},
    span::{MaError, Result},
};
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Naming {
    Chinese,
    English,
}
const MATRIX: [(Naming, Style); 4] = [
    (Naming::Chinese, Style::Compact),
    (Naming::English, Style::Compact),
    (Naming::Chinese, Style::Pretty),
    (Naming::English, Style::Pretty),
];

#[derive(Default, Debug, Clone, Copy)]
pub struct TokenCounts {
    pub ma: usize,
    pub python: usize,
    pub typescript: usize,
}
#[derive(Default, Debug, Clone, Copy)]
pub struct SourceStats {
    pub chars: TokenCounts,
    pub punctuation: TokenCounts,
    pub lines: TokenCounts,
    pub body: [TokenCounts; 2],
    pub declarations: [TokenCounts; 2],
    pub shared: [TokenCounts; 2],
}
#[derive(Debug)]
pub struct VariantResult {
    pub naming: Naming,
    pub style: Style,
    pub actual: Value,
    pub o200k: TokenCounts,
    pub cl100k: TokenCounts,
    pub stats: SourceStats,
}
#[derive(Debug)]
pub struct BenchCaseResult {
    pub name: &'static str,
    pub expected: Value,
    pub variants: [VariantResult; 4],
}
pub struct Trial {
    pub attempts: usize,
    pub passed: bool,
    pub input: usize,
    pub output: usize,
}
pub struct GenerationSummary {
    pub first_pass: f64,
    pub final_pass: f64,
    pub tokens_per_success: Option<f64>,
}
mod cases;
mod report;
use crate::{compile_path_to_js, run_js_with_node};
use cases::{Case, Program, Source};
pub use report::format_benchmark_report;
use std::fs;
use tiktoken_rs::{cl100k_base_singleton, o200k_base_singleton};

fn normalized(src: &str) -> String {
    let mut s = src.replace("\r\n", "\n").replace('\r', "\n");
    if s.ends_with('\n') {
        s.pop();
    }
    s
}
pub fn count_tokens_o200k(s: &str) -> usize {
    o200k_base_singleton().encode_ordinary(&normalized(s)).len()
}
pub fn count_tokens_cl100k(s: &str) -> usize {
    cl100k_base_singleton()
        .encode_ordinary(&normalized(s))
        .len()
}
pub fn savings(ma: usize, reference: usize) -> f64 {
    1. - ma as f64 / reference as f64
}
pub fn break_even(fixed: f64, net_per_use: f64) -> Option<usize> {
    (net_per_use > 0.).then(|| ((fixed / net_per_use).ceil() as usize).max(1))
}
pub fn generation_summary(trials: &[Trial]) -> Option<GenerationSummary> {
    if trials.is_empty() {
        return None;
    }
    let total = trials.len() as f64;
    let passed = trials.iter().filter(|t| t.passed).count();
    let first = trials
        .iter()
        .filter(|t| t.passed && t.attempts == 1)
        .count();
    let tokens = trials.iter().map(|t| t.input + t.output).sum::<usize>();
    Some(GenerationSummary {
        first_pass: first as f64 / total,
        final_pass: passed as f64 / total,
        tokens_per_success: (passed != 0).then(|| tokens as f64 / passed as f64),
    })
}

impl Naming {
    fn label(self) -> &'static str {
        match self {
            Self::Chinese => "中文命名",
            Self::English => "英文命名",
        }
    }
}
fn style_label(s: Style) -> &'static str {
    match s {
        Style::Compact => "compact",
        Style::Pretty => "fmt",
    }
}
fn label(name: &str, naming: Naming, style: Style) -> String {
    format!("{} {} {}", name, naming.label(), style_label(style))
}

// Use an actual ESM namespace. Errors without a validation path are compiler or runtime failures.
fn execute(src: &str, entry: &str, args: &Value, api: bool) -> Result<Value> {
    let io = |e| MaError::new(format!("基准临时文件写入失败 {e}"));
    let dir = tempfile::tempdir().map_err(io)?;
    let path = dir.path().join("input.ma");
    fs::write(&path, src).map_err(io)?;
    let (js, _) = compile_path_to_js(&path, None, false)?;
    let driver = format!(
        r#"
 const lib = await import("data:text/javascript," + encodeURIComponent({module}))
 const results = []
 for(const args of {args}) {{
    if ({api}) args[0] = "data:application/json," + encodeURIComponent(JSON.stringify(args[0]))
    try {{
      results.push(await lib[{name}](...args))
    }} catch(e) {{
      if (!{api} || typeof e.path !== "string") throw e
      results.push({{error:e.path}})
    }}
 }}
 console.log(JSON.stringify(results))
 "#,
        module = json!(js),
        name = json!(entry)
    );
    let output = run_js_with_node(&driver)?;
    serde_json::from_str(&output).map_err(|e| MaError::new(format!("基准输出不是合法的 JSON {e}")))
}

impl std::ops::AddAssign for TokenCounts {
    fn add_assign(&mut self, rhs: Self) {
        self.ma += rhs.ma;
        self.python += rhs.python;
        self.typescript += rhs.typescript;
    }
}
impl std::iter::Sum for TokenCounts {
    fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        let mut sum = Self::default();
        for c in iter {
            sum += c;
        }
        sum
    }
}
fn measure(texts: &[String; 3], measure: fn(&str) -> usize) -> TokenCounts {
    let [ma, python, typescript] = texts.each_ref().map(|s| measure(s));
    TokenCounts {
        ma,
        python,
        typescript,
    }
}

fn run_variant(case: &Case, naming: Naming, style: Style) -> Result<VariantResult> {
    let mut stats = SourceStats::default();
    let mut actual = vec![];
    let mut full = [TokenCounts::default(); 2];
    for Program {
        zh,
        en,
        python,
        typescript,
        args,
        api,
        ..
    } in &case.programs
    {
        let (entry, ma) = match naming {
            Naming::Chinese => *zh,
            Naming::English => *en,
        };
        let parts = |get: fn(Source) -> &'static str| -> Result<[String; 3]> {
            Ok([
                render(get(ma), "case.ma", style)?,
                get(*python).into(),
                get(*typescript).into(),
            ])
        };
        let decl = parts(|s| s.declaration)?;
        let shared = parts(|s| s.shared)?;
        let body = parts(|s| s.body)?;
        // Encode the assembled program again. Token boundaries can span the separator.
        let sources = std::array::from_fn(|i| {
            [&decl[i], &shared[i], &body[i]]
                .into_iter()
                .filter(|s| !s.is_empty())
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join("\n\n")
        });
        actual.push(execute(&sources[0], entry, args, *api)?);
        stats.chars += measure(&sources, |s| s.chars().count());
        stats.punctuation += measure(&sources, |s| {
            s.chars().filter(|c| c.is_ascii_punctuation()).count()
        });
        stats.lines += measure(&sources, |s| {
            s.lines().filter(|l| !l.trim().is_empty()).count()
        });
        for (i, count) in [count_tokens_o200k as fn(&str) -> usize, count_tokens_cl100k]
            .into_iter()
            .enumerate()
        {
            stats.body[i] += measure(&body, count);
            stats.declarations[i] += measure(&decl, count);
            stats.shared[i] += measure(&shared, count);
            full[i] += measure(&sources, count);
        }
    }
    Ok(VariantResult {
        naming,
        style,
        actual: Value::Array(actual),
        stats,
        o200k: full[0],
        cl100k: full[1],
    })
}
fn verify(case: &BenchCaseResult) -> Result<()> {
    for v in &case.variants {
        if v.actual != case.expected {
            return Err(MaError::new(format!(
                "{} 预期 {}，实际 {}",
                label(case.name, v.naming, v.style),
                case.expected,
                v.actual
            )));
        }
    }
    Ok(())
}

pub fn run_all_benchmarks() -> Result<Vec<BenchCaseResult>> {
    let mut results = vec![];
    for case in cases::all() {
        let mut variants = vec![];
        for (naming, style) in MATRIX {
            let v = run_variant(&case, naming, style)
                .map_err(|e| MaError::new(format!("{} {e}", label(case.name, naming, style))))?;
            variants.push(v);
        }
        let expected = Value::Array(case.programs.into_iter().map(|p| p.expected).collect());
        let result = BenchCaseResult {
            name: case.name,
            expected,
            variants: variants.try_into().unwrap(),
        };
        verify(&result)?;
        results.push(result);
    }
    Ok(results)
}

#[cfg(test)]
mod tests;
