//! Logseq's advanced queries, as far as chapter 08 names them: no Datalog is run. Each variable stands for one of few things
//! (`things`), each clause becomes a condition on it, and a clause that does not refuses the query: never half an answer.
mod clauses;
mod days;
mod fields;
mod parts;
mod things;
mod transform;

use super::{Asked, NotRun, Query, Shown, WhyNotRun, current_page, later};
use clauses::{Attr, Clause, Clauses, Value, Var, What, bit};
use page::Day;
use parts::{Form, Part, cut, refused};
use things::Things;

pub(super) use parts::too_deep;
pub(super) use transform::order;

type Read<T> = Result<T, NotRun>;

/// `query` is the vector `[:find …]`, `map` the whole map it stands in, for `:inputs` and the options; empty if there is
/// none.
pub(super) fn read(query: &str, map: &str, asked: Asked) -> Result<Query, NotRun> {
    let map = if map.is_empty() { None } else { Some(cut(map)?) };
    if map.as_ref().is_some_and(|map| map.get(":rules").is_some()) {
        return Err(refused(":rules", WhyNotRun::DoesNotFit));
    }
    let whole = cut(query)?;
    let [find, inputs, clauses] = sections(&whole)?;
    let sought = pulled(find)?;
    let inputs = named(inputs, map.as_ref().and_then(|map| map.get(":inputs")), asked)?;
    let mut all = Clauses::new(inputs);
    let sought = all.var(sought)?;
    if clauses.is_empty() {
        return Err(refused(":where", WhyNotRun::NotWhole));
    }
    let clauses = all.all(clauses)?;
    let of_page = evidence(&clauses, sought);
    if let (Some(_), Some(page)) = of_page {
        return Err(refused(page, WhyNotRun::DoesNotFit));
    }
    let pages = of_page.1.is_some();
    let used = vec![false; all.count];
    let what = Things { clauses: &mut all, sought, pages, used }.query(&clauses)?;
    Ok(Query {
        of_blocks: !pages,
        what: Some(what),
        order: vec![],
        sample: None,
        shown: Shown::default(),
        each_alone: false,
        left_out: vec![],
    })
}

/// What stands after `:find`, `:in` and `:where`.
fn sections<'p, 'a>(query: &'p Part<'a>) -> Read<[&'p [Part<'a>]; 3]> {
    let all = query.vector().ok_or_else(|| query.refuse(WhyNotRun::DoesNotFit))?;
    let mut found: [Option<(usize, usize)>; 4] = [None; 4];
    let mut current = None;
    for (at, part) in all.iter().enumerate() {
        if let Some(word) = part.word().filter(|word| word.starts_with(':')) {
            let section = match word {
                ":find" => 0,
                ":in" => 1,
                ":where" => 2,
                ":keys" => 3,
                ":with" | ":strs" | ":syms" => return Err(part.refuse(WhyNotRun::DoesNotFit)),
                _ => return Err(part.refuse(WhyNotRun::NotKnown)),
            };
            if found[section].is_some() {
                return Err(part.refuse(WhyNotRun::DoesNotFit));
            }
            found[section] = Some((at + 1, at + 1));
            current = Some(section);
        } else {
            let section = current.and_then(|section: usize| found[section].as_mut());
            section.ok_or_else(|| part.refuse(WhyNotRun::DoesNotFit))?.1 = at + 1;
        }
    }
    let [find, inputs, clauses, keys] = found;
    if let Some((from, to)) = keys
        && (to != from + 1 || all[from].word().is_none())
    {
        return Err(refused(":keys", WhyNotRun::DoesNotFit));
    }
    Ok([find, inputs, clauses].map(|range| range.map_or(&[][..], |(from, to)| &all[from..to])))
}

/// The variable of `(pull ?b [*])`, the one thing that can be found.
fn pulled<'p, 'a>(find: &'p [Part<'a>]) -> Read<&'p Part<'a>> {
    let (first, more) = find.split_first().ok_or_else(|| refused(":find", WhyNotRun::NotWhole))?;
    let wrong = || first.refuse(WhyNotRun::DoesNotFit);
    let (head, args) = first.list().and_then(<[_]>::split_first).ok_or_else(wrong)?;
    if head.word() != Some("pull") {
        return Err(if head.word().is_some() { head.refuse(WhyNotRun::NotKnown) } else { wrong() });
    }
    let [var, pattern] = args else { return Err(wrong()) };
    let is_all = matches!(pattern.vector(), Some([star]) if star.word() == Some("*"));
    if let Some(next) = more.first() {
        return Err(next.refuse(WhyNotRun::DoesNotFit));
    }
    let narrow = pattern
        .vector()
        .is_some_and(|fields| !fields.is_empty() && fields.iter().all(|field| clauses::attribute(field).is_ok()));
    if is_all || narrow { Ok(var) } else { Err(wrong()) }
}

