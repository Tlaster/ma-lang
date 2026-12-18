use ma::{
    compile_checked, loader::load_single_source, run_js_with_node, typecheck::typecheck_program,
};

fn compile(src: &str) -> ma::span::Result<String> {
    let program = load_single_source(src, "语法.码")?;
    Ok(compile_checked(&typecheck_program(&program)?, false)?.0)
}

fn run(src: &str) -> String {
    run_js_with_node(&compile(src).unwrap()).unwrap()
}

#[test]
fn library_calls_and_pipeline_shorthand_agree_without_mutating_the_source() {
    let src = r#"求拆以"乙甲甲丙"与""乃到
求去重以到
求留以其与2
求弃以其与1
求推以其与"丁"
印求连以其与"、"
到
去重
留2弃1推"丁"连"、"
印其
印求长以到
印求升排以到
印求降排以到
印到"#;
    assert_eq!(run(src), "甲、丁\n甲、丁\n4\n[ '丙', '乙', '甲', '甲' ]\n[ '甲', '甲', '乙', '丙' ]\n[ '乙', '甲', '甲', '丙' ]\n");
    for src in [
        "求留以(列1)与真",
        "求推以(列1)与\"二\"",
        "求连以(列1)与\",\"",
        "求去重以列录名为1",
        "求降排以列真与假",
    ] {
        assert!(compile(src).is_err(), "{src}");
    }
}

#[test]
fn project_names_override_calls_but_cannot_capture_existing_shorthand() {
    let src = r#"立推受表与项则表
立印受值则加1
立索受值则乘2
列1乃旧
推2
印其
印求推以旧与2
旧
映求印以其
映求索以其
印其
索"data:application/json,5"
定数
印其"#;
    assert_eq!(run(src), "[ 1, 2 ]\n[ 1 ]\n[ 4 ]\n5\n");
    for expression in [
        "求印以其",
        "求读以其",
        "求写以其与其",
        "求索以其",
        "求外以\"node:path\"与\"basename\"与其",
    ] {
        let err = compile(&format!("列\"甲\"\n映{expression}")).unwrap_err();
        assert!(err.message.contains("同步纯"), "{expression}: {err}");
    }
}

#[test]
fn local_names_win_at_action_boundaries() {
    assert_eq!(run("立原受和则和\n立测受长度与组合则长度加组合\n立存受留则留1\n列1与2乃表\n印求原以表\n印求测以3与5\n印求存以表"), "[ 1, 2 ]\n8\n[ 1 ]\n");
}

#[test]
fn split_by_code_point_evaluates_separator_once() {
    assert_eq!(
        run("印\"😀汉\"之长\n\"😀汉\"\n拆印\"\"\n长\n印其\n\"a::b\"\n拆\"::\"\n印其"),
        "2\n\n2\n[ 'a', 'b' ]\n"
    );
}

#[test]
fn sum_uses_a_private_demand_loaded_prelude() {
    assert_eq!(
        run("立计受表则和\n列3与4乃表\n印求和以表\n印求计以空列"),
        "7\n0\n"
    );
    assert_eq!(run("立和受表则长\n列3与4\n和\n印其"), "2\n");
    let js = compile("立计受表则和").unwrap();
    let url = format!(
        "data:text/javascript,{}",
        js.as_bytes()
            .iter()
            .map(|b| format!("%{b:02X}"))
            .collect::<String>()
    );
    assert_eq!(
        run_js_with_node(&format!(
            "console.log(Object.keys(await import('{url}')).join())"
        ))
        .unwrap(),
        "计\n"
    );
    assert_eq!(load_single_source("立例则1", "例.码").unwrap().fns.len(), 1);
}

#[test]
fn jumps_target_nearest_loop_and_end_the_path() {
    assert_eq!(run("列1与2乃表\n遍表得甲\n0乃计\n复计小于4\n计加1乃计\n若计等于1则续\n若计等于3则止\n印甲乘10加计\n也\n也\n印其"), "12\n22\n[ 1, 2 ]\n");
    for s in [
        "止",
        "立错受x则若x则续",
        "复真\n止\n1\n也",
        "复真\n续乃名\n也",
    ] {
        let error = compile(s).unwrap_err().to_string();
        assert!(
            error.contains("循环") || error.contains("终止") || error.contains("不可达"),
            "{error}"
        );
    }
}

