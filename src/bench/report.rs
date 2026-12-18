use super::*;
use crate::prompt::{text, ALL};
use std::fmt::{self, Write};

impl fmt::Display for TokenCounts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}/{}", self.ma, self.python, self.typescript)
    }
}
impl TokenCounts {
    fn rates(self) -> String {
        let pct = |n| {
            if n == 0 {
                "—".into()
            } else {
                format!("{:.1}%", 100. * savings(self.ma, n))
            }
        };
        format!("{} {}", pct(self.python), pct(self.typescript))
    }
}
fn proportions(p: TokenCounts, n: TokenCounts) -> String {
    let share = |a: usize, b: usize| 100. * a as f64 / b.max(1) as f64;
    format!(
        "{:.1}/{:.1}/{:.1}%",
        share(p.ma, n.ma),
        share(p.python, n.python),
        share(p.typescript, n.typescript)
    )
}

pub(super) fn format_generation(summary: Option<GenerationSummary>) -> String {
    let Some(s) = summary else {
        return "真实模型生成未测".into();
    };
    let per_success = s.tokens_per_success.map_or_else(
        || "无成功任务".into(),
        |n| format!("每个成功任务 {n:.1} Token"),
    );
    format!(
        "真实模型首次通过 {:.1}% 最终通过 {:.1}% {per_success}",
        s.first_pass * 100.,
        s.final_pass * 100.
    )
}

pub(super) struct Cost {
    pub raw: usize,
    pub weighted: f64,
}
pub(super) fn cost(src: usize, card: usize, batches: usize, repeat: bool, price: f64) -> Cost {
    let fixed = card * if repeat { batches } else { 1 };
    Cost {
        raw: src * batches + fixed,
        weighted: (src * batches) as f64 + fixed as f64 * price,
    }
}

fn scenarios(out: &mut String, total: TokenCounts, lines: usize, card: usize, name: &str) {
    for (price, scale) in [(1., "全价"), (0.1, "10%")] {
        for (repeat, frequency) in [(false, "首次"), (true, "每批")] {
            let one = cost(total.ma, card, 1, repeat, price);
            let two = cost(total.ma, card, 2, repeat, price);
            let threshold = |reference: usize| {
                let charge = card as f64 * price;
                let (fixed, recurring) = if repeat { (0., charge) } else { (charge, 0.) };
                let net = reference as f64 - total.ma as f64 - recurring;
                let point = break_even(fixed, net)
                    .map_or_else(|| "无回本点".into(), |n| format!("{n}批{}行", n * lines));
                format!("{net:+.1} {point}")
            };
            writeln!(
                out,
                "  {name}({card}) {scale} {frequency}  {}→{:.1}  {}→{:.1}  {}  {}",
                one.raw,
                one.weighted,
                two.raw,
                two.weighted,
                threshold(total.python),
                threshold(total.typescript)
            )
            .unwrap();
        }
    }
}

pub fn format_benchmark_report(results: &[BenchCaseResult]) -> String {
    let mut out = format!(
        "离线基准通过 {} 组 × 4 种组合。{}\n",
        results.len(),
        format_generation(None)
    );
    out.push_str(
        "三列按 码/Python/TypeScript 排列。节省率依次相对 Python 和 TypeScript，负值表示多用。\n",
    );
    out.push_str("源码统计含声明与共用函数，标点按 ASCII 标点数除以全部字符数计算。\n");
    for case in results {
        for v in &case.variants {
            let s = v.stats;
            writeln!(
                out,
                "{}  字符 {}  非空行 {}  标点 {}",
                label(case.name, v.naming, v.style),
                s.chars,
                s.lines,
                proportions(s.punctuation, s.chars)
            )
            .unwrap();
        }
    }
    for (i, (vocab, count)) in [
        ("o200k_base", count_tokens_o200k as fn(&str) -> usize),
        ("cl100k_base", count_tokens_cl100k),
    ]
    .into_iter()
    .enumerate()
    {
        writeln!(
            out,
            "\n{vocab}  完整 Token  节省率  |  项目已有声明和共用函数时的正文 Token  节省率"
        )
        .unwrap();
        let mut totals = [TokenCounts::default(); 4];
        for (j, (naming, style)) in MATRIX.into_iter().enumerate() {
            let mut body = TokenCounts::default();
            let mut declarations = TokenCounts::default();
            let mut shared = TokenCounts::default();
            for case in results {
                let v = &case.variants[j];
                let full = if i == 0 { v.o200k } else { v.cl100k };
                let b = v.stats.body[i];
                writeln!(
                    out,
                    "{}  {full}  {}  |  {b}  {}",
                    label(case.name, naming, style),
                    full.rates(),
                    b.rates()
                )
                .unwrap();
                totals[j] += full;
                body += b;
                declarations += v.stats.declarations[i];
                shared += v.stats.shared[i];
            }
            let t = totals[j];
            writeln!(
                out,
                "{}  {t}  {}  |  {body}  {}",
                label("合计", naming, style),
                t.rates(),
                body.rates()
            )
            .unwrap();
            writeln!(
                out,
                "  单独编码的声明 {declarations}，共用函数 {shared}。完整源码已重新分词。"
            )
            .unwrap();
        }
        for (pair, style) in totals.as_chunks::<2>().0.iter().zip(["compact", "fmt"]) {
            writeln!(
                out,
                "{style} 中文命名改为英文命名  {} → {}  节省 {:.1}%",
                pair[0].ma,
                pair[1].ma,
                100. * savings(pair[1].ma, pair[0].ma)
            )
            .unwrap();
        }
        let cards = ALL.map(|card| count(text(card)));
        let [general, core, collections, algorithm, io] = cards;
        writeln!(out,"\n{vocab} 语法卡  通用 {general}  核心 {core}  集合 {collections}  算法 {algorithm}  IO {io}").unwrap();
        out.push_str("每批生成全部完整源码一次。通用卡共享一次，领域卡按接口、算法和薪资、词频和订单各共享一张，补充查询和重试均为 0 次。\n");
        out.push_str("情景  1批原始→折算  2批原始→折算  对 Python 每批净省与回本点  对 TypeScript 每批净省与回本点\n");
        for (j, (naming, style)) in MATRIX.into_iter().enumerate() {
            let lines = results.iter().map(|c| c.variants[j].stats.lines.ma).sum();
            writeln!(
                out,
                "{} {}  源码 {} Token  {lines} 行",
                naming.label(),
                style_label(style),
                totals[j].ma
            )
            .unwrap();
            scenarios(&mut out, totals[j], lines, general, "通用");
            scenarios(
                &mut out,
                totals[j],
                lines,
                io + algorithm + collections,
                "领域",
            );
        }
    }
    out
}
