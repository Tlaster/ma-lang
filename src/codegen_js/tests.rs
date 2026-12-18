use crate::{compile_path_to_js, run_path};
use std::{fs, process::Command};
use tempfile::tempdir;

fn run(src: &str) -> String {
    let dir = tempdir().unwrap();
    let p = dir.path().join("main.ma");
    fs::write(&p, src).unwrap();
    run_path(&p, None).unwrap().trim_end_matches('\n').into()
}
fn run_export(src: &str, driver: &str) -> String {
    run_modules(&[src], driver)
}
fn run_modules(modules: &[&str], driver: &str) -> String {
    let tmp = tempdir().unwrap();
    let dir = tmp.path();
    for (i, src) in modules.iter().enumerate() {
        fs::write(dir.join(format!("{i}.ma")), src).unwrap()
    }
    let (js, _) = compile_path_to_js(dir, None, false).unwrap();
    fs::write(dir.join("lib.mjs"), &js).unwrap();
    fs::write(dir.join("driver.mjs"), driver).unwrap();
    let out = Command::new("node")
        .current_dir(dir)
        .arg("driver.mjs")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}\n{js}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout)
        .unwrap()
        .trim_end_matches('\n')
        .into()
}

#[test]
fn materialized_ranges_and_counted_loops_agree_at_integer_boundaries() {
    let src = r#"立序列受a与b与s则a至b步s
立遍历受a与b与s
  空列
  定列数乃表
  遍a至b步s得i
    表
    推i乃表
  也
  表
也"#;
    let driver = r#"
        import { 序列, 遍历 } from "./lib.mjs"
        import assert from "node:assert/strict"
        const m = Number.MAX_SAFE_INTEGER
        for (const f of [序列, 遍历]) {
          assert.deepEqual(f(m-1, m, 1), [m-1, m])
          assert.deepEqual(f(-m+1, -m, -1), [-m+1, -m])
          assert.deepEqual(f(m, -m, -m), [m, 0, -m])
          assert.deepEqual(f(-m, m, m), [-m, 0, m])
          assert.throws(() => f(1, 2, NaN), /区间.步长/)
        }
        assert.throws(() => 序列(0, 0xffffffff, 1), /列表过长/)
    "#;
    run_export(src, driver);
}

#[test]
fn tail_recursive_algorithms_run_without_growing_the_stack() {
    let src = include_str!("../../examples/算法/算术.码");
    let driver = r#"
        import { 整数和, 公约数 } from "./lib.mjs"
        console.log(整数和(100000, 0), 公约数(1071, 462), 公约数(17, 0))
    "#;
    assert_eq!(run_export(src, driver), "5000050000 21 17");
}

#[test]
fn text_examples_handle_empty_input_and_unicode() {
    let src = include_str!("../../examples/算法/文本.码");
    let driver = r#"
        import { 回文, 词频 } from "./lib.mjs"
        import assert from "node:assert/strict"
        for (const text of ["", "a", "abba", "😀码😀"]) assert.equal(回文(text), true)
        assert.equal(回文("abca"), false)
        assert.equal(词频("   ").size, 0)
        assert.deepEqual([...词频(" 码  Ma 码 ")], [["码", 2], ["Ma", 1]])
    "#;
    run_export(src, driver);
}

#[test]
fn tail_arguments_read_the_old_frame_once_in_order() {
    let src = "立换受甲与乙与次
若次等于0则返甲乘100加乙
求换以印乙与印甲与次减1
也
印求换以1与2与1";
    assert_eq!(run(src), "2\n1\n201");
}

#[test]
fn tail_branches_keep_list_inputs_and_replace_the_correct_parameter() {
    let src = "立轮受次与甲与乙则若至多0则甲否求轮以减1与乙与甲";
    let driver = r#"
        import { 轮 } from "./lib.mjs"
        const a = Object.freeze([1]), b = Object.freeze([2])
        console.log(JSON.stringify([轮(100001, a, b), 轮(100000, a, b), a, b]))
    "#;
    assert_eq!(run_export(src, driver), "[[2],[1],[1],[2]]");
}

#[test]
fn tail_return_exits_the_inner_loop_and_resets_current() {
    // The loop item shadows a formal parameter. On re-entry the new value
    // must reach the function parameter, not the loop's temporary binding.
    let src = "立行受日与钱
若至多0则返钱
日加1乃甲
列甲乃表
遍表得钱
返求行以日减1与钱
也
0
也
印求行以100000与7";
    assert_eq!(run(src), "2");
}

