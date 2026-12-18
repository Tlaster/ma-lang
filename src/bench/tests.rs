use super::report::{cost, format_generation};
use super::*;
use crate::prompt::{text, Card, ALL};

#[test]
fn algorithm_examples_match_the_guide_and_token_counts() {
    let guide = fs::read_to_string("docs/algorithms.md").unwrap();
    for name in ["文本", "算术"] {
        let src = fs::read_to_string(format!("examples/算法/{name}.码")).unwrap();
        for f in src.trim().split("\n\n") {
            assert!(guide.contains(f), "示例与经典算法文档不符\n{f}");
        }
    }
    let functions: Vec<_> = guide
        .split("```ma\n")
        .skip(1)
        .map(|s| s.split_once("\n```").unwrap().0)
        .filter(|s| s.starts_with("立公约数受"))
        .collect();
    assert_eq!(functions.len(), 3);
    let gcd = cases::all()
        .into_iter()
        .flat_map(|case| case.programs)
        .find(|program| program.en.0 == "gcd")
        .unwrap();
    for (src, counts) in functions.into_iter().zip([(36, 49), (30, 40), (26, 34)]) {
        let compact = render(src, "公约数.码", Style::Compact).unwrap();
        assert_eq!(
            execute(&compact, "公约数", &gcd.args, false).unwrap(),
            gcd.expected
        );
        assert_eq!(
            (count_tokens_o200k(&compact), count_tokens_cl100k(&compact)),
            counts
        );
    }
}

fn examples() -> [Vec<String>; 2] {
    let mut pairs = [Vec::new(), Vec::new()];
    let book = include_str!("../../docs/recipes.md");
    for chapter in book.split("\n## ").skip(1) {
        let mut blocks = chapter.split("```ma\n").skip(1);
        for group in &mut pairs {
            let src = blocks.next().unwrap().split_once("\n```").unwrap().0;
            group.push(render(src, "例题.码", Style::Compact).unwrap());
        }
        assert!(blocks.next().is_none());
    }
    assert_eq!(pairs[0].len(), ZH.len());
    pairs
}

const ZH: [&str; 8] = ["斐", "算薪", "实薪", "公约", "热榜", "词频", "标签", "结算"];
const EN: [&str; 8] = [
    "fib", "pay", "net", "gcd", "top", "words", "tags", "checkout",
];

fn execute_example(i: usize, src: &str, entry: &str) {
    let (args,expected)=[
        (json!([[10]]),json!([55])),
        (json!([[4750,251,1]]),json!([4801])),
        (json!([[8000]]),json!([7500])),
        (json!([[48,18],[17,0]]),json!([6,17])),
        (json!([[[{"active":true,"age":18,"score":2,"name":"甲"},{"active":true,"age":18,"score":2,"name":"乙"}]]]),json!([["甲","乙"]])),
        (json!([["10  2 2 10"]]),json!([["10","2"]])),
        (json!([[",a,b,a,,,c,"]]),json!(["a|b|c"])),
        (json!([[[{"price":3,"qty":2,"active":true}],1]]),json!([7]))
    ][i].clone();
    if i == 4 {
        for s in ["active", "age", "score", "name"] {
            assert!(src.contains(s));
        }
    }
    if i == 7 {
        for s in ["price", "qty", "active"] {
            assert!(src.contains(s));
        }
    }
    assert_eq!(
        execute(src, entry, &args, false).unwrap(),
        expected,
        "{src}"
    );
}

