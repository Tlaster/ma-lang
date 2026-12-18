use super::*;

#[test]
fn byte_export_commits_only_a_complete_valid_result() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    fs::write(
        d.join("bytes.ma"),
        concat!(
            include_str!("../../examples/native/byte-swap/转换字节序.码"),
            r#"
立加印受账则求推以账与256
立盖章受账则求推以账与42
出C 长度(借 字节片) -> 数 为 "count_bytes"
立长度受账则账之长
立原样受账则账
立主则印1"#
        ),
    )
    .unwrap();
    success(ma(
        d,
        &[
            "build",
            "bytes.ma",
            "--kind",
            "staticlib",
            "--export-bytes",
            "转换字节序=ma_swap64",
            "--export-bytes",
            "加印=invalid_byte",
            "--export-bytes",
            "盖章=stamp",
            "--export-bytes",
            "原样=identity",
            "-o",
            "byte-swap.a",
        ],
    ));
    fs::write(
        d.join("client.c"),
        r#"#include "byte-swap.h"
#include <assert.h>
#include <string.h>
int main(void) {
    const uint8_t src[] = {99, 1,0,0,0,0,0,32,0};
    const uint8_t expected[] = {0,32,0,0,0,0,0,1};
    uint8_t out[10];
    memset(out, 55, sizeof out);
    size_t n = 42;
    assert(ma_swap64(NULL, 8, out, 8, &n) == 1);
    assert(ma_swap64(src, 8, NULL, 8, &n) == 1);
    assert(ma_swap64(src, 8, out, 8, NULL) == 1);
    assert(ma_swap64(src, 7, out, 8, &n) == 2);
    assert(invalid_byte(src, 8, out, 9, &n) == 5);
    assert(invalid_byte(src, 8, out, 0, &n) == 5 && n == 42);
    assert(ma_swap64(NULL, 0, NULL, 0, &n) == 0 && n == 0);
    assert(ma_swap64(src+1, 8, NULL, 0, &n) == MA_BUFFER_TOO_SMALL && n == 8);
    n = 0;
    assert(ma_swap64(src+1, 8, out, 7, &n) == MA_BUFFER_TOO_SMALL && n == 8);
    for (size_t i=0; i<sizeof out; i++) assert(out[i] == 55);
    assert(ma_swap64(src+1, 8, out+1, 8, &n) == 0 && n == 8);
    assert(!memcmp(out+1, expected, 8) && out[0] == 55 && out[9] == 55);
    assert(identity(src, 9, out, 10, &n) == 0 && n == 9 && !memcmp(src,out,9));
    uint64_t length = 0;
    assert(count_bytes(src, 9, &length) == 0 && length == 9);
    assert(stamp(src, 9, out, 10, &n) == 0 && n == 10 && out[9] == 42 && !memcmp(src,out,9));
}
"#,
    )
    .unwrap();
    success(cc(d, &["client.c", "byte-swap.a", "-o", "client"]));
    success(Command::new(d.join("client")).output().unwrap());
}

#[test]
fn byte_exports_check_roots_symbols_and_c_contracts_before_linking() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    fs::write(
        d.join("pure.ma"),
        r#"立原样受表则表
立数目受表则表之长
立存受表则求添字节以表与7
立外写受表则求印以表
立不收则列1与2
立主则印42"#,
    )
    .unwrap();
    let mapping = "原样=identity";
    for (bad, reason) in [
        ("", "--export-bytes"),
        ("无名=absent", "找不到函数"),
        ("原样=", "符号"),
        ("原样=bad-name", "符号"),
        ("原样=mp_f", "符号"),
        ("原样=main", "符号"),
        ("数目=count", "类型不匹配"),
        ("不收=no_args", "参数数量"),
        ("外写=impure", "同步纯函数"),
    ] {
        let error = failure(ma(d, &["check", "pure.ma", "--export-bytes", bad]));
        assert!(error.contains(reason), "{bad} {error}");
    }
    for duplicate in ["原样=duplicate", "存=identity"] {
        assert!(failure(ma(
            d,
            &[
                "build",
                "pure.ma",
                "--export-bytes",
                mapping,
                "--export-bytes",
                duplicate
            ]
        ))
        .contains("重复"));
    }
    failure(ma(d, &["compile", "pure.ma", "--export-bytes", mapping]));
    failure(ma(
        d,
        &[
            "build",
            "pure.ma",
            "--kind",
            "bin",
            "--export-bytes",
            mapping,
        ],
    ));
    success(ma(
        d,
        &[
            "check",
            "pure.ma",
            "--kind",
            "staticlib",
            "--export-bytes",
            mapping,
        ],
    ));
    success(ma(
        d,
        &["check", "pure.ma", "--no-alloc", "--export-bytes", mapping],
    ));
    assert!(failure(ma(
        d,
        &[
            "check",
            "pure.ma",
            "--no-alloc",
            "--export-bytes",
            "存=store"
        ]
    ))
    .contains("添字节"));
    success(ma(
        d,
        &[
            "compile",
            "pure.ma",
            "--target",
            "c",
            "--no-alloc",
            "--export-bytes",
            mapping,
            "--header",
            "abi.h",
            "-o",
            "pure.c",
        ],
    ));
    let build = || {
        ma(
            d,
            &[
                "build",
                "pure.ma",
                "--no-alloc",
                "--kind",
                "obj",
                "--export-bytes",
                mapping,
                "--abi-header",
                "abi.h",
                "-o",
                "pure.o",
            ],
        )
    };
    success(build());
    fs::write(d.join("abi.h"), "#include <stdint.h>\n#include <stddef.h>\nint32_t identity(const uint8_t *, size_t, uint64_t *);\n").unwrap();
    assert!(failure(build()).contains("原型"));
}