#[test]
fn tail_recursion_keeps_the_callers_exception_handler() {
    let src = "立查受数
若等于0则崩\"计数归零\"
试
返求查以减1
败得错
错之消息
也
也
印求查以3";
    assert_eq!(run(src), "计数归零");
}
#[test]
fn pipelines_and_branches() {
    let code = "立算薪受底薪与加班费与税率\n加加班费\n若大于5000则减200否其\n乘税率\n也";
    assert_eq!(
        run(&format!(
            "{code}\n印求算薪以4750与250与1\n印求算薪以4750与251与1"
        )),
        "5000\n4801"
    );
    let fib = "立斐受数\n若小于2则返其\n求斐以数减1\n加求斐以数减2\n也\n印求斐以10";
    assert_eq!(run(fib), "55");
    let freq = "立词频受文本\n拆\" \"\n筛不等\"\"\n组其\n依之组之长降排\n留10取键\n也";
    let driver = r#"
        import { 词频 } from "./lib.mjs"
        for (const s of ["码 省  码 快 码 省", "10 2 2 10", "  ", "a\tb c"]) {
            console.log(JSON.stringify(词频(s)))
        }
    "#;
    assert_eq!(
        run_export(freq, driver),
        "[\"码\",\"省\",\"快\"]\n[\"10\",\"2\"]\n[]\n[\"a\\tb\",\"c\"]"
    );
    let one = "立扣受数\n数乃甲\n若大于5000则减200乃甲\n甲\n也\n印求扣以5000\n印求扣以5001";
    assert_eq!(run(one), "5000\n4801");
    let two = "立扣受数\n若大于5000则减200否其乃甲\n甲\n也\n印求扣以5000\n印求扣以5001";
    assert_eq!(run(two), "5000\n4801");
    assert_eq!(
        run("立旁受数\n若大于5000则印\"高\"\n乘2\n也\n印求旁以5001"),
        "高\n10002"
    );
    assert_eq!(run("印1乃甲\n印甲"), "1\n1");
}

#[test]
fn exported_functions_preserve_old_values() {
    let src = "立添受表\n推1\n也\n立内受矩阵\n矩阵第0\n推1\n也\n立排受表\n升排\n也\n立存受表\n筛其大于0乃原\n降排\n原\n也";
    let driver = r#"
        import { 添, 内, 排, 存 } from "./lib.mjs"
        const xs = [10, 2], rows = [[0]]
        const out = [添(xs), 排(xs), 内(rows), 存([2, 10])]
        console.log(JSON.stringify([xs, rows, ...out]))
    "#;
    assert_eq!(
        run_export(src, driver),
        "[[10,2],[[0]],[10,2,1],[2,10],[0,1],[2,10]]"
    );
}

#[test]
fn validate_before_filtering_and_catch_errors() {
    let src = "立拉取受地址\n试\n索地址\n筛之年龄大于17\n留1取姓名\n连\",\"\n败得错\n\"校验失败\"\n也\n也";
    let driver = r#"
        import { 拉取 } from "./lib.mjs"
        const valid = { 年龄: 18, 姓名: "林" }
        for (const row of [valid, {年龄: "18", 姓名: "林"}, {年龄: 10}, {年龄: 10, 姓名: null}]) {
            const data = encodeURIComponent(JSON.stringify([row]))
            console.log(await 拉取("data:application/json," + data))
        }
    "#;
    assert_eq!(run_export(src, driver), "林\n校验失败\n校验失败\n校验失败");
    assert_eq!(run("试\n列1乃表\n表第1\n败得错\n0\n也\n印其"), "0");
}

#[test]
fn same_name_and_stable_sort() {
    let src="立挑受用户与年龄\n筛之年龄至少年龄\n也\n立热榜受用户\n筛之活跃且之年龄大于17\n依之分数降排\n留5取姓名\n也";
    assert_eq!(
        run_export(
            src,
            r#"
 import {挑,热榜} from "./lib.mjs"
 let a=[17,19,18].map(年龄=>({年龄,活跃:true,分数:2,姓名:年龄}))
 console.log(JSON.stringify([挑(a,19).length,热榜(a)]))
 "#
        ),
        "[1,[19,18]]"
    )
}

