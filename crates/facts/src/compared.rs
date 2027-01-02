//! What a name, a text or a value of a property is compared with (chapter 08).
use crate::target::Target;
use page::{Day, PropertyName, Said, Settings, Snapshot, name_key, number, number_before};
use queries::{Compared, NotRun, WhyNotRun, Worth};
use regex::Regex;
use std::cmp::Ordering;

pub(crate) enum Comparison {
    Is(Same),
    Like(Regex),
    /// How the value has to stand to this one.
    Order(fn(Ordering) -> bool, Weight),
}

pub(crate) struct Same {
    text: String,
    number: Option<f64>,
    /// The same as the name of a page.
    page: Target,
}

/// One of the values that a property has.
#[derive(Clone, Copy)]
pub(crate) enum One<'a> {
    /// That of a page.
    Name(&'a str),
    Text(&'a str),
}

impl Comparison {
    pub(crate) fn new(said: &Compared, graph: &Snapshot) -> Result<Self, NotRun> {
        let order = |fits, worth: &Worth| Comparison::Order(fits, Weight::of_worth(worth));
        Ok(match said {
            Compared::Is(said) => {
                let said = said.trim();
                let text = said.strip_prefix('#').filter(|name| !name.is_empty()).unwrap_or(said);
                Comparison::Is(Same { text: name_key(text), number: number(text), page: Target::new(text, graph) })
            }
            Compared::Like(said) => {
                let parts: Vec<String> = said.split('%').map(regex::escape).collect();
                let refused = |_| NotRun { part: said.clone(), why: WhyNotRun::DoesNotFit };
                Comparison::Like(Regex::new(&format!("(?is)^{}$", parts.join(".*"))).map_err(refused)?)
            }
            Compared::Less(worth) => order(Ordering::is_lt, worth),
            Compared::AtMost(worth) => order(Ordering::is_le, worth),
            Compared::More(worth) => order(Ordering::is_gt, worth),
            Compared::AtLeast(worth) => order(Ordering::is_ge, worth),
        })
    }

    pub(crate) fn fits(&self, one: One, settings: &Settings) -> bool {
        let (One::Name(text) | One::Text(text)) = one;
        match (self, one) {
            (Comparison::Is(same), One::Name(name)) => same.page.is_meant(name),
            (Comparison::Is(same), One::Text(text)) => same.is_said(text),
            (Comparison::Like(this), _) => this.is_match(text),
            (Comparison::Order(fits, than), _) => Weight::of(text, settings).compared(than).is_some_and(fits),
        }
    }

    /// `skipped` counts those of another kind.
    pub(crate) fn property(&self, one: One, settings: &Settings, skipped: &std::cell::Cell<usize>) -> bool {
        if let (Comparison::Order(_, than), One::Name(text) | One::Text(text)) = (self, one)
            && Weight::of(text, settings).compared(than).is_none()
        {
            skipped.set(skipped.get() + 1);
            return false;
        }
        self.fits(one, settings)
    }

    pub(crate) fn fits_one_of(
        &self,
        said: &[Said],
        name: &PropertyName,
        settings: &Settings,
        skipped: &std::cell::Cell<usize>,
    ) -> bool {
        let mut found = false;
        for one in values(said, name) {
            found |= self.property(one, settings, skipped);
        }
        found
    }

    pub(crate) fn target(&self) -> Option<&Target> {
        if let Comparison::Is(same) = self { Some(&same.page) } else { None }
    }
}

/// What this property says, one after the other; nothing if it is empty.
pub(crate) fn values<'a>(said: &'a [Said], name: &PropertyName) -> impl Iterator<Item = One<'a>> {
    let said = said.iter().find(|s| s.name == *name);
    let text = said.filter(|s| s.names.is_empty() && !s.value.is_empty()).map(|s| One::Text(&s.value));
    said.into_iter().flat_map(|s| &s.names).map(|name| One::Name(name)).chain(text)
}

