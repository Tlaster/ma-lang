use super::*;
fn check(s: &str) -> Result<TypedProgram> {
    typecheck_program(&crate::loader::load_single_source(s, "类型.码")?)
}
const TOP: &str = "立热榜受用户\n筛之活跃且之年龄大于17\n依之分数降排\n留5取姓名\n也";
const ROW: &str = "型榜项\n活跃乃布尔\n年龄乃数\n分数乃数\n姓名乃文\n也";

#[test]
fn generic_top_and_concrete_decoder() {
    let lib = check(TOP).unwrap();
    let f = &lib.fns[0];
    assert_eq!(
        f.effect,
        Effect {
            is_async: false,
            purity: Purity::Pure
        }
    );
    assert!(matches!(&f.ret_type, Type::List(t) if matches!(t.as_ref(), Type::Var(_))));

    let remote = TOP.replace("受用户", "受地址\n索地址");
    let err = check(&remote).unwrap_err().to_string();
    assert!(err.contains("分数") && err.contains("姓名") && err.contains('定'));

    let fixed = remote.replace("索地址", "索地址\n定列榜项");
    let api = check(&format!("{ROW}\n\n{fixed}")).unwrap();
    assert_eq!(api.fns[0].ret_type, Type::List(Box::new(Type::Str)));
    assert_eq!(
        api.fns[0].effect,
        Effect {
            is_async: true,
            purity: Purity::Impure
        }
    );
    assert!(check("立拉取受地址\n索地址\n筛之年龄大于17\n取姓名\n连\",\"\n也").is_ok());
}

#[test]
fn current_and_type_errors() {
    let unknown = check("立挑受用户则筛之年龄至少年龄")
        .unwrap_err()
        .to_string();
    assert!(unknown.contains("未知变量") && unknown.contains("年龄"));
    for src in [
        "立甲则其",
        "立甲则加1",
        "立甲则升排",
        "印其",
        "立透传受地址则索地址",
        "立甲则空列",
        "立甲则空加1",
        "立错则列1与\"二\"",
        "立错则\"一\"加2",
        "立错\n1乃甲\n真乃甲\n也",
    ] {
        assert!(check(src).is_err(), "{src}");
    }
    assert!(check("立甲\n空列\n定列数\n也").is_ok());
    assert!(check("立挑受用户与年龄则筛之年龄至少年龄").is_ok());
    let pay =
        check("立算薪受底薪与加班费与税率\n加加班费\n若大于5000则减200否其\n乘税率\n也").unwrap();
    assert_eq!(pay.fns[0].ret_type, Type::Num);
    assert!(check("立选受数\n若小于0则返0否其\n也").is_ok());
    assert!(check("立选受数\n若小于0则崩\"越界\"否其\n也").is_ok());
    assert!(check("立错受数\n若小于0则真否其\n也").is_err());
}