#[test]
fn group_order_and_reuse() {
    let group = "立分类受表\n组之类\n也";
    let freq = "立词频受文本\n拆\" \"\n筛不等\"\"\n组其\n依之组之长降排\n留10取键\n也";
    let driver = r#"import {分类,词频} from "./lib.mjs"
 const rows=["b","a","b"].map((类,i)=>({类,序:i+1}))
 console.log(JSON.stringify(分类(rows).map(x=>[x.键,x.组.map(y=>y.序)])))
 console.log(词频("b a a b c d e f g h i j k").join(""))"#;
    let expected = "[[\"b\",[1,3]],[\"a\",[2]]]\nbacdefghij";
    assert_eq!(run_modules(&[group, freq], driver), expected);
    let shared = "立频排受表\n组其\n依之组之长降排\n也";
    assert_eq!(
        run_modules(
            &[
                group,
                shared,
                &freq.replace("组其\n依之组之长降排", "求频排以其")
            ],
            driver
        ),
        expected
    )
}

#[test]
fn tags_and_salary() {
    let src="立标签受文本\n拆\",\"\n筛不等\"\"\n去重\n留5连\"|\"\n也\n立实薪受薪资\n若至多3000则返其\n若至多8000则返其乘0.9加300\n乘0.8加1100\n也";
    assert_eq!(
        run_export(
            src,
            r#"import {标签,实薪} from "./lib.mjs"
 console.log(JSON.stringify([",a,b,a,,,c,",",,,"," a,a "].map(标签)))
 for (let [n,s] of [[3000,3000],[3001,3000.9],[8000,7500],[8001,7500.8]]) {
  if (!(Math.abs(实薪(n)-s)<1e-8)) throw Error(n)
 }"#
        ),
        r#"["a|b|c",""," a|a "]"#
    )
}

#[test]
fn split_ambiguous_expression() {
    let src = "立合受表则和\n立甲\n列1与2乃表\n列求合以表\n也\n立乙\n求合以列1乃甲\n列甲与2\n也";
    assert_eq!(
        run_export(
            src,
            r#"import {甲,乙} from "./lib.mjs"
 console.log(JSON.stringify([甲(),乙()]))"#
        ),
        "[[3],[1,2]]"
    )
}

#[test]
fn loop_preserves_current() {
    assert_eq!(
        run("立计数受次数\n0乃计\n复计小于次数\n计加1乃计\n也\n其加计\n也\n印求计数以3"),
        "3"
    );
    assert_eq!(
        run("列1与2乃表\n0乃和数\n遍表得项\n「和数」加项乃和数\n也\n印其加和数"),
        "3"
    )
}
#[test]
fn slice_bounds() {
    let src="立首受表与n\n试\n留n\n败得错\n列0\n也\n也\n立尾受表与n\n试\n弃n\n败得错\n列0\n也\n也\n立项受表与n\n试\n表第n\n败得错\n0\n也\n也";
    assert_eq!(
        run_export(
            src,
            r#"import {首,尾,项} from "./lib.mjs"
 for (let n of [5,-1,0.5]) console.log(JSON.stringify([首,尾,项].map(f=>f([1,2],n))))"#
        ),
        "[[1,2],[],0]\n[[0],[0],0]\n[[0],[0],0]"
    )
}

#[test]
fn declared_schema() {
    let src="型榜项\n活跃乃布尔\n年龄乃数\n分数乃数\n姓名乃文\n也\n立热榜受地址\n索地址\n定列榜项\n筛之活跃且之年龄大于17\n依之分数降排\n留5取姓名\n也\n立尝试受地址\n试\n求热榜以地址\n败得错\n列\"替代\"\n也\n也";
    assert_eq!(
        run_export(
            src,
            r#"import {热榜,尝试} from "./lib.mjs"
 const url=分数=>"data:application/json,"+encodeURIComponent(JSON.stringify([{活跃:true,年龄:20,分数,姓名:"好"}]))
 console.log((await 热榜(url(1)))[0])
 try{await 热榜(url("1"))}catch(e){console.log(e.path)}
 console.log((await 尝试(url("1")))[0])"#
        ),
        "好\n$[0].分数\n替代"
    )
}