impl Same {
    fn is_said(&self, text: &str) -> bool {
        let text = text.trim();
        let inside = text.strip_prefix('"').and_then(|t| t.strip_suffix('"')).unwrap_or(text);
        let is_number = || self.number.is_some() && self.number == number(text);
        [text, inside].iter().any(|t| name_key(t) == self.text) || is_number() || self.page.is_meant(text)
    }
}

/// What results are sorted by and values compared by: numbers as numbers, days as days, else as text.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Weight {
    Error(crate::formula::Wrong),
    Number(f64),
    /// `4 h`: a number, and what stands behind it.
    Size(f64, String),
    Day(Day, Option<(u8, u8)>),
    Text(String),
}

impl Weight {
    pub(crate) fn of(text: &str, settings: &Settings) -> Self {
        if let Some(number) = number(text) {
            return Weight::Number(number);
        }
        match (Weight::of_name(text, settings), number_before(text)) {
            (Weight::Text(_), Some((number, behind))) => Weight::Size(number, name_key(behind)),
            (weight, _) => weight,
        }
    }

    /// `2026-03-09 14:30` is a day too.
    pub(crate) fn of_name(name: &str, settings: &Settings) -> Self {
        let day = |text: &str| Day::named(text, &settings.day_title);
        let with_time = || {
            let (before, time) = name.trim().rsplit_once(' ')?;
            let (hour, minute) = time.split_once(':')?;
            Some(Weight::Day(day(before)?, Some((hour.parse().ok()?, minute.parse().ok()?))))
        };
        let alone = day(name).map(|day| Weight::Day(day, None));
        alone.or_else(with_time).unwrap_or_else(|| Weight::Text(name_key(name)))
    }

    fn of_worth(worth: &Worth) -> Self {
        match worth {
            Worth::Number(number) => Weight::Number(*number),
            Worth::Day(day) => Weight::Day(*day, None),
            Worth::Text(text) => Weight::Text(name_key(text)),
        }
    }

    /// `None`: they are not of the same kind. A day with a time is that day.
    fn compared(&self, other: &Self) -> Option<Ordering> {
        match (self, other) {
            (Weight::Day(a, _), Weight::Day(b, _)) => Some(a.cmp(b)),
            (Weight::Number(a) | Weight::Size(a, _), Weight::Number(b) | Weight::Size(b, _)) => a.partial_cmp(b),
            (Weight::Text(a), Weight::Text(b)) => Some(a.cmp(b)),
            _ => None,
        }
    }

    /// The order of the results.
    pub(crate) fn order(&self, other: &Self) -> Ordering {
        use Weight::{Number, Size, Text};
        fn behind(weight: &Weight) -> &str {
            if let Size(_, behind) = weight { behind } else { "" }
        }
        match (self, other) {
            (Weight::Error(_), Weight::Error(_)) => Ordering::Equal,
            (_, Weight::Error(_)) => Ordering::Less,
            (Weight::Error(_), _) => Ordering::Greater,
            (Number(a) | Size(a, _), Number(b) | Size(b, _)) => {
                a.total_cmp(b).then_with(|| behind(self).cmp(behind(other)))
            }
            (Weight::Day(a, at), Weight::Day(b, bt)) => (a, at).cmp(&(b, bt)),
            (Text(a), Text(b)) => a.cmp(b),
            (Number(_) | Size(..), _) | (Weight::Day(..), Text(_)) => Ordering::Less,
            _ => Ordering::Greater,
        }
    }

    /// The same from the last to the first. What is of another kind stays behind: words come after the numbers either way.
    pub(crate) fn order_down(&self, other: &Self) -> Ordering {
        let kind = |weight: &Self| match weight {
            Weight::Number(_) | Weight::Size(..) => 0,
            Weight::Day(..) => 1,
            Weight::Text(_) => 2,
            Weight::Error(_) => 3,
        };
        let is_alike = kind(self) == kind(other);
        if is_alike { other.order(self) } else { self.order(other) }
    }
}
