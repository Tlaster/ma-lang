//! Exercise the CLI and a separately compiled C client, including the final link.
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tempfile::tempdir;

#[path = "native/bytes.rs"]
mod bytes;
#[path = "native/numbers.rs"]
mod numbers;

fn native_example(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("examples/native")
        .join(name)
}

fn ma(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ma"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap()
}
fn success(out: Output) -> String {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}
fn cc(dir: &Path, args: &[&str]) -> Output {
    let mut cc = Command::new("cc");
    cc.current_dir(dir)
        .args(["-std=c11", "-pedantic-errors"])
        .args(args);
    if cfg!(target_os = "linux") && !args.contains(&"-c") && !args.contains(&"-lm") {
        cc.arg("-lm");
    }
    cc.output().unwrap()
}
const SOURCE: &str = include_str!("../examples/native/temperature/temperature.码");
fn fixture(dir: &Path) {
    fs::create_dir(dir.join("include")).unwrap();
    fs::write(
        dir.join("include/calibration.h"),
        include_str!("../examples/native/temperature/include/calibration.h"),
    )
    .unwrap();
    fs::write(dir.join("temperature.码"), SOURCE).unwrap();
}
#[test]
fn scalar_archive_calls_external_host() {
    let tmp = tempdir().unwrap();
    let dir = tmp.path();
    fixture(dir);
    success(ma(
        dir,
        &[
            "build",
            "temperature.码",
            "--kind",
            "staticlib",
            "--include",
            "include",
        ],
    ));
    fs::write(
        dir.join("client.c"),
        include_str!("../examples/native/temperature/client.c"),
    )
    .unwrap();
    fs::write(
        dir.join("missing.c"),
        "#include <temperature.h>\nint main(void){return ma_temperature(128) == 25 ? 0 : 1;}\n",
    )
    .unwrap();
    let args = [
        "-Iinclude",
        "-Itarget/native",
        "client.c",
        "target/native/libtemperature.a",
        "-o",
        "client",
    ];
    let missing = cc(
        dir,
        &[
            "-Itarget/native",
            "missing.c",
            "target/native/libtemperature.a",
            "-o",
            "missing",
        ],
    );
    assert!(
        !missing.status.success()
            && String::from_utf8_lossy(&missing.stderr).contains("host_calibrate")
    );
    success(cc(dir, &args));
    success(Command::new(dir.join("client")).output().unwrap());
}

fn failure(out: Output) -> String {
    assert!(
        !out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert!(out.stdout.is_empty());
    String::from_utf8(out.stderr).unwrap()
}

#[test]
fn targets_bind_before_pruning_and_check_needs_no_toolchain() {
    let t = tempdir().unwrap();
    let d = t.path();
    let decl = r#"引C 外(数) -> 数 为 "transform" 自 "absent.h""#;
    let write = |body: &str| fs::write(d.join("test.ma"), format!("{decl}\n{body}\n")).unwrap();
    write("印求外以1");
    success(ma(d, &["check", "test.ma"]));
    success(ma(d, &["check", "test.ma", "--all"]));
    let msg = failure(ma(d, &["compile", "test.ma"]));
    assert!(msg.contains("引C") && msg.contains("外"), "{msg}");
    write("立不用则求外以1\n印7");
    assert_eq!(success(ma(d, &["run", "test.ma"])), "7\n");
    write("立不用则求外以真\n印7");
    success(ma(d, &["check", "test.ma"]));
    failure(ma(d, &["check", "test.ma", "--all"]));
    write("出C 原值(数) -> 数 为 \"same\"\n立原值受x则x");
    let js = success(ma(d, &["compile", "test.ma"]));
    assert!(js.contains("export") && !js.contains("transform"));
    for cmd in ["fmt", "compact"] {
        assert!(success(ma(d, &[cmd, "test.ma"])).starts_with(decl));
    }
}

#[test]
fn source_and_object_share_exports_and_evaluation_order() {
    let t = tempdir().unwrap();
    let d = t.path();
    fs::write(
        d.join("a.ma"),
        r#"出C 算(数, 数) -> 数 为 "eval_pair"
引C 记(数) -> 数 为 "observe" 自 "hooks.h"
立减法受甲与乙则甲减乙
立算受甲与乙
  加乙乃和数
  求减法以(求记以和数)与(求记以甲)
  乘0.5
也
印999
"#,
    )
    .unwrap();
    fs::write(d.join("b.ma"), "印42\n立无关则印7\n").unwrap();
    fs::write(d.join("hooks.h"), "double observe(double);\n").unwrap();
    let out = ma(
        d,
        &[
            "compile",
            ".",
            "--target",
            "c",
            "--kind",
            "staticlib",
            "--include",
            ".",
            "--header",
            "api.h",
            "--dump-mir",
        ],
    );
    let dump = String::from_utf8_lossy(&out.stderr);
    assert!(
        dump.contains("observe")
            && dump.contains("eval_pair")
            && dump.contains("fn 算(Num, Num) -> Num")
            && dump.contains("Impure")
            && !dump.contains("无关"),
        "{dump}"
    );
    let src = success(out);
    assert!(!src.contains("main(") && !src.contains("Program {"));
    fs::write(d.join("impl.c"), src).unwrap();
    fs::write(
        d.join("client.c"),
        r#"#include "api.h"
#include "hooks.h"
#include <assert.h>
static int index_;
double observe(double n) { assert(n == (index_++ ? 2.0 : 7.0)); return n; }
int main(void){ assert(eval_pair(2.0,5.0)==2.5 && index_==2); return 0; }
"#,
    )
    .unwrap();
    let header = fs::read_to_string(d.join("api.h")).unwrap();
    assert!(
        header.contains("eval_pair")
            && !header.contains("observe")
            && !header.contains("ma_priv_fn")
    );
    success(ma(
        d,
        &[
            "build",
            ".",
            "--kind",
            "obj",
            "--include",
            ".",
            "-o",
            "pair.o",
        ],
    ));
    assert_eq!(fs::read_to_string(d.join("pair.h")).unwrap(), header);
    for file in ["impl.c", "pair.o"] {
        success(cc(d, &["-I.", "-O2", file, "client.c", "-o", "run"]));
        success(Command::new(d.join("run")).output().unwrap());
    }
}

#[test]
fn verifies_linkage_in_addition_to_c_types() {
    let t = tempdir().unwrap();
    let d = t.path();
    fixture(d);
    for declaration in [
        "double host_calibrate();",
        "double host_calibrate(double, ...);",
        "int host_calibrate(double);",
        "double host_calibrate(int);",
        "#define host_calibrate(x) (x)",
        "double host_calibrate(double);\n#define host_calibrate(x) (x)",
        "static inline double host_calibrate(double n){return n+100;}",
        "double host_calibrate(double) __asm__(\"old_calibrate\");",
        "double host_calibrate(double n){return n+100;}",
        "",
    ] {
        fs::write(d.join("include/calibration.h"), format!("{declaration}\n")).unwrap();
        let msg = failure(ma(
            d,
            &[
                "compile",
                "temperature.码",
                "--target",
                "c",
                "--include",
                "include",
            ],
        ));
        assert!(
            msg.contains("host_calibrate") && msg.contains("temperature.码:1:"),
            "{declaration:?} {msg}"
        );
    }
    failure(ma(d, &["build", "temperature.码", "--include", "include"]));
    assert!(!d.join("target/native/libtemperature.a").exists());
}

#[test]
fn atomic_publication_handles_aliases_and_preserves_inputs() {
    let t = tempdir().unwrap();
    let d = t.path();
    fixture(d);
    let run = |main: &str, h: &str| {
        ma(
            d,
            &[
                "build",
                "temperature.码",
                "--include",
                "include",
                "-o",
                main,
                "--header",
                h,
            ],
        )
    };
    let header = d.join("include/calibration.h");
    fs::write(d.join("a.a"), "old").unwrap();
    fs::write(d.join("a.h"), "old header").unwrap();
    success(run("a.a", "a.h"));
    let good = fs::read(d.join("a.a")).unwrap();
    assert_ne!(good, b"old");
    let old_h = fs::read(d.join("a.h")).unwrap();
    failure(run("a.a", "include/calibration.h"));
    failure(run("a.a", "temperature.码"));
    failure(run("new.a", "new.a"));
    assert!(!d.join("new.a").exists());
    fs::hard_link(&header, d.join("alias.h")).unwrap();
    failure(run("new.a", "alias.h"));
    assert!(!d.join("new.a").exists());
    assert_eq!(
        fs::read(&header).unwrap(),
        fs::read(d.join("alias.h")).unwrap()
    );
    assert_eq!(fs::read(d.join("a.a")).unwrap(), good);
    assert_eq!(fs::read(d.join("a.h")).unwrap(), old_h);
    for (first, second) in [("Sample.H", "sample.h"), ("café.h", "cafe\u{301}.h")] {
        let probe = tempdir().unwrap();
        fs::write(probe.path().join(first), "test").unwrap();
        if probe.path().join(second).exists() {
            failure(run(first, second));
            assert!(!d.join(first).exists() && !d.join(second).exists());
        } else {
            success(run(first, second));
        }
    }
}

#[test]
fn diagnostics_distinguish_unsupported_code_invalid_declarations_and_cli_options() {
    let t = tempdir().unwrap();
    let d = t.path();
    let write = |s: &str| fs::write(d.join("lib.ma"), s).unwrap();
    for (s, why) in [
        ("出C 甲(数) -> 数 为 \"x\"\n立甲则1", "参数数量"),
        ("出C 甲(数) -> 数 为 \"x\"\n立甲受n则真", "Num"),
        ("出C 甲(数) -> 数 为 \"x\"\n立甲受n则印n", "原生纯库"),
        ("出C 甲(数) -> 数 为 \"main\"\n立甲受n则n", "保留"),
        ("出C 甲(数) -> 数 为 \"bad-name\"\n立甲受n则n", "C 符号"),
        ("出C 甲(T) -> T 为 \"x\"\n立甲受n则n", "具体类型"),
        (
            "出C 甲() -> 数 为 \"x\"\n立甲则1\n出C 乙() -> 数 为 \"x\"\n立乙则1",
            "重复",
        ),
        ("引C 甲() -> 数 为 \"x\" 自 \"x.h\"\n立甲则1", "重复"),
        (
            "引C 乙() -> 数 为 \"x\" 自 \"x.h\"\n出C 甲() -> 数 为 \"x\"\n立甲则1",
            "重复",
        ),
        ("出C 甲() -> 数 为 \"x\"", "找不到"),
        (
            "出C 甲(数) -> 数 为 \"f\"\n立甲受n则求外以\"./host.mjs\"与\"go\"与n",
            "异步",
        ),
    ] {
        write(s);
        let msg = failure(ma(d, &["compile", "lib.ma", "--target", "c"]));
        assert!(msg.contains("lib.ma:") && msg.contains(why), "{s}\n{msg}");
    }
    write("立甲则1");
    assert!(failure(ma(d, &["build", "lib.ma"])).contains("出C"));
    write("出C 甲() -> 数 为 \"test_value\"\n立甲则1");
    for args in [
        &["compile", "lib.ma", "--target", "c", "--checked-exports"][..],
        &["compile", "lib.ma", "--kind", "staticlib"],
        &["compile", "lib.ma", "--target", "c", "--entry", "lib.ma"],
        &["build", "lib.ma", "--kind", "obj", "--ar", "ar"],
    ] {
        failure(ma(d, args));
    }
}

#[test]
fn dependency_protection_covers_transitive_headers_shadowing_and_failed_tools() {
    let t = tempdir().unwrap();
    let dir = t.path();
    fixture(dir);
    let inc = dir.join("headers with spaces");
    fs::create_dir(&inc).unwrap();
    fs::write(inc.join("types.h"), "typedef double sample_t;\n").unwrap();
    fs::write(
        dir.join("include/calibration.h"),
        "#include <types.h>\nsample_t host_calibrate(sample_t);\n",
    )
    .unwrap();
    let emit = |header: &str| {
        ma(
            dir,
            &[
                "compile",
                "temperature.码",
                "--target",
                "c",
                "--include",
                "headers with spaces",
                "--include",
                "include",
                "--header",
                header,
                "-o",
                "out file.c",
            ],
        )
    };
    success(emit("out file.h"));
    let previous = fs::read(dir.join("out file.c")).unwrap();
    for header in [
        "headers with spaces/types.h",
        "include/calibration.h",
        "headers with spaces/calibration.h",
    ] {
        failure(emit(header));
        assert_eq!(fs::read(dir.join("out file.c")).unwrap(), previous);
    }
    assert!(!inc.join("calibration.h").exists());
    fs::write(dir.join("old.a"), "archive").unwrap();
    fs::write(dir.join("old.h"), "header").unwrap();
    // A tool runner can also report failed exec as a nonzero exit status.
    #[cfg(unix)]
    {
        let msg = failure(ma(
            dir,
            &[
                "build",
                "temperature.码",
                "--include",
                "include",
                "--include",
                "headers with spaces",
                "--cc",
                "/usr/bin/false",
                "-o",
                "old.a",
            ],
        ));
        assert!(
            msg.contains("/usr/bin/false") && msg.contains("C 原型检查"),
            "{msg}"
        );
        assert_eq!(fs::read(dir.join("old.a")).unwrap(), b"archive");
        assert_eq!(fs::read(dir.join("old.h")).unwrap(), b"header");
    }
    for flag in ["--cc", "--ar"] {
        let msg = failure(ma(
            dir,
            &[
                "build",
                "temperature.码",
                "-o",
                "old.a",
                "--include",
                "include",
                "--include",
                "headers with spaces",
                flag,
                "no-such-native-tool",
            ],
        ));
        assert!(msg.contains("no-such-native-tool"), "{msg}");
        assert_eq!(fs::read(dir.join("old.a")).unwrap(), b"archive");
        assert_eq!(fs::read(dir.join("old.h")).unwrap(), b"header");
    }
    fs::write(dir.join("unused.ma"), "立未用则印7").unwrap();
    fs::write(dir.join("pure.ma"), "出C 例() -> 数 为 \"pure\"\n立例则1").unwrap();
    failure(ma(
        dir,
        &[
            "compile",
            ".",
            "--target",
            "c",
            "--kind",
            "staticlib",
            "--include",
            "headers with spaces",
            "--include",
            "include",
            "--header",
            "unused.ma",
        ],
    ));
    assert_eq!(
        fs::read_to_string(dir.join("unused.ma")).unwrap(),
        "立未用则印7"
    );
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(inc.join("types.h"), dir.join("alias.h")).unwrap();
        failure(emit("alias.h"));
    }
}

