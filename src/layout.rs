use crate::span::Result;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Pretty,
    Compact,
}

pub fn render(source: &str, file_name: &str, style: Style) -> Result<String> {
    let (_, depths) = crate::parser::parse_with_layout(source, file_name)?;
    let mut out = String::with_capacity(source.len());
    for (line, depth) in source.split_inclusive('\n').zip(depths) {
        if style == Style::Pretty {
            out.push_str(&"  ".repeat(depth));
        }
        out.push_str(line.trim_start_matches([' ', '\t']));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_file;
    #[test]
    fn format_round_trip() {
        use Style::{Compact, Pretty};
        let flat = "立例受数\n试\n若小于0\n0\n否\n其\n也\n败得错\n0\n也\n也";
        let pretty = "立例受数\n  试\n    若小于0\n      0\n    否\n      其\n    也\n  败得错\n    0\n  也\n也";
        for src in [flat, pretty] {
            assert_eq!(render(src, "例.码", Pretty).unwrap(), pretty);
            assert_eq!(render(src, "例.码", Compact).unwrap(), flat);
        }
        assert!(render("立例受数\n  加1", "例.码", Compact).is_err());
    }

    #[test]
    fn preserve_source_text() {
        let src = "立取值受row\r\n\t注 也  否\r\n\t\"a  b\"\r\n \t\r\n\trow之「a  b」\r\n也\r\n";
        let flat = "立取值受row\r\n注 也  否\r\n\"a  b\"\r\n\r\nrow之「a  b」\r\n也\r\n";
        assert_eq!(render(src, "a.ma", Style::Compact).unwrap(), flat);
        assert_eq!(
            render(src, "a.ma", Style::Pretty).unwrap(),
            flat.replace("\n注", "\n  注")
                .replace("\n\"", "\n  \"")
                .replace("\nrow", "\n  row")
        );
    }
    #[test]
    fn type_loop_and_inline() {
        for src in [
        "型榜项\n活跃乃布尔\n年龄乃数\n分数乃数\n姓名乃文\n也",
        "立公约受甲与乙\n复乙不等0\n甲余乙乃丙\n乙乃甲\n丙乃乙\n也\n甲\n也",
        "立逐个受表\n遍表得项\n印项\n也\n也",
        "立subtotal受item则之price乘之qty\n\n立checkout受items与shipping\n筛之active\n映求subtotal以其\n和\n加shipping\n也",
        "立连表受表\n留5连\"|\"\n也\n"
    ]{
        let pretty=render(src,"a",Style::Pretty).unwrap();
        let compact=render(&pretty,"a",Style::Compact).unwrap();
        assert_eq!(compact,src);
        assert_eq!(render(&pretty,"a",Style::Pretty).unwrap(),pretty);
        assert_eq!(render(&compact,"a",Style::Compact).unwrap(),compact);
        if src.contains("checkout"){assert!(pretty.contains("\n\n立checkout"));}
        if src.contains("留5"){assert!(pretty.contains("\n  留5连\"|\"\n"));}
        let ast=parse_file(src,"a").unwrap();
        for version in [&pretty,&compact]{
            let parsed=parse_file(version,"a").unwrap();
            assert_eq!(ast.body,parsed.body);
            assert_eq!(ast.fns.len(),parsed.fns.len());
            assert_eq!(ast.types.len(),parsed.types.len());
            for (a,b) in ast.fns.iter().zip(&parsed.fns){
                assert_eq!((&a.name,&a.params,&a.body),(&b.name,&b.params,&b.body));
            }
            for (a,b) in ast.types.iter().zip(&parsed.types){
                assert_eq!((&a.name,&a.fields),(&b.name,&b.fields));
            }
        }
    }
        for bad in ["否", "也"] {
            for style in [Style::Pretty, Style::Compact] {
                let pos = render(&format!("注\n \t{bad}"), "例.码", style)
                    .unwrap_err()
                    .span
                    .unwrap();
                assert_eq!((pos.line, pos.column), (2, 3));
            }
        }
    }
}
