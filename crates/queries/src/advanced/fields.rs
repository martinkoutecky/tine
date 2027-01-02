//! What a test of one field is as a condition.
use super::clauses::{Attr, Op, Test, Value, page_name};
use super::days::days;
use crate::{Around, Compared, Condition, Fact, WhyNotRun, Worth};
use page::Priority;
use page::{DateKind, Day};
use page::{PropertyName, State};

/// Why not, and the word that is wrong, if it is one.
pub(super) type Wrong = (WhyNotRun, Option<String>);
type Made = Result<Condition, Wrong>;

const DOES_NOT_FIT: Wrong = (WhyNotRun::DoesNotFit, None);
const NOT_BUILT: Wrong = (WhyNotRun::NotBuilt, None);

/// The field of a block or of a page, or of the name directly above a page.
#[derive(Clone, Copy)]
pub(super) struct Of {
    pub(super) page: bool,
    pub(super) above: bool,
}

pub(super) fn is(fact: Fact) -> Condition {
    Condition::Is(fact)
}

pub(super) fn not(condition: Condition) -> Condition {
    Condition::Not(Box::new(condition))
}

/// Of one, itself. What says nothing is left out.
pub(super) fn all(these: Vec<Condition>) -> Condition {
    let mut these: Vec<_> = these.into_iter().filter(|c| *c != Condition::All(vec![])).collect();
    match these.len() {
        1 => these.pop().unwrap_or(Condition::All(vec![])),
        _ => Condition::All(these),
    }
}

pub(super) fn any(mut these: Vec<Condition>) -> Condition {
    match these.len() {
        1 => these.pop().unwrap_or(Condition::Any(vec![])),
        _ => Condition::Any(these),
    }
}

/// It has the field.
pub(super) fn has(attr: Attr, of: Of) -> Made {
    Ok(match attr {
        Attr::Marker => is(Fact::State(State::ALL.to_vec())),
        Attr::Priority => is(Fact::Priority(Priority::ALL.to_vec())),
        Attr::Scheduled => is(Fact::Dated(DateKind::Scheduled, Day::MIN, Day::MAX)),
        Attr::Deadline => is(Fact::Dated(DateKind::Deadline, Day::MIN, Day::MAX)),
        Attr::JournalDay => is(Fact::IsDay(Day::MIN, Day::MAX)),
        Attr::Name if of.above => is(Fact::NameAbove(Compared::Like("%".into()))),
        Attr::Parent | Attr::Content | Attr::Name | Attr::Journal => Condition::All(vec![]),
        Attr::Property(key) if of.page => is(Fact::PageHas(PropertyName::of(key))),
        Attr::Property(key) => is(Fact::Has(PropertyName::of(key))),
        _ => return Err(NOT_BUILT),
    })
}

/// The test holds for the field, which it has.
pub(super) fn tested(attr: Attr, of: Of, test: &Test) -> Made {
    if let Test::Compare(op, Value::Block(input)) = test {
        if attr != Attr::Parent {
            return Err(DOES_NOT_FIT);
        }
        return block(crate::BlockInput::Parent, *op, *input);
    }
    match attr {
        Attr::Marker => {
            let these = chosen(State::ALL, |s| Value::Text(s.word().into()), test)?;
            Ok(is(Fact::State(these)))
        }
        Attr::Priority => {
            let these = chosen(Priority::ALL, |p| Value::Text(format!("{p:?}")), test)?;
            Ok(is(Fact::Priority(these)))
        }
        Attr::Journal => {
            let day = is(Fact::IsDay(Day::MIN, Day::MAX));
            Ok(match chosen(&[true, false], Value::Bool, test)?[..] {
                [true] => day,
                [false] => not(day),
                [] => Condition::Any(vec![]),
                _ => Condition::All(vec![]),
            })
        }
        Attr::Scheduled => dated(|from, to| Fact::Dated(DateKind::Scheduled, from, to), test),
        Attr::Deadline => dated(|from, to| Fact::Dated(DateKind::Deadline, from, to), test),
        Attr::JournalDay => dated(Fact::IsDay, test),
        Attr::Content => match test {
            Test::Includes(text) => Ok(is(Fact::Holds(text.clone()))),
            _ => said(Fact::Text, |text| text, test),
        },
        Attr::Name => {
            let name = |c| if of.above { Fact::NameAbove(c) } else { Fact::Name(c) };
            match test {
                // `%` in a name would stand for anything
                Test::StartsWith(begin) if begin.contains('%') => Err(NOT_BUILT),
                Test::StartsWith(begin) => Ok(is(name(Compared::Like(format!("{begin}%"))))),
                _ => said(name, page_name, test),
            }
        }
        Attr::Property(key) => property(PropertyName::of(key), of.page, test),
        _ => Err(DOES_NOT_FIT),
    }
}

