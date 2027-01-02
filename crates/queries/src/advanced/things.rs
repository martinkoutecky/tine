//! What each variable stands for, and so what the clauses ask of the block or page that is sought.
use super::clauses::{Attr, Clause, Clauses, MOST_VARS, Op, Test, To, Var, Vars, What, bit, bound, mentioned};
use super::fields::{Of, Wrong, all, any, has, is, not, tested};
use super::parts::refused;
use crate::{Around, Condition, Fact, NotRun, WhyNotRun};
use page::PropertyName;

type Read<T> = Result<T, NotRun>;

/// How a page of its own is reached.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Link {
    Refs,
    PathRefs,
    Tags,
}

/// A block or page, or the page of it.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Holder {
    /// The variable of the thing that the conditions are asked of.
    node: Var,
    its_page: bool,
}

#[derive(Clone, PartialEq, Eq)]
enum Thing<'a> {
    Sought,
    /// A page that another thing links to.
    Linked(Link, Var),
    PageOf(Var),
    /// The page directly above, of which only the name is asked.
    Above(Holder),
    AboveName(Holder),
    Properties(Holder),
    Field(Holder, Attr<'a>),
}

impl Thing<'_> {
    /// The block or page that it is, `var` being its variable.
    fn holder(&self, var: Var) -> Option<Holder> {
        match self {
            Thing::Sought | Thing::Linked(..) => Some(Holder { node: var, its_page: false }),
            Thing::PageOf(node) => Some(Holder { node: *node, its_page: true }),
            _ => None,
        }
    }
}

/// What the variables that are known stand for, by their numbers.
type Known<'a> = Vec<Option<Thing<'a>>>;

/// Conditions, each with the thing it is asked of.
type Asked = Vec<(Var, Condition)>;

pub(super) struct Things<'c, 'a> {
    pub(super) clauses: &'c mut Clauses<'a>,
    pub(super) sought: Var,
    pub(super) pages: bool,
    /// Which clauses have been used: none may be passed over.
    pub(super) used: Vec<bool>,
}