#[test]
fn pure_library_has_no_imports_and_keeps_binary64_semantics() {
    let t = tempdir().unwrap();
    let dir = t.path();
    fs::write(
        dir.join("pure.ma"),
        r#"出C 半() -> 数 为 "half_value"
出C 原值(数) -> 数 为 "identity"
出C 比(数, 数) -> 数 为 "ratio"
立半则1除2
立原值受x则x
立比受甲与乙
  甲乃旧
  0乃甲
  返旧除乙
也
"#,
    )
    .unwrap();
    let src = success(ma(
        dir,
        &["compile", "pure.ma", "--target", "c", "--header", "pure.h"],
    ));
    assert!(fs::read_to_string(dir.join("pure.h"))
        .unwrap()
        .contains("half_value(void)"));
    fs::write(dir.join("pure.c"), src).unwrap();
    fs::write(
        dir.join("main.c"),
        r#"#include "pure.h"
#include <assert.h>
#include <math.h>
int main(void) {
  assert(half_value() == 0.5);
  assert(signbit(identity(-0.0)));
  assert(ratio(9.0,3.0) == 3.0);
  assert(ratio(1.0,-0.0) == -INFINITY);
  assert(isnan(ratio(0.0,0.0)));
  assert(isnan(ratio(INFINITY,INFINITY)));
  return 0;
}
"#,
    )
    .unwrap();
    success(cc(
        dir,
        &[
            "-fsanitize=float-divide-by-zero",
            "-fno-sanitize-recover=all",
            "pure.c",
            "main.c",
            "-o",
            "pure",
        ],
    ));
    success(Command::new(dir.join("pure")).output().unwrap());
}

#[test]
fn scans_the_actual_translation_unit_for_publication() {
    let t = tempdir().unwrap();
    let dir = t.path();
    fixture(dir);
    let inc = dir.join("include");
    fs::write(inc.join("calibration.h"),"#if __INCLUDE_LEVEL__ == 1\n#include \"platform.h\"\n#endif\ndouble host_calibrate(double);\n").unwrap();
    let platform = inc.join("platform.h");
    fs::write(&platform, "/* supplied platform configuration */\n").unwrap();
    let result = ma(
        dir,
        &[
            "compile",
            "temperature.码",
            "--target",
            "c",
            "--include",
            "include",
            "--header",
            "include/platform.h",
        ],
    );
    assert_eq!(
        fs::read_to_string(&platform).unwrap(),
        "/* supplied platform configuration */\n"
    );
    failure(result);
}

#[test]
fn numeric_abi_specializes_the_same_function_without_changing_legacy_exports() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    fs::write(
        d.join("increment.ma"),
        r#"出C 整型递增(数) -> 数 为 "inc_integer"
出C 浮点递增(数) -> 数 为 "inc_float"
出C 大整数() -> 数 为 "large_integer"
出C 对半() -> 数 为 "half_value"
出C 整数一() -> 数 为 "integer_one"
出C 浮点一() -> 数 为 "float_one"
立递增受值则加1
立整型递增受值则求递增以值
立浮点递增受值则求递增以值
立大整数则9007199254740993
立对半则1除2
立一则1
立整数一则求一
立浮点一则求一
"#,
    )
    .unwrap();
    let contract = r#"#include <stdint.h>
