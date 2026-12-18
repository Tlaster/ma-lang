use ma::layout::{render, Style};
use std::{
    fs,
    process::{Command, Output},
};
use tempfile::tempdir;
fn ma(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ma"))
        .args(args)
        .output()
        .unwrap()
}
fn success(args: &[&str]) -> String {
    let out = ma(args);
    assert!(
        out.status.success(),
        "{args:?} {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}
fn failure(args: &[&str]) -> String {
    let out = ma(args);
    assert!(!out.status.success(), "{args:?}");
    assert!(out.stdout.is_empty());
    String::from_utf8(out.stderr).unwrap()
}

#[test]
fn only_enabled_features_appear_in_the_cli() {
    let help = success(&["--help"]);
    assert!(help.contains("码语言编译器"));
    for cmd in ["check", "compile", "run", "fmt", "compact"] {
        assert!(help.contains(cmd), "{help}");
    }
    for cmd in ["prompt", "grammar", "bench"] {
        assert_eq!(help.contains(cmd), cfg!(feature = "agent-tools"), "{help}");
    }
    assert_eq!(help.contains("build"), cfg!(feature = "native"), "{help}");
    let compile = success(&["compile", "--help"]);
    assert_eq!(compile.contains("--header"), cfg!(feature = "native"));
    assert_eq!(
        success(&["compile", "examples/追加.码", "--target", "js"]),
        success(&["compile", "examples/追加.码"])
    );
    if !cfg!(feature = "native") {
        let dir = tempdir().unwrap();
        let file = dir.path().join("导出.码");
        fs::write(&file, "出C 算(数) -> 数 为 \"calc\"\n立算受甲则甲").unwrap();
        failure(&["check", file.to_str().unwrap()]);
    }
}

#[test]
fn date_arithmetic_uses_a_local_esm_module() {
    assert_eq!(
        success(&["run", "examples/日期.码"]),
        "2024-02-29\n2024-03-01\n"
    );
}

#[test]
fn list_examples_preserve_order_and_leave_the_input_unchanged() {
    assert_eq!(success(&["run", "examples/高频.码"]), "[ 4, 2, 3 ]\n");
    assert_eq!(
        success(&["run", "examples/追加.码"]),
        "[ 1, 2 ]\n[ 1, 2, 3 ]\n"
    );
    assert_eq!(success(&["run", "examples/查重.码"]), "[ 3, 1 ]\n");
}

#[test]
fn examples_run_with_their_own_entries() {
    assert_eq!(
        success(&["run", "examples/入门"]),
        "1\n2\nFizz\n4\nBuzz\nFizzBuzz\n55\n[ '小红', '小明', '小林' ]\n"
    );
    assert_eq!(
        success(&["run", "examples/算法"]),
        "6\n5050\ntrue\nfalse\nhello 2\nworld 1\n"
    );
    assert_eq!(success(&["run", "examples/公约.码"]), "6\n");
    assert_eq!(success(&["run", "examples/你好.码"]), "你好，世界！\n");
    assert_eq!(success(&["run", "examples/平方和.码"]), "56\n");
    assert_eq!(
        success(&["run", "examples/区间.码"]),
        "120\n[ 1, 3, 5, 7, 9 ]\n3\n2\n1\n"
    );
    assert!(include_str!("../docs/algorithms.md").contains(include_str!("../examples/平方和.码")));
    let (function, _) = include_str!("../examples/高频.码")
        .split_once("\n\n")
        .unwrap();
    assert!(include_str!("../README.md").contains(function));
}

#[cfg(feature = "native")]
#[test]
fn native_examples_can_be_checked_alongside_the_other_examples() {
    success(&["check", "--all", "examples"]);
    assert!(failure(&["run", "examples"]).contains("--entry"));
    assert_eq!(success(&["run", "examples", "--entry", "公约.码"]), "6\n");
    for name in ["read-u64", "stream-sum", "byte-swap"] {
        let path = format!("examples/native/{name}");
        let err = failure(&["run", &path, "--", "a", "b"]);
        assert!(err.contains(&format!("用法 {name} [文件]")), "{err}");
    }
}

#[test]
fn tail_transfers_are_visible_in_mir_and_keep_the_module_on_stdout() {
    let output = ma(&["compile", "examples/算法/算术.码", "--dump-mir"]);
    let mir = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{mir}");
    assert_eq!(mir.matches(" recur ").count(), 2, "{mir}");
    let module = String::from_utf8(output.stdout).unwrap();
    assert!(module.contains("export function 整数和("));
    assert_eq!(module.matches("continue $tail;").count(), 2);
    for line in module.split("continue $tail;").skip(1) {
        assert!(
            line.trim_start().starts_with('}'),
            "dead code after tail transfer: {line}"
        );
    }
}

#[cfg(feature = "agent-tools")]
#[test]
fn card_selection() {
    use ma::prompt::{text, ALL};
    let flags = ["--core", "--collections", "--algorithm", "--io"];
    for (i, c) in ALL.into_iter().enumerate() {
        let mut args = vec!["prompt"];
        if i > 0 {
            args.push(flags[i - 1])
        }
        assert_eq!(success(&args), format!("{}\n", text(c)));
    }
    for (i, a) in flags.iter().enumerate() {
        for b in &flags[i + 1..] {
            failure(&["prompt", a, b]);
        }
    }
}
#[test]
fn layout_stdout() {
    let tmp = tempdir().unwrap();
    for (name, src) in [
        ("a.ma", "立foo受n\r\n\t加1\r\n也\r\n"),
        ("中文.码", "立值受数\n注 一个   注释\n数\n也"),
    ] {
        let path = tmp.path().join(name);
        fs::write(&path, src).unwrap();
        for (cmd, style) in [("fmt", Style::Pretty), ("compact", Style::Compact)] {
            assert_eq!(
                success(&[cmd, path.to_str().unwrap()]),
                render(src, name, style).unwrap()
            );
            assert_eq!(fs::read_to_string(&path).unwrap(), src);
        }
    }
}

#[test]
fn layout_failure() {
    let tmp = tempdir().unwrap();
    let dir = tmp.path().to_str().unwrap();
    let path = tmp.path().join("错.ma");
    let name = path.to_str().unwrap();
    for cmd in ["fmt", "compact"] {
        assert!(failure(&[cmd, dir]).contains(dir));
        for (src, pos) in [
            ("  立值受数\n加1", ":1:3"),
            ("立例\n\t列求合以列1与2\n也", ":2:8"),
        ] {
            fs::write(&path, src).unwrap();
            let err = failure(&[cmd, name]);
            assert!(err.contains(&format!("{name}{pos}")), "{err}");
            assert_eq!(fs::read_to_string(&path).unwrap(), src);
        }
    }
}

#[test]
fn equivalent_scripts() {
    let tmp = tempdir().unwrap();
    let path = tmp.path().join("公约.码");
    let name = path.to_str().unwrap();
    let src = "立公约受a与b\n复b不等0\n\ta余b乃r\nb乃a\nr乃b\n也\na\n也\n印求公约以48与18";
    fs::write(&path, src).unwrap();
    for s in [
        src.into(),
        success(&["compact", name]),
        success(&["fmt", name]),
    ] {
        fs::write(&path, s).unwrap();
        success(&["check", name]);
        assert_eq!(success(&["run", name]), "6\n");
    }
}

#[cfg(feature = "agent-tools")]
#[test]
fn bench_status() {
    let report = success(&["bench"]);
    for needle in [
        "API 热榜",
        "递归与循环",
        "分段算薪",
        "文本词频",
        "订单结算",
        "中文命名 compact",
        "中文命名 fmt",
        "英文命名 compact",
        "英文命名 fmt",
        "o200k_base",
        "cl100k_base",
        "未测",
    ] {
        assert!(report.contains(needle), "{needle}");
    }
}
#[test]
fn library_and_explicit_entry() {
    let tmp = tempdir().unwrap();
    let dir = tmp.path().to_str().unwrap();
    fs::write(
        tmp.path().join("库.码"),
        "立双倍受n则乘2\n立数据受url\n索url\n定文\n也",
    )
    .unwrap();
    success(&["check", dir]);
    assert!(failure(&["run", dir]).contains("入口"));
    let lib = success(&["compile", dir]);
    assert!(lib.contains("export function 双倍(") && lib.contains("export async function 数据("));
    assert!(!lib.contains("node:fs"));
    fs::write(tmp.path().join("other.ma"), "印1").unwrap();
    fs::write(tmp.path().join("test.ma"), "印求双倍以21").unwrap();
    assert!(failure(&["run", dir]).contains("--entry"));
    fs::write(tmp.path().join("main.ma"), "印0").unwrap();
    assert_eq!(success(&["run", dir, "--entry", "test.ma"]), "42\n");
    let path = tmp.path().join("out.mjs");
    let out = ma(&[
        "compile",
        dir,
        "--entry",
        "test.ma",
        "-o",
        path.to_str().unwrap(),
        "--dump-mir",
    ]);
    assert!(out.status.success() && out.stdout.is_empty());
    let mir = String::from_utf8(out.stderr).unwrap();
    for msg in ["fn 双倍", "async=false", "Move"] {
        assert!(mir.contains(msg), "{mir}");
    }
    let node = Command::new("node").arg(path).output().unwrap();
    assert!(node.status.success());
    assert_eq!(node.stdout, b"42\n");
}
#[test]
fn diagnostics_keep_output_clean() {
    let tmp = tempdir().unwrap();
    let p = tmp.path().join("例.码");
    let name = p.to_str().unwrap();
    fs::write(&p, "立扣受数\n若大于3则减1\n也\n印求扣以5").unwrap();
    let out = ma(&["run", name]);
    assert!(out.status.success());
    assert_eq!(out.stdout, b"5\n");
    assert!(String::from_utf8_lossy(&out.stderr).contains("否其"));
    fs::write(&p, "印1加\"3\"").unwrap();
    for cmd in ["check", "compile", "run"] {
        assert!(failure(&[cmd, name]).contains(&format!("{name}:1:1")));
    }
}

#[test]
fn compile_refuses_to_overwrite_a_source() {
    let tmp = tempdir().unwrap();
    let dir = tmp.path().to_str().unwrap();
    let file = tmp.path().join("main.ma");
    let name = file.to_str().unwrap();
    let original = "印42";
    fs::write(&file, original).unwrap();
    let alias = tmp.path().join("alias.mjs");
    fs::hard_link(&file, &alias).unwrap();
    for input in [name, dir] {
        for output in [name, alias.to_str().unwrap()] {
            assert!(failure(&["compile", input, "-o", output]).contains("源文件"));
            assert_eq!(fs::read_to_string(&file).unwrap(), original);
        }
    }
}

#[cfg(unix)]
#[test]
fn compile_refuses_source_symlinks() {
    let tmp = tempdir().unwrap();
    let src = tmp.path().join("主.码");
    fs::write(&src, "印1").unwrap();
    let link = tmp.path().join("out.mjs");
    std::os::unix::fs::symlink(&src, &link).unwrap();
    failure(&[
        "compile",
        tmp.path().to_str().unwrap(),
        "-o",
        link.to_str().unwrap(),
    ]);
    assert_eq!(fs::read_to_string(src).unwrap(), "印1");
}

#[cfg(feature = "agent-tools")]
#[test]
fn native_cards_teach_complete_compilable_functions() {
    use ma::bench::{count_tokens_cl100k, count_tokens_o200k};
    let dir = tempdir().unwrap();
    let file = dir.path().join("examples.ma");
    for lang in ["zh", "en"] {
        for flag in ["--core", "--algorithm", "--collections"] {
            let card = success(&["prompt", "--naming", lang, flag]);
            assert!(count_tokens_cl100k(&card) <= 350 && count_tokens_o200k(&card) <= 350);
            let examples = card
                .lines()
                .skip_while(|l| !l.starts_with('立'))
                .collect::<Vec<_>>();
            assert!(examples.iter().filter(|s| s.starts_with('立')).count() >= 2);
            if flag == "--algorithm" {
                assert!(examples.iter().any(|s| s.starts_with('复')));
                assert!(card.contains(if lang == "zh" { "乃甲" } else { "乃a" }));
            }
            if flag == "--collections" {
                for op in ["筛", "映", "遍"] {
                    assert!(examples.iter().any(|s| s.starts_with(op)));
                }
            }
            fs::write(&file, examples.join("\n")).unwrap();
            success(&["check", file.to_str().unwrap()]);
        }
        failure(&["prompt", "--io", "--naming", lang]);
    }
}

#[cfg(feature = "agent-tools")]
#[test]
fn typed_grammar_checks_the_public_signature() {
    let fixed = [
        "grammar",
        "立f受rows与limit",
        "--naming",
        "en",
        "--max-steps",
        "8",
    ];
    let grammar = |args: &[&str]| {
        let mut cmd = fixed.to_vec();
        cmd.extend_from_slice(args);
        ma(&cmd)
    };
    let valid = grammar(&[
        "--param",
        "列{rank:数,id:文}",
        "--param",
        "数",
        "--returns",
        "列文",
    ]);
    assert!(
        valid.status.success(),
        "{}",
        String::from_utf8_lossy(&valid.stderr)
    );
    let g = String::from_utf8(valid.stdout).unwrap();
    assert!(g.starts_with("root ::= \"立f受rows与limit\""));
    assert!(g.contains("rank") && g.contains("id"));
    for params in [
        vec!["--param", "数", "--returns", "数"],
        vec!["--param", "数", "--param", "数"],
        vec![
            "--param",
            "列{a:数,a:布尔}",
            "--param",
            "数",
            "--returns",
            "数",
        ],
        vec!["--param", "列{a:数}", "--param", "数", "--returns", "未知"],
        vec![
            "--param",
            "列{a\nroot:数}",
            "--param",
            "数",
            "--returns",
            "数",
        ],
        vec![
            "--param",
            "文",
            "--param",
            "数",
            "--returns",
            "文",
            "--field",
            "extra",
        ],
    ] {
        let result = grammar(&params);
        assert!(
            !result.status.success() && result.stdout.is_empty(),
            "{params:?}"
        );
    }
}

#[cfg(feature = "agent-tools")]
#[test]
fn grammar_fixes_signature_and_lexical_scope() {
    let en = success(&["grammar", "立mix受a与x", "--naming", "en", "--field", "id"]);
    assert!(en.starts_with("root ::= \"立mix受a与x\" \"\\n\" block0 \"也\""));
    assert!(en.contains("var0 ::= \"a\" | \"x\"\n"));
    assert!(en.contains("var1 ::= \"a\" | \"x\" | \"b\"\n"));
    assert!(en.contains("\"得\" \"b\" \"\\n\" block1"));
    assert!(en
        .lines()
        .find(|l| l.starts_with("field ::="))
        .unwrap()
        .contains("\"id\""));
    assert!(en.contains("\"至少\"") && !en.contains("大于等于"));
    let zh = success(&["grammar", "立比较受甲与数", "--naming", "zh"]);
    assert!(zh.contains("var1 ::= \"甲\" | \"数\" | \"乙\"\n"));
    assert!(!zh.contains("\"id\""));
}

#[cfg(feature = "agent-tools")]
#[test]
fn grammars_support_stepped_ranges_and_numeric_loops() {
    for result in [None, Some("数"), Some("列数")] {
        let mut args = vec!["grammar", "立例受n", "--naming", "en"];
        if let Some(ty) = result {
            args.extend(["--param", "数", "--returns", ty]);
        }
        let grammar = success(&args);
        assert!(grammar
            .lines()
            .any(|s| s.contains("\"至\"") && s.contains("\"步\"")));
        if result != Some("列数") {
            assert!(grammar.contains("\"遍\""));
        }
    }
}

#[cfg(feature = "agent-tools")]
#[test]
fn grammar_rejects_injected_or_ambiguous_headers() {
    let error = failure(&["grammar", "立错受注释", "--naming", "zh"]);
    assert!(error.contains("普通参数"), "{error}");
    for header in [
        "",
        "立算",
        "立算受x与x",
        "立算受x则x",
        "立算受x\n0\n也",
        "立算受若",
        "立算受x\nroot ::= \"hi\"",
    ] {
        failure(&["grammar", header, "--naming", "en"]);
    }
    for field in ["", "之名", "x\nroot ::= \"hi\"", "a.b"] {
        failure(&["grammar", "立读值受表", "--naming", "zh", "--field", field]);
    }
}

#[cfg(feature = "agent-tools")]
#[test]
fn grammar_can_limit_steps_without_leaking_scope() {
    let grammar = success(&["grammar", "立f受x", "--naming", "en", "--max-steps", "2"]);
    assert!(grammar.contains("block0 ::= block0-2\n"));
    assert!(grammar.contains("again0-1 ::= \"\\n\"\n"));
    assert!(grammar.contains("again1-2 ::= \"\\n\" block1-1?"));
    assert!(grammar.contains("\"乃\" \"a\" again1-2"));
    assert!(grammar.contains("\"得\" \"a\" \"\\n\" block1 \"也\" again0-2"));
    for bad in ["0", "33"] {
        failure(&["grammar", "立f受x", "--naming", "en", "--max-steps", bad]);
    }
}

#[cfg(feature = "agent-tools")]
#[test]
fn grammar_escapes_arithmetic_words_in_recursive_calls() {
    let grammar = success(&["grammar", "立相加受甲与乙", "--naming", "zh"]);
    assert!(grammar.contains("\"求「相加」以\" expr0 \"与\" expr0"));
    let single = success(&["grammar", "立计受求", "--naming", "zh"]);
    assert!(!single.contains("\"求计以\""));
}

#[test]
fn run_forwards_binary_input_arguments_output_and_status_to_node() {
    use std::io::Write;
    use std::process::Stdio;
    let t = tempdir().unwrap();
    let d = t.path();
    fs::write(
        d.join("echo.mjs"),
        "export function echo(s) { console.error(s); return 23 }",
    )
    .unwrap();
    fs::write(
        d.join("主.码"),
        r#"印求参数个数
求读字节以"-"乃册
求写字节以"-"与册
求外以"./echo.mjs"与"echo"与求参数以0
定数
求退出以其"#,
    )
    .unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_ma"))
        .current_dir(d)
        .args(["run", "主.码", "--", "--算 账"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&[0, 255, 128])
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(
        out.status.code(),
        Some(23),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.stdout, b"1\n\x00\xff\x80");
    assert_eq!(out.stderr, "--算 账\n".as_bytes());
}

#[test]
fn byte_swap_handles_backpressure_on_both_ends_of_a_pipe() {
    use std::{io::Write, process::Stdio, thread, time::Duration};
    let input: Vec<u8> = (0..1024 * 1024 + 8).map(|i| i as u8).collect();
    let mut child = Command::new(env!("CARGO_BIN_EXE_ma"))
        .args(["run", "examples/native/byte-swap"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut writer = child.stdin.take().unwrap();
    let sending = thread::spawn(move || {
        for part in input.chunks(1021) {
            writer.write_all(part)?;
            thread::sleep(Duration::from_micros(100));
        }
        std::io::Result::Ok(input)
    });
    thread::sleep(Duration::from_millis(150));
    let out = child.wait_with_output().unwrap();
    let sent = sending.join().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let mut expected = sent.unwrap();
    for word in expected.chunks_mut(8) {
        word.reverse();
    }
    assert_eq!(out.stdout.len(), expected.len());
    assert!(out.stdout == expected);
}
