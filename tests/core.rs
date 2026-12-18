use ma::{
    compile_checked, loader::load_single_source, run_js_with_node, typecheck::typecheck_program,
};

fn compile(src: &str) -> ma::span::Result<String> {
    let program = load_single_source(src, "新例.码")?;
    Ok(compile_checked(&typecheck_program(&program)?, false)?.0)
}

fn run(src: &str) -> String {
    run_js_with_node(&compile(src).unwrap()).unwrap()
}

#[test]
fn control_has_priority_over_bare_names_but_quotes_read_the_local() {
    for name in ["返n", "m"] {
        assert_eq!(
            run(&format!(
                "立算受n与{name}\n若真则返n否99\n0\n也\n印求算以2与9"
            )),
            "2\n"
        );
    }
    assert_eq!(run("立算受返n则「返n」\n印求算以9"), "9\n");
    assert_eq!(
        run("立试探受n与崩n\n试\n崩n\n败得错\n错之消息\n也\n也\n印求试探以\"出错\"与\"没事\""),
        "出错\n"
    );
}

#[test]
fn only_an_action_target_starts_an_update() {
    assert_eq!(
        run("录源自为3乃记录\n印记录之源自等于3\n印记录之源自加4\n1乃数\n数自加3\n印数"),
        "true\n7\n4\n"
    );
    assert!(compile("1乃数\n数自等于1").is_err());
}

#[test]
fn coalescing_does_not_force_an_otherwise_required_number_to_be_optional() {
    for expr in ["(x否则1)加(x加1)", "(x加1)加(x否则1)"] {
        let src = format!("立增受x则{expr}\n印求增以");
        assert_eq!(run(&format!("{src}1")), "3\n");
        assert!(compile(&format!("{src}空")).is_err());
    }
    assert_eq!(run("立补受x则x否则5\n印求补以空\n印求补以0"), "5\n0\n");
}

#[test]
fn optional_length_distinguishes_records_and_sequences_even_through_a_function() {
    assert_eq!(
        run("印(录长为空)?之长否则4\n印(录宽为空)?之宽否则4"),
        "4\n4\n"
    );
    let src = "立量受物则物?之长否则4\n印求量以(录长为空)\n印求量以(录长为7)\n印求量以\"天\"\n印求量以(列1与2)";
    assert_eq!(run(src), "4\n7\n1\n2\n");
    assert!(compile("印(录长为空)之长加1").is_err());
}

#[test]
fn tail_alternatives_contribute_only_their_base_cases() {
    for tail in [
        "若n等于1则1否求归以n减2",
        "若n等于1则返1\n求归以n减2",
        "若n不等1则求归以n减2否1",
    ] {
        let src =
            format!("立归受n\n若n等于0则返空\n{tail}\n也\n印(求归以5)否则9\n印(求归以4)否则9");
        assert_eq!(run(&src), "1\n9\n");
    }
    assert!(compile("立歧受n\n若n等于0则返空\n若n等于1则1否求歧以n减1\n加1\n也").is_err());
    assert!(compile("立歧受n则若n等于0则1否列求歧以n减1").is_err());
}

#[test]
fn narrowing_tracks_the_actual_loop_or_catch_binding() {
    for item in ["额", "项"] {
        let src = format!("空乃额\n3乃额\n若真\n遍列1得{item}\n{item}自加1\n也\n也\n印额加1");
        assert_eq!(run(&src), "4\n");
    }
    assert_eq!(
        run("空乃额\n3乃额\n试\n崩1\n败得额\n额乃额\n也\n印额加1"),
        "4\n"
    );
    assert!(compile("空乃额\n3乃额\n遍列1得项\n空乃额\n也\n印额加1").is_err());
}

#[test]
fn check_all_checks_unused_functions_types_and_each_entry_without_exporting_them() {
    use std::{fs, process::Command};
    let dir = tempfile::tempdir().unwrap();
    let other = dir.path().join("乙.码");
    fs::write(dir.path().join("主.码"), "印0").unwrap();
    let ma = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_ma"))
            .args(args)
            .arg(dir.path())
            .output()
            .unwrap()
    };
    for (source, error) in [
        ("立坏受x则1加\"两\"", "类型不匹配"),
        ("型坏\n值乃不存在\n也", "未知类型"),
        ("印1加\"两\"", "类型不匹配"),
    ] {
        fs::write(&other, source).unwrap();
        let checked = ma(&["check", "--all"]);
        assert!(!checked.status.success());
        let diagnostic = String::from_utf8(checked.stderr).unwrap();
        assert!(
            diagnostic.contains("乙.码") && diagnostic.contains(error),
            "{diagnostic}"
        );
        assert!(ma(&["compile"]).status.success());
    }
    fs::write(other, "立好受x则x加1\n印求好以4").unwrap();
    assert!(ma(&["check", "--all"]).status.success());
    assert!(!String::from_utf8(ma(&["compile"]).stdout)
        .unwrap()
        .contains("好"));
}