int32_t inc_integer(uint64_t, uint64_t *);
double inc_float(double);
int32_t large_integer(uint64_t *);
double half_value(void);
int32_t integer_one(uint64_t *);
double float_one(void);
"#;
    fs::write(d.join("contract.h"), contract).unwrap();
    success(ma(d, &["build", "increment.ma", "-o", "legacy.a"]));
    assert!(fs::read_to_string(d.join("legacy.h"))
        .unwrap()
        .contains("double inc_integer(double);"));
    let out = ma(
        d,
        &[
            "build",
            "increment.ma",
            "--abi-header",
            "contract.h",
            "--dump-mir",
            "-o",
            "increment.a",
        ],
    );
    let dump = String::from_utf8_lossy(&out.stderr).into_owned();
    success(out);
    assert!(
        dump.contains("递增") && dump.contains("U64") && dump.contains("F64"),
        "{dump}"
    );
    fs::write(
        d.join("client.c"),
        r#"#include "contract.h"
#include "increment.h"
#include <assert.h>
#include <stddef.h>
int main(void) {
  uint64_t value = 42;
  assert(inc_integer(UINT64_C(9007199254740992), &value)==0 && value==UINT64_C(9007199254740993));
  assert(large_integer(&value)==0 && value==UINT64_C(9007199254740993));
  assert(inc_float(1.5)==2.5 && half_value()==0.5);
  assert(integer_one(&value)==0 && value==1 && float_one()==1.0);
  value=42;
  assert(inc_integer(UINT64_MAX, &value)==5 && value==42);
  assert(inc_integer(1,NULL)==1);
}"#,
    )
    .unwrap();
    success(cc(d, &["client.c", "increment.a", "-o", "run"]));
    success(Command::new(d.join("run")).output().unwrap());
    failure(ma(
        d,
        &[
            "build",
            "increment.ma",
            "--abi-header",
            "contract.h",
            "--header",
            "contract.h",
        ],
    ));
    assert_eq!(fs::read_to_string(d.join("contract.h")).unwrap(), contract);
}

#[test]
fn checked_control_flow_ranges_recursion_and_local_errors() {
    let t = tempdir().unwrap();
    let d = t.path();
    fs::write(
        d.join("math.ma"),
        r#"出C 求积(数) -> 数 为 "fact"
出C 公因(数, 数) -> 数 为 "gcd_value"
出C 整数和(数, 数) -> 数 为 "sum_to"
出C 跳数(数) -> 数 为 "loop_sum"
出C 兜底(数) -> 数 为 "recover"
立求积受n则求「阶乘」以n
立公因受甲与乙则求公约数以甲与乙
立整数和受n与总
  若n至多0则返总
  求整数和以n减1与总加n
也
立跳数受n
  0乃总
  复n大于0
    n自减1
    若n等于2则续
    若n等于0则止
    总自加n
  也
  总
也
立兜底受n
  试
    若n等于0或(1余n等于0且n小于0)则崩"错"
    n加2
  败得错
    42
  也
也"#,
    )
    .unwrap();
    fs::write(
        d.join("math_api.h"),
        r#"#include <stdint.h>
int32_t fact(uint64_t,uint64_t *);
int32_t gcd_value(int64_t,int64_t,int64_t *);
int32_t sum_to(uint64_t,uint64_t,uint64_t *);
int32_t loop_sum(uint64_t,uint64_t *);
int32_t recover(uint64_t,uint64_t *);
"#,
    )
    .unwrap();
    success(ma(
        d,
        &[
            "build",
            "math.ma",
            "--abi-header",
            "math_api.h",
            "-o",
            "arith.a",
        ],
    ));
    fs::write(
        d.join("client.c"),
        r#"#include "arith.h"
#include <assert.h>
int main(void){
  uint64_t n=42;
  int64_t i=42;
  assert(fact(21,&n)==5 && n==42);
  assert(fact(20,&n)==0 && n==UINT64_C(2432902008176640000));
  assert(fact(0,&n)==0 && n==1);
  assert(gcd_value(-48,18,&i)==0 && i==6);
  assert(sum_to(1000000,0,&n)==0 && n==UINT64_C(500000500000));
  assert(loop_sum(5,&n)==0 && n==8);
  assert(recover(0,&n)==0 && n==42);
  assert(recover(1,&n)==0 && n==3);
}"#,
    )
    .unwrap();
    success(cc(d, &["client.c", "arith.a", "-o", "run"]));
    success(Command::new(d.join("run")).output().unwrap());
}

#[test]
fn executable_and_native_runner_forward_arguments_and_exit_codes() {
    let t = tempdir().unwrap();
    let d = t.path();
    fs::write(
        d.join("app.ma"),
        r#"立主
  若求参数个数不等1则崩"需要一个数"
  求参数以0
  化数
  加1
  印"值"拼化文其
  求退出以7
也"#,
    )
    .unwrap();
    success(ma(d, &["build", "app.ma"]));
    let check = |o: Output| {
        assert_eq!(o.status.code(), Some(7), "{o:?}");
        assert_eq!(o.stdout, "值9007199254740993\n".as_bytes());
        assert!(o.stderr.is_empty());
    };
    check(
        Command::new(d.join("target/native/app"))
            .arg("9007199254740992")
            .env("PATH", "")
            .output()
            .unwrap(),
    );
    check(ma(
        d,
        &["run", "app.ma", "--native", "--", "9007199254740992"],
    ));
    let err = failure(ma(d, &["run", "app.ma", "--native"]));
    assert_eq!(err, "需要一个数\n");
    let source = success(ma(
        d,
        &["compile", "app.ma", "--target", "c", "--kind", "bin"],
    ));
    fs::write(d.join("app.c"), source).unwrap();
    success(cc(d, &["app.c", "-o", "again"]));
    check(
        Command::new(d.join("again"))
            .arg("9007199254740992")
            .output()
            .unwrap(),
    );
    assert!(!d.join("target/native/app.h").exists());
    fs::write(
        d.join("math.ma"),
        "印求公约数以48与18\n印求「阶乘」以5\n印1除2\n印真\n印负0",
    )
    .unwrap();
    assert_eq!(
        success(ma(d, &["run", "--native", "math.ma"])),
        "6\n120\n0.5\ntrue\n-0\n"
    );
}

