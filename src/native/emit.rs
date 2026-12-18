use super::abi::Scalar;
use super::ir::{Export, Instance, Program};
use crate::stdlib::Module;
use std::fmt::Write;

fn prototype(id: usize, f: &Instance) -> String {
    let mut params = vec!["mp_ctx *mp".to_string()];
    for (i, k) in f.args.iter().enumerate() {
        params.push(format!("{} p{i}", k.c()));
    }
    format!("static {} mp_fn{id}({})", f.ret.c(), params.join(", "))
}
fn export(ir: &Program, x: &Export, source: &mut String, header: &mut String, custom: bool) {
    let name = if custom {
        format!("{}_with_allocator", x.decl.symbol)
    } else {
        x.decl.symbol.clone()
    };
    let abi = &x.abi;
    let ret = abi.result_c();
    let prefix = if custom {
        "const ma_allocator *allocator, "
    } else {
        ""
    };
    writeln!(header, "{ret} {name}({prefix}{});", abi.params(false)).unwrap();
    writeln!(source, "{ret} {name}({prefix}{}) {{", abi.params(true)).unwrap();
    if custom {
        source.push_str(
            "  if (!allocator || !allocator->allocate || !allocator->release) return 1;\n",
        );
    }
    let bytes = abi.result == Scalar::Bytes;
    if bytes {
        source.push_str("  if (!mp_needed || (!mp_dst && mp_capacity)) return 1;\n");
    } else if abi.checked {
        source.push_str("  if (!mp_out) return 1;\n");
    }
    let mut args = vec!["&ctx".to_string()];
    for (i, k) in abi.args.iter().enumerate() {
        if *k == Scalar::Bytes {
            writeln!(source, "  if (!mp_p{i} && mp_len{i}) return 1;").unwrap();
            args.push(format!("(mp_view){{mp_p{i}, mp_len{i}}}"));
        } else {
            args.push(format!("mp_p{i}"));
        }
    }
    let ty = ir.functions[x.target].key.ret.c();
    let init = if custom { ".allocator=allocator" } else { "0" };
    writeln!(
        source,
        "  mp_ctx ctx = {{{init}}};\n  {ty} result = mp_fn{}({});",
        x.target,
        args.join(", ")
    )
    .unwrap();
    if bytes {
        source.push_str(
            "  int32_t status = mp_copy_result(&ctx, result, mp_dst, mp_capacity, mp_needed);\n",
        );
    }
    if ir.memory {
        source.push_str("  mp_release(&ctx);\n");
    }
    if bytes {
        source.push_str("  return status;\n");
    } else if abi.checked {
        source.push_str("  if (ctx.error.code) return ctx.error.code;\n");
        match abi.result {
            Scalar::I32 => {
                source.push_str("  if (result<INT32_MIN || result>INT32_MAX) return 5;\n")
            }
            Scalar::U32 => source.push_str("  if (result>UINT32_MAX) return 5;\n"),
            _ => (),
        }
        source.push_str("  *mp_out = result;\n  return 0;\n");
    } else {
        source.push_str("  return ctx.error.code ? NAN : result;\n");
    }
    source.push_str("}\n");
}
pub(super) fn emit(ir: &Program) -> (String, String) {
    let mut source = String::new();
    if ir.entry.is_some() {
        source.push_str("#define MP_CLI 1\n");
    }
    if ir.layouts.nested() {
        source.push_str("#define MP_NESTED 1\n");
    }
    if !ir.layouts.shapes.is_empty() {
        source.push_str("#define MP_DATA 1\n");
    }
    if ir.memory {
        source.push_str("#define MP_MEMORY 1\n");
    }
    source.push_str(include_str!("../stdlib/native/number.h"));
    if ir.memory {
        source.push_str(include_str!("../stdlib/native/allocator.h"));
        source.push_str(include_str!("../stdlib/native/memory.h"));
        if ir.modules.contains(&Module::Buffers) {
            source.push_str("#define MP_BUFFERS 1\n");
            source.push_str(include_str!("../stdlib/native/buffer.h"));
        }
    }
    if ir.entry.is_some() || ir.modules.contains(&Module::Text) {
        source.push_str(include_str!("../stdlib/native/format.h"));
        if ir.memory {
            source.push_str(include_str!("../stdlib/native/text.h"));
        }
    }
    if ir.entry.is_some() {
        if ir.modules.contains(&Module::Files) {
            source.push_str(include_str!("../stdlib/native/files.h"));
        }
        source.push_str(include_str!("../stdlib/native/process.h"));
    }
    ir.layouts.emit(&mut source, ir.memory);
    if ir.modules.contains(&Module::Binary) {
        source.push_str(include_str!("../stdlib/native/binary.h"));
    }
    let mut guard = String::from("MA_PRIV_API");
    let mut seen = std::collections::HashSet::new();
    for d in &ir.declarations {
        if let Some(h) = &d.header {
            if seen.insert(h) {
                writeln!(source, "#include <{h}>").unwrap();
            }
            source.push_str(&ir.imports[&d.name].1.import_check(&d.symbol));
        } else {
            write!(guard, "_{}_{}", d.symbol.len(), d.symbol).unwrap();
        }
    }
    let mut header = format!("#ifndef {guard}\n#define {guard}\n");
    if ir
        .exports
        .iter()
        .any(|e| e.abi.checked || e.abi.args.iter().any(|k| *k != Scalar::F64))
    {
        header.push_str("#include <stdint.h>\n#include <stddef.h>\n");
    }
    for (id, f) in ir.functions.iter().enumerate() {
        writeln!(source, "{};", prototype(id, &f.key)).unwrap();
    }
    for (id, f) in ir.functions.iter().enumerate() {
        writeln!(source, "{} {{\n{}\n}}", prototype(id, &f.key), f.body).unwrap();
        if ir.debug {
            source.push_str("#line 1 \"ma-generated.c\"\n");
        }
    }
    if ir.with_allocator {
        header.push_str(include_str!("../stdlib/native/allocator.h"));
    }
    if ir.exports.iter().any(|e| e.abi.result == Scalar::Bytes) {
        header.push_str("/* Byte results: disjoint buffers, needed is required. Only a size error\n   sets *needed on failure. Data pointers may be NULL for zero sizes. */\n#define MA_BUFFER_TOO_SMALL (-1)\n");
    }
    for x in &ir.exports {
        export(ir, x, &mut source, &mut header, false);
        if ir.with_allocator && x.abi.checked {
            export(ir, x, &mut source, &mut header, true);
        }
    }
    if let Some(id) = ir.entry {
        writeln!(source,"int main(int argc, char **argv) {{\n  mp_ctx ctx={{.argc=argc-1,.argv=argv+1}};\n  mp_fn{id}(&ctx);\n  return mp_finish(&ctx);\n}}").unwrap();
    }
    header.push_str("#endif\n");
    (source, header)
}