#[test]
fn finally_on_normal_return_jump_and_failure() {
    let src = r#"立留名受名则印名
立查受数
  试
    若数等于0则返42
    若数等于1则崩"出错"
    数加1
  败得错
    印错之消息
    7
  终
    求留名以其
  也
也
印求查以0
印求查以1
印求查以2
列1与2与3乃表
遍表得项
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
也"#;
    assert_eq!(run(src), "0\n42\n出错\n1\n7\n2\n3\n1\n2\n清\n内\n");
    let flat = ma::layout::render(src, "语法.码", ma::layout::Style::Compact).unwrap();
    assert_eq!(
        ma::layout::render(&flat, "语法.码", ma::layout::Style::Pretty).unwrap(),
        src
    );
}

#[test]
fn finally_keeps_frames_and_visibility() {
    let source = "立计受n\n试\n若n等于0则返0\n返求计以n减1\n终\n印n\n也\n也\n印求计以3";
    assert_eq!(run(source), "0\n1\n2\n3\n0\n");
    assert_eq!(
        run("立例受数\n试\n数加1乃数\n返7\n终\n印其\n返数\n也\n也\n印求例以1"),
        "1\n2\n"
    );
    for src in [
        "终",
        "试\n1\n也",
        "试\n1\n终\n2\n终\n3\n也",
        "试\n1\n败得错\n1\n终\n印错\n也",
    ] {
        assert!(compile(src).is_err(), "{src}");
    }
}

#[test]
fn groups_end_calls_and_isolate_argument_separators() {
    assert_eq!(run("立倍受数则乘2\n立合受甲与乙则甲加乙\n印(求倍以2)加1\n印求合以(求合以1与2)与(3加4)乘2\n印(列5与8)第1"), "5\n17\n8\n");
    for bad in ["印()", "印(2加3", "印2)", "印(2乃甲)", "印(2与3)"] {
        assert!(compile(bad).is_err(), "{bad}");
    }
}

#[test]
fn power_is_right_associative_and_binds_below_signs() {
    assert_eq!(
        run("印2幂3幂2\n印(2幂3)幂2\n印-2幂2\n印负2幂2\n印负(2幂2)\n印2幂-2\n印3乘2幂3"),
        "512\n64\n4\n4\n-4\n0.25\n24\n"
    );
    assert!(compile("印真幂2").is_err());
}

#[test]
fn update_binds_once_and_only_after_success() {
    let src = r#"2乃总
总自加3乘2
印其
总自幂2
总自减4
总自除3
总自乘2
总自余7
若真则总自加印2
印总
"a"乃文
文自拼"b"
印其
假乃旗
旗自且印真
旗自或真
旗自或印假
印旗
试
  总自加(列1)第3
败得错
  印总
也
1乃「两数之和」
「两数之和」自加1
印其"#;
    assert_eq!(run(src), "8\n2\n7\nab\ntrue\n7\n2\n");
    for src in [
        "甲自加1",
        "1乃甲\n甲自加2乃乙",
        "1乃甲\n甲自加真",
        "1乃甲\n印(甲自加1)",
        "录源为1乃项\n项之源自加1",
    ] {
        assert!(compile(src).is_err(), "{src}");
    }
}

#[test]
fn a_field_ending_in_zi_is_not_an_update_target() {
    for field in ["源自", "「源自」"] {
        let src = format!("立取值受项则项之{field}加1\n录源自为4乃项\n印求取值以项");
        assert_eq!(run(&src), "5\n");
    }
    assert!(compile("立取值受项则项之源自加1\n印求取值以(录源为4)").is_err());
}

#[test]
fn coalescing_is_lazy_and_keeps_non_null_falsey_values() {
    let src = r#"立补受x则x否则印7
印空
印空等于空
印空不等0
印0否则印9
印假否则印真
印""否则印"无"
印空否则空否则2加3
印求补以空
印求补以1
空乃值
值自否则5
值自否则印9
印其加1
若真则印空否则3否印4"#;
    assert_eq!(run(src), "null\ntrue\ntrue\n0\nfalse\n\n5\n7\n7\n1\n6\n3\n");
    for bad in ["空加1", "1否则真", "空幂2", "若空则印1"] {
        assert!(compile(bad).is_err(), "{bad}");
    }
}

