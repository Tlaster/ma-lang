//! C declarations are contextual. In particular, a local called 引C still works.
use super::{CDecl, CParam, Cursor, Result};

const RESERVED: &str = "auto break case char const continue default do double else enum extern \
    float for goto if inline int long main register restrict return short signed sizeof static \
    struct switch typedef union unsigned void volatile while";

pub(crate) fn valid_c_symbol(symbol: &str) -> bool {
    symbol
        .as_bytes()
        .first()
        .is_some_and(u8::is_ascii_alphabetic)
        && symbol
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && !symbol.starts_with("ma_priv_")
        && !symbol.starts_with("mp_")
        && !symbol.starts_with("MP_")
        && !RESERVED.split_whitespace().any(|word| word == symbol)
}
fn space(c: &mut Cursor<'_>) {
    c.rest = c.rest.trim_start_matches([' ', '\t']);
}
fn token(c: &mut Cursor<'_>, s: &str) -> Result<()> {
    space(c);
    c.need(s)?;
    space(c);
    Ok(())
}
fn quoted(c: &mut Cursor<'_>) -> Result<String> {
    c.need("\"")?;
    let (text, rest) = c
        .rest
        .split_once('"')
        .ok_or_else(|| c.error("C 声明缺少结束引号"))?;
    c.rest = rest;
    Ok(text.into())
}
fn number(c: &mut Cursor<'_>) -> Result<()> {
    if !c.eat("数") {
        return Err(c.error("C 签名需要具体类型数或借 字节片"));
    }
    space(c);
    Ok(())
}

pub(super) fn declaration(c: &mut Cursor<'_>) -> Result<Option<CDecl>> {
    let Some(kw) = ["引C", "出C"].into_iter().find(|k| {
        c.rest
            .strip_prefix(k)
            .is_some_and(|s| s.starts_with([' ', '\t']))
    }) else {
        return Ok(None);
    };
    token(c, kw)?;
    let name = c.declared()?;
    token(c, "(")?;
    let mut params = Vec::new();
    if !c.eat(")") {
        loop {
            if c.eat("借") {
                token(c, "字节片")?;
                params.push(CParam::Bytes);
            } else {
                number(c)?;
                params.push(CParam::Number);
            }
            if c.eat(")") {
                break;
            }
            token(c, ",")?;
        }
    }
    token(c, "->")?;
    number(c)?;
    token(c, "为")?;
    let symbol = quoted(c)?;
    if !valid_c_symbol(&symbol) {
        return Err(c.error(&format!("非法或保留的 C 符号 {symbol}")));
    }
    let header = if kw == "引C" {
        token(c, "自")?;
        let path = quoted(c)?;
        if path.split('/').any(|part| matches!(part, "" | "." | ".."))
            || path
                .chars()
                .any(|ch| ch.is_control() || matches!(ch, '<' | '>' | '\\' | '?' | '*'))
        {
            return Err(c.error("C 头文件须为有效的相对包含路径"));
        }
        Some(path)
    } else {
        None
    };
    c.end()?;
    Ok(Some(CDecl {
        span: c.start.clone(),
        name,
        symbol,
        params,
        result: CParam::Number,
        header,
    }))
}