#[test]
fn effects_reach_callers_and_restrict_collection_expressions() {
    let log = "立记受数则印数";
    let local = check(log).unwrap();
    assert_eq!(
        local.fns[0].effect,
        Effect {
            is_async: false,
            purity: Purity::Impure
        }
    );
    let cycle = "立甲受数\n若小于1则返\"止\"\n求乙以数减1\n也\n立乙受数\n索\"data:application/json,%22ok%22\"\n定文\n求甲以数减1\n也";
    let typed = check(cycle).unwrap();
    assert_eq!(typed.fns.len(), 2);
    assert!(typed
        .fns
        .iter()
        .all(|f| f.effect.is_async && f.effect.purity == Purity::Impure));
    for action in ["筛求记以其", "映求记以其", "依求记以其降排", "组求记以其"]
    {
        let src = format!("{log}\n立测受表\n{action}\n也");
        assert!(check(&src).unwrap_err().to_string().contains("同步纯"));
    }
    let fetch = "立查受址\n索址\n定文\n也\n立测受表\n映求查以其\n也";
    assert!(check(fetch).unwrap_err().to_string().contains("同步纯"));
}
fn list_of(t: Type) -> Type {
    Type::List(Box::new(t))
}
#[test]
fn short_pipeline_types() {
    for (s, t) in [
        (
            "立词频受文本\n拆\" \"\n筛不等\"\"\n组其\n依之组之长降排\n留10取键\n也",
            list_of(Type::Str),
        ),
        (
            "立标签受文本\n拆\",\"\n筛不等\"\"\n去重\n留5连\"|\"\n也",
            Type::Str,
        ),
        (
            "立实薪受薪资\n若至多3000则返其\n若至多8000则返其乘0.9加300\n乘0.8加1100\n也",
            Type::Num,
        ),
    ] {
        assert_eq!(check(s).unwrap().fns[0].ret_type, t);
    }
    assert!(check("立错受表\n组其\n依之组降排\n也")
        .unwrap_err()
        .message
        .contains("Ord"));
}
#[test]
fn group_keys() {
    let helper = "立频排受表\n组其\n依之组之长降排\n也";
    let p = check(&format!(
        "{helper}\n立甲则求频排以列1\n立乙则求频排以列\"词\""
    ))
    .unwrap();
    for (idx, t) in [(1, Type::Num), (2, Type::Str)] {
        assert_eq!(
            p.fns[idx].ret_type,
            list_of(Type::Record(
                [("键".into(), t.clone()), ("组".into(), list_of(t))].into(),
                None
            ))
        );
    }
    assert!(check("立错\n列列1\n组其\n也")
        .unwrap_err()
        .message
        .contains("Eq"));
}
#[test]
fn row_instances() {
    let src=format!("{TOP}\n立甲\n录活跃为真与年龄为20与分数为2与姓名为\"x\"与「其他」为1乃人\n求热榜以列人\n也\n立乙\n录活跃为真与年龄为20与分数为\"a\"与姓名为3乃人\n求热榜以列人\n也");
    let p = check(&src).unwrap();
    assert_eq!(p.fns[1].ret_type, list_of(Type::Str));
    assert_eq!(p.fns[2].ret_type, list_of(Type::Num));
    assert!(check(&src.replace("分数为2", "分数为真"))
        .unwrap_err()
        .message
        .contains("Ord"));
    assert!(check(&src.replace("与姓名为3", "")).is_err());
}
#[test]
fn warns_about_generation_loops_without_rejecting_valid_code() {
    let source = "立例受x与y\ny乃y\nx加1乃x\nx加1乃x\nx加1乃x\nx加1乃x\n也";
    let p = check(source).unwrap();
    assert_eq!(p.warnings.len(), 2);
    assert!(p.warnings[0].contains("自赋值") && p.warnings[0].contains("y"));
    assert!(p.warnings[1].contains("连续重复"));
    assert!(check("立例受x\nx减1乃x\nx减1乃x\n也")
        .unwrap()
        .warnings
        .is_empty());
    assert!(check("立例受x\n印x\n印x\n印x\n也")
        .unwrap()
        .warnings
        .is_empty());
    assert!(check("立例受x\n返x\nx\n也")
        .unwrap_err()
        .message
        .contains("不可达"));
}
#[test]
fn branch_effects() {
    let p = check("立甲受数\n若大于5000则印\"高额\"\n乘0.9\n也").unwrap();
    assert_eq!(p.fns[0].ret_type, Type::Num);
    assert_eq!(
        p.fns[0].effect,
        Effect {
            is_async: false,
            purity: Purity::Impure
        }
    );
    assert!(check("立例受数则若小于0则返\"错\"否其").is_err());
    assert!(!check("立例受数\n若大于0则减1\n也")
        .unwrap()
        .warnings
        .is_empty());
}
#[test]
fn nested_decoder() {
    assert!(check("立查受地址\n索地址\n取姓名\n定列文\n也").is_ok());
    assert!(check("立查受地址\n索地址\n取子项\n映之姓名\n也").is_err());
    assert!(check("型甲\n值乃列甲\n也\n立甲受a\n定甲\n也").is_ok());
    assert!(check("型甲\n值乃甲\n也\n立甲受a\n定甲\n也").is_err());
}
#[test]
fn bool_subscript_can_select_a_dictionary_key() {
    assert!(check("立选受a则a第真\n求典乃册\n求置以册与真与7乃册\n印求选以册").is_ok());
}

#[test]
fn reject_bad_types() {
    for s in [
        "立甲受x则列x与列x",
        "立错受x则x加\"a\"",
        "立例则求没定义",
        "立错受a则a第真\n印求错以(列1)",
        "立坏受n则若n则1否2\n立测则求坏以1",
        "立例受a则求例",
        "立甲受x则x加x之值",
        "立甲受x则x等于列x",
    ] {
        assert!(check(s).is_err(), "{s}");
    }
}
#[test]
fn recursive_return_and_overloaded_length() {
    let p=check("立fib受n\n若小于2则返其\n求fib以n减1\n加求fib以n减2\n也\n立甲受表则之长\n立乙则求甲以列1\n立丙\n录长为\"长\"乃人\n人之长\n也").unwrap();
    assert_eq!(p.fns[0].ret_type, Type::Num);
    assert_eq!(p.fns[2].ret_type, Type::Num);
    assert_eq!(p.fns[3].ret_type, Type::Str);
}

#[test]
fn callers_finish_boundary_inference() {
    let src = "立拉受址\n索址\n筛之年龄大于17\n也\n求拉以\"地址\"";
    for suffix in ["取姓名", "依之分数降排"] {
        let err = check(&format!("{src}\n{suffix}")).unwrap_err().to_string();
        assert!(err.contains("类型未定") && err.contains("索"), "{err}");
        if suffix.starts_with('依') {
            assert!(err.contains("Ord"), "{err}");
        }
    }
    let t = check("立取值受址则索址\n求取值以\"地址\"\n定文").unwrap();
    assert_eq!(t.fns[0].boundaries[0].ty, Type::Str);
}
#[test]
fn absent_current_does_not_become_unit() {
    for src in [
        "若真\n否\n也\n印其",
        "试\n败得错\n也\n印其",
        "立测\n若真\n崩\"x\"\n否\n也\n印其\n也",
    ] {
        assert!(check(src).unwrap_err().message.contains("当前值"));
    }
    assert!(check("若真\n否\n也\n印1").is_ok());
    assert!(check("1\n若假\n2\n否\n也\n印其").is_ok());
    assert!(check("若真\n1\n否\n也\n印其").is_err());
}
#[test]
fn conversion_inputs_follow_the_declared_types() {
    for src in [
        "印化数真",
        "印化数1",
        "印化文\"1\"",
        "立转受x则化文x\n印求转以\"1\"",
    ] {
        assert!(check(src).is_err(), "{src}");
    }
    assert!(check("立转受x则化文x\n印求转以真\n印求转以1\n印化数\"3\"").is_ok());
}
