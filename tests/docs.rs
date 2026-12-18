//! Each Ma block in the public guides is an independent source file.
use ma::{compile_checked, loader::load_single_source, typecheck::typecheck_program};

const README: &str = include_str!("../README.md");
const README_EN: &str = include_str!("../README.en.md");

#[test]
fn handbook_programs_compile_as_displayed() {
    for (file, doc) in [
        ("README.md", README),
        ("README.en.md", README_EN),
        ("SKILL.md", include_str!("../skills/ma-lang/SKILL.md")),
        ("tutorial.md", include_str!("../docs/tutorial.md")),
        ("stdlib.md", include_str!("../docs/stdlib.md")),
        ("advanced.md", include_str!("../docs/advanced.md")),
        ("language.md", include_str!("../docs/language.md")),
        ("cli.md", include_str!("../docs/cli.md")),
        ("recipes.md", include_str!("../docs/recipes.md")),
        ("algorithms.md", include_str!("../docs/algorithms.md")),
    ] {
        for block in doc.split("```ma\n").skip(1) {
            let (source, _) = block.split_once("\n```").expect("unclosed Ma block");
            let result = load_single_source(source, file)
                .and_then(|program| typecheck_program(&program))
                .and_then(|typed| compile_checked(&typed, false));
            if let Err(error) = result {
                panic!("{file}\n{source}\n{error}");
            }
        }
    }
}

#[cfg(feature = "agent-tools")]
#[test]
fn readme_tokens() {
    use ma::bench::{count_tokens_cl100k, count_tokens_o200k};
    use serde_json::{json, Value};

    let snippet = |language: &str| {
        let fence = format!("```{language}\n");
        let [zh, en] = [README, README_EN].map(|doc| {
            let (_, rest) = doc.split_once(&fence).expect("missing README example");
            rest.split_once("\n```").expect("unclosed README example").0
        });
        assert_eq!(zh, en, "{language} examples differ");
        zh
    };
    let (ma, python, js) = (snippet("ma"), snippet("python"), snippet("js"));
    let cases = json!([
        [],
        [7, 7],
        [2, 1, 2],
        [4, 2, 4, 3, 2, 4, 1],
        [9, -1, 5, 0, -1, 0]
    ]);
    // Compare both the return values and the input after each call.
    let expected = json!({"results": [[], [7], [2, 1], [4, 2, 3], [-1, 0, 9]], "inputs": cases});
    let program = load_single_source(ma, "README.md").unwrap();
    let (module, _) = compile_checked(&typecheck_program(&program).unwrap(), false).unwrap();
    for (src, entry) in [(module.as_str(), "前三"), (js, "top3")] {
        let output = ma::run_js_with_node(&format!(
            "{src}
             const inputs = {cases}
             const results = inputs.map(nums => {entry}(nums))
             console.log(JSON.stringify({{results, inputs}}))"
        ))
        .unwrap();
        assert_eq!(serde_json::from_str::<Value>(&output).unwrap(), expected);
    }
    let driver = format!(
        "{python}\n\
         import json, sys\n\
         inputs = json.loads(sys.argv[1])\n\
         results = [top3(nums) for nums in inputs]\n\
         print(json.dumps(dict(results=results, inputs=inputs)))"
    );
    let output = std::process::Command::new("python3")
        .args(["-c", &driver])
        .arg(cases.to_string())
        .output()
        .expect("README comparison requires Python 3");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        expected
    );

    for (zh, en, source) in [
        ("码", "Ma", ma),
        ("Python", "Python", python),
        ("JavaScript", "JavaScript", js),
    ] {
        let counts = format!(
            "| {} | {} |",
            count_tokens_o200k(source),
            count_tokens_cl100k(source)
        );
        println!("| {zh} {counts}");
        for (doc, name) in [(README, zh), (README_EN, en)] {
            let row = format!("| {name} {counts}");
            assert!(doc.lines().any(|line| line == row), "expected {row}");
        }
    }
}

#[cfg(feature = "agent-tools")]
#[test]
fn prompt_commands_match_documented_costs() {
    use ma::{
        bench::{count_tokens_cl100k, count_tokens_o200k},
        prompt::ALL,
    };
    let guide = include_str!("../docs/agents.md");
    let rows: Vec<_> = guide
        .lines()
        .filter(|line| line.starts_with("| `ma prompt"))
        .collect();
    assert_eq!(rows.len(), ALL.len());
    for (card, row) in ALL.into_iter().zip(rows) {
        let command = row.split('`').nth(1).unwrap();
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_ma"))
            .args(command.split_whitespace().skip(1))
            .output()
            .unwrap();
        assert!(output.status.success(), "{command}");
        let body = String::from_utf8(output.stdout).unwrap();
        assert_eq!(body.trim_end(), ma::prompt::text(card));
        let counts = format!(
            "| {} | {} |",
            count_tokens_o200k(&body),
            count_tokens_cl100k(&body)
        );
        assert!(row.ends_with(&counts), "{row} expected {counts}");
    }
}
