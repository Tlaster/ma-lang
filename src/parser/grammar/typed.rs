//! Type-directed sampling for a bounded subset of pure Ma. All productions
//! emit source text. The public signature is the only source of type facts.
use super::{alternatives, field_names, header_names, literal, local_names, Naming};
use crate::{
    span::{MaError, Result},
    types::{Fields, Type, Type::*},
};
use std::{collections::BTreeMap, fmt::Write};

fn scalar(name: &str) -> Result<Type> {
    match name {
        "数" => Ok(Num),
        "文" => Ok(Str),
        "布尔" => Ok(Bool),
        _ => Err(MaError::new(format!("需要数、文或布尔，得到 {name}"))),
    }
}

fn parse_type(name: &str) -> Result<Type> {
    let inner = name.strip_prefix('列').unwrap_or(name);
    let ty = if let Some(record) = inner.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
        let mut fields = Fields::new();
        for entry in record.split(',') {
            let (key, value) = entry
                .split_once(':')
                .ok_or_else(|| MaError::new("字段需要 名:类型"))?;
            field_names(&[key.into()])?;
            if fields.insert(key.into(), scalar(value)?).is_some() {
                return Err(MaError::new(format!("重复字段 {key}")));
            }
        }
        Record(fields, None)
    } else {
        scalar(inner)?
    };
    Ok(if inner == name {
        ty
    } else {
        List(Box::new(ty))
    })
}

// Build bottom-up. A missing continuation means this state cannot reach
// the requested result within budget; never emit a dead branch to llama.cpp.
#[derive(Default)]
struct Rules {
    body: String,
    next: usize,
}
impl Rules {
    fn rule(&mut self, rhs: impl std::fmt::Display) -> String {
        let id = format!("r{}", self.next);
        self.next += 1;
        writeln!(self.body, "{id} ::= {rhs}").unwrap();
        id
    }
    fn one_of(&mut self, choices: Vec<String>) -> Option<String> {
        (!choices.is_empty()).then(|| self.rule(choices.join(" | ")))
    }
}

#[derive(Clone, Default)]
struct Scope {
    nums: Vec<String>,
    texts: Vec<String>,
    bools: Vec<String>,
}
impl Scope {
    fn expose(&mut self, name: &str, ty: &Type) {
        match ty {
            Num => self.nums.push(name.to_owned()),
            Str => self.texts.push(name.to_owned()),
            Bool => self.bools.push(name.to_owned()),
            Record(fields, _) => {
                for (key, t) in fields {
                    self.expose(&format!("{name}之{key}"), t);
                }
            }
            List(_) => self.nums.push(format!("{name}之长")),
            _ => unreachable!(),
        }
    }
}

