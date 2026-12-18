use super::Scope;
use crate::{
    ast::*,
    span::{MaError, Result, Span},
};
use BinOp::*;
const RANGE_PREC: u8 = 4;
const PREFIX_PREC: u8 = 8;
pub(super) const OPS: &[(&str, BinOp, u8)] = &[
    ("否则", Coalesce, 0),
    ("或", Or, 1),
    ("且", And, 2),
    ("等于", Eq, 3),
    ("不等", Ne, 3),
    ("大于", Gt, 3),
    ("小于", Lt, 3),
    ("至少", Ge, 3),
    ("至多", Le, 3),
    ("加", Add, 5),
    ("减", Sub, 5),
    ("拼", Concat, 5),
    ("乘", Mul, 6),
    ("除", Div, 6),
    ("余", Mod, 6),
    ("幂", Pow, 7),
];
fn op(s: &str) -> Option<(&'static str, BinOp, u8)> {
    OPS.iter().copied().find(|(k, _, _)| s.starts_with(k))
}
// Quoted declarations can contain punctuation and structural words. Only
// names that scan as one bare identifier may participate in longest match.
fn bare_len(text: &str, operators: bool, stops: &[&str], call: bool) -> usize {
    for (i, ch) in text.char_indices() {
        let rest = &text[i..];
        if !(ch == '_' || ch.is_alphabetic() || (i != 0 && ch.is_ascii_digit()))
            || "立受与乃为若则否也之第其且或".contains(ch)
            || op(rest).is_some_and(|(_, _, prec)| prec <= 3 || (operators && i != 0))
            || (i != 0
                && ((operators && ch == '至')
                    || (call && ch == '以')
                    || stops.iter().any(|s| rest.starts_with(s))))
        {
            return i;
        }
    }
    text.len()
}
pub(super) struct Cursor<'a> {
    pub start: Span,
    pub rest: &'a str,
    len: usize,
    stops: Vec<&'static str>,
}
impl<'a> Cursor<'a> {
    pub fn new(start: Span, rest: &'a str) -> Self {
        Self {
            start,
            rest,
            len: rest.chars().count(),
            stops: vec![],
        }
    }
    fn position(&self) -> Span {
        let mut s = self.start.clone();
        s.column += self.len - self.rest.chars().count();
        s
    }
    pub fn error(&self, msg: &str) -> MaError {
        self.position().error(msg)
    }
    pub fn nested_function(&self, names: &Scope) -> MaError {
        // Only suggest a concrete binding if its right-hand side parses in this scope.
        let mut probe = Cursor::new(self.start.clone(), self.rest);
        probe.eat("立");
        let rest = probe.rest;
        if probe.declared().is_ok() && probe.rest.starts_with('受') {
            let name = &rest[..rest.len() - probe.rest.len()];
            probe.eat("受");
            let value = if probe.rest == "[]" {
                "空列"
            } else {
                probe.rest
            };
            let mut expression = Cursor::new(self.start.clone(), value);
            if expression.expression(names).is_ok() && expression.rest.is_empty() {
                return self.error(&format!(
                    "函数内不能嵌套声明。局部赋值用值乃名，若要保存结果请写 {value}乃{name}"
                ));
            }
        }
        self.error("函数内不能嵌套声明。立只在顶层定义函数，局部赋值用值乃名")
    }
    // Inspect only the unconsumed token. Quoted names and strings are handled by their lexers.
    fn unexpected(&self, message: &str) -> MaError {
        let rest = self.rest.trim_start();
        let hint = [
            (">=", "大于或等于写至少"),
            ("<=", "小于或等于写至多"),
            (">", "比较用大于"),
            ("<", "比较用小于"),
            ("==", "比较用等于"),
            ("!=", "比较用不等"),
            ("=", "赋值用值乃名，比较用等于"),
            ("为空", "若要判断列表为空，写表之长等于0"),
            ("为[]", "若要判断列表为空，写表之长等于0"),
            ("为null", "判空写等于空，判断空列表写表之长等于0"),
            ("空则", "若要判断列表为空，写表之长等于0"),
            ("为", "比较用等于，赋值用值乃名"),
            ("受", "受只引出函数参数，赋值用值乃名"),
            ("自", "复合赋值只用于已有局部名，如总自加1"),
            ("+", "数字用加，文本用拼"),
            ("-", "减法用减，取相反数用负"),
            ("*", "乘法用乘"),
            ("/", "除法用除"),
            ("%", "取余用余"),
            ("&&", "逻辑与用且"),
            ("||", "逻辑或用或"),
            (".", "字段用之连接，如对象之字段"),
            ("[]", "空列表写空列"),
            ("[", "列表写列甲与乙，取首项写表第0"),
            ("(", "调用写求名以参数，分组用半角括号"),
            ("（", "调用写求名以参数，分组用半角括号"),
        ]
        .into_iter()
        .find_map(|(token, hint)| rest.starts_with(token).then_some(hint));
        let mut err = self.error(message);
        if self.rest != rest {
            err.message.push_str("。语句内部不要加空格");
        }
        if let Some(hint) = hint {
            err.message.push('。');
            err.message.push_str(hint);
        }
        err
    }
    pub fn eat(&mut self, s: &str) -> bool {
        if let Some(t) = self.rest.strip_prefix(s) {
            self.rest = t;
            true
        } else {
            false
        }
    }
    pub fn need(&mut self, s: &str) -> Result<()> {
        if self.eat(s) {
            Ok(())
        } else {
            Err(self.error(&format!("需要{s}")))
        }
    }
    pub fn end(&self) -> Result<()> {
        if self.rest.is_empty() {
            Ok(())
        } else {
            Err(self.unexpected(&format!("多余的内容 {}", self.rest)))
        }
    }
    // Declarations may contain arithmetic words. References use the lexical
    // table first, then the delimiters of their particular syntactic context.
    pub fn declared(&mut self) -> Result<String> {
        self.name(false, false)
    }
    fn name(&mut self, operators: bool, call: bool) -> Result<String> {
        if self.eat("「") {
            let (n, end) = self
                .rest
                .split_once('」')
                .ok_or_else(|| self.error("缺少」"))?;
            if n.is_empty() {
                return Err(self.error("名称不能为空"));
            }
            self.rest = end;
            return Ok(n.into());
        }
        let stops = if operators {
            self.stops.as_slice()
        } else {
            &[]
        };
        let (name, rest) = self
            .rest
            .split_at(bare_len(self.rest, operators, stops, call));
        if name.is_empty() || name == "空" {
            return Err(self.unexpected("需要合法名称，保留字请用「」转义"));
        }
        self.rest = rest;
        Ok(name.to_owned())
    }
    pub fn type_ref(&mut self) -> Result<TypeRef> {
        let mut wrappers: Vec<fn(Box<TypeRef>) -> TypeRef> = vec![];
        loop {
            if self.eat("列") {
                wrappers.push(TypeRef::List);
            } else if self.eat("集") {
                wrappers.push(TypeRef::Set);
            } else if self.eat("可空") {
                wrappers.push(TypeRef::Optional);
            } else {
                break;
            }
        }
        let base = if self.eat("典") {
            let key = ["文", "数", "布尔"]
                .into_iter()
                .find(|k| self.eat(k))
                .ok_or_else(|| self.error("典需要文、数或布尔键，如典文数"))?;
            TypeRef::Dict(key.into(), Box::new(self.type_ref()?))
        } else {
            TypeRef::Named(self.declared()?)
        };
        Ok(wrappers
            .into_iter()
            .rev()
            .fold(base, |ty, wrap| wrap(Box::new(ty))))
    }
    fn string(&mut self) -> Result<String> {
        let mut out = String::new();
        while let Some(ch) = self.rest.chars().next() {
            self.rest = &self.rest[ch.len_utf8()..];
            match ch {
                '"' => return Ok(out),
                '\\' => {
                    if self.eat("n") {
                        out.push('\n')
                    } else if self.eat("\"") {
                        out.push('"')
                    } else if self.eat("\\") {
                        out.push('\\')
                    } else {
                        return Err(self.error("无效的字符串转义"));
                    }
                }
                _ => out.push(ch),
            }
        }
        Err(self.error("字符串未闭合"))
    }
    fn number(&mut self) -> Result<Expr> {
        let raw = self.rest;
        self.eat("-");
        let whole = self.rest;
        self.rest = self.rest.trim_start_matches(|c: char| c.is_ascii_digit());
        if whole == self.rest {
            return Err(self.error("缺少数字"));
        }
        if self.eat(".") {
            let frac = self.rest;
            self.rest = self.rest.trim_start_matches(|c: char| c.is_ascii_digit());
            if frac == self.rest {
                return Err(self.error("缺少小数位"));
            }
        }
        let token = &raw[..raw.len() - self.rest.len()];
        if !token.contains('.') {
            let n = token
                .parse::<i128>()
                .ok()
                .filter(|n| (i64::MIN as i128..=u64::MAX as i128).contains(n))
                .ok_or_else(|| self.error("整数超出范围"))?;
            // Preserve the sign of an explicit negative zero.
            if n != 0 || !token.starts_with('-') {
                return Ok(Expr::Int(n));
            }
        }
        let n: f64 = token.parse().map_err(|_| self.error("无效数值"))?;
        if !n.is_finite() {
            return Err(self.error("数值超出范围"));
        }
        Ok(Expr::Num(n))
    }
    pub fn expression(&mut self, names: &Scope) -> Result<Expr> {
        self.expr(names, 0, 0)
    }
    pub fn until(
        &mut self,
        names: &Scope,
        open: usize,
        stops: &'static [&'static str],
    ) -> Result<Expr> {
        let saved = std::mem::replace(&mut self.stops, stops.to_vec());
        let result = self.expr(names, 0, open);
        self.stops = saved;
        result
    }
    fn expr(&mut self, names: &Scope, min: u8, open: usize) -> Result<Expr> {
        let mut lhs = self.atom(names, min, open)?;
        loop {
            if self.eat("?之") {
                lhs = Expr::SafeField(Box::new(lhs), self.name(true, false)?);
            } else if self.eat("?第") {
                lhs = Expr::SafeIndex(
                    Box::new(lhs),
                    Box::new(self.atom(names, PREFIX_PREC, open)?),
                );
            } else if self.eat("之") {
                lhs = Expr::Field(Box::new(lhs), self.name(true, false)?);
            } else if self.eat("第") {
                lhs = Expr::Index(
                    Box::new(lhs),
                    Box::new(self.atom(names, PREFIX_PREC, open)?),
                );
            } else if let Some((s, action, p)) = op(self.rest) {
                if p < min {
                    break;
                }
                self.eat(s);
                if matches!(action, Gt | Lt) && self.rest.starts_with("等于") {
                    let word = if action == Gt { "至少" } else { "至多" };
                    return Err(self.error(&format!("比较符 {s}等于 请写成 {word}")));
                }
                let rhs = self.expr(
                    names,
                    if matches!(action, Pow | Coalesce) {
                        p
                    } else {
                        p + 1
                    },
                    open,
                )?;
                lhs = Expr::Binary(action, Box::new(lhs), Box::new(rhs));
            } else if min <= RANGE_PREC && self.eat("至") {
                // Try 至少 and 至多 above first. 步 only delimits the upper
                // bound, alongside any outer delimiter such as 遍…得.
                if matches!(lhs, Expr::Range(..)) {
                    return Err(self.error("区间不能连写多个至，指定步长用步"));
                }
                self.stops.push("步");
                let end = self.range_operand(names, open, "终点")?;
                self.stops.pop();
                let step = if self.eat("步") {
                    self.range_operand(names, open, "步长")?
                } else {
                    Expr::Int(1)
                };
                lhs = Expr::Range(Box::new(lhs), Box::new(end), Box::new(step));
            } else {
                break;
            }
        }
        Ok(lhs)
    }
    fn range_operand(&mut self, names: &Scope, open: usize, part: &str) -> Result<Expr> {
        if self.rest.is_empty()
            || self.rest.starts_with([')', '与', '乃', '则', '否'])
            || (self.stops.iter().any(|s| self.rest.starts_with(s)) && self.local(names).is_none())
        {
            return Err(self.error(&format!("区间缺少{part}，例如1至9步2")));
        }
        self.expr(names, RANGE_PREC + 1, open)
    }
    fn local<'n>(&self, names: &'n Scope) -> Option<&'n String> {
        names
            .iter()
            .filter(|n| self.rest.starts_with(n.as_str()))
            .filter(|n| {
                !matches!(n.as_str(), "空" | "真" | "假" | "空列")
                    && bare_len(n, false, &[], false) == n.len()
            })
            .max_by_key(|n| n.len())
    }
    pub(super) fn local_action(&self, names: &Scope) -> bool {
        self.local(names).is_some_and(|n| {
            let tail = &self.rest[n.len()..];
            tail.is_empty()
                || tail.starts_with(['之', '第', '乃', '否', '?', '至'])
                || op(tail).is_some()
                || tail.strip_prefix('自').and_then(op).is_some()
        })
    }
    fn atom(&mut self, names: &Scope, min: u8, open: usize) -> Result<Expr> {
        use Expr::*;
        if self.eat("(") {
            let inner = self.until(names, 0, &[])?;
            self.need(")")?;
            return Ok(inner);
        }
        if self.eat("\"") {
            return Ok(Str(self.string()?));
        }
        if self
            .rest
            .starts_with(|c: char| c == '-' || c.is_ascii_digit())
        {
            return self.number();
        }
        if self.eat("其")
            || self.rest.starts_with('之')
            || self.rest.starts_with("?之")
            || self.rest.starts_with("?第")
        {
            return Ok(Current);
        }
        if self.rest.starts_with('「') {
            return Ok(Var(self.declared()?));
        }
        if let Some(n) = self.local(names) {
            self.eat(n);
            return Ok(Var(n.clone()));
        }
        if self.eat("真") {
            return Ok(Bool(true));
        }
        if self.eat("假") {
            return Ok(Bool(false));
        }
        if self.eat("空列") {
            return Ok(List(vec![]));
        }
        if self.eat("空") {
            return Ok(Null);
        }
        if self.eat("求") {
            let name = self.name(true, true)?;
            let args = if self.eat("以") {
                self.args(names, open)?
            } else {
                vec![]
            };
            return Ok(Call(name, args));
        }
        if self.eat("列") {
            return Ok(List(self.args(names, open)?));
        }
        if self.eat("录") {
            let mut fields = vec![];
            loop {
                let k = self.declared()?;
                if fields.iter().any(|(n, _)| *n == k) {
                    return Err(self.error("记录字段重名"));
                }
                self.need("为")?;
                fields.push((k, self.expr(names, 0, open + 1)?));
                if !self.more(open)? {
                    break;
                }
            }
            return Ok(Record(fields));
        }
        if self.eat("写") {
            let path = self.until(names, open, &["以"])?;
            self.need("以")?;
            return Ok(Host("写".into(), vec![path, self.expr(names, 0, open)?]));
        }
        for (word, op) in [("负", UnaryOp::Neg), ("非", UnaryOp::Not)] {
            if self.eat(word) {
                return Ok(Unary(op, Box::new(self.expr(names, PREFIX_PREC, open)?)));
            }
        }
        for word in ["化文", "化数", "索", "印", "读"] {
            if self.eat(word) {
                let value = if matches!(word, "化文" | "化数")
                    && (self.rest.is_empty() || self.rest.starts_with(['乃', '否', ')']))
                {
                    Current
                } else {
                    self.expr(names, if word == "印" { 0 } else { PREFIX_PREC }, open)?
                };
                return Ok(Host(word.into(), vec![value]));
            }
        }
        if min == 0 && op(self.rest).is_some() {
            return Ok(Current);
        }
        Ok(Var(self.name(true, false)?))
    }
    fn more(&mut self, open: usize) -> Result<bool> {
        if open > 0 && self.rest.starts_with('与') {
            return Err(self.error("与有多个归属，请用乃拆行"));
        }
        Ok(self.eat("与"))
    }
    fn args(&mut self, names: &Scope, open: usize) -> Result<Vec<Expr>> {
        let mut args = vec![];
        loop {
            args.push(self.expr(names, 0, open + 1)?);
            if !self.more(open)? {
                return Ok(args);
            }
        }
    }
    fn bind(&mut self, stmt: Stmt) -> Result<Stmt> {
        if self.eat("乃") {
            Ok(Stmt::Bind(self.declared()?, Box::new(stmt)))
        } else {
            Ok(stmt)
        }
    }
    pub fn inline_if(&mut self, cond: Expr, names: &Scope) -> Result<Stmt> {
        if self.rest.is_empty() {
            return Err(
                self.error("则后需在同一行写动作。多行若请去掉则，另起一行写动作，以也结束")
            );
        }
        let mut yes = self.sequence(names)?;
        let if_stmt = if self.eat("否") {
            let no = self.sequence(names)?;
            self.bind(Stmt::If(cond, yes, Some(no)))?
        } else {
            self.bind_last(&mut yes)?;
            Stmt::If(cond, yes, None)
        };
        self.end()?;
        Ok(if_stmt)
    }
    fn bind_last(&mut self, v: &mut [Line]) -> Result<()> {
        if self.eat("乃") {
            let last = v.last_mut().unwrap();
            if matches!(last.stmt, Stmt::Bind(..)) {
                return Err(self.error("复合赋值不能再接乃"));
            }
            let name = self.declared()?;
            let orig = std::mem::replace(&mut last.stmt, Stmt::Eval(Expr::Current));
            last.stmt = Stmt::Bind(name, Box::new(orig));
        }
        Ok(())
    }
    pub fn actions(&mut self, names: &Scope) -> Result<Block> {
        if self.eat("若") {
            let cond = self.expression(names)?;
            self.need("则")?;
            return Ok(vec![Line {
                span: self.position(),
                stmt: self.inline_if(cond, names)?,
            }]);
        }
        let mut block = self.sequence(names)?;
        self.bind_last(&mut block)?;
        self.end()?;
        Ok(block)
    }
    // A compound update is a statement, not a nested assignment expression.
    // Resolve a lexical target before consuming 自, including quoted names.
    fn update(&mut self, names: &Scope) -> Result<Option<Stmt>> {
        let start = self.rest;
        let name = if start.starts_with('「') {
            self.declared()?
        } else if let Some(n) = self.local(names) {
            self.eat(n);
            n.clone()
        } else {
            return Ok(None);
        };
        let Some((word, action, _)) = self.rest.strip_prefix('自').and_then(op) else {
            self.rest = start;
            return Ok(None);
        };
        if !matches!(
            action,
            Add | Sub | Mul | Div | Mod | Pow | Concat | And | Or | Coalesce
        ) {
            return Err(self.error("复合赋值需要算术、拼接或逻辑运算"));
        }
        self.eat("自");
        self.eat(word);
        let value = Expr::Binary(
            action,
            Box::new(Expr::Var(name.clone())),
            Box::new(self.expression(names)?),
        );
        Ok(Some(Stmt::Bind(name, Box::new(Stmt::Eval(value)))))
    }
    fn sequence(&mut self, names: &Scope) -> Result<Block> {
        let span = self.position();
        // A bare control word at the start of an action always wins. Quote
        // a colliding name to read or update it as a local.
        let control = if self.eat("返") {
            Some(Stmt::Return(self.expression(names)?))
        } else if self.eat("崩") {
            Some(Stmt::Raise(self.expression(names)?))
        } else {
            self.update(names)?
        };
        if let Some(stmt) = control {
            return Ok(vec![Line { span, stmt }]);
        }
        let mut v = vec![];
        loop {
            let span = self.position();
            let jump = v.is_empty()
                && self.rest.strip_prefix(['止', '续']).is_some_and(|tail| {
                    tail.is_empty() || (tail.starts_with(['否', '乃']) && !tail.starts_with("否则"))
                });
            let mut chain = false;
            let stmt = if jump {
                if self.eat("止") {
                    Stmt::Break
                } else {
                    self.need("续")?;
                    Stmt::Continue
                }
            } else if v.is_empty() && self.local_action(names) {
                Stmt::Eval(self.expression(names)?)
            } else if self.eat("和") {
                Stmt::Eval(Expr::Call("和".into(), vec![Expr::Current]))
            } else if let Some(step) = self.pipe(names)? {
                use Expr::{Int, Num, Str};
                chain = match &step {
                    Stmt::Eval(Expr::Host(_, args)) => {
                        matches!(args.as_slice(), [_, Int(_) | Num(_) | Str(_)])
                    }
                    Stmt::Pipe(
                        PipeOp::Map(Int(_) | Num(_) | Str(_))
                        | PipeOp::Group(Int(_) | Num(_) | Str(_)),
                    ) => true,
                    _ => false,
                };
                step
            } else if v.is_empty() {
                Stmt::Eval(self.expression(names)?)
            } else {
                return Err(self.error("需要流水线指令"));
            };
            v.push(Line { span, stmt });
            if !chain || self.rest.is_empty() || self.rest.starts_with(['乃', '否']) {
                return Ok(v);
            }
        }
    }
    fn pipe(&mut self, names: &Scope) -> Result<Option<Stmt>> {
        use Expr::{Current, Field, Host};
        use PipeOp::*;
        for word in ["留", "弃", "推", "拆", "连"] {
            if self.eat(word) {
                return Ok(Some(Stmt::Eval(Host(
                    word.into(),
                    vec![Current, self.expression(names)?],
                ))));
            }
        }
        for word in ["去重", "长", "升排", "降排"] {
            if self.eat(word) {
                return Ok(Some(Stmt::Eval(Host(word.into(), vec![Current]))));
            }
        }
        let op = if self.eat("筛") {
            Filter(self.expression(names)?)
        } else if self.eat("映") {
            Map(self.expression(names)?)
        } else if self.eat("组") {
            Group(self.expression(names)?)
        } else if self.eat("取") {
            Map(Field(Box::new(Current), self.declared()?))
        } else if self.eat("依") {
            let key = self.until(names, 0, &["升排", "降排"])?;
            let desc = self.eat("降排");
            if !desc {
                self.need("升排")?
            }
            Sort(key, desc)
        } else if self.eat("定") {
            As(self.type_ref()?)
        } else {
            return Ok(None);
        };
        Ok(Some(Stmt::Pipe(op)))
    }
}
