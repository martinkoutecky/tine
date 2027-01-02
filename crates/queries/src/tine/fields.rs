//! The fields of Tine's query text, and what a comparison of one says in the form of a query.
use crate::reader::excerpt;
use crate::{Around, Asked, Compared, Condition, Fact, NotRun, Of, Subject, WhyNotRun, Worth, boundary};
use page::{DateKind, Day, Moment, Priority, PropertyName, State, number};
use std::cmp::Ordering;

type Read<T> = Result<T, NotRun>;

/// The fields by their names, and of what each is asked.
pub(crate) const FIELDS: [(&str, Subject, Of); 13] = [
    ("name", Subject::Name, Of::Page),
    ("journal", Subject::Journal, Of::Page),
    ("day", Subject::Day, Of::Page),
    ("namespace", Subject::Namespace, Of::Page),
    ("used_as_tag", Subject::UsedAsTag, Of::Page),
    ("content", Subject::Content, Of::Block),
    ("task", Subject::Task, Of::Block),
    ("priority", Subject::Priority, Of::Block),
    ("scheduled", Subject::Scheduled, Of::Block),
    ("deadline", Subject::Deadline, Of::Block),
    ("created_at", Subject::Created, Of::Block),
    ("last_modified_at", Subject::Modified, Of::Block),
    ("value", Subject::Value, Of::Value),
];

/// The field of this name, and of what it can be asked.
pub(super) fn named(word: &str) -> Option<(Subject, Of)> {
    let (word, of_its_page) = word.strip_prefix("page.").map_or((word, false), |word| (word, true));
    let (_, field, of) = FIELDS.into_iter().find(|(name, ..)| *name == word)?;
    match (of_its_page, of) {
        (false, _) => Some((field, of)),
        (true, Of::Page) => Some((field, Of::Block)),
        _ => None,
    }
}

/// Something written for a field to be compared with.
pub(super) struct Value<'a> {
    /// Without quotes and the signs of a name.
    pub(super) word: String,
    pub(super) how: How,
    pub(super) written: &'a str,
    /// Which sign it is.
    pub(super) at: usize,
}

#[derive(PartialEq)]
pub(super) enum How {
    Bare,
    Quoted,
    /// As a link to a page.
    Link,
}