#[test]
fn one_borrowed_byte_reader_serves_both_cli_and_c_without_allocating_in_the_library() {
    use std::{io::Write, process::Stdio};
    let t = tempdir().unwrap();
    let d = t.path();
    let project = native_example("read-u64");
    let path = project.to_str().unwrap();
    success(ma(d, &["build", path, "--kind", "staticlib"]));
    let symbols = success(
        Command::new("nm")
            .current_dir(d)
            .args(["-g", "target/native/libread-u64.a"])
            .output()
            .unwrap(),
    );
    for bad in ["malloc", "calloc", "realloc", "free", "main", "fopen"] {
        assert!(!symbols.contains(bad), "{symbols}");
    }
    success(cc(
        d,
        &[
            project.join("client.c").to_str().unwrap(),
            "-Itarget/native",
            "target/native/libread-u64.a",
            "-o",
            "client",
        ],
    ));
    success(Command::new(d.join("client")).output().unwrap());
    fs::write(d.join("input.bin"), [1, 0, 0, 0, 0, 0, 32, 0, 6]).unwrap();
    assert_eq!(
        success(ma(d, &["run", "--native", path, "--", "input.bin"])),
        "9007199254740993\n"
    );
    success(ma(d, &["build", path, "--kind", "bin"]));
    let run = |input: &[u8]| {
        let mut child = Command::new(d.join("target/native/read-u64"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(input).unwrap();
        child.wait_with_output().unwrap()
    };
    assert_eq!(success(run(&[255; 8])), "18446744073709551615\n");
    assert!(failure(run(&[1; 7])).contains("短输入"));
    fs::write(
        d.join("copy.ma"),
        "求读字节以\"input.bin\"乃输入\n求写字节以\"out.bin\"与输入",
    )
    .unwrap();
    success(ma(d, &["run", "--native", "copy.ma"]));
    assert_eq!(
        fs::read(d.join("out.bin")).unwrap(),
        fs::read(d.join("input.bin")).unwrap()
    );
}

#[test]
fn cleanup_observes_the_saved_current_and_runs_on_every_exit() {
    let t = tempdir().unwrap();
    let d = t.path();
    fs::write(
        d.join("flow.ma"),
        r#"立查受数
  试
    若数等于0则返42
    若数等于1则崩"出错"
    数加1
  败得错
    印错之消息
    7
  终
    印其
  也
也
印求查以0
印求查以1
印求查以2
遍1至3得项
  试
    若项等于1则续
    止
  终
    印项
  也
也
试
  试
    崩"内"
  终
    印"清"
  也
败得错
  印错之消息
也
立改受值
  试
    返值
  终
    若值小于0则返0
  也
也
印求改以-1
试
  求退出以3
终
  印"退出"
也"#,
    )
    .unwrap();
    let out = ma(d, &["run", "--native", "flow.ma"]);
    assert_eq!(out.status.code(), Some(3), "{out:?}");
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "0\n42\n出错\n1\n7\n2\n3\n1\n2\n清\n内\n0\n退出\n"
    );
}

#[test]
fn checked_c_imports_share_one_signature_with_the_cli_and_library() {
    let t = tempdir().unwrap();
    let d = t.path();
    fs::write(
        d.join("host.h"),
        r#"#pragma once
#include <stdint.h>
int32_t adjust(uint64_t,uint64_t,uint64_t *);
int32_t ma_adjust(uint64_t,uint64_t,uint64_t *);
"#,
    )
    .unwrap();
    fs::write(
        d.join("host.c"),
        r#"#include "host.h"
int32_t adjust(uint64_t a,uint64_t b,uint64_t *out){
    *out=99;
    if(b==0)return 7;
    *out=a*10+b;
    return 0;
}"#,
    )
    .unwrap();
    fs::write(
        d.join("app.ma"),
        r#"引C 校正(数, 数) -> 数 为 "adjust" 自 "host.h"
出C 调整(数, 数) -> 数 为 "ma_adjust"
立调整受甲与乙则求校正以甲与乙
立主
  化数求参数以0乃甲
  化数求参数以1乃乙
  印求调整以甲与乙
也"#,
    )
    .unwrap();
    success(cc(d, &["-c", "host.c", "-o", "host.o"]));
    let run = |n: &str| {
        ma(
            d,
            &[
                "run",
                "--native",
                "app.ma",
                "--include",
                ".",
                "--abi-header",
                "host.h",
                "--link",
                "host.o",
                "--",
                "8",
                n,
            ],
        )
    };
    assert_eq!(success(run("3")), "83\n");
    let error = failure(run("0"));
    assert!(error.contains("adjust") && error.contains('7'), "{error:?}");
    success(ma(
        d,
        &[
            "build",
            "app.ma",
            "--include",
            ".",
            "--abi-header",
            "host.h",
            "--link",
            "host.o",
            "-o",
            "adjust-cli",
        ],
    ));
    let standalone = |n: &str| {
        Command::new(d.join("adjust-cli"))
            .args(["8", n])
            .output()
            .unwrap()
    };
    assert_eq!(success(standalone("3")), "83\n");
    assert_eq!(failure(standalone("0")), error);
    success(ma(
        d,
        &[
            "build",
            "app.ma",
            "--kind",
            "staticlib",
            "--include",
            ".",
            "--abi-header",
            "host.h",
            "-o",
            "app.a",
        ],
    ));
    fs::write(
        d.join("client.c"),
        r#"#include "app.h"
#include <assert.h>
int main(void){
  uint64_t v=42;
  assert(ma_adjust(8,0,&v)==7 && v==42);
  assert(ma_adjust(8,3,&v)==0 && v==83);
}"#,
    )
    .unwrap();
    success(cc(d, &["client.c", "app.a", "host.o", "-o", "run"]));
    success(Command::new(d.join("run")).output().unwrap());
    let old = fs::read(d.join("host.o")).unwrap();
    failure(ma(
        d,
        &[
            "build",
            "app.ma",
            "--include",
            ".",
            "--abi-header",
            "host.h",
            "--link",
            "host.o",
            "-o",
            "host.o",
        ],
    ));
    assert_eq!(fs::read(d.join("host.o")).unwrap(), old);
}

#[test]
fn abi_rejects_a_known_loss_before_writing_c() {
    let t = tempdir().unwrap();
    let d = t.path();
    for (body, header, reason) in [
        (
            "9007199254740993",
            "double amount(void);",
            "整数不能无损转浮点",
        ),
        ("1除2", "int32_t amount(uint64_t *);", "需要显式的数值检查"),
    ] {
        fs::write(
            d.join("a.ma"),
            format!("出C 金额() -> 数 为 \"amount\"\n立金额则{body}"),
        )
        .unwrap();
        fs::write(
            d.join("contract.h"),
            format!("#include <stdint.h>\n{header}\n"),
        )
        .unwrap();
        let err = failure(ma(
            d,
            &[
                "compile",
                "a.ma",
                "--target",
                "c",
                "--abi-header",
                "contract.h",
                "-o",
                "out.c",
            ],
        ));
        assert!(err.contains(reason) && err.contains("a.ma:2:"), "{err}");
        assert!(!d.join("out.c").exists());
    }
}

#[test]
fn a_c_import_can_return_an_exact_integer_directly() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    fs::write(
        d.join("host.h"),
        "#include <stdint.h>\nuint64_t get_balance(uint32_t);\n",
    )
    .unwrap();
    fs::write(d.join("host.c"),"#include \"host.h\"\nuint64_t get_balance(uint32_t i){return UINT64_C(9007199254740992)+i;}\n").unwrap();
    fs::write(
        d.join("app.ma"),
        r#"引C 查存款(数) -> 数 为 "get_balance" 自 "host.h"
化数求参数以0乃甲
印求查存款以甲"#,
    )
    .unwrap();
    success(cc(d, &["-c", "host.c", "-o", "host.o"]));
    let run = |n: &str| {
        ma(
            d,
            &[
                "run",
                "--native",
                "app.ma",
                "--include",
                ".",
                "--abi-header",
                "host.h",
                "--link",
                "host.o",
                "--",
                n,
            ],
        )
    };
    assert_eq!(success(run("1")), "9007199254740993\n");
    assert!(failure(run("4294967296")).contains("整数溢出"));
}

#[test]
fn byte_loops_and_integer_arithmetic_match_js() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    fs::write(d.join("账.bin"), [0, 1, 2, 3, 255]).unwrap();
    fs::write(
        d.join("sum.ma"),
        r#"求读字节以"账.bin"乃账
0乃和
遍账得项
  若项等于2则续
  和加项乃和
也
印和
印-9223372036854775808
印负(-9223372036854775808)
印2幂63
印18446744073709551615减9007199254740993
印18446744073709551615大于9007199254740993
印9007199254740993余256
印9007199254740992等于9007199254740992.0
印9007199254740993不等9007199254740992.0
印-3余3
印-3乘0
印负0乘1
印9007199254740993加1.0
印0.00001
印1除10000000"#,
    )
    .unwrap();
    let expected="259\n-9223372036854775808\n9223372036854775808\n9223372036854775808\n18437736874454810622\ntrue\n1\ntrue\ntrue\n0\n0\n-0\n9007199254740994\n0.00001\n1e-7\n";
    assert_eq!(success(ma(d, &["run", "sum.ma"])), expected);
    assert_eq!(success(ma(d, &["run", "--native", "sum.ma"])), expected);
}

#[test]
fn generic_branch_layout_comes_from_arguments_before_returning_a_length() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    fs::write(d.join("账.bin"), [2, 3, 5]).unwrap();
    fs::write(
        d.join("branch.ma"),
        r#"立量受值与旗
  若旗则值否值
  长
也
印求量以"你好"与真
求读字节以"账.bin"乃账
印求量以账与假"#,
    )
    .unwrap();
    for args in [
        &["run", "branch.ma"][..],
        &["run", "--native", "branch.ma"][..],
    ] {
        assert_eq!(success(ma(d, args)), "2\n3\n");
    }
}

#[test]
fn native_errors_cross_resultless_calls_and_keep_failure_paths() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    fs::write(d.join("empty"), []).unwrap();
    fs::write(
        d.join("errors.ma"),
        r#"立闹则崩"坏了"
试
  求闹
败得错
  印错之消息
也
0乃步数
试
  遍1至2步步数得项
    印项
  也
败得错
  印错之路径
  0
也
求读字节以"empty"乃账
试
  印账第12
败得错
  印错之路径
  0
也"#,
    )
    .unwrap();
    let expected = "坏了\n区间.步长\n$[12]\n";
    assert_eq!(success(ma(d, &["run", "errors.ma"])), expected);
    assert_eq!(success(ma(d, &["run", "--native", "errors.ma"])), expected);
}

fn pipe_input(cmd: &mut Command, bytes: &[u8]) -> Output {
    use std::{io::Write, process::Stdio};
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(bytes).unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn limited_reads_consume_only_the_requested_input_and_preserve_the_previous_view() {
    let dir = tempdir().unwrap();
    let d = dir.path();
    fs::write(
        d.join("chunks.ma"),
        r#"求读字节以"-"与0
求读字节以"-"与1乃甲
求读字节以"-"与1乃乙
印甲第0
印乙第0
求读字节以"-"与8
印其之长"#,
    )
    .unwrap();
    success(ma(d, &["compile", "chunks.ma", "-o", "chunks.mjs"]));
    success(ma(d, &["build", "chunks.ma", "-o", "chunks"]));
    for c in [
        Command::new("node").current_dir(d).arg("chunks.mjs"),
        &mut Command::new(d.join("chunks")),
    ] {
        assert_eq!(success(pipe_input(c, b"ABxyz")), "65\n66\n3\n");
    }
}

// Count requests made by the emitted C translation unit, not stdio internals.
fn measured_program(d: &Path, source: &str) -> Command {
    fs::write(d.join("meter.h"), include_str!("../benchmarks/meter.h")).unwrap();
    fs::write(d.join("measured.ma"), source).unwrap();
    success(ma(
        d,
        &[
            "compile",
            "measured.ma",
            "--target",
            "c",
            "-o",
            "measured.c",
        ],
    ));
    success(cc(
        d,
        &["-include", "meter.h", "measured.c", "-o", "measured"],
    ));
    let mut cmd = Command::new(d.join("measured"));
    cmd.current_dir(d);
    cmd
}

#[test]
fn printing_numbers_needs_no_heap() {
    let dir = tempdir().unwrap();
    let out = measured_program(
        dir.path(),
        "遍1至1000得项\n  印项\n也\n印负0\n印1除2\n印18446744073709551615",
    )
    .output()
    .unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stderr), "0 0 0\n");
    let text = success(out);
    assert!(text.ends_with("1000\n-0\n0.5\n18446744073709551615\n"));
}