pub(super) fn block(of: crate::BlockInput, op: Op, input: crate::BlockInput) -> Made {
    let same = is(Fact::Block(of, input));
    match op {
        Op::Eq => Ok(same),
        Op::Ne => Ok(not(same)),
        _ => Err(DOES_NOT_FIT),
    }
}

/// Of the few values a field can have, those that pass. A word that is none of them is a slip.
fn chosen<T: Copy>(all: &[T], value: impl Fn(T) -> Value, test: &Test) -> Result<Vec<T>, Wrong> {
    let values: Vec<Value> = all.iter().map(|one| value(*one)).collect();
    let known = |wanted: &Value| match wanted {
        _ if values.contains(wanted) => Ok(()),
        Value::Text(word) if matches!(values.first(), Some(Value::Text(_))) => {
            Err((WhyNotRun::NotKnown, Some(word.clone())))
        }
        _ => Err(DOES_NOT_FIT),
    };
    match test {
        Test::Compare(Op::Eq | Op::Ne, wanted) => known(wanted)?,
        Test::In(wanted) => wanted.iter().try_for_each(known)?,
        Test::Compare(_, Value::Text(_)) if matches!(values.first(), Some(Value::Text(_))) => {}
        _ => return Err(DOES_NOT_FIT),
    }
    let passes = |one: &Value| match (test, one) {
        (Test::In(wanted), _) => wanted.contains(one),
        (Test::Compare(Op::Eq, wanted), _) => one == wanted,
        (Test::Compare(Op::Ne, wanted), _) => one != wanted,
        (Test::Compare(op, Value::Text(than)), Value::Text(one)) => match op {
            Op::Lt => one < than,
            Op::Le => one <= than,
            Op::Gt => one > than,
            _ => one >= than,
        },
        _ => false,
    };
    Ok(all.iter().zip(&values).filter(|(_, value)| passes(value)).map(|(one, _)| *one).collect())
}

fn dated(fact: impl Fn(Day, Day) -> Fact, test: &Test) -> Made {
    let range = |op, value: &Value| match value {
        Value::Number(n) if n.fract() == 0.0 => {
            let (from, to) = days(op, *n as i64);
            Ok(is(fact(from, to)))
        }
        _ => Err(DOES_NOT_FIT),
    };
    match test {
        Test::Compare(Op::Ne, value) => Ok(all(vec![is(fact(Day::MIN, Day::MAX)), not(range(Op::Eq, value)?)])),
        Test::Compare(op, value) => range(*op, value),
        Test::In(values) => Ok(any(values.iter().map(|v| range(Op::Eq, v)).collect::<Result<_, _>>()?)),
        _ => Err(DOES_NOT_FIT),
    }
}

/// A text or a name, which every block or page has.
fn said(fact: impl Fn(Compared) -> Fact, read: impl Fn(&str) -> &str, test: &Test) -> Made {
    let text = |value: &Value| match value {
        Value::Text(text) => Ok(read(text).to_owned()),
        _ => Err(DOES_NOT_FIT),
    };
    let same = |value| Ok::<_, Wrong>(is(fact(Compared::Is(text(value)?))));
    Ok(match test {
        Test::Compare(Op::Eq, value) => same(value)?,
        Test::Compare(Op::Ne, value) => not(same(value)?),
        Test::Compare(op, value) => is(fact(ordered(*op, Worth::Text(text(value)?)))),
        Test::In(values) => any(values.iter().map(same).collect::<Result<_, _>>()?),
        _ => return Err(DOES_NOT_FIT),
    })
}

fn ordered(op: Op, than: Worth) -> Compared {
    match op {
        Op::Lt => Compared::Less(than),
        Op::Le => Compared::AtMost(than),
        Op::Gt => Compared::More(than),
        _ => Compared::AtLeast(than),
    }
}

fn property(key: PropertyName, page: bool, test: &Test) -> Made {
    let says =
        |compared| is(if page { Fact::PageSays(key.clone(), compared) } else { Fact::Says(key.clone(), compared) });
    let same = |value: &Value| says(Compared::Is(value.text()));
    let name = |value: &Value| Compared::Is(page_name(&value.text()).to_owned());
    Ok(match test {
        Test::Contains(value) => same(value),
        // `[[Name]]` compared with `=` is the name, as Logseq reads it
        Test::Compare(Op::Eq, value) => says(name(value)),
        // one of its values is another one
        Test::Compare(Op::Ne, value) => {
            let around = if page { Around::ValuesOfPage(key.clone()) } else { Around::Values(key.clone()) };
            let other = not(is(Fact::Value(name(value))));
            Condition::Some(around, Box::new(other))
        }
        Test::Compare(op, Value::Number(n)) => says(ordered(*op, Worth::Number(*n))),
        Test::Compare(op, Value::Text(than)) => says(ordered(*op, Worth::Text(than.clone()))),
        Test::In(values) => any(values.iter().map(same).collect()),
        _ => return Err(DOES_NOT_FIT),
    })
}