#[test]
fn nullable_results_preserve_type_across_branches_returns_and_lists() {
    let src = r#"立补受值与默认则值否则默认
立择受选则若选则空否9
立早受选
若选则返2
返空
也
印(求择以真)否则0
印(求早以真)否则9
印求补以空与"无"
印求补以3与4
列空与8与空乃表
印表第0否则5
印表第1否则0
印(列1与空)第1等于空"#;
    assert_eq!(run(src), "0\n2\n无\n3\n5\n8\ntrue\n");
    for src in [
        "列空与1与真",
        "立例受选则若选则空否1\n印(求例以假)加1",
        "立例受选\n若选则返空\n若选则返1\n真\n也",
    ] {
        assert!(compile(src).is_err(), "{src}");
    }
}

#[test]
fn safe_access_short_circuits_only_at_null_and_evaluates_once() {
    let src = r#"立名受人则人?之好友?之名否则"无名"
立见受值
印"见"
值
也
立首受表则表?第(印0)否则9
印求名以空
录名为"甲"乃小明
录好友为小明乃人
印求名以人
印(求见以人)?之好友?之名
印(印空)?之名等于空
印求首以空
印求首以列8
印(印"😀")?之长
试
  印(列1)?第2否则7
败得错
  印错之路径
  0
也"#;
    assert_eq!(
        run(src),
        "无名\n甲\n见\n甲\nnull\ntrue\n9\n0\n8\n😀\n1\n$[2]\n"
    );
    for src in [
        "印空之名",
        "印空第0",
        "印真?之名",
        "印(列1)?第假",
        "印(列1)?第0加1",
    ] {
        assert!(compile(src).is_err(), "{src}");
    }
}