fn js(src: &str, script: &str) -> String {
    run_js_with_node(&format!("{}\n{script}", compile(src).unwrap())).unwrap()
}

#[test]
fn js_specialized_arithmetic_preserves_exact_and_float_boundaries() {
    let src = "立和受x与y则x加y\n立差受x与y则x减y\n立积受x与y则x乘y\n立商受x与y则x除y\n立模受x与y则x余y\n立方受x与y则x幂y";
    js(
        src,
        r#"
import assert from "node:assert/strict"
const max = 18446744073709551615n, min = -9223372036854775808n
assert.equal(和(Number.MAX_SAFE_INTEGER, 2), 9007199254740993n)
assert.equal(差(9007199254740993n, 2), Number.MAX_SAFE_INTEGER)
assert.equal(积(4294967295, 4294967295), 18446744065119617025n)
assert.equal(模(max, 97), 60)
assert.equal(模(min, -1), 0)
assert.equal(模(-8, 4), 0)
assert.equal(积(-3, 0), 0)
assert.equal(积(-0, 1), -0)
assert.equal(模(-0, 2), -0)
assert.equal(模(1, -0), NaN)
assert.equal(商(1, -0), -Infinity)
assert.equal(方(2, -1), 0.5)
assert.equal(方(2, 63), 9223372036854775808n)
assert.throws(() => 模(1, 0), /整数取余除数不能为0/)
assert.throws(() => 和(max, 1), /整数溢出/)
assert.throws(() => 差(min, 1), /整数溢出/)
assert.throws(() => 积(max, 2), /整数溢出/)
assert.throws(() => 方(2, 64), /整数溢出/)
assert.throws(() => 商(max, 1), /整数不能无损转浮点/)
assert.throws(() => 和(max, 0.5), /整数不能无损转浮点/)
"#,
    );
    assert!(!compile(src).unwrap().contains("$arith("));
}

#[test]
fn private_loop_accumulator_grows_without_slicing_prefixes() {
    let src = "立累计受表\n0乃总\n空列乃结果\n遍表得项\n总自加项\n结果\n推总乃结果\n也\n结果\n也";
    let script = r#"
const slice = Array.prototype.slice
let n = 0
Array.prototype.slice = function(...args) { n++; return slice.apply(this, args) }
const out = 累计(Array(4000).fill(1))
Array.prototype.slice = slice
console.log(out.length, out[3999], n)"#;
    assert_eq!(js(src, script), "4000 4000 0\n");
    let saved = "立留存受表\n空列\n定列数乃果\n遍表得项\n果\n推项乃果\n也\n录前为其与后为果\n也";
    assert_eq!(
        js(saved, "console.log(JSON.stringify(留存([2,3])))"),
        "{\"前\":[],\"后\":[2,3]}\n"
    );
    let shared = "立累计受表\n空列\n定列数乃果\n果乃旧\n遍表得项\n果\n推项乃果\n也\n旧\n也";
    assert_eq!(js(shared, "console.log(累计([2,3]).length)"), "0\n");
    let alias = "立留存受表\n空列\n定列数乃果\n遍表得项\n印其之长\n果\n推项乃果\n也\n果\n也";
    assert_eq!(js(alias, "留存([2,3])"), "0\n0\n");
    let input = "立添受表\n遍列2与3得项\n表\n推项乃表\n也\n表\n也";
    assert_eq!(
        js(input, "const x=[1];console.log(添(x).length,x.length)"),
        "3 1\n"
    );
}

#[test]
fn byte_accumulator_reuses_storage_across_counter_initialization_and_increment() {
    let src = include_str!("../examples/native/byte-swap/转换字节序.码");
    let script = r#"
const slice = Array.prototype.slice
let copies = 0
Array.prototype.slice = function(...args) { copies++; return slice.apply(this, args) }
const out = 转换字节序(Array.from({length: 8192}, (_, i) => i % 256))
Array.prototype.slice = slice
console.log(out.length, out[0], out[8191], copies)"#;
    assert_eq!(js(src, script), "8192 7 248 0\n");

    // The implicit current value can save an alias before or after the update.
    let saved = "求空册乃册\n其乃旧\n0乃位\n复位小于2\n求添字节以册与位乃册\n位自加1\n也\n印旧之长";
    assert_eq!(run(saved), "0\n");
    let escaped = "空列\n定列列数乃旧\n求空册乃册\n0乃位\n复位小于2\n求添字节以册与位乃册\n求推以旧与其乃旧\n位自加1\n也\n印(旧第0)之长";
    assert_eq!(run(escaped), "1\n");
}