#[test]
fn bilingual_recipes() {
    let cells = [
        [(32, 37), (29, 34), (35, 41), (32, 38)],
        [(35, 46), (29, 33), (39, 49), (33, 36)],
        [(40, 51), (38, 45), (44, 53), (42, 47)],
        [(35, 48), (33, 36), (46, 60), (41, 44)],
        [(28, 38), (27, 33), (33, 44), (32, 39)],
        [(31, 38), (30, 35), (40, 48), (39, 45)],
        [(22, 27), (22, 25), (28, 36), (28, 34)],
        [(39, 44), (34, 39), (45, 49), (40, 44)],
    ];
    let versions = examples();
    let mut totals = [(0, 0); 4];
    for (i, row) in cells.iter().enumerate() {
        for (j, (naming, style)) in MATRIX.into_iter().enumerate() {
            let (sources, names) = match naming {
                Naming::Chinese => (&versions[0], ZH),
                Naming::English => (&versions[1], EN),
            };
            let src = render(&sources[i], "example.ma", style).unwrap();
            execute_example(i, &src, names[i]);
            let pair = (count_tokens_o200k(&src), count_tokens_cl100k(&src));
            assert_eq!(pair, row[j], "{src}");
            totals[j].0 += pair.0;
            totals[j].1 += pair.1;
        }
        println!("例题 {} / {} {row:?}", ZH[i], EN[i]);
    }
    assert_eq!(totals, [(262, 329), (242, 280), (310, 380), (287, 327)]);
    assert_eq!(
        format!("{:.1}%", 100. * savings(totals[1].0, totals[0].0)),
        "7.6%"
    );
    assert_eq!(
        format!("{:.1}%", 100. * savings(totals[1].1, totals[0].1)),
        "14.9%"
    );
}
#[test]
fn mixed_names() {
    let mut total = (0, 0);
    for (i, english) in examples()[1].iter().enumerate() {
        let mut src = english.replacen(&format!("立{}受", EN[i]), &format!("立{}受", ZH[i]), 1);
        if i == 0 {
            src = src.replace("求fib以", "求斐以");
        }
        if i == 7 {
            src =
                src.replacen("立subtotal受", "立小计受", 1)
                    .replacen("求subtotal以", "求小计以", 1);
        }
        execute_example(i, &src, ZH[i]);
        total.0 += count_tokens_o200k(&src);
        total.1 += count_tokens_cl100k(&src);
    }
    assert_eq!(total, (252, 301));
}
#[test]
fn real_vocabulary_counts() {
    let counts = |s: &str| (count_tokens_o200k(s), count_tokens_cl100k(s));
    assert_eq!(counts("大于"), (2, 2));
    assert_eq!(counts("年龄"), (1, 3));
    assert_eq!(counts("列1与2与3与4与5与6"), (12, 12));
    assert_eq!(counts("1至6"), (3, 3));
    let expected = [(225, 282), (154, 194), (163, 206), (178, 223), (137, 158)];
    for (card, pair) in ALL.into_iter().zip(expected) {
        let measured = counts(text(card));
        assert_eq!(measured, pair, "{card:?}");
        assert!(measured.0 <= 350 && measured.1 <= 350);
    }
}
#[test]
fn five_groups_with_four_variants() {
    let results = run_all_benchmarks().unwrap();
    assert_eq!(results.len(), 5);
    for case in &results {
        for variant in &case.variants {
            assert_eq!(variant.actual, case.expected, "{}", case.name);
            for counts in [&variant.o200k, &variant.cl100k] {
                assert!(counts.ma > 0 && counts.python > 0 && counts.typescript > 0);
            }
        }
    }
    let report = format_benchmark_report(&results);
    for label in [
        "o200k_base",
        "cl100k_base",
        "Python",
        "TypeScript",
        "中文命名",
        "英文命名",
        "fmt",
        "compact",
        "语法卡",
        "未测",
    ] {
        assert!(report.contains(label), "{label}");
    }
}

