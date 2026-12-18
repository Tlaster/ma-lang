use super::*;
use std::fs::write;
use std::path::PathBuf;
fn tempfile_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "{}-{}-{}",
        label,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&dir).unwrap();
    dir
}
#[test]
fn test_single_file_isolation_ignores_siblings() {
    let dir = tempfile_dir("ma_iso");
    std::fs::write(dir.join("甲.码"), "立同名则1").unwrap();
    std::fs::write(dir.join("乙.码"), "立同名则2").unwrap();
    let prog = load_project(&dir.join("甲.码"), None).unwrap();
    assert_eq!(prog.fns.len(), 1);
    assert_eq!(prog.fns[0].name, "同名");
}

#[test]
fn test_directory_pool_tree_shakes_unused_and_detects_duplicates() {
    let dir = tempfile_dir("ma_pool");
    std::fs::write(dir.join("主.码"), "印求入口").unwrap();
    std::fs::write(dir.join("业务.码"), "立入口则求辅助\n立辅助则42").unwrap();
    std::fs::write(dir.join("死码.码"), "立未用则99").unwrap();
    let prog = load_project(&dir, None).unwrap();
    let mut names: Vec<_> = prog.fns.iter().map(|f| f.name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(names, vec!["入口", "辅助"]);

    std::fs::write(dir.join("冲突.码"), "立辅助则0").unwrap();
    let err = load_project(&dir, None).unwrap_err();
    assert!(err.to_string().contains("辅助"));
}

#[test]
fn test_pure_library_keeps_all_functions() {
    let prog = load_single_source("立一则1\n立二则2", "库.码").unwrap();
    assert!(prog.is_library);
    assert_eq!(prog.fns.len(), 2);
}

#[test]
fn unrelated_function_cannot_change_a_local_expression() {
    let dir = tempfile_dir("ma_names");
    std::fs::write(dir.join("主.码"), "立算受数则数加1\n印求算以2").unwrap();
    let before = load_project(&dir, None).unwrap();
    std::fs::write(dir.join("旁.ma"), "立数加1则99").unwrap();
    let after = load_project(&dir, None).unwrap();
    assert_eq!(after.fns.len(), 1);
    assert_eq!(before.fns[0].body, after.fns[0].body);
}
#[test]
fn type_dependencies() {
    let dir = tempfile_dir("ma_types");
    write(
        dir.join("型.码"),
        "型榜项\n姓名乃文\n也\n型未用\n值乃数\n也",
    )
    .unwrap();
    write(
        dir.join("api.ma"),
        "立热榜受地址\n索地址\n定列榜项\n也\n印求热榜以\"a\"",
    )
    .unwrap();
    let p = load_project(&dir, None).unwrap();
    assert_eq!(p.types.len(), 1);
    assert_eq!(p.types[0].name, "榜项");
    write(dir.join("other.ma"), "型榜项\n值乃数\n也").unwrap();
    assert!(load_project(&dir, None)
        .unwrap_err()
        .message
        .contains("榜项"));
}
#[test]
fn entry_selection() {
    let dir = tempfile_dir("ma_entry");
    write(dir.join("a.ma"), "印1").unwrap();
    write(dir.join("b.码"), "印2").unwrap();
    assert!(load_project(&dir, None).is_err());
    let selected = load_project(&dir, Some(Path::new("b.码"))).unwrap();
    assert!(selected.body[0].span.file.ends_with("b.码"));
    write(dir.join("主.码"), "印3").unwrap();
    assert!(load_project(&dir, None).unwrap().body[0]
        .span
        .file
        .ends_with("主.码"));
    write(dir.join("main.ma"), "印4").unwrap();
    assert!(load_project(&dir, None).is_err());
    assert!(load_project(&dir, Some(Path::new("missing.ma"))).is_err());
    let p = load_single_source("立主则印1\n立未用则2", "a").unwrap();
    assert!(!p.is_library);
    assert_eq!(p.fns.len(), 1);
    assert_eq!(p.body.len(), 1);
}
#[test]
fn shared_frequency_helper() {
    let dir = tempfile_dir("ma_frequency");
    write(dir.join("通用.ma"), "立频排受表\n组其\n依之组之长降排\n也").unwrap();
    let src = "立词频受文本\n拆\" \"\n筛不等\"\"\n求频排以其\n留10取键\n也\n印求词频以\"b a\"";
    let path = dir.join("主.码");
    write(&path, src).unwrap();
    for (input, exported) in [(&dir, true), (&path, false)] {
        let program = load_project(input, None).unwrap();
        assert_eq!(program.fns.len(), 2);
        let helper = program.fns.iter().find(|f| f.name == "频排").unwrap();
        assert_eq!(helper.exported, exported);
        assert_eq!(helper.span.file == "<基础库>", !exported);
    }
    write(path, src.replace("求频排以其", "组其\n依之组之长降排")).unwrap();
    assert_eq!(load_project(&dir, None).unwrap().fns.len(), 1);
}