#[test]
fn dictionaries_use_dynamic_keys_and_value_semantics() {
    let src = r#"求典乃册
求置以册与"甲"与10乃册
册乃旧
"甲"乃名
求置以册与名与11乃册
求置以册与"__proto__"与5乃册
印册第名
印求查以旧与名
印册第"乙"否则0
印册之长
印求含以册与名
求删以册与名乃后
印后第名
印求键以册
印求值以后"#;
    assert_eq!(
        run(src),
        "11\n10\n0\n2\ntrue\nnull\n[ '甲', '__proto__' ]\n[ 5 ]\n"
    );
    let generic =
        "立寻受表与键则求查以表与键\n求典\n定典数文乃册\n求置以册与2与\"有\"乃册\n印求寻以册与2";
    assert_eq!(run(generic), "有\n");
    for bad in [
        "求典乃表\n求置以表与(列1)与1",
        "求典乃表\n求置以表与2与1乃表\n求置以表与2与真",
        "求典\n定典文数乃册\n印册第1",
        "求典\n定典文数乃册\n印册第\"甲\"加1",
    ] {
        assert!(compile(bad).is_err(), "{bad}");
    }
}

#[test]
fn ordered_sets_share_membership_and_removal_with_maps() {
    let src = r#"立有受表与项则求含以表与项
求集以(列3与1与3)乃甲
求集乃乙
求入以乙与1乃乙
求入以乙与2乃乙
印求有以甲与3
印求值以(求并以甲与乙)
印求值以(求交以甲与乙)
印求值以(求差以甲与乙)
求删以乙与1乃丙
印丙之长
印乙之长
求典乃册
求置以册与"甲"与空乃册
印求有以册与"甲"
印求有以册与"乙""#;
    assert_eq!(
        run(src),
        "true\n[ 3, 1, 2 ]\n[ 1 ]\n[ 3 ]\n1\n2\ntrue\nfalse\n"
    );
    assert_eq!(run("求集\n定集文乃表\n印求含以表与\"甲\""), "false\n");
    for bad in [
        "求集以列录甲为1",
        "求集\n定集数乃表\n求含以表与假",
        "求集以列1乃表\n求交以表与(求集以列真)",
        "求集乃表\n求置以表与1与2",
    ] {
        assert!(compile(bad).is_err(), "{bad}");
    }
}

#[test]
fn guarded_recursive_records_accept_finite_values_and_reject_infinite_layouts() {
    let src = "型节点\n值乃数\n子乃列节点\n也\n立合计受根\n定节点\n之值乃总\n遍根之子得项\n总自加求合计以项\n也\n总\n也";
    let tree = "录值为2与子为空列乃叶\n录值为3与子为(列叶与叶)乃根\n印求合计以根";
    assert_eq!(run(&format!("{src}\n{tree}")), "7\n");
    assert!(compile(&format!("{src}\n{}", tree.replace("值为2", "值为真"))).is_err());
    let chain = "型节\n值乃数\n尾乃可空节\n也\n立查尾受头\n定节\n之尾?之值否则0\n也";
    assert_eq!(
        run(&format!(
            "{chain}\n录值为3乃末\n录值为2与尾为末乃首\n印求查尾以首"
        )),
        "3\n"
    );
    for bad in [
        "型环\n子乃环\n也\n立查受x\n定环\n也",
        "型甲\n子乃乙\n也\n型乙\n父乃甲\n也\n立查受x\n定甲\n也",
    ] {
        assert!(compile(bad).unwrap_err().to_string().contains("循环"));
    }
    assert!(compile("型甲\n子乃列乙\n也\n型乙\n父乃甲\n也\n立查受x\n定甲\n也").is_ok());
}

#[test]
fn external_data_decodes_recursive_schemas_and_collections_at_every_level() {
    let src = r#"型目录
名乃文
子乃列目录
统计乃典文数
标签乃集文
也
立访受址
索址
定目录
也"#;
    let script = r#"
const url = x => 'data:application/json,' + encodeURIComponent(JSON.stringify(x))
const leaf = {名:"甲",子:[],统计:{文件:3},标签:["文档","文档"],额外:true}
const tree = {名:"乙",子:[leaf],统计:{},标签:[]}
const row = (await 访(url(tree))).子[0]
console.log(row.名, row.统计.get("文件"), row.标签.size, Object.hasOwn(row,"额外"))
for (const bad of [{统计:{文件:false}},{标签:[3]},{子:[{}]}]) {
  try { await 访(url({...tree,子:[{...leaf,...bad}]})) } catch(e) { console.log(e.path) }
}"#;
    assert_eq!(
        js(src, script),
        "甲 3 1 false\n$.子[0].统计.文件\n$.子[0].标签[0]\n$.子[0].子[0].名\n"
    );
}

