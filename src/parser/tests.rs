use super::*;
fn body(src: &str) -> Vec<Stmt> {
    parse_file(src, "例.码")
        .unwrap()
        .fns
        .remove(0)
        .body
        .into_iter()
        .map(|l| l.stmt)
        .collect()
}
fn bin(op: BinOp, l: Expr, r: Expr) -> Expr {
    Expr::Binary(op, Box::new(l), Box::new(r))
}
fn field(k: &str) -> Expr {
    Expr::Field(Box::new(Expr::Current), k.into())
}
#[test]
fn current_field_and_longest_match() {
    use Expr::{Current, Var};
    assert_eq!(
        body("立算薪受底薪与加班费与税率\n加加班费\n也"),
        vec![Stmt::Eval(bin(BinOp::Add, Current, Var("加班费".into())))]
    );
    assert_eq!(
        body("立挑受用户与年龄\n筛之年龄至少年龄\n也"),
        vec![Stmt::Pipe(PipeOp::Filter(bin(
            BinOp::Ge,
            field("年龄"),
            Var("年龄".into())
        )))]
    );
    assert_eq!(body("立甲受人则之姓名"), body("立甲受人则其之姓名"));
    assert_eq!(
        body("立甲受人则之「总余额」"),
        vec![Stmt::Eval(field("总余额"))]
    );
    assert_eq!(
        body("立甲受加班费与余额则加班费加余额"),
        vec![Stmt::Eval(bin(
            BinOp::Add,
            Var("加班费".into()),
            Var("余额".into())
        ))]
    );
}

#[test]
fn call_argument_and_ambiguous_separator() {
    use Expr::{Call, Current, Int, Var};
    let diff = bin(BinOp::Sub, Var("数".into()), Int(2));
    assert_eq!(
        body("立斐受数\n加求斐以数减2\n也"),
        vec![Stmt::Eval(bin(
            BinOp::Add,
            Current,
            Call("斐".into(), vec![diff])
        ))]
    );
    let err = parse_file("立例\n列求合以列1与2\n也", "例.码").unwrap_err();
    let loc = err.span.unwrap();
    assert_eq!((loc.line, loc.column), (2, 7));
    assert!(err.message.contains('与') && err.message.contains('乃'));
    assert!(parse_file("列1与2乃表\n列求合以表", "甲.码").is_ok());
    assert!(parse_file("求合以列1乃甲\n列甲与2", "乙.码").is_ok());
}
#[test]
fn layout_depths() {
    let src =
        "立例受数\n  试\n    若小于0\n      0\n    否\n      其\n    也\n  败得错\n    0\n  也\n也";
    let (_, depths) = parse_with_layout(src, "例.码").unwrap();
    assert_eq!(depths, [0, 1, 2, 3, 2, 3, 2, 1, 2, 1, 0]);
    let flat = src
        .lines()
        .map(str::trim_start)
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(body(src), body(&flat));
    assert!(parse_file(src.trim_end_matches("\n也"), "例.码").is_err());
}
#[test]
fn literal_chain() {
    assert_eq!(
        body("立例受表则留5取姓名"),
        body("立例受表\n留5\n映之姓名\n也")
    );
    assert_eq!(
        body("立例受文则拆\" \"去重"),
        body("立例受文\n拆\" \"\n去重\n也")
    );
    assert!(parse_file("立例受表与n则留n去重", "a").is_err());
    // A two-argument library call is not necessarily a pipeline step.
    assert!(parse_file("写\"例\"以\"文\"留2", "a").is_err());
}
#[test]
fn comment_and_escape() {
    assert_eq!(
        body("立甲受注册数\n 注册数\n「注册数」\n也"),
        [Stmt::Eval(Expr::Var("注册数".into()))]
    );
    assert_eq!(
        body("立例受「我与你」则列「我与你」与\"与\""),
        [Stmt::Eval(Expr::List(vec![
            Expr::Var("我与你".into()),
            Expr::Str("与".into())
        ]))]
    );
    for s in [
        "立错受甲与甲则1",
        "立若好则1",
        "立甲受数则\"错",
        "立甲则「」",
        "立二受1则1",
        "立错则1加",
        "立错受x则x+1",
    ] {
        assert!(parse_file(s, "a").is_err(), "{s}");
    }
}
#[test]
fn english_identifiers() {
    use Expr::*;
    assert_eq!(
        body("立pay受base与overtime则加overtime"),
        [Stmt::Eval(bin(BinOp::Add, Current, Var("overtime".into())))]
    );
    assert_eq!(
        body("立fib受n则求fib以n减1"),
        [Stmt::Eval(Call(
            "fib".into(),
            vec![bin(BinOp::Sub, Var("n".into()), Int(1))]
        ))]
    );
    assert_eq!(
        body("立结算受表则映求subtotal以其"),
        [Stmt::Pipe(PipeOp::Map(Call(
            "subtotal".into(),
            vec![Current]
        )))]
    );
    assert_eq!(
        body("立公约受a与b则a余b"),
        [Stmt::Eval(bin(
            BinOp::Mod,
            Var("a".into()),
            Var("b".into())
        ))]
    );
    assert_eq!(
        body("立小计受item则之price乘之qty"),
        [Stmt::Eval(bin(BinOp::Mul, field("price"), field("qty")))]
    );
}
#[test]
fn inline_binding() {
    let v = body("立例则若真则1乃甲");
    assert!(matches!(&v[0],Stmt::If(_,a,None) if matches!(a[0].stmt,Stmt::Bind(..))));
    let v = body("立例则若真则1否2乃甲");
    assert!(matches!(&v[0],Stmt::Bind(n,x) if n=="甲" && matches!(**x,Stmt::If(_,_,Some(_)))));
}
#[test]
fn constructors() {
    assert!(
        matches!(&body("立甲受数则求倍以数加1")[0],Stmt::Eval(Expr::Call(_,args)) if matches!(&args[..],[Expr::Binary(BinOp::Add,..)]))
    );
    assert!(
        matches!(&body("立甲受表则映录词为之键与次为之组之长")[0],Stmt::Pipe(PipeOp::Map(Expr::Record(v))) if v.len()==2)
    );
    for s in ["录甲为列1与2", "列求合以列1与2", "录x为1与x为2"] {
        assert!(parse_file(s, "a").is_err());
    }
}
#[test]
fn type_and_blocks() {
    let (file, depths) = parse_with_layout(
        "型榜项\n活跃乃布尔\n年龄乃数\n分数乃数\n姓名乃文\n也\n遍表得项\n印项\n也",
        "a",
    )
    .unwrap();
    assert_eq!(depths, [0, 1, 1, 1, 1, 0, 0, 1, 0]);
    assert_eq!(file.types[0].fields.len(), 4);
    assert_eq!(file.types[0].fields[0].1, TypeRef::Named("布尔".into()));
    assert!(matches!(file.body[0].stmt, Stmt::Each(..)));
}
#[test]
fn layout_literals() {
    let (_, depths) = parse_with_layout(
        "立双倍受n则n乘2\n立例受表\n注 也\n\"否\"\n之「也」\n也\n\n印1",
        "a",
    )
    .unwrap();
    assert_eq!(depths, [0, 0, 1, 1, 1, 0, 0, 0]);
}
#[test]
fn explicit_end() {
    for (s, l, c) in [
        ("立例受数\n加1", 1, 1),
        ("立甲则1\n也", 2, 1),
        ("立例\n  列求合以列1与2\n也", 2, 9),
        ("否", 1, 1),
    ] {
        let loc = parse_file(s, "a").unwrap_err().span.unwrap();
        assert_eq!((loc.line, loc.column), (l, c));
    }
}
#[test]
fn short_pipelines() {
    assert_eq!(
        body("立例受表则筛不等\"\""),
        [Stmt::Pipe(PipeOp::Filter(bin(
            BinOp::Ne,
            Expr::Current,
            Expr::Str("".into())
        )))]
    );
    assert_eq!(
        body("立例受表则依之组之长降排"),
        [Stmt::Pipe(PipeOp::Sort(
            Expr::Field(Box::new(field("组")), "长".into()),
            true
        ))]
    );
    assert_eq!(
        body("立例受表则留5连\"|\""),
        body("立例受表\n留5\n连\"|\"\n也")
    );
}

