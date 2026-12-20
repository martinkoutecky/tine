//! Variable scope in advanced `:where` clauses.
//! DataScript 1.5.3 `query.cljc` `-resolve-clause`: `or-join` and
//! `not-join` limit their branches to the join vector, so every other
//! variable of a branch is local to it; a `not` keeps only what is bound
//! before it, as a `not-join` over those; `and` and `or` are transparent.
//! Locals get fresh names (a space cannot occur in an EDN symbol), so after
//! [`resolve`] equal spelling means the same variable everywhere.
use super::*;
use std::collections::{BTreeSet, HashMap};

type Names = BTreeSet<String>;

pub(super) struct Where {
    main: Vec<Edn>,
    independent: Vec<(Vec<Edn>, String)>,
}

impl Where {
    pub(super) fn parts(&self) -> (&[Edn], &[(Vec<Edn>, String)]) {
        (&self.main, &self.independent)
    }
}

pub(super) fn for_each_variable<'a>(value: &'a Edn, visit: &mut impl FnMut(&'a str)) {
    match value {
        Edn::Symbol(name) if name.starts_with('?') => visit(name),
        Edn::Vec(items) | Edn::List(items) | Edn::Set(items) => {
            items.iter().for_each(|item| for_each_variable(item, visit))
        }
        Edn::Map(entries) => {
            for item in entries.iter().flat_map(|(key, value)| [key, value]) {
                for_each_variable(item, visit);
            }
        }
        _ => {}
    }
}

fn head(value: &Edn) -> Option<&str> {
    list(value)?.first()?.symbol()
}

fn bind(clause: &Edn, bound: &mut Names) {
    match list(clause) {
        Some([head, body @ ..]) if head.symbol() == Some("and") => {
            body.iter().for_each(|child| bind(child, bound));
        }
        Some([head, ..]) if head.symbol() == Some("not") => {}
        _ => for_each_variable(clause, &mut |name| bound.extend([name.to_owned()])),
    }
}

struct Scoper {
    next: usize,
}

fn localize(value: &mut Edn, keep: &Names, suffix: &str) {
    match value {
        Edn::Symbol(name) if name.starts_with('?') && !keep.contains(name) => name.push_str(suffix),
        Edn::Vec(items) | Edn::List(items) | Edn::Set(items) => {
            for item in items {
                localize(item, keep, suffix);
            }
        }
        Edn::Map(entries) => {
            for item in entries.iter_mut().flat_map(|(key, value)| [key, value]) {
                localize(item, keep, suffix);
            }
        }
        _ => {}
    }
}

impl Scoper {
    fn suffix(&mut self) -> String {
        self.next += 1;
        format!(" {}", self.next)
    }

    /// One clause list in order: `bound` holds what earlier positive clauses
    /// of this list and the enclosing ones mention (DataScript's check-bound).
    fn list(&mut self, clauses: &[Edn], bound: &Names) -> Result<Vec<Edn>, &'static str> {
        let mut bound = bound.clone();
        let mut out = Vec::new();
        for clause in clauses {
            let resolved = self.clause(clause, &bound)?;
            bind(&resolved, &mut bound);
            out.push(resolved);
        }
        Ok(out)
    }

    /// A `not` over `body`: variables outside `keep` are renamed local to it.
    fn negation(&mut self, body: &[Edn], keep: &Names, inner: &Names) -> Result<Edn, &'static str> {
        let mut body = body.to_vec();
        let suffix = self.suffix();
        body.iter_mut()
            .for_each(|clause| localize(clause, keep, &suffix));
        let mut out = vec![Edn::Symbol("not".into())];
        out.extend(self.list(&body, inner)?);
        Ok(Edn::List(out))
    }

    fn clause(&mut self, clause: &Edn, bound: &Names) -> Result<Edn, &'static str> {
        let Some([first, rest @ ..]) = list(clause) else {
            return Ok(clause.clone());
        };
        match first.symbol() {
            Some(join @ ("or-join" | "not-join")) => {
                let [join_vars, branches @ ..] = rest else {
                    return Err("join variables");
                };
                let vars = vector(join_vars).ok_or("join variables")?;
                let (required, optional) = match vars {
                    [Edn::Vec(required), rest @ ..] if join == "or-join" => {
                        (required.as_slice(), rest)
                    }
                    _ if join == "not-join" => (vars, &[][..]),
                    _ => (&[][..], vars),
                };
                let mut keep = Names::new();
                for (index, var) in required.iter().chain(optional).enumerate() {
                    let name = variable(var).ok_or("join variables")?;
                    if index < required.len() && !bound.contains(name) {
                        return Err(if join == "or-join" {
                            "or-join required variable"
                        } else {
                            "not-join required variable"
                        });
                    }
                    keep.insert(name.to_owned());
                }
                let inner = bound.intersection(&keep).cloned().collect();
                if join == "not-join" {
                    return self.negation(branches, &keep, &inner);
                }
                let flat = required.iter().chain(optional).cloned().collect();
                let mut out = vec![first.clone(), Edn::Vec(flat)];
                let free: Names = keep.difference(bound).cloned().collect();
                for mut branch in branches.iter().cloned() {
                    let mut missing = free.clone();
                    for_each_variable(&branch, &mut |name| {
                        missing.remove(name);
                    });
                    if !missing.is_empty() {
                        return Err("or-join branch variables");
                    }
                    localize(&mut branch, &keep, &self.suffix());
                    out.push(self.clause(&branch, &inner)?);
                }
                Ok(Edn::List(out))
            }
            // DataScript's `not` sees what is bound before it; its other
            // variables are its own, as in a `not-join` over the bound ones.
            Some("not") => self.negation(rest, bound, bound),
            Some("and") => {
                let mut out = vec![first.clone()];
                out.extend(self.list(rest, bound)?);
                Ok(Edn::List(out))
            }
            Some("or") => {
                let mut out = vec![first.clone()];
                for item in rest {
                    out.push(self.clause(item, bound)?);
                }
                Ok(Edn::List(out))
            }
            _ => Ok(clause.clone()),
        }
    }
}