/// What stands behind a field. `=` is `In` of one.
pub(super) enum Test<'a> {
    Alone,
    In(Vec<Value<'a>>),
    /// `!=`: there is a value, and it is another.
    Not(Value<'a>),
    /// `<`, `<=`, `>`, `>=`: which way, and whether the same fits.
    Order(Ordering, bool, Value<'a>),
    Between(Value<'a>, Value<'a>),
    Like(Value<'a>),
    Match(Value<'a>),
    Regexp(Value<'a>),
    Null,
    NotNull,
}

/// `operator`: as written, to be named if the field has no such comparison.
pub(super) fn condition(field: &Subject, test: &Test, operator: &str, asked: Asked) -> Read<Condition> {
    let found = match field {
        Subject::Task => words(test, State::ALL, State::word, Fact::State)?,
        Subject::Priority => words(test, Priority::ALL, Priority::word, Fact::Priority)?,
        Subject::Scheduled | Subject::Deadline => {
            let kind = if *field == Subject::Scheduled { DateKind::Scheduled } else { DateKind::Deadline };
            days(test, asked, |from, to| Fact::Dated(kind, from.unwrap_or(Day::MIN), to.unwrap_or(Day::MAX)))?
        }
        Subject::Day => days(test, asked, |from, to| Fact::IsDay(from.unwrap_or(Day::MIN), to.unwrap_or(Day::MAX)))?,
        Subject::Created | Subject::Modified => {
            let name = if *field == Subject::Created { "created-at" } else { "last-modified-at" };
            let start = |day| Moment { day, hour: 0, minute: 0, second: 0 };
            days(test, asked, |from, to| {
                Fact::Since(PropertyName::of(name), from.map(start), to.map(|day| start(day.plus(1))))
            })?
        }
        Subject::Journal => truth(test, Fact::IsDay(Day::MIN, Day::MAX))?,
        Subject::UsedAsTag => truth(test, Fact::IsTag)?,
        _ => compared(field, test, asked)?,
    };
    found.ok_or_else(|| NotRun { part: excerpt(operator), why: WhyNotRun::DoesNotFit })
}

/// Few words are possible, so every comparison is the list of those for which it is true. `None`: there is no such one.
fn words<T: Copy>(
    test: &Test,
    all: &[T],
    word: fn(T) -> &'static str,
    fact: fn(Vec<T>) -> Fact,
) -> Read<Option<Condition>> {
    let all: Vec<_> = all.iter().map(|it| (*it, word(*it))).collect();
    let those = |fits: &dyn Fn(&str) -> bool| {
        Condition::Is(fact(all.iter().filter(|(_, word)| fits(word)).map(|(it, _)| *it).collect()))
    };
    let known = |values: &[Value]| -> Read<Vec<String>> {
        let one = |value: &Value| {
            let word = value.word.to_uppercase();
            let is_known = all.iter().any(|(_, known)| *known == word);
            if is_known { Ok(word) } else { Err(refused(value, WhyNotRun::NotKnown)) }
        };
        values.iter().map(one).collect()
    };
    let upper = |value: &Value| value.word.to_uppercase();
    Ok(Some(match test {
        Test::In(values) => {
            let these = known(values)?;
            those(&|word| these.iter().any(|this| this == word))
        }
        Test::Not(value) => {
            let this = known(std::slice::from_ref(value))?;
            those(&|word| this[0] != word)
        }
        Test::Order(way, or_same, than) => {
            let than = upper(than);
            those(&|word| fits(word.cmp(&than), *way, *or_same))
        }
        Test::Between(from, to) => {
            let (from, to) = (upper(from), upper(to));
            those(&|word| word >= from.as_str() && word <= to.as_str())
        }
        Test::Like(pattern) => {
            let pattern = text(pattern)?.to_uppercase();
            those(&|word| like(&pattern, word))
        }
        Test::Null => not(those(&|_| true)),
        Test::NotNull => those(&|_| true),
        Test::Alone | Test::Match(_) | Test::Regexp(_) => return Ok(None),
    }))
}

fn fits(is: Ordering, way: Ordering, or_same: bool) -> bool {
    is == way || or_same && is == Ordering::Equal
}

/// `%` stands for anything.
fn like(pattern: &str, word: &str) -> bool {
    let mut parts = pattern.split('%');
    let Some(mut rest) = word.strip_prefix(parts.next().unwrap_or_default()) else { return false };
    let Some(last) = parts.next_back() else { return rest.is_empty() };
    for part in parts {
        let Some(at) = rest.find(part) else { return false };
        rest = &rest[at + part.len()..];
    }
    rest.ends_with(last)
}

/// A date or the day of a time. `on` is true from a day to a day, both with them, and without end where there is none.
fn days(test: &Test, asked: Asked, on: impl Fn(Option<Day>, Option<Day>) -> Fact) -> Read<Option<Condition>> {
    let day = |value: &Value| day_of(&value.word, asked).ok_or_else(|| refused(value, WhyNotRun::DoesNotFit));
    let never = || Condition::Any(vec![]);
    let span = |from: Option<Day>, to: Option<Day>| {
        let is_empty = from.zip(to).is_some_and(|(from, to)| from > to);
        if is_empty { never() } else { Condition::Is(on(from, to)) }
    };
    let before = |day: Day| if day == Day::MIN { never() } else { span(None, Some(day.plus(-1))) };
    let after = |day: Day| if day == Day::MAX { never() } else { span(Some(day.plus(1)), None) };
    let one_of = |values: &[Value]| -> Read<Condition> {
        let each = values.iter().map(|value| day(value).map(|day| span(Some(day), Some(day))));
        Ok(any(each.collect::<Read<_>>()?))
    };
    Ok(Some(match test {
        Test::In(values) => one_of(values)?,
        Test::Not(value) => any(vec![before(day(value)?), after(day(value)?)]),
        Test::Order(Ordering::Less, false, than) => before(day(than)?),
        Test::Order(Ordering::Less, true, than) => span(None, Some(day(than)?)),
        Test::Order(_, false, than) => after(day(than)?),
        Test::Order(_, true, than) => span(Some(day(than)?), None),
        Test::Between(from, to) => span(Some(day(from)?), Some(day(to)?)),
        Test::Null => not(span(None, None)),
        Test::NotNull => span(None, None),
        Test::Alone | Test::Like(_) | Test::Match(_) | Test::Regexp(_) => return Ok(None),
    }))
}

/// `journal`, `used_as_tag`: alone, or `= true`, `= false`.
fn truth(test: &Test, fact: Fact) -> Read<Option<Condition>> {
    let is = Condition::Is(fact);
    let says = |value: &Value| match (&value.how, value.word.to_lowercase().as_str()) {
        (How::Bare, "true") => Ok(is.clone()),
        (How::Bare, "false") => Ok(not(is.clone())),
        _ => Err(refused(value, WhyNotRun::DoesNotFit)),
    };
    let one_of = |values: &[Value]| values.iter().map(says).collect::<Read<Vec<_>>>().map(any);
    Ok(Some(match test {
        Test::Alone => is.clone(),
        Test::In(values) => one_of(values)?,
        Test::Not(value) => not(says(value)?),
        Test::Null => Condition::Any(vec![]),
        Test::NotNull => Condition::All(vec![]),
        _ => return Ok(None),
    }))
}

/// A field that holds names, numbers or texts.
fn compared(field: &Subject, test: &Test, asked: Asked) -> Read<Option<Condition>> {
    let of = |said: Compared| of_field(field, said);
    let is = |value: &Value| of(Compared::Is(as_it_is(value, asked)));
    let one_of = |values: &[Value]| any(values.iter().map(is).collect());
    // `None`: it is always there
    let there = match field {
        Subject::Namespace => Some(Condition::Is(Fact::NameAbove(Compared::Like("%".into())))),
        Subject::Property(key) => Some(Condition::Is(Fact::Has(key.clone()))),
        Subject::PageProperty(key) => Some(Condition::Is(Fact::PageHas(key.clone()))),
        _ => None,
    };
    let present = || there.clone().unwrap_or(Condition::All(vec![]));
    Ok(Some(match test {
        Test::Alone if matches!(field, Subject::Property(_) | Subject::PageProperty(_)) => present(),
        Test::Alone => return Ok(None),
        Test::In(values) => one_of(values),
        Test::Not(value) => match &there {
            Some(there) => Condition::All(vec![there.clone(), not(is(value))]),
            None => not(is(value)),
        },
        Test::Order(way, or_same, than) => {
            let kind = match (way, or_same) {
                (Ordering::Less, false) => Compared::Less,
                (Ordering::Less, true) => Compared::AtMost,
                (_, false) => Compared::More,
                (_, true) => Compared::AtLeast,
            };
            of(kind(worth(than, asked)))
        }
        Test::Between(from, to) => between(field, worth(from, asked), worth(to, asked)),
        Test::Like(pattern) => of(Compared::Like(text(pattern)?.to_owned())),
        Test::Match(typed) if matches!(field, Subject::Content) => Condition::Is(Fact::Words(text(typed)?.to_owned())),
        Test::Regexp(said) if matches!(field, Subject::Content) => {
            Condition::Is(Fact::Expression(text(said)?.to_owned()))
        }
        Test::Match(_) | Test::Regexp(_) => return Ok(None),
        Test::Null => not(present()),
        Test::NotNull => present(),
    }))
}

fn of_field(field: &Subject, said: Compared) -> Condition {
    Condition::Is(match field {
        Subject::Name => Fact::Name(said),
        Subject::Namespace => Fact::NameAbove(said),
        Subject::Property(key) => Fact::Says(key.clone(), said),
        Subject::PageProperty(key) => Fact::PageSays(key.clone(), said),
        Subject::Value => Fact::Value(said),
        _ => Fact::Text(said),
    })
}

/// Of several values of a property one and the same has to fit both ends.
fn between(field: &Subject, from: Worth, to: Worth) -> Condition {
    let ends = [Compared::AtLeast(from), Compared::AtMost(to)];
    let around = match field {
        Subject::Property(key) => Around::Values(key.clone()),
        Subject::PageProperty(key) => Around::ValuesOfPage(key.clone()),
        _ => return Condition::All(ends.map(|said| of_field(field, said)).into()),
    };
    let both = Condition::All(ends.map(|said| of_field(&Subject::Value, said)).into());
    Condition::Some(around, Box::new(both))
}

/// What is to be equal: as written, a day told from today as `yyyy-MM-dd`.
fn as_it_is(value: &Value, asked: Asked) -> String {
    relative(value, asked).map_or_else(|| value.word.clone(), |day| day.as_said("yyyy-MM-dd"))
}

/// What is to be more or less.
fn worth(value: &Value, asked: Asked) -> Worth {
    let word = &value.word;
    if value.how == How::Link {
        return Day::named(word, &asked.settings.day_title).map_or_else(|| Worth::Text(word.clone()), Worth::Day);
    }
    if let Some(number) = number(word) {
        return Worth::Number(number);
    }
    let day = relative(value, asked).or_else(|| Day::read(word, "yyyy-MM-dd"));
    day.map_or_else(|| Worth::Text(word.clone()), Worth::Day)
}

/// `today` without quotes, `'+7d'` with or without.
fn relative(value: &Value, asked: Asked) -> Option<Day> {
    let word = value.word.to_lowercase();
    let is_word = value.how == How::Bare && ["today", "yesterday", "tomorrow"].contains(&word.as_str());
    let is_offset = word.starts_with(['+', '-']);
    day_of(&word, asked).filter(|_| is_word || is_offset)
}

/// The day that a word says; `now` and hours say none.
fn day_of(word: &str, asked: Asked) -> Option<Day> {
    let is_time = word.eq_ignore_ascii_case("now") || word.ends_with(['h', 'n']);
    let named = Day::named(word, &asked.settings.day_title);
    named.or_else(|| boundary(word, asked).filter(|_| !is_time).map(|moment| moment.day))
}

/// `like`, `match` and `regexp` take a text in quotes.
fn text<'v>(value: &'v Value) -> Read<&'v str> {
    if value.how == How::Quoted { Ok(&value.word) } else { Err(refused(value, WhyNotRun::DoesNotFit)) }
}

fn refused(value: &Value, why: WhyNotRun) -> NotRun {
    NotRun { part: excerpt(value.written), why }
}

pub(super) fn not(this: Condition) -> Condition {
    Condition::Not(Box::new(this))
}

fn any(mut these: Vec<Condition>) -> Condition {
    if these.len() == 1 { these.remove(0) } else { Condition::Any(these) }
}