#[test]
fn quoted_bindings_cannot_consume_unquoted_syntax() {
    assert_eq!(
        body("立f受a与b与「a与b」则列a与b"),
        body("立f受a与b则列a与b")
    );
    assert_eq!(
        body("立f受a与b与「a大于b」则a大于b"),
        body("立f受a与b则a大于b")
    );
    assert_eq!(
        body("立f受「a与b」则「a与b」"),
        [Stmt::Eval(Expr::Var("a与b".into()))]
    );
    assert!(parse_file("立f受「a-b」则a-b", "a.ma").is_err());
    assert!(parse_file("立例受空则空", "a.ma").is_err());
}
#[test]
fn only_pipes_can_follow_literal_pipeline_operands() {
    for src in ["立例受表则留1返其", "立例受表则弃1崩\"坏\""] {
        assert!(parse_file(src, "a.ma").is_err(), "{src}");
    }
}

#[test]
fn hints_for_local_bindings_operators_and_blocks() {
    for (line, expected, col) in [
        ("    立差受x减y", "x减y乃差", 5),
        ("立out受[]", "空列乃out", 1),
        ("若x大于等于3则返真", "至少", 5),
        ("若x小于等于3则返真", "至多", 5),
        ("若x>=3则返真", "至少", 3),
        ("若x为真则返真", "等于", 3),
        ("若x为空则返真", "表之长等于0", 3),
        ("若x为[]则返真", "表之长等于0", 3),
        ("x=y", "值乃名", 2),
        ("返x + y", "文本用拼", 3),
        ("返x.v", "之", 3),
        ("x[0]", "第0", 2),
        ("若 x", "空格", 2),
        ("若x则", "多行", 4),
    ] {
        let src = format!("立算受x与y\n{line}\n也");
        let err = parse_file(&src, "错.码").unwrap_err();
        let span = err.span.as_ref().unwrap();
        assert_eq!((span.line, span.column), (2, col), "{err}");
        assert!(err.message.contains(expected), "{line} => {err}");
    }
    let err = parse_file("立算受x\n复真\nx", "错.码").unwrap_err();
    assert!(err.message.contains("单独一行也"), "{err}");
    assert_eq!(err.span.unwrap().line, 2);
}

#[test]
fn hints_do_not_rewrite_quoted_text_or_nested_functions() {
    for body in ["立另受x与y", "立另受x则x", "立错受x+", "立空受1"] {
        let err = parse_file(&format!("立算受x\n{body}\n也"), "错.码").unwrap_err();
        assert!(
            !err.message.contains("乃另")
                && !err.message.contains("乃错")
                && !err.message.contains("乃空"),
            "{err}"
        );
    }
    parse_file(
        "立算受「a.b」\n注 x>=3 []\n\"立差受x减y + []\"乃名\n「a.b」\n也",
        "例.码",
    )
    .unwrap();
    let err = parse_file("立算受x\n\"x>=1+2\".v\n也", "错.码").unwrap_err();
    assert!(
        err.message.contains('之') && !err.message.contains("至少"),
        "{err}"
    );
}