/// Open `and`, one-branch `or` and one-branch `or-join` (their locals already
/// renamed), at the top level and inside `not` bodies.
fn open(clause: &Edn, out: &mut Vec<Edn>) {
    match list(clause) {
        Some([head, body @ ..]) if head.symbol() == Some("and") => {
            body.iter().for_each(|child| open(child, out));
        }
        Some([head, branch]) if head.symbol() == Some("or") => open(branch, out),
        Some([head, _, branch]) if head.symbol() == Some("or-join") => open(branch, out),
        Some([head, body @ ..]) if head.symbol() == Some("not") => {
            let mut not = vec![head.clone()];
            body.iter().for_each(|child| open(child, &mut not));
            out.push(Edn::List(not));
        }
        _ => out.push(clause.clone()),
    }
}

/// Subjects (triple subject, a rule call's first argument) and triple objects
/// of the positive clauses, through `and`/`or`/`or-join`, not through `not`.
fn roles(clause: &Edn, subjects: &mut Names, objects: &mut Names) {
    if let Some((subject, _, object)) = triple(clause) {
        subjects.insert(subject.to_owned());
        objects.extend(object.and_then(variable).map(str::to_owned));
        return;
    }
    let Some([first, rest @ ..]) = list(clause) else {
        return;
    };
    let children = match first.symbol() {
        Some("and" | "or") => rest,
        Some("or-join") => rest.get(1..).unwrap_or_default(),
        Some("not") | None => return,
        _ => {
            subjects.extend(rest.first().and_then(variable).map(str::to_owned));
            return;
        }
    };
    children
        .iter()
        .for_each(|child| roles(child, subjects, objects));
}

pub(super) fn resolve(
    authored: &[Edn],
    inputs: &[&str],
    find: &str,
) -> Result<Where, &'static str> {
    let mut scoper = Scoper { next: 0 };
    let bound = inputs.iter().map(|name| (*name).into()).collect();
    let mut clauses = Vec::new();
    for clause in scoper.list(authored, &bound)? {
        open(&clause, &mut clauses);
    }
    // Union-find over variables; each clause joins its variables.
    let mut parent = HashMap::new();
    fn root<'a>(parent: &mut HashMap<&'a str, &'a str>, name: &'a str) -> &'a str {
        let up = parent.get(name).copied().unwrap_or(name);
        if up == name {
            return up;
        }
        let top = root(parent, up);
        parent.insert(name, top);
        top
    }
    let mut clause_roots = Vec::with_capacity(clauses.len());
    for clause in &clauses {
        let mut first = None;
        for_each_variable(clause, &mut |name| {
            if !inputs.contains(&name) {
                let group = root(&mut parent, name);
                parent.insert(group, *first.get_or_insert(group));
            }
        });
        clause_roots.push(first);
    }
    if !parent.contains_key(find) {
        return Ok(Where {
            main: clauses,
            independent: Vec::new(),
        });
    }
    let main_root = root(&mut parent, find);
    let mut indices = HashMap::from([(main_root, 0)]);
    let mut group_ids = Vec::with_capacity(clause_roots.len());
    for name in clause_roots {
        let key = name.map_or(main_root, |name| root(&mut parent, name));
        let next = indices.len();
        group_ids.push(*indices.entry(key).or_insert(next));
    }
    let mut groups = vec![Vec::new(); indices.len()];
    for (clause, index) in clauses.into_iter().zip(group_ids) {
        groups[index].push(clause);
    }
    let main = groups.remove(0);
    let mut independent = Vec::new();
    for members in groups {
        let (mut subjects, mut objects) = (BTreeSet::new(), BTreeSet::new());
        for clause in &members {
            roles(clause, &mut subjects, &mut objects);
        }
        let mut roots = subjects
            .difference(&objects)
            .filter(|name| !inputs.contains(&name.as_str()));
        let only = roots
            .next()
            .filter(|_| roots.next().is_none())
            .ok_or("independent clause")?;
        independent.push((members, only.clone()));
    }
    // DataScript's find projection does not see bindings inside a top-level
    // `and`. Keep Tine's existing single-component wrapper support.
    if !independent.is_empty() && authored.iter().any(|clause| head(clause) == Some("and")) {
        return Err("top-level and");
    }
    Ok(Where { main, independent })
}
