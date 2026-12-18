use super::*;

fn release_c(d: &Path, path: &str) -> String {
    success(ma(d, &["compile", path, "--target", "c", "--release"]))
}

#[test]
fn induction_bounds_include_exit_test_and_reject_intervening_writes() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    fs::write(
        d.join("exit.ma"),
        r#"试
  1乃位
  复位乘位至多1
    位自加4294967295
  也
  印0
败得错
  印错之路径
  0
也
试
  1乃数
  复数乘数至多1
    若数等于1则4294967295乃数
    数自加1
  也
  印0
败得错
  印错之路径
  0
也"#,
    )
    .unwrap();
    assert_eq!(compare_backends(d, "exit.ma"), "$\n$\n");
    assert_eq!(
        success(ma(d, &["run", "--native", "--release", "exit.ma"])),
        "$\n$\n"
    );
}

#[test]
fn argument_bounds_cover_loop_exit_without_narrowing_other_callers() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    fs::write(
        d.join("calls.ma"),
        r#"立判定受数
  3乃位
  复位乘位至多数
    若数余位等于0则返假
    位自加2
  也
  真
也
立平方受数则数乘数
列1与2与3与4与5与6与7与8与9乃表
遍3至表之长步2得项
  印求判定以项
也
印求平方以4294967295
试
  印求平方以4294967296
败得错
  印错之路径
  0
也"#,
    )
    .unwrap();
    assert_eq!(
        compare_backends(d, "calls.ma"),
        "true\ntrue\ntrue\nfalse\n18446744065119617025\n$\n"
    );
    let c = release_c(d, "calls.ma");
    assert_eq!(c.matches(" = mp_mul_u(").count(), 1, "only the wide square");
    assert!(!c.contains(" = mp_add_u("));
}

#[test]
fn bounded_arithmetic_elides_checks_only_for_proven_values() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    fs::write(
        d.join("bounded.ma"),
        r#"18446744073709551615余256乃低
遍1至3得位
  印低乘位加1
也"#,
    )
    .unwrap();
    assert_eq!(compare_backends(d, "bounded.ma"), "256\n511\n766\n");
    let c = release_c(d, "bounded.ma");
    assert!(!c.contains(" = mp_mul_u(") && !c.contains(" = mp_add_u("));

    fs::write(
        d.join("changed.ma"),
        r#"1乃数
遍1至2得位
  试
    印数乘数
  败得错
    印错之路径
    0
  也
  若位等于1则4294967296乃数
也
试
  印18446744073709551615加1
败得错
  印错之路径
  0
也"#,
    )
    .unwrap();
    assert_eq!(compare_backends(d, "changed.ma"), "1\n$\n$\n");
    let c = release_c(d, "changed.ma");
    assert!(c.contains(" = mp_mul_u(") && c.contains(" = mp_add_u("));
}

#[test]
fn scalar_loops_skip_rewinds_but_allocating_conditions_and_calls_keep_them() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    fs::write(
        d.join("scalar.ma"),
        r#"立平方受n
  1乃位
  复位乘位小于n
    位自加1
  也
  位乘位等于n
也
列1与2乃表
遍1至表之长得项
  若求平方以项则印项
也"#,
    )
    .unwrap();
    assert_eq!(compare_backends(d, "scalar.ma"), "1\n");
    let c = release_c(d, "scalar.ma");
    assert_eq!(
        c.matches("=mp->blocks;").count(),
        1,
        "only the entry frame allocates"
    );

    fs::write(
        d.join("allocate.ma"),
        r#"立添受字则字拼"x"
"a"乃串
复(串拼"b")之长小于4
  求添以串乃串
也
遍1至2得项
  求添以串乃串
也
印串"#,
    )
    .unwrap();
    assert_eq!(compare_backends(d, "allocate.ma"), "axxxx\n");
    let c = release_c(d, "allocate.ma");
    assert_eq!(c.matches("mp_rewind(mp,t").count(), 4);
}

#[test]
fn exact_integer_comparisons_and_remainders_stay_unboxed() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    fs::write(
        d.join("exact.ma"),
        r#"18446744073709551615乃大
-9223372036854775808乃小
印大大于9223372036854775808
印大至少18446744073709551615
印大余97等于60
印大余2不等0
印小小于-1
印小至多-9223372036854775808
试
  印大余0
败得错
  印错之路径
  0
也"#,
    )
    .unwrap();
    assert_eq!(
        compare_backends(d, "exact.ma"),
        "true\ntrue\ntrue\ntrue\ntrue\ntrue\n$\n"
    );
    let c = release_c(d, "exact.ma");
    assert!(!c.contains(" = mp_order("));
    assert!(!c.contains(" = mp_rem("));
}