#[test]
fn streaming_has_bounded_storage_and_does_not_overwrite_a_saved_chunk() {
    let dir = tempdir().unwrap();
    let mut cmd = measured_program(
        dir.path(),
        r#"求读字节以"-"与1乃旧
0乃总
复真
  求读字节以"-"与65536乃块
  若块之长等于0则止
  总自加块之长
  若总等于65536则块乃旧
  续
也
印总
印旧第0"#,
    );
    let mut bytes = vec![0; 4 * 1024 * 1024 + 1];
    bytes[1] = 42;
    let out = pipe_input(&mut cmd, &bytes);
    let stats = String::from_utf8_lossy(&out.stderr)
        .split_whitespace()
        .map(|s| s.parse::<usize>().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(success(out), "4194304\n42\n");
    assert!(
        stats[0] <= 5 && stats[1] < 140000 && stats[2] == 0,
        "{stats:?}"
    );
}

#[test]
fn growing_byte_buffers_preserve_aliases_and_validate_before_commit() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    fs::write(
        d.join("app.ma"),
        r#"求空册乃空本
求添字节以空本与65乃初
求添字节以初与66乃一
求添字节以初与67乃二
印空本之长
印初之长
印一第1
印二第1
试
  求添字节以一与256乃一
败得错
  一
也
遍1至8000得项
  求添字节以一与(项余256)乃一
也
印一之长
印一第1
求写字节以"out"与一"#,
    )
    .unwrap();
    for args in [&["run", "app.ma"][..], &["run", "--native", "app.ma"][..]] {
        assert_eq!(success(ma(d, args)), "0\n1\n66\n67\n8002\n66\n");
        let bytes = fs::read(d.join("out")).unwrap();
        assert_eq!(bytes.len(), 8002);
        assert_eq!(&bytes[..5], b"AB\x01\x02\x03");
        assert_eq!(bytes[8001], 64);
    }
}

#[test]
fn file_handles_can_be_borrowed_and_close_on_returns_and_jumps() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    fs::write(d.join("账"), b"ABC").unwrap();
    fs::write(
        d.join("read.ma"),
        r#"立取受卷则求读块以卷与1
立查
  求开卷以"账"乃卷
  求取以卷乃甲
  求读块以卷与8乃乙
  求合卷以卷
  返甲第0加乙第1
也
立首
  求开卷以"账"
  求读块以其与1
  返其第0
也
遍1至400得项
  求开卷以"账"乃档
  若项等于400则止
  续
也
印求查
印求首"#,
    )
    .unwrap();
    for args in [&["run", "read.ma"][..], &["run", "--native", "read.ma"][..]] {
        assert_eq!(success(ma(d, args)), "132\n65\n");
    }
}

#[test]
fn check_tracks_a_file_across_its_current_slot_branches_and_cleanup() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    for (source, diagnostic) in [
        ("求开卷以\"账\"乃卷\n求合卷以其\n求读块以卷与1", "已关闭"),
        ("求开卷以\"账\"乃卷\n求合卷以卷\n求合卷以卷", "已关闭"),
        (
            "求开卷以\"账\"乃卷\n若真则求合卷以卷\n求读块以其与2",
            "已关闭",
        ),
        (
            "求开卷以\"账\"乃卷\n试\n  求合卷以卷\n终\n  求读块以其与2\n也",
            "已关闭",
        ),
        ("求开卷以\"账\"乃卷\n遍1至2得项\n  求合卷以卷\n也", "循环"),
        ("求开卷以\"账\"乃卷\n卷乃副本", "逃逸"),
        ("立开受路则求开卷以路", "逃逸"),
        ("立偷受甲则甲\n求开卷以\"账\"乃卷\n求偷以卷", "逃逸"),
        ("求开卷以\"账\"乃卷\n列卷与卷", "逃逸"),
        ("立关受卷则求合卷以卷", "借用"),
        ("求读块以(求开卷以\"账\")与1", "开卷"),
    ] {
        fs::write(d.join("bad.ma"), source).unwrap();
        let err = failure(ma(d, &["check", "bad.ma"]));
        assert!(
            err.contains(diagnostic) && err.contains("bad.ma:"),
            "{source}: {err}"
        );
    }
}

#[test]
fn file_cleanup_runs_once_on_exception_loop_tail_return_and_process_exit() {
    let dir = tempdir().unwrap();
    let d = dir.path();
    fs::write(d.join("账"), [97]).unwrap();
    fs::write(
        d.join("close.ma"),
        r#"立递受项
  求开卷以"账"乃卷
  若项等于0则返42
  求递以项减1
也
印求递以2
遍1至3得项
  求开卷以"账"乃卷
  若项等于2则止
  续
也
试
  求开卷以"账"乃卷
  崩"案"
败得错
  印错之消息
也
试
  求开卷以"账"乃卷
  求合卷以卷
  0
败得错
  印错之消息
  0
也
试
  求开卷以"账"乃卷
  求退出以9
终
  印"退"
也"#,
    )
    .unwrap();
    fs::write(
        d.join("hooks.h"),
        r#"#include <stdio.h>
#include <assert.h>
static int opened,closed;
static FILE *observe_open(const char *path, const char *mode) {
    assert(opened==closed);
    opened++;
    return fopen(path,mode);
}
static int observe_close(FILE *f) {
    assert(++closed==opened);
    assert(!fclose(f));
    return EOF;
}
static void report(void) __attribute__((destructor));
static void report(void){fprintf(stderr,"%d %d\n",opened,closed);}
#define fopen observe_open
#define fclose observe_close
"#,
    )
    .unwrap();
    success(ma(
        d,
        &["compile", "close.ma", "--target", "c", "-o", "close.c"],
    ));
    success(cc(d, &["-include", "hooks.h", "close.c", "-o", "close"]));
    let o = Command::new(d.join("close"))
        .current_dir(d)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(9), "{o:?}");
    assert_eq!(o.stderr, b"8 8\n");
    assert_eq!(o.stdout, "42\n案\n关闭文件失败\n退\n".as_bytes());
    success(ma(d, &["compile", "close.ma", "-o", "close.mjs"]));
    let o = Command::new("node")
        .arg("close.mjs")
        .current_dir(d)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(9), "{o:?}");
    assert_eq!(o.stdout, "42\n案\n退\n".as_bytes());
}

#[test]
fn no_alloc_follows_native_roots_and_rejects_unproven_external_calls() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    fs::write(
        d.join("plain.ma"),
        r#"出C 计(借 字节片) -> 数 为 "measure"
立计受册则册之长
立另则求添字节以求空册与0
立主则印求另之长"#,
    )
    .unwrap();
    success(ma(
        d,
        &["build", "plain.ma", "--kind", "staticlib", "--no-alloc"],
    ));
    fs::write(d.join("print.ma"), "印42").unwrap();
    assert_eq!(
        success(ma(d, &["run", "--native", "print.ma", "--no-alloc"])),
        "42\n"
    );
    success(ma(d, &["check", "print.ma", "--no-alloc"]));
    success(ma(d, &["build", "print.ma", "--no-alloc", "-o", "out"]));
    let refs = success(
        Command::new("nm")
            .current_dir(d)
            .args(["-u", "out"])
            .output()
            .unwrap(),
    );
    for bad in ["malloc", "realloc", "free", "fopen"] {
        assert!(!refs.contains(bad), "{refs}");
    }
    for (file, why) in [
        ("plain.ma", "添字节"),
        ("read.ma", "读字节"),
        ("host.ma", "校正"),
    ] {
        fs::write(d.join("read.ma"), "求读字节以\"-\"与1").unwrap();
        fs::write(
            d.join("host.ma"),
            "引C 校正(数) -> 数 为 \"adjust\" 自 \"missing.h\"\n印求校正以1",
        )
        .unwrap();
        let err = failure(ma(
            d,
            &[
                "compile",
                file,
                "--target",
                "c",
                "--no-alloc",
                "-o",
                "bad.c",
            ],
        ));
        assert!(
            err.contains(why) && err.contains("--no-alloc") && err.contains(file),
            "{err}"
        );
        assert!(!d.join("bad.c").exists());
    }
}

