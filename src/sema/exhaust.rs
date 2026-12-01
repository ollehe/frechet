//! `match` exhaustiveness and unreachable arms, via the usefulness algorithm
//! (Maranget, "Warnings for pattern matching", 2007), specialized to tuples,
//! records, `bool` and literals.

use crate::hir::{PatKind, Pattern};

#[derive(Debug, Clone, PartialEq)]
enum P {
    Wild,
    Lit(Key),
    /// Tuples and records: one constructor with `n` fields.
    Tuple(Vec<P>),
    Or(Vec<P>),
}

#[derive(Debug, Clone, PartialEq)]
enum Key {
    Int(i64),
    /// Bits, with `-0.0` as `0.0` (A7).
    Real(u64),
    Bool(bool),
    Str(String),
    /// A set-membership test; never complete. Unique per occurrence.
    Test(usize),
}

pub struct Report {
    pub exhaustive: bool,
    /// Indices of arms no value can reach.
    pub unreachable: Vec<usize>,
}

/// `arms` are (pattern, has guard). Guarded arms don't count toward coverage.
pub fn check(arms: &[(&Pattern, bool)]) -> Report {
    let mut tests = 0;
    let mut rows: Vec<Vec<P>> = Vec::new();
    let mut unreachable = Vec::new();
    for (i, (pat, guarded)) in arms.iter().enumerate() {
        let p = lower(pat, &mut tests);
        if !useful(&rows, std::slice::from_ref(&p)) {
            unreachable.push(i);
        }
        if !guarded {
            rows.push(vec![p]);
        }
    }
    Report {
        exhaustive: !useful(&rows, &[P::Wild]),
        unreachable,
    }
}

fn lower(p: &Pattern, tests: &mut usize) -> P {
    match &p.kind {
        PatKind::Wildcard | PatKind::Bind(_) => P::Wild,
        PatKind::Int(v) => P::Lit(Key::Int(*v)),
        PatKind::Real(v) => P::Lit(Key::Real((v + 0.0).to_bits())),
        PatKind::Bool(v) => P::Lit(Key::Bool(*v)),
        PatKind::Str(s) => P::Lit(Key::Str(s.clone())),
        PatKind::Tuple(ps) | PatKind::Record(ps) => {
            P::Tuple(ps.iter().map(|p| lower(p, tests)).collect())
        }
        PatKind::In(..) => {
            *tests += 1;
            P::Lit(Key::Test(*tests))
        }
        PatKind::Or(ps) => P::Or(ps.iter().map(|p| lower(p, tests)).collect()),
    }
}

/// Is there a value matched by `q` but by no row of `rows`?
fn useful(rows: &[Vec<P>], q: &[P]) -> bool {
    let Some((head, rest)) = q.split_first() else {
        return rows.is_empty();
    };
    let rows = expand_or(rows);
    match head {
        P::Or(alts) => alts.iter().any(|a| useful(&rows, &cons(a.clone(), rest))),
        P::Tuple(ps) => useful(
            &specialize_tuple(&rows, ps.len()),
            &[ps.as_slice(), rest].concat(),
        ),
        P::Lit(k) => useful(&specialize_lit(&rows, k), rest),
        P::Wild => {
            let heads: Vec<&P> = rows.iter().map(|r| &r[0]).collect();
            if let Some(n) = heads.iter().find_map(|h| match h {
                P::Tuple(ps) => Some(ps.len()),
                _ => None,
            }) {
                let wilds = vec![P::Wild; n];
                return useful(
                    &specialize_tuple(&rows, n),
                    &[wilds.as_slice(), rest].concat(),
                );
            }
            let has = |b| heads.contains(&&P::Lit(Key::Bool(b)));
            if has(true) && has(false) {
                return [true, false]
                    .iter()
                    .any(|b| useful(&specialize_lit(&rows, &Key::Bool(*b)), rest));
            }
            let default: Vec<Vec<P>> = rows
                .iter()
                .filter(|r| r[0] == P::Wild)
                .map(|r| r[1..].to_vec())
                .collect();
            useful(&default, rest)
        }
    }
}

fn cons(p: P, rest: &[P]) -> Vec<P> {
    let mut v = vec![p];
    v.extend_from_slice(rest);
    v
}

fn expand_or(rows: &[Vec<P>]) -> Vec<Vec<P>> {
    let mut out = Vec::new();
    for r in rows {
        match &r[0] {
            P::Or(alts) => {
                let alt_rows: Vec<Vec<P>> = alts.iter().map(|a| cons(a.clone(), &r[1..])).collect();
                out.extend(expand_or(&alt_rows));
            }
            _ => out.push(r.clone()),
        }
    }
    out
}

fn specialize_tuple(rows: &[Vec<P>], n: usize) -> Vec<Vec<P>> {
    rows.iter()
        .filter_map(|r| match &r[0] {
            P::Tuple(ps) => Some([ps.as_slice(), &r[1..]].concat()),
            P::Wild => Some([vec![P::Wild; n].as_slice(), &r[1..]].concat()),
            _ => None,
        })
        .collect()
}

fn specialize_lit(rows: &[Vec<P>], k: &Key) -> Vec<Vec<P>> {
    rows.iter()
        .filter_map(|r| match &r[0] {
            P::Lit(k2) if k2 == k => Some(r[1..].to_vec()),
            P::Wild => Some(r[1..].to_vec()),
            _ => None,
        })
        .collect()
}