#[test]
fn append_preserves_the_shape_of_js_arrays_and_does_not_modify_them() {
    run_export(
        "立加项受表则推3\n立再加受表则求推以表与4",
        r#"
        import { 加项, 再加 } from "./lib.mjs"
        import assert from "node:assert/strict"
        const input = Object.freeze([1,,2])
        assert.deepEqual(加项(input), [1,,2,3])
        assert.deepEqual(再加(input), [1,,2,4])
        assert.deepEqual(input, [1,,2])
    "#,
    );
}

#[test]
fn fresh_sort() {
    let src = "立排受表\n筛其大于0\n降排\n也";
    let dir = tempdir().unwrap();
    let file = dir.path().join("lib.ma");
    fs::write(&file, src).unwrap();
    let (_, mir) = compile_path_to_js(&file, None, true).unwrap();
    assert!(mir.unwrap().contains("in_place=true"));
    assert_eq!(
        run_export(
            src,
            r#"import {排} from "./lib.mjs"
 const a=[2,-1,10], slice=Array.prototype.slice
 let copies=0
 Array.prototype.slice = function(...args) { copies++; return slice.apply(this, args) }
 const result = 排(a)
 Array.prototype.slice = slice
 console.log(JSON.stringify([result,a,copies]))"#
        ),
        "[[10,2],[2,-1,10],0]"
    )
}

#[test]
fn host_calls_keep_sync_files_and_checked_async_results() {
    let src = r#"立存取受路与文
  求写以路与文
  求读以路
也
立取数受址
  求索以址
  定列数
也
立禀报受址则求取数以址
立转受表则映求化数以其"#;
    run_export(
        src,
        r#"
      import {存取, 禀报, 转} from "./lib.mjs"
      import assert from "node:assert/strict"
      assert.equal(存取("卷.txt", "甲乙"), "甲乙")
      assert.deepEqual(转(["2","3"]), [2,3])
      const result = 禀报("data:application/json,[2,3]")
      assert.ok(result instanceof Promise)
      assert.deepEqual(await result, [2,3])
      await assert.rejects(禀报("data:application/json,[2,false]"), {path:"$[1]"})
    "#,
    );
}

#[test]
fn escaped_names_and_io() {
    assert_eq!(
        run_export(
            "立class受row则row之「x-y」\n立读回受路径\n写路径以\"内容\"\n读路径\n也",
            r#"
 import {class as read,读回} from "./lib.mjs"
 console.log(read({"x-y":读回("tmp.txt")}))"#
        ),
        "内容"
    )
}

#[test]
fn unary_negation_and_short_circuit() {
    assert_eq!(run("印负-5\n列1乃表\n印假且表第1等于0"), "5\nfalse")
}

#[test]
fn decoder_uses_fields_required_by_callers_before_filtering() {
    let src="立拉受址\n索址\n筛之年龄大于17\n也\n立姓名表受址\n求拉以址\n取姓名\n也\n立名受址\n试\n求姓名表以址\n连\" \"\n败得错\n错之路径\n也\n也";
    let driver = r#"import {名} from "./lib.mjs"
 for(const row of [{年龄:19,姓名:"甲"},{年龄:16},{年龄:19,姓名:null},{年龄:12,姓名:1}]){
  console.log(await 名("data:application/json,"+encodeURIComponent(JSON.stringify([row]))))
 }"#;
    assert_eq!(
        run_export(src, driver),
        "甲\n$[0].姓名\n$[0].姓名\n$[0].姓名"
    );
}

#[test]
fn catch_binding_does_not_kill_an_outer_alias() {
    for op in ["升排", "推3"] {
        let src = format!("列2与1乃原\n{op}\n试\n崩\"错\"\n败得原\n0\n也\n印原");
        assert_eq!(run(&src), "[ 2, 1 ]");
    }
}

#[test]
fn conversion_guides_decoding() {
    assert_eq!(
        run("索\"data:application/json,%2210%22\"\n化数\n加1\n印其"),
        "11"
    );
}

#[test]
fn contextual_words_stay_in_names() {
    assert_eq!(
        run("立获得受x则x\n录所得为42乃实\n印求获得以实之所得"),
        "42"
    );
    assert_eq!(
        run("录所以为42与总升排数为1乃实\n印实之所以加实之总升排数"),
        "43"
    );
    assert_eq!(run("录值为列1乃实\n遍实之值得项\n印项\n也"), "1");
}