#[test]
fn overhead_and_failed_attempts() {
    assert_eq!(savings(125, 100), -0.25);
    assert_eq!(savings(100, 100), 0.0);
    assert_eq!(break_even(112.0, 36.0), Some(4));
    assert_eq!(break_even(11.2, 36.0), Some(1));
    assert_eq!(break_even(0.0, 36.0), Some(1));
    assert_eq!(break_even(112.0, 0.0), None);
    assert_eq!(break_even(112.0, -1.0), None);
    let runs = [
        Trial {
            attempts: 2,
            passed: false,
            input: 200,
            output: 100,
        },
        Trial {
            attempts: 1,
            passed: true,
            input: 100,
            output: 50,
        },
        Trial {
            attempts: 2,
            passed: true,
            input: 300,
            output: 150,
        },
    ];
    let summary = generation_summary(&runs).unwrap();
    assert_eq!(summary.first_pass, 1.0 / 3.0);
    assert_eq!(summary.final_pass, 2.0 / 3.0);
    assert_eq!(summary.tokens_per_success, Some(450.0));
    assert!(generation_summary(&runs[..1])
        .unwrap()
        .tokens_per_success
        .is_none());
    assert!(generation_summary(&[]).is_none());
}

#[test]
fn variant_matrix() {
    for result in run_all_benchmarks().unwrap() {
        for key in MATRIX {
            assert_eq!(
                result
                    .variants
                    .iter()
                    .filter(|v| (v.naming, v.style) == key)
                    .count(),
                1
            )
        }
    }
}
#[test]
fn benchmark_mismatch() {
    let mut result = sample("注入错误", 10, 20);
    verify(&result).unwrap();
    result.variants[3].actual = json!(["错"]);
    let msg = verify(&result).unwrap_err().to_string();
    for label in ["注入错误", "英文命名", "fmt"] {
        assert!(msg.contains(label), "{msg}");
    }
}
fn sample(name: &'static str, ma: usize, reference: usize) -> BenchCaseResult {
    let counts = TokenCounts {
        ma,
        python: reference,
        typescript: ma,
    };
    BenchCaseResult {
        name,
        expected: json!([42]),
        variants: MATRIX.map(|(naming, style)| VariantResult {
            naming,
            style,
            actual: json!([42]),
            o200k: counts,
            cl100k: counts,
            stats: SourceStats::default(),
        }),
    }
}
#[test]
fn report_totals() {
    let mut x = sample("短", 10, 20);
    let mut y = sample("长", 90, 100);
    x.variants[3].o200k.ma = 21;
    y.variants[3].o200k.ma = 100;
    let report = format_benchmark_report(&[x, y]);
    for label in ["100/120/100", "16.7%", "0.0%", "-0.8%", "无回本点"] {
        assert!(report.contains(label), "{label}");
    }
    assert_eq!(report.matches("100/120/100").count(), 7);
    assert!(format_generation(Some(GenerationSummary {
        first_pass: 0.,
        final_pass: 0.,
        tokens_per_success: None
    }))
    .contains("无成功任务"));
}
#[test]
fn card_costs() {
    let mut output = [0, 0];
    for src in &examples()[0][4..] {
        output[0] += count_tokens_o200k(src);
        output[1] += count_tokens_cl100k(src);
    }
    assert_eq!(output, [120, 147]);
    let en = &examples()[1][4..];
    assert_eq!(en.iter().map(|s| count_tokens_o200k(s)).sum::<usize>(), 113);
    assert_eq!(
        en.iter().map(|s| count_tokens_cl100k(s)).sum::<usize>(),
        132
    );
    for (src, card, sum) in [
        (output[0], count_tokens_o200k(text(Card::Collections)), 283),
        (output[1], count_tokens_cl100k(text(Card::Collections)), 353),
    ] {
        assert_eq!(cost(src, card, 1, false, 1.).raw, sum);
        assert_eq!(cost(src, card, 2, true, 1.).raw, 2 * sum);
        let discounted = cost(src, card, 2, false, 0.1);
        assert_eq!(discounted.raw, 2 * src + card);
        assert_eq!(discounted.weighted, 2. * src as f64 + 0.1 * card as f64);
    }
}
#[test]
fn preserve_interior_whitespace() {
    for count in [count_tokens_o200k, count_tokens_cl100k] {
        assert_eq!(count("甲\r\n  乙\r\n"), count("甲\n  乙"));
        assert_ne!(count("甲\n\n"), count("甲\n"));
    }
}