fn checked_module(src: &str) -> Result<String, String> {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("库.码");
    std::fs::write(&file, src).unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_ma"))
        .args(["compile", "--checked-exports"])
        .arg(file)
        .output()
        .unwrap();
    if out.status.success() {
        Ok(String::from_utf8(out.stdout).unwrap())
    } else {
        Err(String::from_utf8(out.stderr).unwrap())
    }
}

#[test]
fn checked_js_exports_validate_the_caller_once_and_keep_ma_calls_internal() {
    let src = r#"型单
价乃数
项乃列单
也
立增一受数则加1
立总受单
定单
之价乃和数
遍单之项得行
和数自加求总以行
也
和数
也
立default受数则求增一以数
立纳受表
定典文数
其第"价"否则0
也"#;
    let module = checked_module(src).unwrap();
    let script = r#"
const api = await import('data:text/javascript,' + encodeURIComponent(moduleText))
console.log(api.增一(9),api.default(1),api.总({价:3,项:[{价:6,项:[]}]}),api.纳(new Map([["价",4]])))
for (const go of [() => api.增一("9"), () => api.增一(), () => api.总({价:2,项:[{价:false}]}), () => api.纳({价:"坏"})]) {
  try { go() } catch(e) { console.log(e.path) }
}"#;
    let js = format!(
        "const moduleText = {};\n{script}",
        serde_json::json!(module)
    );
    assert_eq!(
        run_js_with_node(&js).unwrap(),
        "10 2 9 4\n增一.数\n增一\n总.单.项[0].价\n纳.表.价\n"
    );
    assert!(checked_module("立原受x则x").unwrap_err().contains("原.x"));
}

#[test]
fn external_calls_accept_literal_esm_targets_and_validate_results() {
    let src = r#"立取名受路
求外以"node:path"与"basename"与路
定文
也
印求取名以"示例/算法/算术.码""#;
    assert_eq!(run(src), "算术.码\n");
    let src = r#"列1与2乃旧
求外以"data:text/javascript,export async function add(a){a.push(3);return a}"与"add"与旧
定列数
印其之长
印旧之长
试
求外以"node:path"与"basename"与"出错"
定数
败得错
印错之路径
0
也"#;
    assert_eq!(run(src), "3\n2\n$\n");
    for bad in [
        "立坏受址则求外以址与\"f\"",
        "求外以\"node:path\"与\"basename\"与\"x\"",
        "列1\n映求外以\"m\"与\"f\"与其",
    ] {
        assert!(compile(bad).is_err(), "{bad}");
    }
    assert_eq!(run("立外受x则x加10\n列1\n映求外以其\n印其第0"), "11\n");
}

#[test]
fn ordinary_library_helpers_link_on_demand_and_yield_to_project_functions() {
    let src = r#"印求公约数以-48与18
印求「阶乘」以5
印求「阶乘」以0
印求查分身以(列"甲"与"乙"与"甲")
求词频以" 乙 甲 甲  "乃簿
印簿第"甲"
印求键以簿"#;
    assert_eq!(run(src), "6\n120\n1\n[ '甲' ]\n2\n[ '乙', '甲' ]\n");
    assert_eq!(run("立查重受表则0\n印求查分身以(列1与2与1)"), "[ 1 ]\n");
    assert_eq!(run("立阶乘受数则42\n印求「阶乘」以5"), "42\n");
    assert!(compile("印求「阶乘」以\"五\"").is_err());
    let js = compile("立算受数则求「阶乘」以数").unwrap();
    assert!(!js.contains("node:fs") && !js.contains("fetch(") && !js.contains("import("));
    assert!(!js.contains("export function 阶乘"));
}