#[test]
fn writers_append_validated_chunks_and_leave_standard_output_open() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    fs::write(
        d.join("app.ma"),
        r#"立交受卷与册则求写块以卷与册
求开写卷以"out"乃档
求交以档与(列0与255)
试
  求写块以档与(列65与256)
败得错
  求写块以档与(列1与2)
也
求合卷以档
求开写卷以"-"乃屏
求写块以屏与(列65与66)
求合卷以屏
求写字节以"-"与(列67与68)
试
  求开写卷以"partial"乃另
  求写块以另与(列42与10)
  崩2
败得错
  求读字节以"partial"乃片
  求写字节以"-"与片
也"#,
    )
    .unwrap();
    for args in [&["run", "app.ma"][..], &["run", "--native", "app.ma"]] {
        fs::write(d.join("out"), [9; 100]).unwrap();
        fs::write(d.join("partial"), []).unwrap();
        assert_eq!(success(ma(d, args)), "ABCD*\n");
        assert_eq!(fs::read(d.join("out")).unwrap(), [0, 255, 1, 2]);
    }
    fs::write(
        d.join("bad.ma"),
        "求开写卷以\"out\"乃卷\n求合卷以卷\n求写块以卷与(列1与2)",
    )
    .unwrap();
    assert!(failure(ma(d, &["check", "bad.ma"])).contains("已关闭"));
    for (source, reason) in [
        ("求开卷以\"out\"乃卷\n求写块以卷与(列1与2)", "读卷不能写"),
        ("求开写卷以\"new\"乃卷\n求读块以卷与1", "写卷不能读"),
    ] {
        fs::write(d.join("mode.ma"), source).unwrap();
        for args in [&["run", "mode.ma"][..], &["run", "--native", "mode.ma"]] {
            assert!(failure(ma(d, args)).contains(reason));
        }
    }
    assert_eq!(fs::read(d.join("out")).unwrap(), [0, 255, 1, 2]);
}

#[test]
fn byte_swap_shares_the_same_transform_with_both_clis_and_c_libraries() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let project = native_example("byte-swap");
    let path = project.to_str().unwrap();
    success(ma(d, &["build", path, "--release", "-o", "byte-swap"]));
    success(ma(d, &["compile", path, "-o", "byte-swap.mjs"]));
    let mut input = vec![0; 65536];
    input[..8].copy_from_slice(&9007199254740993u64.to_le_bytes());
    input.extend_from_slice(&u64::MAX.to_le_bytes());
    let mut expected = vec![0; 65536];
    expected[..8].copy_from_slice(&9007199254740993u64.to_be_bytes());
    expected.extend_from_slice(&u64::MAX.to_be_bytes());
    for cmd in [
        Command::new("node").current_dir(d).arg("byte-swap.mjs"),
        &mut Command::new(d.join("byte-swap")),
    ] {
        for len in [0, 8, 65536, 65543, 65544] {
            fs::write(d.join("in.bin"), &input[..len]).unwrap();
            let o = cmd
                .stdin(fs::File::open(d.join("in.bin")).unwrap())
                .output()
                .unwrap();
            assert_eq!(
                o.status.success(),
                len % 8 == 0,
                "{}",
                String::from_utf8_lossy(&o.stderr)
            );
            assert_eq!(o.stdout.len(), if len == 65543 { 65536 } else { len });
            assert_eq!(o.stdout, &expected[..o.stdout.len()]);
        }
    }
    for kind in ["staticlib", "dylib"] {
        let library = if kind == "staticlib" {
            "byte-swap.a"
        } else {
            "byte-swap.shared"
        };
        success(ma(
            d,
            &[
                "build",
                path,
                "--release",
                "--kind",
                kind,
                "--export-bytes",
                "转换字节序=ma_swap64",
                "-o",
                library,
            ],
        ));
        success(cc(
            d,
            &[
                "-I.",
                project.join("client.c").to_str().unwrap(),
                library,
                local_rpath(),
                "-o",
                "client",
            ],
        ));
        success(Command::new(d.join("client")).output().unwrap());
    }
}

#[test]
fn byte_swap_keeps_live_storage_bounded_by_chunk_size() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut cmd = measured_program(
        d,
        concat!(
            include_str!("../../examples/native/byte-swap/转换字节序.码"),
            "\n",
            include_str!("../../examples/native/byte-swap/主.码")
        ),
    );
    for chunks in [1, 64] {
        let input = fs::File::create(d.join("input")).unwrap();
        input.set_len(chunks * 65536).unwrap();
        let out = cmd
            .stdin(fs::File::open(d.join("input")).unwrap())
            .stdout(fs::File::create(d.join("output")).unwrap())
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        assert_eq!(
            fs::metadata(d.join("output")).unwrap().len(),
            chunks * 65536
        );
        let stats = String::from_utf8_lossy(&out.stderr)
            .split_whitespace()
            .map(|s| s.parse::<u64>().unwrap())
            .collect::<Vec<_>>();
        assert!(
            stats[0] <= 16 * chunks && stats[1] < 4 * 65536 && stats[2] == 0,
            "{stats:?}"
        );
    }
}

#[test]
fn byte_exports_isolate_concurrent_calls_and_discard_every_failed_allocation() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let project = native_example("byte-swap");
    success(ma(
        d,
        &[
            "build",
            project.to_str().unwrap(),
            "--export-bytes",
            "转换字节序=ma_swap64",
            "--with-allocator",
            "--release",
            "-o",
            "byte-swap.a",
        ],
    ));
    fs::write(
        d.join("host.c"),
        include_str!("../fixtures/byte-swap-host.c"),
    )
    .unwrap();
    success(cc(d, &["-pthread", "host.c", "byte-swap.a", "-o", "host"]));
    success(Command::new(d.join("host")).output().unwrap());
}