#[test]
fn optional_json_validates_present_values_and_normalizes_missing_fields() {
    let src = r#"型玩家
name乃文
score乃可空数
也
立查受址
索址
定列可空玩家
映其?之score否则0
也
印求查以"data:application/json,[null,{\"name\":\"a\"},{\"name\":\"b\",\"score\":null},{\"name\":\"c\",\"score\":9}]"
立得分受址
索址
?之score否则42
也
印求得分以"data:application/json,{}"
印求得分以"data:application/json,null"
立表受址
索址
定可空列数
?第0否则6
也
印求表以"data:application/json,null"
索"data:application/json,{\"name\":\"x\"}"
定玩家
印之score等于空"#;
    assert_eq!(run(src), "[ 0, 0, 0, 9 ]\n42\n42\n6\ntrue\n");
    let read =
        compile("型玩家\nname乃文\nscore乃可空数\n也\n立查受址\n索址\n定列可空玩家\n也").unwrap();
    for (payload, path) in [
        (r#"[{"name":"a","score":"bad"}]"#, "$[0].score"),
        ("[{}]", "$[0].name"),
        (r#"[{"name":null}]"#, "$[0].name"),
    ] {
        let error = run_js_with_node(&format!(
            "{read}\nawait 查('data:application/json,{payload}')"
        ))
        .unwrap_err();
        assert!(error.to_string().contains(path), "{error}");
    }
}

#[test]
fn handbook_example_skips_invalid_data_and_stops_at_the_end_marker() {
    let spec = include_str!("../docs/advanced.md");
    let src = spec
        .split_once("## 异常与清理")
        .unwrap()
        .1
        .split_once("```ma\n")
        .unwrap()
        .1
        .split_once("\n```")
        .unwrap()
        .0;
    let cases = r#"录无效为假与结束为假与值为5乃甲
录无效为真与结束为假与值为10乃乙
录无效为假与结束为假与值为空乃丙
录无效为假与结束为真与值为300乃丁
录无效为假与结束为假与值为500乃戊
印求汇总以(列甲与乙与丙与丁与戊)"#;
    assert_eq!(run(&format!("{src}\n{cases}")), "读取结束\n5\n");
}

#[test]
fn optional_slots_accept_present_values_and_safe_reads_ignore_inherited_properties() {
    let src = r#"立查受项则项?之值否则9
录名为"甲"乃项
印项?之值否则3
印项?之constructor等于空
印求查以项
列1与2
定列可空数
推3
推空
印其
5
定可空数
印其否则0"#;
    assert_eq!(run(src), "3\ntrue\n9\n[ 1, 2, 3, null ]\n5\n");
    assert!(compile("录名为1乃项\n印项之值").is_err());
}

#[test]
fn unconditional_cleanup_overrides_hidden_return_type() {
    assert_eq!(
        run("立任务\n试\n返1\n终\n返\"完成\"\n也\n也\n印求任务拼\"。\""),
        "完成。\n"
    );
    assert!(compile("立错受旗\n试\n返1\n终\n若旗则返\"完成\"\n也\n也").is_err());
}

#[test]
fn omitted_coalescing_left_side_uses_current_value() {
    assert_eq!(run("立免受额\n否则7\n也\n印求免以空\n印求免以0"), "7\n0\n");
    assert_eq!(run("空\n否则5乃甲\n印甲"), "5\n");
}

#[cfg(feature = "agent-tools")]
#[test]
fn sampling_grammar_exposes_nullable_atoms_and_grouped_access() {
    use ma::parser::grammar::{function_grammar, Naming};
    let grammar = function_grammar("立查受项", Naming::Zh, &["值".into()], Some(3)).unwrap();
    for token in ["空", "否则", "?之", "?第", "(", ")", "幂"] {
        assert!(grammar.contains(&format!("\"{token}\"")), "missing {token}");
    }
}

#[test]
fn decoder_does_not_expose_unchecked_extra_fields() {
    let src = r#"型人
名乃文
也
索"data:application/json,{\"名\":\"甲\",\"薪\":\"x\"}"
定人
印(其?之薪否则0)加1"#;
    assert_eq!(run(src), "1\n");
}

#[test]
fn nullable_tail_recursion_infers_the_base_cases() {
    let src = "立递受n\n若n等于0则返空\n求递以n减1\n也\n立号受n\n若n等于0则返空\n若n等于1则返1\n求号以n减2\n也\n印(求递以3)否则5\n印(求号以8)否则9\n印(求号以7)否则9";
    assert_eq!(run(src), "5\n9\n1\n");
    assert!(compile("立环受甲则列求环以甲").is_err());
}

#[test]
fn recursive_value_inside_a_list_is_not_a_tail_result() {
    assert!(compile("立错受n则列1与求错以n").is_err());
    assert_eq!(
        run("立查受n则若n等于0则空否求查以n减1\n印(求查以3)否则5"),
        "5\n"
    );
}

#[test]
fn generic_safe_reads_accept_optional_items_and_stronger_later_requirements() {
    let src = r#"立首受表则表?第0否则1
列空与2乃数表
印求首以数表
印求首以列4
立取岁受人
人?之名否则0
人之岁
也
录名为1与岁为2乃甲
印求取岁以甲"#;
    assert_eq!(run(src), "1\n4\n2\n");
    assert!(compile("立错受人\n人?之名否则0\n人之岁\n也\n印求错以空").is_err());
}

#[test]
fn nullable_slots_preserve_write_type_without_unsound_branch_narrowing() {
    let slot = "空\n定可空数乃额\n3乃额\n印额加1\n空乃额\n印额\n额自否则5\n印额加1";
    assert_eq!(run(slot), "4\nnull\n6\n");
    assert!(compile("空\n定可空数乃额\n3乃额\n若真则空乃额\n印额加1").is_err());
    assert!(compile("空\n定可空数乃额\n3乃额\n\"错\"乃额").is_err());
}

#[test]
fn whole_words_win_over_action_and_literal_prefixes() {
    let src="空乃止\n止否则3\n印其\n空乃续\n续否则4\n印其\n1乃复利\n复利自加2\n印复利\n立取受试题与遍历与真心与假期与空列表与型别\n试题加遍历加真心加假期加空列表加型别\n也\n印求取以1与2与3与4与5与6";
    assert_eq!(run(src), "3\n4\n3\n21\n");
}

#[test]
fn both_sides_of_conditional_updates_support_result_binding() {
    let src = "1乃计\n若假则2否计自加1乃额\n印额\n若真则计自加1否2乃余款\n印余款";
    assert_eq!(run(src), "2\n3\n");
    assert!(compile("1乃计\n若真则计自加1乃额").is_err());
}

#[test]
fn ranges_are_inclusive_numeric_lists() {
    let src = r#"印1至6
印1至5步2
印10至1步-2
印-3至-1
印3至3步-1
印1至0
印1至3步-1
印求和以1至6
印(10至2步-2)第2
1至6乃原
筛其余2等于0
映其幂2
和
印其
印原之长"#;
    assert_eq!(run(src), "[ 1, 2, 3, 4, 5, 6 ]\n[ 1, 3, 5 ]\n[ 10, 8, 6, 4, 2 ]\n[ -3, -2, -1 ]\n[ 3 ]\n[]\n[]\n21\n6\n56\n6\n");
}

#[test]
fn range_bounds_take_arithmetic_and_preserve_comparisons_and_names() {
    let src = r#"立取段受表与步长
  0至表之长减1步步长
也
印求取段以(列1与2与3)与2
印1加1至2幂3加1步1加2
印1至少1且2至多3
印(1至2)之长等于2
录起为1与尾为6与间隔为2乃段
印段之起至段之尾步段之间隔
2乃同步
印同步至4
印"至步""#;
    assert_eq!(
        run(src),
        "[ 0, 2 ]\n[ 2, 5, 8 ]\ntrue\ntrue\n[ 1, 3, 5 ]\n[ 2, 3, 4 ]\n至步\n"
    );
    let compact = ma::layout::render(src, "区间.码", ma::layout::Style::Compact).unwrap();
    assert_eq!(
        ma::layout::render(&compact, "区间.码", ma::layout::Style::Pretty).unwrap(),
        src
    );
}

#[test]
fn range_loops_capture_inputs_once_and_isolate_the_iteration_variable() {
    let src = r#"立记受值
  印值
也
6乃末
2乃距
99乃i
遍(求记以1)至(求记以末)步(求记以距)得i
  0乃末
  99乃距
  若i等于3则续
  印i
  i自加10
也
印其
印i
遍10至1步-2得i
  若i小于7则止
  印i
也
遍1至0得i
  印0
也"#;
    assert_eq!(run(src), "1\n6\n2\n1\n5\n99\n99\n10\n8\n");
}

#[test]
fn ranges_propagate_effects_and_respect_item_scope() {
    let src = r#"立取值受n
  遍1至n步(索"data:application/json,2")得i
    印i
  也
也
求取值以5
列2与3
映(1至其)之长
印其"#;
    assert_eq!(run(src), "1\n3\n5\n[ 2, 3 ]\n");
    assert!(compile("列1与2\n映1至其步(印1)").is_err());
}

#[test]
fn direct_range_loops_do_not_materialize_the_list() {
    let src = "立首受n\n遍1至n得i\n返i\n也\n0\n也\n印求首以9007199254740991\n印求首以0";
    let js = compile(src).unwrap();
    let body = js.split_once("export function 首(").unwrap().1;
    assert!(
        body.contains("for (let ") && !body.contains("$range("),
        "{body}"
    );
    assert_eq!(run_js_with_node(&js).unwrap(), "1\n0\n");
}

#[test]
fn invalid_ranges_report_the_offending_part() {
    for (src, message) in [
        ("1至", "终点"),
        ("1至2步", "步长"),
        ("1至2至3", "至"),
        ("1至5步0", "步长"),
        ("1.2至2", "起点"),
        ("1至9007199254740992", "终点"),
        ("真至3", "起点"),
        ("遍1至\"3\"得i\n印i\n也", "终点"),
        ("1至2步空", "步长"),
    ] {
        let error = compile(src).unwrap_err().to_string();
        assert!(error.contains(message), "{src}: {error}");
    }
    let src = r#"立测试受始与末与距
  试
    始至末步距
  败得错
    印错之路径
    空列
  也
  试
    遍始至末步距得i
      印i
    也
    0
  败得错
    印错之路径
    0
  也
  0
也
求测试以0.5与3与1
求测试以0与9007199254740992与1
求测试以3与1与0
求测试以1与3与0.5"#;
    assert_eq!(
        run(src),
        "区间.起点\n区间.起点\n区间.终点\n区间.终点\n区间.步长\n区间.步长\n区间.步长\n区间.步长\n"
    );
}

#[test]
fn one_number_retains_integer_precision_and_checks_mixed_arithmetic() {
    let src = r#"立递增受值则加1
印求递增以9007199254740992
印求递增以1.5
印1除2
印18446744073709551615减1
印9007199254740993余2
印负9007199254740993
印9007199254740993等于9007199254740992
印化数"9007199254740993"
试
  印化文(18446744073709551615加1)
败得错
  印"溢出"
也
试
  印化文(9007199254740993加0.5)
败得错
  印"精度"
也"#;
    assert_eq!(run(src), "9007199254740993\n2.5\n0.5\n18446744073709551614\n1\n-9007199254740993\nfalse\n9007199254740993\n溢出\n精度\n");
    for n in ["18446744073709551616", "-9223372036854775809"] {
        assert!(compile(n).is_err(), "{n}");
    }
}