/// The variables after `$` with what `:inputs` gives for each.
fn named<'a>(names: &[Part<'a>], inputs: Option<&Part>, asked: Asked) -> Read<Vec<(&'a str, Value)>> {
    let inputs = match inputs {
        None => &[][..],
        Some(all) => all.vector().ok_or_else(|| all.refuse(WhyNotRun::DoesNotFit))?,
    };
    let names = match names.split_first() {
        None => &[][..],
        Some((source, names)) if source.word() == Some("$") => names,
        Some((source, _)) => return Err(source.refuse(WhyNotRun::DoesNotFit)),
    };
    let mut found: Vec<(&str, Value)> = Vec::new();
    for (at, name) in names.iter().enumerate() {
        let word = name.word().filter(|word| word.starts_with('?') && !found.iter().any(|(n, _)| n == word));
        let word = word.ok_or_else(|| name.refuse(WhyNotRun::DoesNotFit))?;
        let input = inputs.get(at).ok_or_else(|| name.refuse(WhyNotRun::NotWhole))?;
        found.push((word, value(input, asked, true)?));
    }
    if found.len() < inputs.len() {
        return Err(refused(":inputs", WhyNotRun::NotWhole));
    }
    Ok(found)
}

/// One of `:inputs`, or of a set or vector there.
fn value(input: &Part, asked: Asked, outer: bool) -> Read<Value> {
    let wrong = || input.refuse(WhyNotRun::DoesNotFit);
    Ok(match &input.form {
        Form::Text(text) => Value::Text(clauses::page_name(text).to_owned()),
        Form::Set(all) | Form::Vector(all) if outer => {
            Value::Many(all.iter().map(|one| value(one, asked, false)).collect::<Read<_>>()?)
        }
        Form::Word(word) if outer && word.starts_with(':') => {
            keyword(&word[1..], asked).ok_or_else(|| input.refuse(WhyNotRun::NotKnown))?
        }
        Form::Word(word) => Value::Number(word.parse().ok().filter(|n: &f64| n.is_finite()).ok_or_else(wrong)?),
        _ => return Err(wrong()),
    })
}

/// `:today`, `:-7d`, `:current-page`.
fn keyword(word: &str, asked: Asked) -> Option<Value> {
    let today = asked.now.day;
    let day = match word {
        "current-page" | "query-page" => return Some(Value::Text(current_page(asked))),
        "current-block" => return Some(Value::Block(crate::BlockInput::Current)),
        "parent-block" => return Some(Value::Block(crate::BlockInput::Parent)),
        "today" => today,
        "yesterday" => today.plus(-1),
        "tomorrow" => today.plus(1),
        _ if word.starts_with(['+', '-']) && word.ends_with(['d', 'w', 'm', 'y']) => later(word, today)?.day,
        // the older ones, `:7d-after`; without an end it is before
        _ => {
            let (number, sign) = match word.strip_suffix("-after") {
                Some(number) => (number, '+'),
                None => (word.strip_suffix("-before").unwrap_or(word), '-'),
            };
            let digits = number.strip_suffix('d').filter(|d| d.bytes().all(|b| b.is_ascii_digit()))?;
            later(&format!("{sign}{digits}d"), today)?.day
        }
    };
    Some(Value::Number(number(day)))
}

/// `yyyymmdd`, as Logseq keeps days.
fn number(day: Day) -> f64 {
    f64::from(u32::from(day.year) * 10_000 + u32::from(day.month) * 100 + u32::from(day.day))
}

/// The first clause that says the sought one is a block, and the first that says it is a page.
fn evidence<'a>(clauses: &[Clause<'a>], sought: Var) -> (Option<&'a str>, Option<&'a str>) {
    let mut found = (None, None);
    for clause in clauses {
        let of_page = match &clause.what {
            What::Bind { of, attr, .. } if *of == sought => attr.of_page(),
            What::Rule { of, of_page, .. } if *of == sought => Some(*of_page),
            What::Test { var, test: clauses::Test::Missing(attr) } if *var == sought => {
                // that it has no name says it is a block
                if *attr == Attr::Name { Some(false) } else { attr.of_page() }
            }
            What::Not(body, join) if join.is_none_or(|join| join & bit(sought) != 0) => {
                merge(&mut found, evidence(body, sought));
                None
            }
            What::Or(branches, join) if join.is_none_or(|join| join & bit(sought) != 0) => {
                branches.iter().for_each(|branch| merge(&mut found, evidence(branch, sought)));
                None
            }
            _ => None,
        };
        match of_page {
            Some(true) => merge(&mut found, (None, Some(clause.said))),
            Some(false) => merge(&mut found, (Some(clause.said), None)),
            None => {}
        }
    }
    found
}

fn merge<'a>(found: &mut (Option<&'a str>, Option<&'a str>), more: (Option<&'a str>, Option<&'a str>)) {
    *found = (found.0.or(more.0), found.1.or(more.1));
}
