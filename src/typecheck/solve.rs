//! Substitutions share an id space for ordinary variables and record tails.
//! An open record is extended through its tail, never by mutating a scheme.
use crate::{
    span::{Result, Span},
    types::*,
};
use std::collections::HashMap;
use Type::*;

#[derive(Default)]
pub(super) struct Solver {
    pub schemas: Schemas,
    bindings: Vec<Option<Type>>,
    safe_inputs: Vec<(Type, Type, Span)>,
}
pub(super) type Renaming = HashMap<usize, usize>;
pub(super) fn list(t: Type) -> Type {
    List(Box::new(t))
}
pub(super) fn optional(t: Type) -> Type {
    match t {
        Optional(_) => t,
        inner => Optional(Box::new(inner)),
    }
}
impl Solver {
    pub fn id(&mut self) -> usize {
        let id = self.bindings.len();
        self.bindings.push(None);
        id
    }
    pub fn fresh(&mut self) -> Type {
        Var(self.id())
    }
    pub fn resolve(&self, t: &Type) -> Type {
        match t {
            Var(n) => self.bindings[*n]
                .as_ref()
                .map_or_else(|| t.clone(), |ty| self.resolve(ty)),
            List(x) => list(self.resolve(x)),
            Set(x) => Set(Box::new(self.resolve(x))),
            Dict(k, v) => Dict(Box::new(self.resolve(k)), Box::new(self.resolve(v))),
            Optional(x) => optional(self.resolve(x)),
            Record(fields, tail) => {
                let mut fs: Fields = fields
                    .iter()
                    .map(|(k, v)| (k.clone(), self.resolve(v)))
                    .collect();
                let mut rest = *tail;
                if let Some(i) = rest {
                    if let Record(other, row) = self.resolve(&Var(i)) {
                        fs.extend(other);
                        rest = row
                    }
                }
                Record(fs, rest)
            }
            Fn(args, r, e) => Fn(
                args.iter().map(|x| self.resolve(x)).collect(),
                Box::new(self.resolve(r)),
                *e,
            ),
            _ => t.clone(),
        }
    }
    // Expand one record only when a consumer needs its fields. Keeping its
    // children named makes resolving a recursive schema finite.
    pub fn shape(&self, ty: &Type) -> Type {
        match self.resolve(ty) {
            Named(n) => Record(self.schemas[&n].clone(), None),
            t => t,
        }
    }
    pub fn instantiate(&mut self, t: &Type, ren: &mut Renaming) -> Type {
        match t {
            Var(i) => Var(*ren.entry(*i).or_insert_with(|| self.id())),
            List(t) => list(self.instantiate(t, ren)),
            Set(t) => Set(Box::new(self.instantiate(t, ren))),
            Dict(k, v) => Dict(
                Box::new(self.instantiate(k, ren)),
                Box::new(self.instantiate(v, ren)),
            ),
            Optional(t) => optional(self.instantiate(t, ren)),
            Record(fs, r) => Record(
                fs.iter()
                    .map(|(k, v)| (k.clone(), self.instantiate(v, ren)))
                    .collect(),
                r.map(|i| *ren.entry(i).or_insert_with(|| self.id())),
            ),
            Fn(args, t, e) => Fn(
                args.iter().map(|a| self.instantiate(a, ren)).collect(),
                Box::new(self.instantiate(t, ren)),
                *e,
            ),
            _ => t.clone(),
        }
    }
    fn occurs(i: usize, t: &Type) -> bool {
        match t {
            Var(n) => *n == i,
            Dict(k, v) => Self::occurs(i, k) || Self::occurs(i, v),
            Optional(x) | List(x) | Set(x) => Self::occurs(i, x),
            Record(fs, r) => r == &Some(i) || fs.values().any(|x| Self::occurs(i, x)),
            Fn(a, r, _) => Self::occurs(i, r) || a.iter().any(|x| Self::occurs(i, x)),
            _ => false,
        }
    }
    fn bind(&mut self, i: usize, t: Type, at: &Span) -> Result<()> {
        if Self::occurs(i, &t) {
            return Err(at.error("类型无限递归"));
        }
        self.bindings[i] = Some(t);
        Ok(())
    }
    pub fn unify(&mut self, a: &Type, b: &Type, at: &Span) -> Result<()> {
        let (a, b) = (self.resolve(a), self.resolve(b));
        if a == b {
            return Ok(());
        }
        match (a, b) {
            (Var(i), t) | (t, Var(i)) => self.bind(i, t, at),
            (Optional(a), Optional(b)) | (List(a), List(b)) | (Set(a), Set(b)) => {
                self.unify(&a, &b, at)
            }
            (Dict(k, v), Dict(l, w)) => {
                self.unify(&k, &l, at)?;
                self.unify(&v, &w, at)
            }
            (t @ Named(_), rec @ Record(..)) | (rec @ Record(..), t @ Named(_)) => {
                self.unify(&self.shape(&t), &rec, at)
            }
            (Record(mut a, r), Record(mut b, s)) => {
                let common: Vec<_> = a.keys().filter(|k| b.contains_key(*k)).cloned().collect();
                for k in common {
                    self.unify(&a.remove(&k).unwrap(), &b.remove(&k).unwrap(), at)?;
                }
                if (r.is_none() && !b.is_empty())
                    || (s.is_none() && !a.is_empty())
                    || r == s && (!a.is_empty() || !b.is_empty())
                {
                    return Err(at.error(format!(
                        "记录字段不匹配 {}",
                        a.keys()
                            .chain(b.keys())
                            .cloned()
                            .collect::<Vec<_>>()
                            .join("、")
                    )));
                }
                if r != s {
                    let tail = if r.is_some() && s.is_some() {
                        Some(self.id())
                    } else {
                        None
                    };
                    if let Some(i) = r {
                        self.unify(&Var(i), &Record(b, tail), at)?;
                    }
                    if let Some(i) = s {
                        self.unify(&Var(i), &Record(a, tail), at)?;
                    }
                }
                Ok(())
            }
            (a, b) => Err(at.error(format!("类型不匹配 {a:?} 与 {b:?}"))),
        }
    }
    pub fn field(&mut self, t: &Type, key: &str, at: &Span) -> Result<Type> {
        let result = self.fresh();
        let want = Record([(key.to_owned(), result.clone())].into(), Some(self.id()));
        self.unify(t, &want, at)?;
        Ok(result)
    }
    pub fn element(&mut self, t: &Type, at: &Span) -> Result<Type> {
        let v = self.fresh();
        self.unify(t, &list(v.clone()), at)?;
        Ok(v)
    }
    // Safe access accepts both T and T?. Ordinary uses in this component
    // may still require T. Delay choosing the broader input until then.
    pub fn safe_input(&mut self, ty: &Type, at: &Span) -> Type {
        match self.resolve(ty) {
            Optional(inner) => *inner,
            input @ Var(_) => {
                let inner = self.fresh();
                self.safe_inputs.push((input, inner.clone(), at.clone()));
                inner
            }
            known => known,
        }
    }
    fn projection(&mut self, result: &Type, actual: Type, at: &Span) -> Result<()> {
        // Safe access and a later coalesce may both have widened the result.
        // Allow a non-null projection there, but never discard actual nulls.
        let value = if matches!(self.resolve(result), Optional(_)) {
            optional(actual)
        } else {
            actual
        };
        self.unify(result, &value, at)
    }
    pub fn solve(
        &mut self,
        mut pending: Vec<(Constraint, Type, Span)>,
    ) -> Result<Vec<(Constraint, Type)>> {
        for (input, inner, at) in std::mem::take(&mut self.safe_inputs) {
            match self.resolve(&input) {
                Optional(t) => self.unify(&t, &inner, &at)?,
                // The fallback can be the very same variable (x否则x).
                v @ Var(_) if v == self.resolve(&inner) => (),
                Var(_) => self.unify(&input, &optional(inner), &at)?,
                concrete => self.unify(&concrete, &inner, &at)?,
            }
        }
        loop {
            let prev = pending.len();
            let mut rest = Vec::new();
            for (c, ty, at) in pending {
                let t = self.resolve(&ty);
                if matches!(t, Var(_)) {
                    rest.push((c, t, at));
                    continue;
                }
                let ok = match &c {
                    Constraint::Length(ret) => {
                        let actual = match t {
                            Str | List(_) | Dict(..) | Set(_) => Num,
                            Record(..) | Named(_) => self.field(&t, "长", &at)?,
                            _ => return Err(at.error("之长 需要字符串、容器或带长字段的记录")),
                        };
                        self.projection(ret, actual, &at)?;
                        true
                    }
                    Constraint::Index(key, out) => {
                        let value = match &t {
                            List(item) => {
                                self.unify(key, &Num, &at)?;
                                item.as_ref().clone()
                            }
                            Dict(k, v) => {
                                self.unify(key, k, &at)?;
                                optional(v.as_ref().clone())
                            }
                            _ => return Err(at.error("第需要列表或字典")),
                        };
                        self.projection(out, value, &at)?;
                        true
                    }
                    Constraint::Key(out) | Constraint::Value(out) => {
                        let item = match &t {
                            Set(item) => item,
                            Dict(k, v) => {
                                if matches!(c, Constraint::Key(_)) {
                                    k
                                } else {
                                    v
                                }
                            }
                            _ => return Err(at.error("需要典或集")),
                        };
                        self.unify(item, out, &at)?;
                        true
                    }
                    Constraint::Ord => matches!(t, Num | Str),
                    Constraint::Eq => matches!(t, Num | Str | Bool),
                    Constraint::ToStr => matches!(t, Num | Bool),
                };
                if !ok {
                    return Err(at.error(format!("{t:?} 不满足 {c:?} 约束")));
                }
            }
            if rest.len() == prev {
                return Ok(rest
                    .into_iter()
                    .map(|(c, t, _)| {
                        let c = c.map_type(|t| self.resolve(t));
                        (c, self.resolve(&t))
                    })
                    .collect());
            }
            pending = rest;
        }
    }
}
