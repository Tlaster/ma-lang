use super::*;
use std::collections::{BTreeSet, HashSet};
pub(super) type Effects = HashMap<String, Effect>;
pub(super) fn expression(expr: &Expr, functions: &Effects) -> Effect {
    scan_expr(expr, &mut |name| functions.get(name).copied())
}
fn scan_expr(expr: &Expr, resolve: &mut impl FnMut(&str) -> Option<Effect>) -> Effect {
    let mut effect = Effect::default();
    expr.visit(&mut |e| {
        let callee = match e {
            Expr::Call(n, _) => resolve(n),
            Expr::Host(n, _) => crate::stdlib::lookup(n).map(|f| f.module.effect()),
            _ => None,
        };
        if let Some(value) = callee {
            effect.merge(value);
        }
    });
    effect
}
impl Effect {
    fn merge(&mut self, e: Effect) {
        self.is_async |= e.is_async;
        if e.purity == Purity::Impure {
            self.purity = e.purity
        }
    }
}
pub(super) fn block(body: &[Line], functions: &Effects) -> Effect {
    scan(body, |name| functions.get(name).copied())
}
fn scan(body: &[Line], mut resolve: impl FnMut(&str) -> Option<Effect>) -> Effect {
    let mut result = Effect::default();
    for l in body {
        l.stmt.visit(&mut |s| {
            if let Some(e) = s.operand() {
                result.merge(scan_expr(e, &mut resolve));
            }
        })
    }
    result
}
// Each closure includes its own function. Mutually recursive functions have
// identical closures, and a proper dependency's closure is strictly smaller.
pub(super) fn components(program: &Program) -> (Vec<Vec<usize>>, Effects) {
    let fns = &program.fns;
    let index: HashMap<_, _> = fns
        .iter()
        .enumerate()
        .map(|(i, f)| (f.name.as_str(), i))
        .collect();
    let mut effects = Effects::new();
    #[cfg(feature = "native")]
    for d in program.c_decls.iter().filter(|d| d.header.is_some()) {
        effects.insert(
            d.name.clone(),
            Effect {
                is_async: false,
                purity: Purity::Impure,
            },
        );
    }
    // Collect direct effects and local call edges in one traversal. Imported
    // functions have known effects, local ones are solved by reachability below.
    let calls: Vec<_> = fns
        .iter()
        .map(|f| {
            let mut edges = Vec::new();
            let direct = scan(&f.body, |name| {
                if let Some(&i) = index.get(name) {
                    edges.push(i);
                    None
                } else {
                    effects.get(name).copied()
                }
            });
            (direct, edges)
        })
        .collect();
    let mut groups: HashMap<BTreeSet<usize>, Vec<usize>> = HashMap::new();
    for (i, f) in fns.iter().enumerate() {
        let mut seen = HashSet::new();
        let mut stack = vec![i];
        let mut e = Effect::default();
        while let Some(j) = stack.pop() {
            if seen.insert(j) {
                let (direct, edges) = &calls[j];
                e.merge(*direct);
                stack.extend(edges);
            }
        }
        effects.insert(f.name.clone(), e);
        groups
            .entry(seen.into_iter().collect())
            .or_default()
            .push(i);
    }
    let mut ordered: Vec<_> = groups.into_iter().collect();
    ordered.sort_by_key(|(deps, ids)| (deps.len(), ids[0]));
    (ordered.into_iter().map(|(_, ids)| ids).collect(), effects)
}