#[test]
fn allocator_can_fail_every_request_and_unwinds_without_publishing_output() {
    let t = tempdir().unwrap();
    let d = t.path();
    fs::write(
        d.join("lib.ma"),
        r#"出C 存(借 字节片) -> 数 为 "store_bytes"
立添受册与值则求添字节以册与值
立存受输入
  求空册乃册
  遍输入得字
    求添以册与字乃册
  也
  若册之长小于1则崩2
  册之长加册第0
也"#,
    )
    .unwrap();
    let fail = failure(ma(d, &["check", "lib.ma", "--no-alloc"]));
    assert!(fail.contains("添字节"), "{fail}");
    success(ma(
        d,
        &["build", "lib.ma", "--with-allocator", "-o", "lib.a"],
    ));
    fs::write(
        d.join("client.c"),
        r#"#include "lib.h"
#include <assert.h>
#include <stdlib.h>
typedef struct {size_t n, fail, active;} Stats;
static void *take(void *opaque, size_t size, size_t align){
    Stats *s=opaque;
    assert(align<=_Alignof(max_align_t));
    if(++s->n==s->fail)return NULL;
    void *p=malloc(size);
    assert(p && (uintptr_t)p%align==0);
    ++s->active;
    return p;
}
static void give(void *opaque,void *ptr,size_t size,size_t align){
    Stats *s=opaque;
    assert(s->active>0 && ptr && size && align);
    --s->active;
    free(ptr);
}
int main(void){
    Stats s={0};
    ma_allocator a={&s,take,give};
    uint8_t bytes[513]={42};
    uint64_t result=99;
    assert(store_bytes_with_allocator(NULL,bytes,513,&result)==1 && result==99);
    assert(store_bytes_with_allocator(&a,bytes,513,&result)==0 && result==555);
    size_t total=s.n;
    assert(total>1 && total<12 && s.active==0);
    for(size_t k=1;k<=total;k++){
        result=99;
        s=(Stats){0,k,0};
        assert(store_bytes_with_allocator(&a,bytes,513,&result)==7);
        assert(s.n==k && s.active==0 && result==99);
    }
    assert(store_bytes(bytes,513,&result)==0 && result==555);
}"#,
    )
    .unwrap();
    success(cc(d, &["client.c", "lib.a", "-o", "client"]));
    success(Command::new(d.join("client")).output().unwrap());
}

#[test]
fn stream_sum_matches_js_across_chunks_and_its_c_library_needs_no_allocator() {
    let t = tempdir().unwrap();
    let d = t.path();
    let project = native_example("stream-sum");
    let p = project.to_str().unwrap();
    success(ma(d, &["build", p, "-o", "stream-sum"]));
    success(ma(d, &["compile", p, "-o", "stream-sum.mjs"]));
    let mut input = vec![0; 65536];
    input[..8].copy_from_slice(&9007199254740993u64.to_le_bytes());
    input.extend_from_slice(&2u64.to_le_bytes());
    for cmd in [
        Command::new("node").current_dir(d).arg("stream-sum.mjs"),
        Command::new(env!("CARGO_BIN_EXE_ma"))
            .current_dir(d)
            .args(["run", p]),
        &mut Command::new(d.join("stream-sum")),
    ] {
        assert_eq!(success(pipe_input(cmd, &input)), "9007199254740995\n");
        assert_eq!(success(pipe_input(cmd, &[])), "0\n");
    }
    assert!(failure(pipe_input(
        &mut Command::new(d.join("stream-sum")),
        &input[..65543]
    ))
    .contains("短输入"));
    success(ma(
        d,
        &[
            "build",
            p,
            "--kind",
            "staticlib",
            "--no-alloc",
            "-o",
            "stream-sum.a",
        ],
    ));
    success(cc(
        d,
        &[
            "-I.",
            project.join("client.c").to_str().unwrap(),
            "stream-sum.a",
            "-o",
            "client",
            "-lm",
        ],
    ));
    success(Command::new(d.join("client")).output().unwrap());
}

#[test]
fn borrowing_a_new_reader_for_recursion_keeps_its_owner_alive() {
    let dir = tempdir().unwrap();
    let d = dir.path();
    fs::write(d.join("账"), [42]).unwrap();
    fs::write(
        d.join("tail.ma"),
        r#"立轮受卷与项
  若项等于0
    求读块以卷与1
    返其第0
  也
  求开卷以"账"乃另
  求轮以另与项减1
也
求开卷以"账"乃首
印求轮以首与3"#,
    )
    .unwrap();
    for args in [&["run", "tail.ma"][..], &["run", "--native", "tail.ma"][..]] {
        assert_eq!(success(ma(d, args)), "42\n");
    }
}

#[test]
fn returned_views_and_errors_live_through_cleanup_but_not_every_loop_iteration() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut cmd = measured_program(
        d,
        r#"
立递受文与项
  若项等于0则返文
  求递以(化文项)与(项减1)
也
立作受数
  试
    返"值"拼化文数
  终
    遍1至2得次
      化文次
    也
  也
也
印求递以"空"与10000
印求作以42
0乃数
"空"乃上
复数小于1000
  数自加1
  求作以数乃上
  若数小于500则续
  试
    崩"出错"拼化文数
  败得错
    错之消息乃上
  也
也
印上"#,
    );
    success(cc(
        d,
        &["-Werror=return-type", "-c", "measured.c", "-o", "checked.o"],
    ));
    let out = cmd.output().unwrap();
    let stats = String::from_utf8_lossy(&out.stderr)
        .split_whitespace()
        .map(|s| s.parse::<usize>().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(success(out), "1\n值42\n出错1000\n");
    assert!(stats[1] < 4096 && stats[2] == 0, "{stats:?}");
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn dylib_links_host_privately_and_is_relocatable() {
    let t = tempdir().unwrap();
    let d = t.path();
    fixture(d);
    let mut args = vec![
        "build",
        "temperature.码",
        "--kind",
        "dylib",
        "--include",
        "include",
    ];
    let err = failure(ma(d, &args));
    assert!(err.contains("host_calibrate"), "{err}");
    fs::write(
        d.join("host.c"),
        "#include <calibration.h>\ndouble host_calibrate(double x){return x+1;}\n",
    )
    .unwrap();
    success(cc(d, &["-Iinclude", "-fPIC", "-c", "host.c"]));
    args.extend(["--link", "host.o"]);
    success(ma(d, &args));
    let lib = format!(
        "target/native/libtemperature.{}",
        std::env::consts::DLL_EXTENSION
    );
    let lib = lib.as_str();
    fs::write(
        d.join("client.c"),
        "#include <temperature.h>\nint main(void){return ma_temperature(128)==25 ? 0 : 1;}\n",
    )
    .unwrap();
    let symbols = success(
        Command::new("nm")
            .current_dir(d)
            .args(if cfg!(target_os = "macos") {
                vec!["-gU", lib]
            } else {
                vec!["-D", "--defined-only", "-g", lib]
            })
            .output()
            .unwrap(),
    );
    assert_eq!(
        symbols
            .lines()
            .map(|s| s.split_whitespace().last().unwrap())
            .collect::<Vec<_>>(),
        [if cfg!(target_os = "macos") {
            "_ma_temperature"
        } else {
            "ma_temperature"
        }]
    );
    success(cc(
        d,
        &[
            "-Itarget/native",
            "client.c",
            lib,
            local_rpath(),
            "-o",
            "target/native/client",
        ],
    ));
    fs::rename(d.join("target/native"), d.join("release")).unwrap();
    success(Command::new(d.join("release/client")).output().unwrap());
}

fn compare_backends(d: &Path, path: &str) -> String {
    let js = success(ma(d, &["run", path]));
    assert_eq!(success(ma(d, &["run", "--native", path])), js, "{path}");
    js
}

#[test]
fn lists_preserve_old_values_exact_numbers_and_range_snapshots() {
    let t = tempdir().unwrap();
    let d = t.path();
    fs::write(
        d.join("lists.ma"),
        r#"立增受表与项则推项
列1与256与9007199254740993乃账
求增以账与负2乃新
印账之长
遍新得项
  印项
  求推以新与项乃新
也
印新之长
9至1步-2
弃1留2乃段
印求和以段
列"旧"乃旧
求增以旧与"新"乃新名
印旧之长
印新名第1"#,
    )
    .unwrap();
    assert_eq!(
        compare_backends(d, "lists.ma"),
        "3\n1\n256\n9007199254740993\n-2\n8\n12\n1\n新\n"
    );
    assert!(failure(ma(d, &["check", "lists.ma", "--no-alloc"])).contains("--no-alloc"));
}

#[test]
fn native_example_output_matches_javascript() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for path in [
        "examples/你好.码",
        "examples/公约.码",
        "examples/区间.码",
        "examples/高频.码",
        "examples/追加.码",
        "examples/平方和.码",
        "examples/入门",
        "examples/查重.码",
        "examples/算法",
    ] {
        let expected = compare_backends(root, path);
        assert_eq!(
            success(ma(root, &["run", "--native", "--release", path])),
            expected,
            "{path}"
        );
    }
}

#[test]
fn pipeline_order_and_returned_nested_storage() {
    let t = tempdir().unwrap();
    let d = t.path();
    fs::write(
        d.join("rows.ma"),
        r#"立验受项
  若项等于2则崩"验账失败"
  真
也
立算受项
  若项等于1则崩"计算失败"
  项
也
立构造受值
  录名为("项"拼化文值)与分数为值乃记录
  列记录与记录
也
试
  列1与2
  筛求验以其
  映求算以其
  "完"
败得错
  印错之消息
也
求构造以3乃旧
遍1至100得项
  求构造以项
也
旧
依之分数降排
取名
连"、"
印其
印1至10"#,
    )
    .unwrap();
    assert!(compare_backends(d, "rows.ma").starts_with("验账失败\n项3、项3\n"));
}

