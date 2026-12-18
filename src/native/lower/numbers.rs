use super::*;

// mp_range_int validates all three operands before entering the loop.
const RANGE_MAX: u64 = (1 << 53) - 1;

// Share a ceiling across all unsigned arguments. Even a recursive function
// gets at most three versions per signature, independent of actual values.
pub(super) fn argument_limit(values: &[Value]) -> u64 {
    let upper = values
        .iter()
        .filter(|v| v.ty == Kind::U64)
        .map(|v| v.upper)
        .max()
        .unwrap_or(u64::MAX);
    if upper <= u32::MAX as u64 {
        u32::MAX as u64
    } else if upper <= RANGE_MAX {
        RANGE_MAX
    } else {
        u64::MAX
    }
}

// A literal initializer followed by a loop with one final increment gives
// two possible entries to the test: the initializer and the back edge.
pub(super) fn bound_induction(env: &mut Env, init: &MirInstr, test: &Expr, body: &MirBlock) {
    let (Some(name), MirRvalue::Eval(Expr::Int(start))) = (&init.bind, &init.value) else {
        return;
    };
    let Ok(start) = u64::try_from(*start) else {
        return;
    };
    let Expr::Binary(BinOp::Lt | BinOp::Le, lhs, rhs) = test else {
        return;
    };
    let limit = match &**rhs {
        Expr::Int(n) if *n >= 0 => *n as u64,
        Expr::Var(n) => match env.vars.get(n) {
            Some(v) if v.ty == Kind::U64 => v.upper,
            _ => return,
        },
        _ => return,
    };
    let counter = |e: &Expr| matches!(e, Expr::Var(n) if n == name);
    let last = match &**lhs {
        Expr::Binary(BinOp::Mul, x, y) if counter(x) && counter(y) => limit.isqrt(),
        e if counter(e) => limit,
        _ => return,
    };
    let Some((update, rest)) = body.code.split_last() else {
        return;
    };
    let MirRvalue::Eval(Expr::Binary(BinOp::Add, x, y)) = &update.value else {
        return;
    };
    let Expr::Int(step) = **y else { return };
    if !counter(x)
        || step < 0
        || update.bind.as_ref() != Some(name)
        || incompatible(rest, name, None)
    {
        return;
    }
    if let Some(slot) = env.vars.get_mut(name).filter(|v| v.ty == Kind::U64) {
        // Include the test on exit, even if the last step overshoots the bound.
        slot.upper = start.max(last.saturating_add(step as u64));
    }
}

pub(super) fn range_limit(start: &Expr, end: &Expr, step: &Expr) -> Option<u64> {
    match (start, end, step) {
        (Expr::Int(a), Expr::Int(b), _) if *a >= 0 && *b >= 0 => Some((*a).max(*b) as u64),
        (Expr::Int(a), _, Expr::Int(s)) if *a >= 0 && *s > 0 => Some(RANGE_MAX),
        _ => None,
    }
}

impl Lower<'_, '_> {
    pub(super) fn unsigned(&mut self, op: BinOp, a: &Value, b: &Value) -> Value {
        let (symbol, helper, limit) = match op {
            BinOp::Add => ("+", "mp_add_u", a.upper.checked_add(b.upper)),
            BinOp::Mul => ("*", "mp_mul_u", a.upper.checked_mul(b.upper)),
            BinOp::Mod => {
                // A bound on the divisor cannot rule out zero.
                let code = format!("mp_rem_u(mp,{},{})", a.expr, b.expr);
                return self
                    .capture(Kind::U64, code, true)
                    .bounded(a.upper.min(b.upper.saturating_sub(1)));
            }
            _ => unreachable!(),
        };
        if let Some(upper) = limit {
            let code = format!("({}) {symbol} ({})", a.expr, b.expr);
            self.capture(Kind::U64, code, false).bounded(upper)
        } else {
            self.capture(
                Kind::U64,
                format!("{helper}(mp,{},{})", a.expr, b.expr),
                true,
            )
        }
    }

    pub(super) fn compare(
        &mut self,
        op: BinOp,
        left: &Value,
        right: &Value,
        at: &Span,
    ) -> Result<Value> {
        // C's usual conversions would turn negative signed operands
        // into large unsigned values in a mixed comparison.
        if left.ty == right.ty && matches!(left.ty, Kind::U64 | Kind::I64) {
            let sign = match op {
                BinOp::Eq => "==",
                BinOp::Ne => "!=",
                BinOp::Gt => ">",
                BinOp::Lt => "<",
                BinOp::Ge => ">=",
                BinOp::Le => "<=",
                _ => unreachable!(),
            };
            let test = format!("({}) {sign} ({})", left.expr, right.expr);
            return Ok(self.capture(Kind::Bool, test, false));
        }
        let comparison = match left.ty {
            Kind::Text => format!("mp_text_order({},{})", left.expr, right.expr),
            Kind::Bool => format!("({})-({})", left.expr, right.expr),
            Kind::U64 | Kind::I64 | Kind::F64 | Kind::Num => {
                format!("mp_order({},{})", left.number()?, right.number()?)
            }
            _ => return Err(at.error("不能比较这些原生值")),
        };
        let ord = self.capture(Kind::Bool, comparison, false).expr;
        let cond = match op {
            BinOp::Eq => format!("{ord}==0"),
            BinOp::Ne => format!("{ord}!=0"),
            BinOp::Gt => format!("{ord}==1"),
            BinOp::Lt => format!("{ord}==-1"),
            BinOp::Ge => format!("{ord}==0 || {ord}==1"),
            BinOp::Le => format!("{ord}<=0"),
            _ => unreachable!(),
        };
        Ok(self.capture(Kind::Bool, cond, false))
    }
}