// Closed expression families. An omitted left operand is allowed only
// at the start of a predicate with a known current element.
struct Exprs {
    number: String,
    text: String,
    boolean: String,
    num_atom: String,
}
impl Exprs {
    fn new(g: &mut Rules, scope: &Scope, item: Option<&Type>) -> Self {
        let mut vars = scope.clone();
        if let Some(t) = item {
            vars.expose("其", t);
            if matches!(t, Record(..)) {
                vars.expose("", t);
            }
        }
        let mut atoms = |base: &str, names: &[String]| {
            if names.is_empty() {
                base.to_owned()
            } else {
                g.rule(format!(
                    "{base} | {}",
                    alternatives(names.iter().map(String::as_str))
                ))
            }
        };
        let num_atom = atoms("number", &vars.nums);
        let string_atom = atoms("string", &vars.texts);
        let bool_atom = atoms("boolean", &vars.bools);
        // A step limit alone cannot stop a model extending one arithmetic
        // expression forever. Bound each chain separately in the current sampler.
        let repeat = "{0,7}";
        let number = g.rule(format!("{num_atom} (math {num_atom}){repeat}"));
        let text = g.rule(format!(r#"{string_atom} ("拼" {string_atom}){repeat}"#));
        let test = g.rule(format!(
            r#""非"? {bool_atom} | {number} cmp {number} | {text} cmp {text}"#
        ));
        let short = match item {
            Some(Num) => format!(" | cmp {number}"),
            Some(Str) => format!(" | cmp {text}"),
            _ => String::new(),
        };
        let boolean = g.rule(format!(r#"({test}{short}) (("且" | "或") {test}){repeat}"#));
        Self {
            number,
            text,
            boolean,
            num_atom,
        }
    }
    fn get(&self, ty: &Type) -> &str {
        match ty {
            Num => &self.number,
            Str => &self.text,
            Bool => &self.boolean,
            _ => unreachable!(),
        }
    }
}

// Each step updates the element type of 其. Forbid consecutive identical
// operation families (e.g. sort-sort); never expose a discarded record field.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Op {
    Filter,
    Map,
    Sort,
    Unique,
    Take,
    Skip,
    Split,
    Reduce,
}

struct Edge {
    op: Op,
    rhs: String,
    result: Type,
}

fn pipeline_edges(g: &mut Rules, scope: &Scope, ty: &Type) -> Vec<Edge> {
    let mut edges = Vec::new();
    let mut add = |op, rhs: String, result| edges.push(Edge { op, rhs, result });
    if *ty == Str {
        add(Op::Split, r#""拆" string"#.into(), List(Box::new(Str)));
        add(Op::Reduce, literal("长"), Num);
    }
    let List(elem) = ty else { return edges };
    let expr = Exprs::new(g, scope, Some(elem));
    add(Op::Filter, format!(r#""筛" {}"#, expr.boolean), ty.clone());
    add(Op::Take, r#""留" uint"#.into(), ty.clone());
    add(Op::Skip, r#""弃" uint"#.into(), ty.clone());
    add(Op::Reduce, literal("长"), Num);
    if **elem == Num {
        add(Op::Reduce, literal("和"), Num);
    }
    if **elem == Str {
        add(Op::Reduce, r#""连" string"#.into(), Str);
    }
    if matches!(**elem, Num | Str | Bool) {
        add(Op::Unique, literal("去重"), ty.clone());
    }
    if matches!(**elem, Num | Str) {
        add(Op::Sort, "order".into(), ty.clone());
    }
    if let Record(fields, _) = &**elem {
        for (k, t) in fields {
            add(
                Op::Map,
                literal(&format!("取{k}")),
                List(Box::new(t.clone())),
            );
        }
    }
    for t in [Num, Str, Bool] {
        let present = match &**elem {
            Record(fs, _) => fs.values().any(|v| v == &t),
            x => *x == t,
        };
        if present {
            if t != Bool {
                add(
                    Op::Sort,
                    format!(r#""依" {} order"#, expr.get(&t)),
                    ty.clone(),
                );
            }
            add(
                Op::Map,
                format!(r#""映" {}"#, expr.get(&t)),
                List(Box::new(t)),
            );
        }
    }
    edges
}

fn pipeline(
    g: &mut Rules,
    scope: &Scope,
    first: &Type,
    output: &Type,
    limit: u8,
) -> Option<String> {
    if !matches!(first, List(_) | Str) {
        return None;
    }
    let mut states = vec![first.clone()];
    let mut graph = Vec::new();
    while graph.len() < states.len() {
        let edges = pipeline_edges(g, scope, &states[graph.len()]);
        for edge in &edges {
            if edge.op != Op::Reduce && !states.contains(&edge.result) {
                states.push(edge.result.clone());
            }
        }
        graph.push(edges);
    }
    let mut next = BTreeMap::<(usize, Op), String>::new();
    for left in 1..=limit {
        let mut here = BTreeMap::new();
        for (id, edges) in graph.iter().enumerate() {
            let mut choices = Vec::new();
            for edge in edges {
                let stop = edge.result == *output;
                let tail = states
                    .iter()
                    .position(|s| s == &edge.result)
                    .and_then(|dest| next.get(&(dest, edge.op)))
                    .filter(|_| edge.op != Op::Reduce);
                let rhs = match (stop, tail) {
                    (false, None) => continue,
                    (true, None) => edge.rhs.clone(),
                    (false, Some(t)) => format!(r#"{} "\n" {t}"#, edge.rhs),
                    (true, Some(t)) => format!(r#"{} ("\n" {t})?"#, edge.rhs),
                };
                choices.push((edge.op, g.rule(rhs)));
            }
            if left == limit {
                return g.one_of(choices.into_iter().map(|(_, rule)| rule).collect());
            }
            for prev in [
                Op::Filter,
                Op::Map,
                Op::Sort,
                Op::Unique,
                Op::Take,
                Op::Skip,
                Op::Split,
            ] {
                if let Some(s) = g.one_of(
                    choices
                        .iter()
                        .filter(|(op, _)| *op != prev)
                        .map(|(_, rule)| rule.clone())
                        .collect(),
                ) {
                    here.insert((id, prev), s);
                }
            }
        }
        next = here;
    }
    None
}

// Updates can only target existing numeric bindings. A bare copy must
// change the name. This excludes x乃x without excluding x加1乃x.
fn update(g: &mut Rules, e: &Exprs, scope: &Scope, writable: &[String]) -> Option<String> {
    if writable.is_empty() {
        return None;
    }
    let dest = g.rule(alternatives(writable.iter().map(String::as_str)));
    let mut forms = vec![format!(
        r#"({} math {} | number) "乃" {dest}"#,
        e.num_atom, e.number
    )];
    for src in &scope.nums {
        let other = alternatives(writable.iter().filter(|v| *v != src).map(String::as_str));
        if !other.is_empty() {
            forms.push(format!(r#"{} "乃" ({other})"#, literal(src)));
        }
    }
    let write = g.one_of(forms)?;
    Some(g.rule(format!(r#""若" {} "则" {write} | {write}"#, e.boolean)))
}

fn loop_body(
    g: &mut Rules,
    scope: &Scope,
    writable: &[String],
    tmp: Option<&String>,
    limit: u8,
) -> String {
    let expr = Exprs::new(g, scope, None);
    let mut forms = Vec::new();
    // A loop may introduce a numeric intermediate, scoped to this loop.
    for declare in [false, true] {
        let mut local = scope.clone();
        let mut prefix = String::new();
        let mut steps = limit;
        if declare {
            let Some(name) = tmp.filter(|_| limit > 1) else {
                break;
            };
            local.nums.push(name.clone());
            prefix = format!(r#"{} "乃" {} "\n" "#, expr.number, literal(name));
            steps -= 1;
        }
        let e = Exprs::new(g, &local, None);
        let stmt = update(g, &e, &local, writable).unwrap();
        forms.push(format!(r#"{prefix}({stmt} "\n"){{1,{steps}}}"#));
        // Carry a numeric intermediate on 其 across two lines, e.g.
        // subtraction followed by division before rebinding the quotient.
        if steps >= 2 {
            let before = if steps == 2 {
                String::new()
            } else {
                format!(r#"({stmt} "\n"){{0,{}}} "#, steps - 2)
            };
            let targets = alternatives(writable.iter().map(String::as_str));
            forms.push(format!(
                r#"{prefix}{before}{} "\n" math {} "乃" ({targets}) "\n""#,
                e.number, e.number
            ));
        }
    }
    g.one_of(forms).unwrap()
}

struct Step {
    end: String,
    guard: String,
    initialize: Option<String>,
    update: Option<String>,
    loops: Option<String>,
    current: Option<String>,
}

// Restrict literal operands to safe integers and literal strides to nonzero
// values. Dynamic operands are checked at runtime, as in unrestricted code.
fn range_rule(g: &mut Rules, scope: &Scope) -> String {
    let names = if scope.nums.is_empty() {
        String::new()
    } else {
        format!(" | {}", alternatives(scope.nums.iter().map(String::as_str)))
    };
    let atom = g.rule(format!(r#""-"? [0-9]{{1,15}}{names}"#));
    let bound = g.rule(format!(r#"{atom} (("加" | "减") {atom})?"#));
    let step = g.rule(format!(r#""-"? [1-9] [0-9]{{0,14}}{names}"#));
    g.rule(format!(r#"{bound} "至" {bound} ("步" {step})?"#))
}

fn scalar_body(
    g: &mut Rules,
    params: &[(String, Type)],
    scope: &Scope,
    locals: &[String],
    output: &Type,
    limit: u8,
) -> String {
    let mut writable: Vec<_> = params
        .iter()
        .filter(|(_, t)| *t == Num)
        .map(|(s, _)| s.clone())
        .collect();
    let mut visible = scope.clone();
    let mut steps = Vec::new();
    // Numeric accumulators use the same ordered name pool as ordinary GBNF.
    // A conditional early return preserves 其. Only a terminal expression
    // or an explicit return may end the function.
    let cap = locals.len().min(3).min((limit - 1).into());
    for n in 0..=cap {
        let e = Exprs::new(g, &visible, None);
        let ret = e.get(output);
        let end = g.rule(format!(
            r#""返"? {ret} | "若" {} "则" {ret} "否" {ret}"#,
            e.boolean
        ));
        let guard = g.rule(format!(r#""若" {} "则返" {ret}"#, e.boolean));
        let current = (*output == Num).then(|| {
            g.rule(format!(
                r#"{} "\n若" cmp {} "则返" {ret} "\n其""#,
                e.number, e.number
            ))
        });
        let initialize =
            (n < cap).then(|| g.rule(format!(r#"{} "乃" {}"#, e.number, literal(&locals[n]))));
        let update = update(g, &e, &visible, &writable);
        let mut loops = Vec::new();
        if !writable.is_empty() && limit > 1 {
            let body = loop_body(g, &visible, &writable, locals.get(n), limit);
            loops.push(format!(r#""复" {} "\n" {body} "也""#, e.boolean));
            if let Some(item) = locals.get(n) {
                let range = range_rule(g, &visible);
                let mut local = visible.clone();
                local.expose(item, &Num);
                let body = loop_body(g, &local, &writable, locals.get(n + 1), limit);
                loops.push(format!(
                    r#""遍" {range} "得" {} "\n" {body} "也""#,
                    literal(item)
                ));
                for (name, ty) in params {
                    if let List(inner) = ty {
                        let mut local = visible.clone();
                        local.expose(item, inner);
                        let body = loop_body(g, &local, &writable, locals.get(n + 1), limit);
                        loops.push(format!(
                            r#"{} "\n" {body} "也""#,
                            literal(&format!("遍{name}得{item}"))
                        ));
                    }
                }
            }
        }
        steps.push(Step {
            end,
            guard,
            current,
            initialize,
            update,
            loops: g.one_of(loops),
        });
        if let Some(name) = locals.get(n) {
            visible.nums.push(name.clone());
            writable.push(name.clone());
        }
    }
    // At most one loop per function. Restore outer bindings afterwards;
    // only actions reached before a terminal return get a continuation.
    let mut before: Vec<String> = Vec::new();
    let mut after: Vec<String> = Vec::new();
    for left in 1..=limit {
        let mut new_before = Vec::new();
        let mut new_after = Vec::new();
        for (n, s) in steps.iter().enumerate() {
            let mut finish = vec![s.end.clone()];
            if left >= 3 {
                finish.extend(s.current.clone());
            }
            let mut outer = finish.clone();
            if left > 1 {
                finish.push(format!(r#"{} "\n" {}"#, s.guard, after[n]));
                outer.push(format!(r#"{} "\n" {}"#, s.guard, before[n]));
                if let Some(bind) = &s.initialize {
                    outer.push(format!(r#"{bind} "\n" {}"#, before[n + 1]));
                }
                if let Some(write) = &s.update {
                    outer.push(format!(r#"{write} "\n" {}"#, before[n]));
                    finish.push(format!(r#"{write} "\n" {}"#, after[n]));
                }
                if let Some(block) = &s.loops {
                    outer.push(format!(r#"{block} "\n" {}"#, after[n]));
                }
            }
            new_after.push(g.one_of(finish).unwrap());
            new_before.push(g.one_of(outer).unwrap());
        }
        before = new_before;
        after = new_after;
    }
    before.remove(0)
}

/// Produce GBNF from a public interface, without supplying any implementation,
/// tests or examples to the compiler. All names are checked by the Ma parser.
pub fn typed_grammar(
    header: &str,
    naming: Naming,
    params: &[String],
    returns: &str,
    limit: u8,
) -> Result<String> {
    if !(1..=32).contains(&limit) {
        return Err(MaError::new("每块语句上限应为 1 到 32"));
    }
    let (_, names) = header_names(header)?;
    if params.len() != names.len() {
        return Err(MaError::new("每个参数必须按顺序提供一个类型"));
    }
    let locals = local_names(naming, &names);
    let inputs = params
        .iter()
        .map(|p| parse_type(p))
        .collect::<Result<Vec<_>>>()?;
    let params: Vec<_> = names.into_iter().zip(inputs).collect();
    let output = parse_type(returns)?;
    let mut scope = Scope::default();
    for (name, ty) in &params {
        scope.expose(name, ty);
    }
    let mut g = Rules::default();
    let mut choices = Vec::new();
    if matches!(output, Num | Str | Bool) {
        choices.push(scalar_body(
            &mut g, &params, &scope, &locals, &output, limit,
        ));
    } else {
        for (name, t) in &params {
            if *t == output {
                choices.push(literal(name));
            }
        }
    }
    if let Some(p) = pipeline(&mut g, &scope, &params[0].1, &output, limit) {
        choices.push(p);
    }
    let numbers = List(Box::new(Num));
    if output == numbers {
        choices.push(range_rule(&mut g, &scope));
    }
    if limit > 1 && matches!(output, Num | List(_)) && !scope.nums.is_empty() {
        if let Some(tail) = pipeline(&mut g, &scope, &numbers, &output, limit - 1) {
            let range = range_rule(&mut g, &scope);
            choices.push(format!(r#"{range} "\n" {tail}"#));
        }
    }
    let body = g
        .one_of(choices)
        .ok_or_else(|| MaError::new("此签名和步数在类型文法子集中没有可用路径"))?;
    Ok(format!(
        r#"root ::= {} "\n" {body} "\n也" "\n"?
uint ::= [0-9]{{1,16}}
number ::= "-"? uint ("." uint)?
boolean ::= "真" | "假"
string ::= "\"" ([^"\\\n\r] | "\\" ["\\n])* "\""
math ::= "加" | "减" | "乘" | "除" | "余" | "幂"
cmp ::= "等于" | "不等" | "大于" | "小于" | "至少" | "至多"
order ::= "升排" | "降排"
{}"#,
        literal(header),
        g.body
    ))
}