#[test]
fn recursive_records_optional_fields_and_short_circuit() {
    let t = tempdir().unwrap();
    let d = t.path();
    fs::write(
        d.join("tree.ma"),
        r#"型节点
值乃数
子乃列节点
也
立合计受根
定节点
之值乃总
遍根之子得项
总自加求合计以项
也
总
也
录值为2与子为空列乃叶
录值为3与子为(列叶与叶)乃根
印求合计以根
型节
值乃数
尾乃可空节
也
立查尾受头
定节
之尾?之值否则0
也
录值为3乃末
录值为2与尾为末乃首
印求查尾以首
印求查尾以末
型商品
  名乃文
  价乃可空数
也
录名为"笔"
定商品乃甲
录名为"笔"与价为空
定商品乃乙
录价为空与名为"笔"
定商品乃丙
列甲与乙与丙乃货
遍货得物
  印物
也
立下标
  印"不应打印"
  0
也
空
定可空列数乃表
印(表?第(求下标)否则42)
印求均以(列1与3)
印空"#,
    )
    .unwrap();
    assert!(compare_backends(d, "tree.ma").starts_with("7\n3\n0\n"));
}

#[test]
fn ordered_collections_and_two_concrete_instantiations_of_empty_dict() {
    let d = tempdir().unwrap();
    let d = d.path();
    fs::write(
        d.join("tables.ma"),
        r#"立新则求典
求新
定典文数乃甲
求新
定典数文乃乙
求置以甲与"a"与1乃甲
求置以乙与2与"b"乃乙
印甲第"a"
印乙第2
甲乃旧
求置以甲与"c"与2乃甲
求置以甲与"a"与3乃甲
印旧
印求键以甲
印求值以甲
印求查以甲与"无"
印求含以甲与"a"
求删以甲与"a"乃甲
求置以甲与"a"与4乃甲
印甲
列1与2与3与1乃表
求集以表乃左
求集以(列2与4)乃右
印求并以左与右
印求交以左与右
印求差以左与右
印求删以左与2
印求入以左与4
印求含以左与4
列负0与0乃负表
去重
印其
印求键以(求频数以负表)
负表
组其
印其
印求频数以(列"甲"与"乙"与"甲")
印求集
印求典"#,
    )
    .unwrap();
    compare_backends(d, "tables.ma");
}

#[test]
fn text_order_numbers_utf8_and_caught_errors_match_js() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    fs::write(d.join("broken"), [b'A', 0xff, b'B', 0xf0, 0x9f]).unwrap();
    fs::write(
        d.join("values.ma"),
        r#"试
  读"missing.ma"
败得错
  印错之路径
  印错之消息
也
读"broken"
印其
印"😀"小于"Ａ"
列"Ａ"与"😀"与"甲"
升排
印其
印化数"0b11"
印化数"0o11"
印化数"0x10"
印化数"　42　"
印化数"0x1p3"
印化数"inf"
印化文(0.1加0.2)
印化文(1除1000000)
印1幂(0除0)
试
  印(列3)第2
败得错
  印错之消息
  0
也
试
  印(列1)第负1
败得错
  印错之消息
  0
也"#,
    )
    .unwrap();
    compare_backends(d, "values.ma");
}

#[test]
fn numeric_list_can_grow_beyond_byte_storage_and_nullable_dictionary_can_widen() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    fs::write(d.join("small"), b"123").unwrap();
    fs::write(
        d.join("values.ma"),
        r#"求读字节以"small"乃表
表乃旧
求推以表与256乃表
求添字节以表与1乃表
印表
印旧
立新则求典
求新
定典数数乃字
求置以字与1与2乃字
字
定典数可空数乃宽
印宽
录名为"甲"乃人
印人?之长
印人?之年龄
试
  崩1
败得错
  印错
也
列1与2
留9007199254740992
印其"#,
    )
    .unwrap();
    assert!(compare_backends(d, "values.ma").starts_with("[ 49, 50, 51, 256, 1 ]\n[ 49, 50, 51 ]"));
}

#[test]
fn grouped_records_long_columns_and_non_total_numeric_order() {
    let d = tempdir().unwrap();
    fs::write(
        d.path().join("group.ma"),
        r#"求频排以(列"乙"与"甲"与"乙"与"丙"与"甲")
印其
录name为"甲"与age为1乃甲
印甲
列负0与0与(0除0)与(0除0)与1与负1乃表
印求频数以表
表
组其
印其
表
升排
印其
印(列"甲"与"乙"与"丙"与"丁"与"戊"与"己"与"庚")
印1至100"#,
    )
    .unwrap();
    compare_backends(d.path(), "group.ma");
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn checked_dynamic_collection_library_rolls_back_every_allocation_failure() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    fs::write(
        d.join("stats.ma"),
        r#"出C 汇总(借 字节片) -> 数 为 "stats"
立汇总受输入
  输入
  筛其大于0
  映其加1
  组其
  依之组之长降排
  取键
  求频数以其乃字
  求键以字
  和
也"#,
    )
    .unwrap();
    assert!(failure(ma(
        d,
        &["check", "stats.ma", "--kind", "dylib", "--no-alloc"]
    ))
    .contains("流水线"));
    let lib = format!("stats.{}", std::env::consts::DLL_EXTENSION);
    success(ma(
        d,
        &[
            "build",
            "stats.ma",
            "--release",
            "--kind",
            "dylib",
            "--with-allocator",
            "-o",
            &lib,
        ],
    ));
    fs::write(
        d.join("client.c"),
        r#"#include "stats.h"
#include <assert.h>
#include <stdlib.h>
typedef struct { size_t calls,fail,live; } meter;
static void *take(void *ctx,size_t n,size_t alignment) {
    meter *m=ctx;
    if(++m->calls==m->fail)return NULL;
    void *p=malloc(n);
    assert(p&&((uintptr_t)p%alignment)==0);
    m->live++;
    return p;
}
static void give(void *ctx,void *p,size_t n,size_t alignment) {
    meter *m=ctx;
    assert(m->live&&n&&p&&alignment);
    m->live--;
    free(p);
}
int main(void){
    meter m={0};
    ma_allocator a={&m,take,give};
    const uint8_t values[]={0,3,2,1,3,1,0,255};
    uint64_t result=42;
    assert(stats(values,8,&result)==0&&result==265);
    assert(stats_with_allocator(&a,values,8,&result)==0&&result==265);
    assert(m.calls&&m.live==0);
    size_t calls=m.calls;
    for(size_t i=1;i<=calls;++i){
        m=(meter){.fail=i};
        result=42;
        assert(stats_with_allocator(&a,values,8,&result)==7);
        assert(m.live==0&&m.calls==i&&result==42);
    }
}"#,
    )
    .unwrap();
    success(cc(d, &["client.c", &lib, local_rpath(), "-o", "client"]));
    success(Command::new(d.join("client")).output().unwrap());
}

#[test]
fn optional_record_without_a_cycle_stays_inline() {
    let t = tempdir().unwrap();
    fs::write(
        t.path().join("box.ma"),
        "型商品\n名乃文\n也\n录名为\"笔\"\n定可空商品\n印其?之名",
    )
    .unwrap();
    assert_eq!(
        success(ma(t.path(), &["run", "--native", "--no-alloc", "box.ma"])),
        "笔\n"
    );
}

#[test]
fn pure_library_can_compose_text_helpers_without_file_or_console_io() {
    let t = tempdir().unwrap();
    let d = t.path();
    fs::write(
        d.join("pure.ma"),
        r#"出C 核(借 字节片) -> 数 为 "eval_text"
立核受账
  化文账之长乃文
  求化数以(文拼"0")
也"#,
    )
    .unwrap();
    success(ma(d, &["build", "pure.ma", "-o", "pure.a"]));
    fs::write(d.join("client.c"),"#include \"pure.h\"\nint main(void){uint64_t out=1;return eval_text((const uint8_t*)\"abc\",3,&out)||out!=30;}\n").unwrap();
    success(cc(d, &["client.c", "pure.a", "-o", "client", "-lm"]));
    success(Command::new(d.join("client")).output().unwrap());
}

#[test]
fn shared_recursive_descendants_survive_return_and_loop_rewinds() {
    let t = tempdir().unwrap();
    fs::write(
        t.path().join("shared.ma"),
        r#"型树
  子乃列树
也
立造受层
  录子为空列
  定树乃根
  遍1至层得次
    录子为(列根与根)
    定树乃根
  也
  根
也
求造以500乃树根
遍1至500得次
  树根之子第0乃树根
也
印树根之子之长"#,
    )
    .unwrap();
    assert_eq!(compare_backends(t.path(), "shared.ma"), "0\n");
}

#[test]
fn length_is_an_ordinary_record_field_in_all_spellings() {
    let t = tempdir().unwrap();
    fs::write(
        t.path().join("length.ma"),
        "录长为9乃记录\n印记录之长\n印求长以记录\n印记录?之长",
    )
    .unwrap();
    assert_eq!(compare_backends(t.path(), "length.ma"), "9\n9\n9\n");
}