impl<'a> Things<'_, 'a> {
    /// What is asked of the sought one.
    pub(super) fn query(&mut self, clauses: &[Clause<'a>]) -> Read<Condition> {
        let said = self.clauses.name(self.sought);
        let mut known: Known = vec![None; MOST_VARS];
        known[self.sought] = Some(Thing::Sought);
        if bound(clauses) & bit(self.sought) == 0 {
            return Err(refused(said, WhyNotRun::NotWhole));
        }
        let asked = self.scope(&clauses.iter().collect::<Vec<_>>(), &known)?;
        if asked.iter().any(|(node, _)| *node != self.sought) || self.used.contains(&false) {
            return Err(refused(said, WhyNotRun::NotBuilt));
        }
        Ok(all(asked.into_iter().map(|(_, c)| c).collect()))
    }

    /// The clauses of one list, all of which hold.
    fn scope(&mut self, clauses: &[&Clause<'a>], outer: &Known<'a>) -> Read<Asked> {
        let known = self.known(clauses, outer)?;
        let mut asked = Asked::new();
        let mut taken = vec![false; clauses.len()];
        // an `or` that gives a variable its value: what else is said of it holds within each branch
        for (i, clause) in clauses.iter().enumerate() {
            let What::Or(branches, join) = &clause.what else { continue };
            if taken[i] {
                continue;
            }
            let along = together(clauses, i, &known, &taken);
            if along.is_empty() {
                continue;
            }
            let shared = along.iter().fold(0, |all, &j| all | clauses[j].mentions);
            // a variable of one branch of an `or-join` is another one than that of the same name outside
            let hidden = branches.iter().fold(0, |all, b| all | mentioned(b)) & !join.unwrap_or(!0);
            if hidden & shared != 0 {
                return Err(refused(clause.said, WhyNotRun::DoesNotFit));
            }
            // counted once more than it grows, so that `or`s of one branch don't nest without end
            let weight: usize = along.iter().map(|&j| clauses[j].weight).sum();
            self.clauses.grow(clause.said, weight.saturating_mul(branches.len()))?;
            let copied: Vec<Vec<&Clause>> =
                branches.iter().map(|b| b.iter().chain(along.iter().map(|&j| clauses[j])).collect()).collect();
            taken[i] = true;
            along.iter().for_each(|&j| taken[j] = true);
            self.used[clause.number] = true;
            let join = join.map(|join| join | shared & vars_of(&known));
            asked.push(self.either(clause.said, &copied, &self.only(&known, join, clause.binds)?)?);
        }
        for (i, clause) in clauses.iter().enumerate() {
            if !taken[i] {
                self.one(clause, clauses, &known, &mut asked)?;
            }
        }
        self.wrap(clauses, outer, &known, asked)
    }

    /// What a join lets in; all of them are to be known outside, but those that it gives a value itself.
    fn only(&self, known: &Known<'a>, join: Option<Vars>, given: Vars) -> Read<Known<'a>> {
        let Some(join) = join else { return Ok(known.clone()) };
        let missing = join & !vars_of(known) & !given;
        if missing != 0 {
            return Err(refused(self.clauses.name(missing.trailing_zeros() as usize), WhyNotRun::NotWhole));
        }
        let kept = |(var, thing): (usize, &Option<Thing<'a>>)| thing.clone().filter(|_| join & bit(var) != 0);
        Ok(known.iter().enumerate().map(kept).collect())
    }

    /// Those that this list gives a thing, as far as they can be reached from what is known.
    fn known(&mut self, clauses: &[&Clause<'a>], outer: &Known<'a>) -> Read<Known<'a>> {
        let mut known = outer.clone();
        let mut grew = true;
        while grew {
            grew = false;
            for clause in clauses {
                let What::Bind { of, attr, to: To::Var(to) } = &clause.what else { continue };
                if known[*of].is_some() && known[*to].is_none() {
                    known[*to] = Some(self.reached(clause.said, *of, *attr, &known)?);
                    grew = true;
                }
            }
        }
        Ok(known)
    }

    fn is_page(&self, holder: Holder) -> bool {
        holder.its_page || holder.node != self.sought || self.pages
    }

    /// What stands behind this attribute of the variable `of`.
    fn reached(&self, said: &str, of: Var, attr: Attr<'a>, known: &Known<'a>) -> Read<Thing<'a>> {
        if let Some(holder) = known[of].as_ref().and_then(|thing| thing.holder(of)) {
            return self.behind(said, holder, attr);
        }
        match &known[of] {
            Some(Thing::Above(holder)) if attr == Attr::Name => Ok(Thing::AboveName(*holder)),
            Some(Thing::Above(_)) => Err(refused(said, WhyNotRun::NotBuilt)),
            Some(Thing::Properties(holder)) if matches!(attr, Attr::Property(_)) => Ok(Thing::Field(*holder, attr)),
            _ => Err(refused(said, WhyNotRun::DoesNotFit)),
        }
    }

    /// An attribute of a block or page.
    fn behind(&self, said: &str, holder: Holder, attr: Attr<'a>) -> Read<Thing<'a>> {
        if matches!(attr, Attr::Property(_)) || attr.of_page().is_some_and(|page| page != self.is_page(holder)) {
            return Err(refused(said, WhyNotRun::DoesNotFit));
        }
        Ok(match attr {
            Attr::Page => Thing::PageOf(holder.node),
            Attr::Refs => Thing::Linked(Link::Refs, holder.node),
            Attr::PathRefs => Thing::Linked(Link::PathRefs, holder.node),
            Attr::Tags => Thing::Linked(Link::Tags, holder.node),
            Attr::Namespace => Thing::Above(holder),
            Attr::Properties => Thing::Properties(holder),
            _ => Thing::Field(holder, attr),
        })
    }

    /// One clause, as conditions of the things it speaks of.
    fn one(&mut self, clause: &Clause<'a>, beside: &[&Clause<'a>], known: &Known<'a>, asked: &mut Asked) -> Read<()> {
        self.used[clause.number] = true;
        let said = clause.said;
        match &clause.what {
            What::Bind { of, attr, to } => asked.push(self.bind(said, (*of, *attr, to), beside, known)?),
            What::Test { var, test } => asked.push(self.test(said, *var, test, known)?),
            What::Rule { of, of_page, condition } => {
                let holder = known[*of].as_ref().and_then(|thing| thing.holder(*of));
                let holder = holder.ok_or_else(|| refused(said, WhyNotRun::DoesNotFit))?;
                if *of_page != self.is_page(holder) {
                    return Err(refused(said, WhyNotRun::DoesNotFit));
                }
                asked.push((holder.node, condition.clone()));
            }
            What::Not(body, join) => {
                let body: Vec<&Clause> = body.iter().collect();
                let inside = self.scope(&body, &self.only(known, *join, 0)?)?;
                let (node, condition) = of_one(said, inside)?;
                asked.push((node, not(condition)));
            }
            What::Or(branches, join) => {
                let branches: Vec<Vec<&Clause>> = branches.iter().map(|b| b.iter().collect()).collect();
                asked.push(self.either(said, &branches, &self.only(known, *join, clause.binds)?)?);
            }
        }
        Ok(())
    }

    /// One of the branches holds; all of them ask the same thing.
    fn either(&mut self, said: &str, branches: &[Vec<&Clause<'a>>], known: &Known<'a>) -> Read<(Var, Condition)> {
        let mut found = Vec::new();
        let mut node = None;
        for branch in branches {
            let (this, condition) = of_one(said, self.scope(branch, known)?)?;
            if node.replace(this).is_some_and(|node| node != this) {
                return Err(refused(said, WhyNotRun::DoesNotFit));
            }
            found.push(condition);
        }
        let node = node.ok_or_else(|| refused(said, WhyNotRun::NotWhole))?;
        Ok((node, any(found)))
    }

    fn bind(
        &mut self,
        said: &str,
        (of, attr, to): (Var, Attr<'a>, &To),
        beside: &[&Clause<'a>],
        known: &Known<'a>,
    ) -> Read<(Var, Condition)> {
        let wrong = |wrong: Wrong| refusal(said, wrong);
        if known[of].is_none() {
            // another block or page, which nothing ties to the sought one
            return Err(refused(said, WhyNotRun::DoesNotFit));
        }
        let thing = self.reached(said, of, attr, known)?;
        if let To::Var(var) = to
            && known[*var].as_ref() != Some(&thing)
        {
            return Err(refused(said, WhyNotRun::DoesNotFit)); // one variable for two things
        }
        Ok(match (thing, to) {
            (Thing::Field(holder, field), _) => {
                let of = Of { page: self.is_page(holder), above: false };
                (holder.node, of_field(field, of, to, beside).map_err(wrong)?)
            }
            (Thing::AboveName(holder), _) => {
                let of = Of { page: true, above: true };
                (holder.node, of_field(Attr::Name, of, to, beside).map_err(wrong)?)
            }
            (_, To::Value(_)) | (Thing::Sought, _) => return Err(refused(said, WhyNotRun::DoesNotFit)),
            (Thing::PageOf(node), _) => (node, Condition::All(vec![])),
            (Thing::Above(holder), _) => {
                // what is said of its name says that it is there
                let named = |var| beside.iter().any(|c| matches!(c.what, What::Bind { of, .. } if of == var));
                let there = match to {
                    To::Var(var) if named(*var) => Ok(Condition::All(vec![])),
                    _ => has(Attr::Name, Of { page: true, above: true }),
                };
                (holder.node, there.map_err(wrong)?)
            }
            (Thing::Properties(holder), _) => {
                // which property is asked about has to be said
                let used = |var| beside.iter().any(|c| c.mentions & bit(var) != 0 && c.said != said);
                if !matches!(to, To::Var(var) if used(*var)) {
                    return Err(refused(said, WhyNotRun::NotBuilt));
                }
                (holder.node, Condition::All(vec![]))
            }
            // the condition of the page that is linked to is made when all of the list is read
            (Thing::Linked(..), To::Var(var)) => (*var, Condition::All(vec![])),
            (Thing::Linked(link, parent), To::Any) => (parent, linked(link, Condition::All(vec![])).map_err(wrong)?),
        })
    }

    fn test(&mut self, said: &str, var: Var, test: &Test<'a>, known: &Known<'a>) -> Read<(Var, Condition)> {
        let wrong = |wrong: Wrong| refusal(said, wrong);
        let unbound = || refused(self.clauses.name(var), WhyNotRun::NotWhole);
        let thing = known[var].as_ref().ok_or_else(unbound)?;
        if let Test::Compare(op, super::clauses::Value::Block(input)) = test
            && matches!(thing, Thing::Sought)
            && !self.pages
        {
            return Ok((var, super::fields::block(crate::BlockInput::Current, *op, *input).map_err(wrong)?));
        }
        if let Test::Missing(attr) = test {
            let holder = thing.holder(var).ok_or_else(|| refused(said, WhyNotRun::DoesNotFit))?;
            let page = self.is_page(holder);
            // a block has no name of its own: saying so says that it is a block
            if *attr == Attr::Name && !page {
                return Ok((holder.node, Condition::All(vec![])));
            }
            if attr.of_page().is_some_and(|of| of != page) || *attr == Attr::Page {
                return Err(refused(said, WhyNotRun::DoesNotFit));
            }
            let there = has(*attr, Of { page, above: false }).map_err(wrong)?;
            return Ok((holder.node, not(there)));
        }
        let (holder, field, above) = match thing {
            Thing::Field(holder, field) => (*holder, *field, false),
            Thing::AboveName(holder) => (*holder, Attr::Name, true),
            _ => return Err(refused(said, WhyNotRun::DoesNotFit)),
        };
        let of = Of { page: above || self.is_page(holder), above };
        Ok((holder.node, tested(field, of, test).map_err(wrong)?))
    }

    /// What is asked of the pages that this list links to becomes a condition of the thing that links to them.
    fn wrap(&mut self, clauses: &[&Clause<'a>], outer: &Known<'a>, known: &Known<'a>, mut asked: Asked) -> Read<Asked> {
        let mut new: Vec<(Link, Var, Var)> = Vec::new();
        for (var, thing) in known.iter().enumerate() {
            if let (Some(Thing::Linked(link, parent)), None) = (thing, &outer[var]) {
                new.push((*link, var, *parent));
            }
        }
        // the tags first: they stand under a page that may itself be linked to
        new.sort_by_key(|(link, ..)| *link != Link::Tags);
        for (link, var, parent) in new {
            let (mine, others): (Asked, Asked) = asked.into_iter().partition(|(node, _)| *node == var);
            asked = others;
            let inside = all(mine.into_iter().map(|(_, c)| c).collect());
            let named = |c: &&&Clause| matches!(&c.what, What::Bind { to: To::Var(to), .. } if *to == var);
            let said = clauses.iter().find(named).map_or("", |c| c.said);
            asked.push((parent, linked(link, inside).map_err(|wrong| refusal(said, wrong))?));
        }
        Ok(asked)
    }
}

/// `[?x :block/marker …]` as a condition.
fn of_field(field: Attr, of: Of, to: &To, beside: &[&Clause]) -> Result<Condition, Wrong> {
    let tests = |var| beside.iter().any(|c| matches!(c.what, What::Test { var: v, .. } if v == var));
    match to {
        To::Value(value) => tested(field, of, &Test::Compare(Op::Eq, value.clone())),
        // a test of it says that it is there
        To::Var(var) if tests(*var) => Ok(Condition::All(vec![])),
        _ => has(field, of),
    }
}

fn refusal(said: &str, (why, word): Wrong) -> NotRun {
    refused(word.as_deref().unwrap_or(said), why)
}

/// The clauses that speak, directly or through others, of a variable that the `or` at `i` gives a value, and of no other
/// known one.
fn together(clauses: &[&Clause], i: usize, known: &Known, taken: &[bool]) -> Vec<usize> {
    let unknown = !vars_of(known);
    let given = clauses[i].binds & unknown;
    let is_asked = |j: usize| j != i && !taken[j] && clauses[j].mentions & given != 0;
    if !(0..clauses.len()).any(is_asked) {
        return vec![];
    }
    let mut shared = given;
    let mut along = vec![];
    let mut grew = true;
    while grew {
        grew = false;
        for (j, clause) in clauses.iter().enumerate() {
            if j != i && !taken[j] && clause.mentions & shared != 0 && !along.contains(&j) {
                along.push(j);
                shared |= clause.mentions & unknown;
                grew = true;
            }
        }
    }
    along.sort_unstable();
    along
}

fn vars_of(known: &Known) -> Vars {
    known.iter().enumerate().filter(|(_, thing)| thing.is_some()).fold(0, |all, (var, _)| all | bit(var))
}

/// All of it asks one thing.
fn of_one(said: &str, asked: Asked) -> Read<(Var, Condition)> {
    let node = asked.first().map(|(node, _)| *node).ok_or_else(|| refused(said, WhyNotRun::NotWhole))?;
    if asked.iter().any(|(other, _)| *other != node) {
        return Err(refused(said, WhyNotRun::DoesNotFit));
    }
    Ok((node, all(asked.into_iter().map(|(_, c)| c).collect())))
}

/// The condition of a block or page that says: a page it links to is like this.
fn linked(link: Link, inside: Condition) -> Result<Condition, Wrong> {
    let names = names(&inside);
    Ok(match (link, names) {
        (Link::Refs, Some(names)) => any(names.into_iter().map(|name| is(Fact::LinksItself(name))).collect()),
        (Link::Refs, None) => Condition::Some(Around::PagesItLinksTo, Box::new(inside)),
        (Link::PathRefs, Some(names)) => any(names.into_iter().map(|name| is(Fact::Links(name))).collect()),
        (Link::Tags, Some(names)) => is(Fact::Tagged(names)),
        (Link::Tags, None) => Condition::Some(Around::ValuesOfPage(PropertyName::TAGS), Box::new(of_value(inside)?)),
        (Link::PathRefs, None) => return Err((WhyNotRun::NotBuilt, None)),
    })
}

/// The names, if all that is asked is that it has one of them.
fn names(condition: &Condition) -> Option<Vec<String>> {
    match condition {
        Condition::Is(Fact::Name(crate::Compared::Is(name))) => Some(vec![name.clone()]),
        Condition::Any(these) if !these.is_empty() => {
            these.iter().map(names).collect::<Option<Vec<_>>>().map(|all| all.concat())
        }
        _ => None,
    }
}

/// What is asked of the name of a tag, as asked of a value of `tags`.
fn of_value(condition: Condition) -> Result<Condition, Wrong> {
    let each = |these: Vec<Condition>| these.into_iter().map(of_value).collect::<Result<Vec<_>, _>>();
    Ok(match condition {
        Condition::All(these) => Condition::All(each(these)?),
        Condition::Any(these) => Condition::Any(each(these)?),
        Condition::Not(this) => not(of_value(*this)?),
        Condition::Is(Fact::Name(compared)) => is(Fact::Value(compared)),
        _ => return Err((WhyNotRun::NotBuilt, None)),
    })
}
