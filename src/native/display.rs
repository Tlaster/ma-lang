//! Only the element accessors depend on the concrete layout. The library
//! determines quoting, line breaks, indentation and column widths.
use super::{
    ir::Kind,
    layout::{literal, Shape},
};
use std::fmt::Write;

pub(super) fn show(k: Kind, value: &str, depth: &str, sink: &str) -> String {
    match k{
        Kind::Text=>format!("mp_show_text({sink},{value},{depth});"),
        Kind::Bool=>format!("mp_raw({sink},({value})?MP_TEXT(\"true\"):MP_TEXT(\"false\"));"),
        Kind::Num=>format!("mp_show_num(mp,{sink},{value},{depth});"),
        Kind::Bytes=>format!("mp_display(mp,{sink},&(mp_list){{({value}).data,({value}).len,1}},({value}).len,{depth},MP_NUMBERS,mp_numeric_row);"),
        Kind::Data(i)=>format!("mp_show{i}(mp,{sink},{value},{depth});"),
        _=>format!("mp_raw({sink},MP_TEXT(\"undefined\"));")
    }
}
pub(super) fn emit(out: &mut String, shapes: &[Shape]) {
    out.push_str(include_str!("../stdlib/native/display.h"));
    for i in 0..shapes.len() {
        writeln!(
            out,
            "MP_INLINE void mp_show{i}(mp_ctx*,mp_measure*,mp_t{i},int);"
        )
        .unwrap();
    }
    for (i, s) in shapes.iter().enumerate() {
        let header =
            format!("MP_INLINE void mp_show{i}(mp_ctx *mp,mp_measure *size,mp_t{i} x,int depth)");
        if let Shape::Optional(k, boxed) = s {
            let value = show(
                *k,
                if *boxed { "*x.value" } else { "x.value" },
                "depth",
                "size",
            );
            writeln!(
                out,
                "{header}{{(void)mp;(void)depth;if(x.some){{{value}}}else MP_PUT(\"null\");}}"
            )
            .unwrap();
            continue;
        }
        if matches!(s, Shape::List(Kind::Num)) {
            writeln!(
                out,
                "{header}{{mp_display(mp,size,&x,x.len,depth,MP_NUMBERS,mp_numeric_row);}}"
            )
            .unwrap();
            continue;
        }
        writeln!(out,"MP_INLINE void mp_row{i}(mp_ctx *mp,mp_measure *size,const void *src,size_t j,int depth){{const mp_t{i} *x=src;(void)x;(void)j;(void)mp;(void)depth;").unwrap();
        let mut length = "x.len".to_string();
        let style = match s {
            Shape::Table(key, value) => {
                out.push_str(&show(
                    *key,
                    &format!("(({}*)x->keys)[j]", key.c()),
                    "depth",
                    "size",
                ));
                if let Some(k) = value {
                    out.push_str("MP_PUT(\" => \");");
                    out.push_str(&show(
                        *k,
                        &format!("(({}*)x->values)[j]", k.c()),
                        "depth",
                        "size",
                    ));
                    "MP_DICT"
                } else {
                    "MP_SET"
                }
            }
            Shape::Record(fields) => {
                length = "0".into();
                for (idx, (key, k)) in fields.iter().enumerate() {
                    let quoted = !key.bytes().enumerate().all(|(i, ch)| {
                        ch.is_ascii_alphabetic()
                            || ch == b'_'
                            || ch == b'$'
                            || i > 0 && ch.is_ascii_digit()
                    });
                    let name = literal(key);
                    let value = show(*k, &format!("x->f{idx}"), "depth", "size");
                    write!(length, "+(x.order[{idx}]!=0)").unwrap();
                    writeln!(out,"if(x->order[{idx}]==j+1){{mp_show_text(size,{name},{});MP_PUT(\": \");{value}}}",i32::from(quoted)).unwrap();
                }
                "MP_RECORD"
            }
            Shape::List(k) => {
                out.push_str(&show(
                    *k,
                    &format!("(({}*)x->data)[j]", k.c()),
                    "depth",
                    "size",
                ));
                "MP_LIST"
            }
            Shape::Optional(..) => unreachable!(),
        };
        writeln!(
            out,
            "}}\n{header}{{mp_display(mp,size,&x,{length},depth,{style},mp_row{i});}}"
        )
        .unwrap();
    }
}
