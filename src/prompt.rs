use crate::{
    parser::grammar::Naming,
    span::{MaError, Result},
};

// These examples are complete programs. Both samplers must accept them when
// given their own signatures and fields. These samples stay within the constrained generation subset.
pub fn native(card: Card, naming: Naming) -> Result<&'static str> {
    use Naming::{En, Zh};
    Ok(match (card, naming) {
        (Card::Core, Zh) => {
            r#"一步一行，末值返回。若…则返…早退。≥写至少，≤写至多，等于 不等 大于 小于 且 或 非 真 假。字符串用拼。只写题目要求的函数。
立扣款受金额与折扣
金额减折扣乃甲
若甲小于0则返0
甲
也
立可用受分与锁定
分至少60且非锁定
也
立称呼受名与贵宾
若贵宾则"尊敬的"拼名否名
也"#
        }
        (Card::Core, En) => {
            r#"一步一行，末值返回。若…则返…早退。≥写至少，≤写至多，等于 不等 大于 小于 且 或 非 真 假。字符串用拼。只写题目要求的函数。
立pay受amount与discount
amount减discount乃a
若a小于0则返0
a
也
立allowed受score与locked
score至少60且非locked
也
立greet受name与vip
若vip则"尊敬的"拼name否name
也"#
        }
        (Card::Algorithm, Zh) => {
            r#"一步一行，值乃名赋值，末值返回。复是while，循环内更新变量，循环后写结果。余是取模。加 减 乘 除 至少 至多 大于 小于 且 或 非。
立乘方受底与次数
1乃甲
复次数大于0
甲乘底乃甲
次数减1乃次数
也
甲
也
立周期受天与间隔
天余间隔等于0且天大于0
也
立奇数和受数
0乃甲
遍1至数步2得乙
甲加乙乃甲
也
甲
也
立折价受价与会员
若会员则价乘8除10乃价
若价小于1则返1
价
也"#
        }
        (Card::Algorithm, En) => {
            r#"一步一行，值乃名赋值，末值返回。复是while，循环内更新变量，循环后写结果。余是取模。加 减 乘 除 至少 至多 大于 小于 且 或 非。
立power受base与n
1乃a
复n大于0
a乘base乃a
n减1乃n
也
a
也
立period受day与step
day余step等于0且day大于0
也
立oddSum受n
0乃a
遍1至n步2得b
a加b乃a
也
a
也
立discount受price与member
若member则price乘8除10乃price
若price小于1则返1
price
也"#
        }
        (Card::Collections, Zh) => {
            r#"首参自动进入流水线，一步一行，直接从操作开始，末值返回。筛=过滤，映=逐项变换，其指元素，之读字段。升排 降排 留3 弃1 去重 和 长。
立达标受表与限
筛之分至少限
依之名升排
取名
也
立补贴受表
映之底加之奖
和
也
立词数受句
拆" "
去重
长
也
立正和受数据
0乃甲
遍数据得乙
若乙大于0则甲加乙乃甲
也
甲
也"#
        }
        (Card::Collections, En) => {
            r#"首参自动进入流水线，一步一行，直接从操作开始，末值返回。筛=过滤，映=逐项变换，其指元素，之读字段。升排 降排 留3 弃1 去重 和 长。
立qualified受rows与limit
筛之score至少limit
依之name升排
取name
也
立bonus受rows
映之base加之extra
和
也
立wordCount受s
拆" "
去重
长
也
立positiveSum受xs
0乃a
遍xs得b
若b大于0则a加b乃a
也
a
也"#
        }
        _ => {
            return Err(MaError::new(
                "--naming 需要选用 --core、--algorithm 或 --collections",
            ))
        }
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Card {
    General,
    Core,
    Collections,
    Algorithm,
    Io,
}
pub const ALL: [Card; 5] = [
    Card::General,
    Card::Core,
    Card::Collections,
    Card::Algorithm,
    Card::Io,
];
pub fn text(card: Card) -> &'static str {
    match card {
        Card::General => {
            r#"一步一行，无空格，末值返回。其初为首参，省左项用其。赋值用值乃名、x自加1。
立cap受value与limit
若大于limit则返limit
其
也
若条件则甲否乙。多行块用也结束。复条件 遍表得项 遍1至n得i 止退出 续跳过。试…败得错…终…也。
加 减 乘 除 余 幂 负 大于 小于 等于 不等 至少 至多 且 或 非 真 假 拼
()分组。求名以甲与乙。人?之名否则"无名"。
立总分受表
筛之有效
取分数
和
也
筛映依组中其指元素。空列 列甲与乙 表第0 表?第0 表之长 录键为值 推值 长 去重 升排 留3 拆"," 印值 索址 定列文"#
        }
        Card::Core => {
            r#"一步一行，无空格。值乃名赋值，x自加1更新。其初为首参，每步更新，省左项用其，末值返回。多行块用也结束。
立double受n则乘2
立cap受value与limit
若大于limit则返limit
其
也
若条件则甲否乙，返早退。加 减 乘 除 余 幂 负 大于 小于 等于 不等 至少 至多 且 或 非 真 假 文本用"甲"拼"乙"
求名以甲与乙，()只分组。空用否则兜底，如人?之名否则"无名"。"#
        }
        Card::Collections => {
            r#"一步一行，无空格。其初为首参，每步更新，省左项用其，末值返回。用值乃名赋值，多行块用也结束。
立双倍受数则乘2
立总分受表
筛之有效
取分数
和
也
筛映依组中其指元素，字段写之名。组返回键和组。
映其加1 依之值降排 升排 留3 弃1 去重 推值 长 拆"," 连"|"
空列 列甲与乙 1至n含两端 表第0 表之长 表?第0否则0 加 减 乘 余 大于 小于 等于 不等 至少 至多 且 或"#
        }
        Card::Algorithm => {
            r#"一步一行，无空格。值乃名赋值，名自加1更新。其初为首参，每步更新，省左项用其，末值返回。多行块用也结束。
立倒序受n则n至1步-1
立fact受n
1乃积
遍1至n得i
积自乘i
也
积
也
至含两端，步长默认1，不能为0。
若条件则甲否乙，返早退。多行若不用则。复条件循环，止退出，续跳过本轮。
加 减 乘 除 余 幂 负 大于 小于 等于 不等 至少 至多 且 或 非 真 假。幂右结合，()分组，求名以甲与乙。"#
        }
        Card::Io => {
            r#"一步一行，无空格。值乃名赋值。其初为首参，每步更新，末值返回。多行块用也结束。
立显示受值则印其
立取文受址
试
索址
定可空文
其否则"无"
败得错
"失败"
终
印"事毕"
也
也
索取回JSON，用定约束类型，如定列文。可空字段可缺失或为null。人?之名否则"无名"。终总执行，保留试或败得结果。读路径 写路径以内容 字段写之名"#
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        loader::load_single_source,
        typecheck::typecheck_program,
        types::{Purity, Type},
    };

    #[test]
    fn cards_exclude_benchmark_solutions() {
        for card in ALL {
            let src = text(card);
            assert!(!src.ends_with('\n'));
            for name in ["立算薪", "立热榜", "立词频", "立结算", "立pay受", "立top受"]
            {
                assert!(!src.contains(name), "{card:?}");
            }
        }
    }
    #[test]
    fn prompt_examples() {
        for card in ALL {
            let mut lines = text(card).lines();
            let mut names = vec![];
            while let Some(header) = lines.find(|s| s.starts_with('立')) {
                let mut src = header.to_string();
                if !header.contains('则') {
                    let mut depth = 1;
                    while depth > 0 {
                        let line = lines.next().expect("卡片示例未闭合");
                        src.push('\n');
                        src.push_str(line);
                        match line {
                            "试" => depth += 1,
                            s if s.starts_with(['复', '遍']) => depth += 1,
                            "也" => depth -= 1,
                            _ => {}
                        }
                    }
                }
                let program = load_single_source(&src, "卡.码").unwrap();
                let typed = typecheck_program(&program).unwrap();
                assert_eq!(typed.fns.iter().filter(|f| f.exported).count(), 1);
                let f = &typed.fns[0];
                names.push(f.name.clone());
                match f.name.as_str() {
                    "cap" => assert_eq!(
                        f.params.iter().map(|p| p.0.as_str()).collect::<Vec<_>>(),
                        ["value", "limit"]
                    ),
                    "取文" => {
                        assert!(f.effect.is_async);
                        assert_eq!(f.ret_type, Type::Str);
                    }
                    "显示" => {
                        assert!(!f.effect.is_async);
                        assert_eq!(f.effect.purity, Purity::Impure);
                    }
                    "总分" => assert_eq!(f.ret_type, Type::Num),
                    _ => {}
                }
            }
            assert_eq!(names.len(), 2);
            match card {
                Card::General => assert_eq!(names, ["cap", "总分"]),
                Card::Core => assert_eq!(names, ["double", "cap"]),
                _ => {}
            }
        }
    }
}
