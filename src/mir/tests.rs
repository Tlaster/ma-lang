use super::*;
fn lower(src: &str) -> MirProgram {
    lower_to_mir(
        &crate::typecheck::typecheck_program(
            &crate::loader::load_single_source(src, "mir.码").unwrap(),
        )
        .unwrap(),
    )
}
fn instructions(b: &MirBlock) -> Vec<&MirInstr> {
    let mut out = vec![];
    for i in &b.code {
        out.push(i);
        use MirRvalue::*;
        match &i.value {
            If(_, a, b) => {
                out.extend(instructions(a));
                if let Some(b) = b {
                    out.extend(instructions(b));
                }
            }
            While(_, a) | Each(_, _, a) => out.extend(instructions(a)),
            Try(a, _, b) | Finally(a, b) => {
                out.extend(instructions(a));
                out.extend(instructions(b));
            }
            _ => (),
        }
    }
    out
}
fn reads(m: &MirProgram, name: &str) -> Vec<OwnershipUse> {
    instructions(&m.fns[0].body)
        .iter()
        .flat_map(|i| i.reads.iter())
        .filter(|r| r.place == Place::Local(name.into()))
        .map(|r| r.usage)
        .collect()
}
fn writes(src: &str) -> Vec<(OwnershipUse, Uniqueness)> {
    instructions(&lower(src).fns[0].body)
        .into_iter()
        .filter_map(|i| i.write)
        .collect()
}
#[test]
fn last_use_and_loop_back_edge() {
    use OwnershipUse::{Clone, Move};
    let mir = lower("立测受表\n升排乃甲\n甲\n留2乃前\n甲\n弃2\n也");
    assert_eq!(reads(&mir, "甲"), vec![Clone, Move]);
    let loop_mir =
        lower("立复排受表与次数\n0乃计\n复计小于次数\n表\n降排乃新表\n计加1乃计\n也\n计\n也");
    assert_eq!(reads(&loop_mir, "表"), vec![Clone]);
}

#[test]
fn last_use_requires_a_unique_target() {
    use OwnershipUse::{Clone, Move};
    use Uniqueness::{Unique, Unknown};
    assert!(can_update_in_place(Move, Unique));
    assert!(!can_update_in_place(Move, Unknown));
    assert!(!can_update_in_place(Clone, Unique));
    assert!(!can_update_in_place(Clone, Unknown));
    assert_eq!(writes("立添受表\n推1\n也"), vec![(Move, Unknown)]);
    assert_eq!(
        writes("立内受矩阵\n矩阵第0\n推1\n也"),
        vec![(Move, Unknown)]
    );
    assert_eq!(
        writes("立新受表\n筛其大于0\n降排\n也"),
        vec![(Move, Unique)]
    );
    let alias = writes("立存受表\n筛其大于0乃原\n降排\n原\n也");
    assert_eq!(alias.len(), 1);
    let (usage, target) = alias.into_iter().next().unwrap();
    assert!(!can_update_in_place(usage, target));
}
#[test]
fn branch_and_handler_liveness() {
    for body in ["若真则印表", "试\n印其\n败得错\n印表\n也"] {
        let p = lower(&format!("立例受表\n表\n升排\n{body}\n也"));
        assert_eq!(reads(&p, "表")[0], OwnershipUse::Clone);
    }
    let p = lower("立查受表与值\n遍值得项\n表\n降排\n也\n也");
    assert_eq!(reads(&p, "表"), [OwnershipUse::Clone]);
}
#[test]
fn dump_details() {
    let p = lower("立例受表\n表\n升排\n表\n筛大于0\n降排\n也");
    let s = format_mir(&p);
    for token in [
        "Num",
        "Pure",
        "async=false",
        "Move",
        "Clone",
        "Unique",
        "Unknown",
        "in_place=true",
        "in_place=false",
    ] {
        assert!(s.contains(token), "{s}");
    }
}

#[test]
fn tail_positions_require_the_call_result_to_reach_the_caller() {
    for (body, count) in [
        ("求例以减1", 1),
        ("若大于0则返求例以减1\n其", 1),
        ("若大于0则求例以减1否求例以加1", 2),
        ("若大于0则求例以减1", 0),
        ("复小于0\n求例以加1\n也", 0),
        ("复小于0\n返求例以加1\n也", 1),
        ("若大于0则求例以减1否其\n加1", 0),
        ("求例以减1\n加求例以数减2", 0),
        ("试\n求例以减1\n败得错\n0\n也", 0),
        ("试\n崩\"罢\"\n败得错\n求例以减1\n也", 1),
        (
            "试\n试\n崩\"罢\"\n败得错\n返求例以减1\n也\n败得误\n0\n也",
            0,
        ),
    ] {
        let mir = lower(&format!("立例受数\n若等于0则返0\n{body}\n也"));
        let text = format_mir(&mir);
        assert_eq!(text.matches(" recur ").count(), count, "{text}");
    }
}

#[test]
fn tail_calls_skip_async_and_mutual_recursion() {
    let mutual = "立甲受数则若小于1则0否求乙以减1\n立乙受数则求甲以减1";
    let asynchronous = "立甲受址\n索址\n定数\n若等于0则返0\n求甲以址\n也";
    for src in [mutual, asynchronous] {
        let text = format_mir(&lower(src));
        assert!(
            text.contains("Call(") && !text.contains(" recur "),
            "{text}"
        );
    }
}