#[test]
fn demand_loaded_prelude_covers_stats_and_frequency_without_new_syntax() {
    let src = r#"列2与-3与7乃账
印求绝对以(账第1)
印求积以账
印求均以账
印求均以空列
印求最小以账
印求最大以账
"乙  甲 甲 乙 丙"
拆" "
求去空以其乃词
求频排以词
取键
印其
求频数以词乃簿
印簿第"甲"
印簿第"丁"否则0"#;
    assert_eq!(
        run(src),
        "3\n-42\n2\nnull\n-3\n7\n[ '乙', '甲', '丙' ]\n2\n0\n"
    );
    assert_eq!(
        run("立频数受x则x加1\n立均受x则x乘3\n印求频数以4\n印求均以4"),
        "5\n12\n"
    );
    assert!(compile("求频数以列录甲为1").is_err());
    assert!(compile("求最大以列真与假").is_err());
    assert!(compile("求均以列\"文本\"").is_err());
    assert!(compile("求频数以列1").is_ok());
}

#[test]
fn coalescing_also_accepts_delayed_length_results_and_a_shared_fallback() {
    let src = "立量受物则物之长否则4\n立补受x则x否则x\n印(列1与2)之长否则0\n印求量以\"甲\"\n印求量以(录长为空)\n印求补以0\n印求补以空";
    assert_eq!(run(src), "2\n1\n4\n0\nnull\n");
    assert!(compile("立量受物则物之长加1\n印求量以(录长为空)").is_err());
}

#[test]
fn subscript_polymorphism_preserves_missing_and_nullable_values() {
    let src = r#"立读项受表与键则表第键否则9
立试读受表与键则表?第键否则8
立看受表与键则(求查以表与键)否则7
求典乃册
求置以册与"甲"与空乃册
印求读项以册与"甲"
印求试读以册与"乙"
印求看以册与"乙"
印求读项以(列4)与0
求典乃簿
求置以簿与1与0乃簿
印求读项以簿与1
印求看以簿与1"#;
    assert_eq!(run(src), "9\n8\n7\n4\n0\n0\n");
    assert!(
        compile("立非空受表与键则表第键加1\n求典\n定典文数乃表\n印求非空以表与\"甲\"").is_err()
    );
    assert!(compile("立取受表与键则表第键\n印求取以(列1)与\"甲\"").is_err());
}

#[test]
fn private_map_and_set_builders_avoid_per_item_copies_without_mutating_aliases() {
    let src = "立造册受表\n求典乃册\n遍表得号\n求置以册与号与号乃册\n也\n册\n也\n立造集受表\n求集乃全\n遍表得号\n求入以全与号乃全\n也\n全\n也";
    let script = r#"
const BaseMap = globalThis.Map, BaseSet = globalThis.Set
let copies = 0
globalThis.Map = class extends BaseMap { constructor(input) { super(input); if(input) copies++ } }
globalThis.Set = class extends BaseSet { constructor(input) { super(input); if(input) copies++ } }
const items = Array.from({length:1000},(_,i)=>i)
const m = 造册(items), s=造集(items)
globalThis.Map = BaseMap
globalThis.Set = BaseSet
console.log(m.size,m.get(999),s.size,copies)"#;
    assert_eq!(js(src, script), "1000 999 1000 0\n");
    let saved = "求典乃册\n遍列1与2得号\n求置以册与号与号乃册\n也\n印其之长\n印册之长";
    assert_eq!(run(saved), "0\n2\n");
    let shadow = "立入受表与项则表\n求集乃全\n遍列1与2得号\n求入以全与号乃全\n也\n印全之长";
    assert_eq!(run(shadow), "0\n");
}

#[test]
fn generic_safe_fields_read_typed_recursive_records_without_losing_required_fields() {
    let src = "型人\n名乃文\n属乃列人\n也\n立取名受人则人?之名否则\"佚名\"\n录名为\"甲\"与属为空列\n定人乃用户\n印求取名以用户";
    assert_eq!(run(src), "甲\n");
    assert!(compile(
        &src.replace("名乃文", "名乃数")
            .replace("名为\"甲\"", "名为1")
    )
    .is_err());
    assert!(compile("立读受表则表第(列1)").is_err());
    assert!(compile("立问受表则求含以表与(录人为1)").is_err());
}

#[test]
fn checked_recursive_boundary_accepts_shared_children_and_diagnoses_back_edges() {
    let module = checked_module("型树\n子乃列树\n也\n立度受根\n定树\n之子之长\n也").unwrap();
    let script = r#"
const api = await import('data:text/javascript,' + encodeURIComponent(moduleText))
const leaf = {子:[]}
const tree = {子:[leaf,leaf]}
console.log(api.度(tree))
tree.子.push(tree)
try { api.度(tree) } catch(e) { console.log(e.path) }"#;
    let js = format!(
        "const moduleText = {};\n{script}",
        serde_json::json!(module)
    );
    assert_eq!(run_js_with_node(&js).unwrap(), "2\n度.根.子[2]\n");
}
