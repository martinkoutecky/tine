//! `:result-transform`: a program that is never run. Those few that only sort are told from how they are written.
use super::parts::{Form, Part, cut, refused};
use crate::{Key, NotRun, OrderBy, WhyNotRun};
use page::DateKind;

/// `(fn [r] (sort-by (fn [h] (get h :block/priority "Z")) r))` and its kin.
pub(crate) fn order(program: &str) -> Result<Vec<OrderBy>, NotRun> {
    let part = cut(program)?;
    sorted(&part).ok_or_else(|| refused(program, WhyNotRun::NotBuilt))
}

/// The one thing a `(fn [x] body)` takes, and its body.
fn function<'p, 'a>(part: &'p Part<'a>) -> Option<(&'a str, &'p Part<'a>)> {
    let [head, takes, body] = part.list()? else { return None };
    let [takes] = takes.vector()? else { return None };
    Some((takes.word()?, body)).filter(|_| head.word() == Some("fn"))
}

/// A list that begins with this word: what follows.
fn call<'p, 'a>(part: &'p Part<'a>, name: &str) -> Option<&'p [Part<'a>]> {
    let (head, rest) = part.list()?.split_first()?;
    Some(rest).filter(|_| head.word() == Some(name))
}

fn sorted(program: &Part) -> Option<Vec<OrderBy>> {
    let (all, mut body) = function(program)?;
    let mut reversed = false;
    while let Some([inside]) = call(body, "reverse") {
        (body, reversed) = (inside, !reversed);
    }
    let (by, down, from) = match call(body, "sort-by")? {
        [by, from] => (by, false, from),
        [by, way, from] if way.word() == Some(">") => (by, true, from),
        [by, way, from] if way.word() == Some("<") => (by, false, from),
        _ => return None,
    };
    let ascending = down == reversed;
    let all_of = match call(by, "juxt") {
        Some(each) if !each.is_empty() => each.iter().collect(),
        Some(_) => return None,
        None => vec![by],
    };
    let one = |by: &&Part| {
        let (h, get) = function(by)?;
        key(call(get, "get")?, h, ascending)
    };
    all_of.iter().map(one).collect::<Option<_>>().filter(|_| from.word() == Some(all))
}

/// Carry the literal default to the row that needs it.
fn key(get: &[Part], h: &str, ascending: bool) -> Option<OrderBy> {
    let (of, attr, default) = match get {
        [of, attr] => (of, attr, None),
        [of, attr, default] => (of, attr, Some(default)),
        _ => return None,
    };
    let what = match attr.word()? {
        ":block/priority" => Key::Priority,
        ":block/scheduled" => Key::Date(DateKind::Scheduled),
        ":block/deadline" => Key::Date(DateKind::Deadline),
        ":block/content" => Key::Text,
        _ => return None,
    };
    let fallback = match (&what, default.map(|d| &d.form)) {
        (_, None) | (Key::Text, Some(Form::Text(_))) => None,
        (Key::Priority, Some(Form::Text(text))) => Some(crate::Fallback::Priority(text.clone())),
        (Key::Date(_), Some(Form::Word(word))) => Some(crate::Fallback::Date(word.parse().ok()?)),
        _ => return None,
    };
    let ascending = if what == Key::Priority { !ascending } else { ascending };
    Some(OrderBy { what, ascending, fallback }).filter(|_| of.word() == Some(h))
}