#[test]
fn native_profiles_keep_checked_math_and_map_debug_lines() {
    let dir = tempdir().unwrap();
    let d = dir.path();
    let file = "整数 溢出.码";
    fs::write(
        d.join(file),
        "9007199254740992乃甲\n印甲加1\n试\n印18446744073709551615加1\n败得错\n印错之消息\n0\n也",
    )
    .unwrap();
    for profile in ["--release", "--debug"] {
        assert_eq!(
            success(ma(d, &["run", file, "--native", profile])),
            "9007199254740993\n整数溢出\n"
        );
        success(ma(d, &["build", file, profile, "-o", "tool"]));
        assert_eq!(
            success(Command::new(d.join("tool")).output().unwrap()),
            "9007199254740993\n整数溢出\n"
        );
    }
    let c = success(ma(d, &["compile", file, "--target", "c", "--debug"]));
    assert!(c
        .lines()
        .any(|s| s.starts_with("#line 2 ") && s.contains(file)));
    #[cfg(target_os = "macos")]
    {
        let lines = success(
            Command::new("dwarfdump")
                .current_dir(d)
                .args(["--debug-line", "tool.dwarf"])
                .output()
                .unwrap(),
        );
        assert!(lines.contains("is_stmt"));
        let symbols = fs::read(d.join("tool.dwarf")).unwrap();
        assert!(symbols.windows(file.len()).any(|s| s == file.as_bytes()));
    }
    failure(ma(d, &["build", file, "--debug", "--release"]));
    failure(ma(d, &["run", file, "--release"]));
    failure(ma(d, &["compile", file, "--debug"]));
}

#[test]
fn binary_words_round_trip_and_preserve_old_lists() {
    let t = tempdir().unwrap();
    let d = t.path();
    fs::write(
        d.join("word.ma"),
        r#"求空册乃册
求写小端以册与9007199254740993与8乃甲
求写大端以甲与18446744073709551615与8乃乙
印册之长
印甲之长
印求读小端以乙与0与8
印求读大端以乙与8与8
印求读大端以乙与0与2
列7与8乃旧
求写大端以旧与66051与3乃新
印旧
印新
印求读小端以新与2与3
印求读大端以新与2与3
遍1至8得宽
  求写小端以旧与255与宽乃伸
  印求读小端以伸与2与宽
也"#,
    )
    .unwrap();
    let expected = format!("0\n8\n9007199254740993\n18446744073709551615\n256\n[ 7, 8 ]\n[ 7, 8, 1, 2, 3 ]\n197121\n66051\n{}", "255\n".repeat(8));
    assert_eq!(compare_backends(d, "word.ma"), expected);
    assert_eq!(
        success(ma(d, &["run", "--native", "--release", "word.ma"])),
        expected
    );
}

#[test]
fn bit_operations_are_exact_checked_and_never_use_js_int32_coercion() {
    let t = tempdir().unwrap();
    let d = t.path();
    fs::write(
        d.join("bits.ma"),
        r#"印求「位与」以18446744073709551615与9007199254740993
印求「位或」以9223372036854775808与1
印求「异或」以18446744073709551615与1
印求左移以1与63
印求右移以18446744073709551615与63
印求右移以18446744073709551615与0"#,
    )
    .unwrap();
    assert_eq!(compare_backends(d,"bits.ma"),"9007199254740993\n9223372036854775809\n18446744073709551614\n9223372036854775808\n1\n18446744073709551615\n");
    let mut cases = String::from("列1与256乃表\n");
    let mut expected = String::new();
    for (expr, msg) in [
        ("求左移以1与64", "移位数应为0到63"),
        ("求右移以9与-1", "移位数应为0到63"),
        ("求左移以9223372036854775808与1", "整数溢出"),
        ("求「位或」以-1与0", "需要非负整数"),
        ("求「异或」以1.5与0", "需要非负整数"),
        ("求读小端以表与0与2", "字节越界"),
        ("求读大端以表与18446744073709551615与1", "短输入"),
        ("求读小端以表与0与0", "字节数应为1到8"),
        ("求写大端以表与256与1", "整数溢出"),
        ("求写小端以表与0与9", "字节数应为1到8"),
    ] {
        cases.push_str(&format!(
            "试\n{expr}\n印\"未报错\"\n败得错\n印错之消息\n也\n"
        ));
        expected.push_str(&format!("$ {msg}\n"));
    }
    fs::write(d.join("bad.ma"), cases).unwrap();
    assert_eq!(compare_backends(d, "bad.ma"), expected);
}

#[test]
fn known_integer_locals_specialize_without_narrowing_mutable_numbers() {
    let t = tempdir().unwrap();
    let d = t.path();
    fs::write(
        d.join("locals.ma"),
        r#"0乃总
-4乃负数
0乃杂
0乃差
遍1至4得位
  总自加1
  若位等于3则0.5乃杂
  差自减1
也
印总
印负数
印杂
印差
遍-1至1得偏
  印偏
也
遍1至2得总
  1.25乃总
  印总
也
印总
试
  总自乘18446744073709551615
  印0
败得错
  印总
也"#,
    )
    .unwrap();
    let out = ma(
        d,
        &[
            "build",
            "--release",
            "--dump-mir",
            "locals.ma",
            "-o",
            "local",
        ],
    );
    let dump = String::from_utf8_lossy(&out.stderr).to_string();
    success(out);
    for slot in ["总 U64", "负数 I64", "位 U64", "偏 I64", "杂 Num", "差 Num"] {
        assert!(dump.contains(slot), "{slot} missing in {dump}");
    }
    let expected = "4\n-4\n0.5\n-4\n-1\n0\n1\n1.25\n1.25\n4\n4\n";
    assert_eq!(
        success(Command::new(d.join("local")).output().unwrap()),
        expected
    );
    assert_eq!(compare_backends(d, "locals.ma"), expected);
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn concurrent_and_reentrant_exports_isolate_errors_allocators_and_outputs() {
    let t = tempdir().unwrap();
    let d = t.path();
    let stats = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/parallel-calls");
    let stream_sum = native_example("stream-sum");
    for kind in ["staticlib", "dylib"] {
        let ext = if kind == "staticlib" {
            "a"
        } else {
            std::env::consts::DLL_EXTENSION
        };
        let sum = format!("stream-sum.{ext}");
        let count = format!("count.{ext}");
        success(ma(
            d,
            &[
                "build",
                stream_sum.to_str().unwrap(),
                "--release",
                "--kind",
                kind,
                "--no-alloc",
                "-o",
                &sum,
            ],
        ));
        success(ma(
            d,
            &[
                "build",
                stats.to_str().unwrap(),
                "--release",
                "--kind",
                kind,
                "--with-allocator",
                "-o",
                &count,
            ],
        ));
        success(cc(
            d,
            &[
                "-I.",
                "-O2",
                "-pthread",
                stats.join("client.c").to_str().unwrap(),
                &sum,
                &count,
                "-lm",
                local_rpath(),
                "-o",
                "client",
            ],
        ));
        success(Command::new(d.join("client")).output().unwrap());
    }
}
fn local_rpath() -> &'static str {
    if cfg!(target_os = "macos") {
        "-Wl,-rpath,@loader_path"
    } else {
        "-Wl,-rpath,$ORIGIN"
    }
}

#[test]
fn release_borrowed_words_and_shifts_have_checked_c_outputs_without_allocating() {
    let t = tempdir().unwrap();
    let d = t.path();
    fs::write(
        d.join("bits.ma"),
        r#"出C 取字(借 字节片, 数, 数) -> 数 为 "read_be"
出C 移位(数, 数) -> 数 为 "shift"
立取字受册与位与宽则求读大端以册与位与宽
立移位受值与距则求左移以值与距"#,
    )
    .unwrap();
    fs::write(d.join("types.h"), "#include <stdint.h>\n#include <stddef.h>\nint32_t read_be(const uint8_t *, size_t, uint64_t, uint64_t, uint64_t *);\nint32_t shift(uint64_t, uint64_t, uint64_t *);\n").unwrap();
    fs::write(
        d.join("client.c"),
        r#"#include "bits.h"
#include <assert.h>
int main(void) {
    const uint8_t data[9] = {0,128,0,0,0,0,0,0,1};
    uint64_t out = 42;
    assert(read_be(data,9,1,8,&out)==0 && out == UINT64_C(9223372036854775809));
    out = 42;
    assert(read_be(data,9,UINT64_MAX,1,&out)==2 && out==42);
    assert(read_be(data,9,0,9,&out)==5 && out==42);
    assert(read_be(NULL,0,0,1,&out)==2 && out==42);
    assert(shift(1,64,&out)==5 && out==42);
    assert(shift(UINT64_MAX,1,&out)==5 && out==42);
    assert(shift(1,63,&out)==0 && out==(UINT64_C(1)<<63));
}
"#,
    )
    .unwrap();
    success(ma(
        d,
        &[
            "build",
            "bits.ma",
            "--no-alloc",
            "--release",
            "--abi-header",
            "types.h",
            "-o",
            "bits.a",
        ],
    ));
    success(cc(d, &["client.c", "bits.a", "-o", "run"]));
    success(Command::new(d.join("run")).output().unwrap());
    fs::write(d.join("allocate.ma"), "求空册乃册\n求写小端以册与1与8").unwrap();
    assert!(failure(ma(d, &["check", "allocate.ma", "--no-alloc"])).contains("写小端"));
}
