//! What a formula comes to in one row, and which rows a filter keeps (chapter 09).
use page::formula::{Expr, Mistake, Sign};
use page::{Moment, PropertyName, date_in, fold};
use std::cmp::Ordering;
use std::collections::HashMap;

/// What stands in a cell, or comes out of a formula.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Number(f64),
    Text(String),
    Bool(bool),
    /// Midnight, if it is only a day.
    Date {
        at: Moment,
        has_time: bool,
    },
    List(Vec<String>),
    Nothing,
}

/// Why there is no value; it goes on to all that uses it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, ts_rs::TS)]
pub enum Wrong {
    /// The formula, or one that it uses, can't be read.
    Unread(Mistake),
    NoColumn(PropertyName),
    NoFormula(PropertyName),
    /// No function, or nothing that this kind of value has, is called so.
    NoFunction(String),
    /// This sign or function doesn't take such values, or not so many.
    Kind(String),
    /// This formula leads back to itself.
    Circle(PropertyName),
    DividedByZero,
    NoSpan(String),
    /// A number, a text or a year beyond what we work with.
    TooLarge,
    /// Formulas that use formulas, too many within each other.
    TooDeep,
    /// Said of a filter, in some row.
    NotTrueOrFalse,
}

pub(crate) type Worked = Result<Value, Wrong>;

/// What all rows of a view share.
pub struct View<'a> {
    pub now: Moment,
    /// All its formulas, by their names.
    pub formulas: &'a HashMap<PropertyName, Result<Expr, Mistake>>,
}

/// The cells of a row, by their names; `None`: the table has no such column. Task state and
/// priority are texts, `tags` is a list, also an empty one, and scheduled and deadline are days; all others, the page too,
/// are what `in_cell` makes of them.
pub type Cells<'a> = &'a dyn Fn(&PropertyName) -> Option<Value>;

/// More would be of no use to anybody, and formulas that double a text soon fill the memory.
const LONGEST: usize = 100_000;
/// Values within each other, through all formulas used: the stack holds them.
const DEEPEST: usize = 500;

/// The value of a property. What is empty is nothing, as if the line weren't there. `4 h` stays a text: nothing is converted
/// silently (chapter 09), and a filter that says `== '4 h'` means it.
pub fn in_cell(text: &str, day_title: &str) -> Value {
    let said = text.trim();
    if said.is_empty() {
        Value::Nothing
    } else if let Some(number) = page::number(said) {
        Value::Number(number)
    } else if let Some((at, has_time)) = date_in(said, day_title) {
        Value::Date { at, has_time }
    } else if said.eq_ignore_ascii_case("true") || said.eq_ignore_ascii_case("false") {
        Value::Bool(said.eq_ignore_ascii_case("true"))
    } else {
        Value::Text(said.to_owned())
    }
}

pub fn value(formula: &Expr, view: &View, cells: Cells) -> Worked {
    Row::new(view, cells).value(formula)
}

/// One row, in which each formula is worked out once.
pub(crate) struct Row<'a> {
    view: &'a View<'a>,
    cells: Cells<'a>,
    /// Formulas met in this row; `None`: it is being worked out.
    known: HashMap<&'a PropertyName, Option<Worked>>,
    deep: usize,
}

impl<'a> Row<'a> {
    pub(crate) fn new(view: &'a View<'a>, cells: Cells<'a>) -> Self {
        Self { view, cells, known: HashMap::new(), deep: 0 }
    }

    /// Does the filter keep it?
    pub(crate) fn keeps(&mut self, filter: &'a Expr) -> Result<bool, Wrong> {
        match self.value(filter)? {
            Value::Bool(yes) => Ok(yes),
            _ => Err(Wrong::NotTrueOrFalse),
        }
    }

    fn value(&mut self, formula: &'a Expr) -> Worked {
        if self.deep == DEEPEST {
            return Err(Wrong::TooDeep);
        }
        self.deep += 1;
        let value = self.worked_out(formula);
        self.deep -= 1;
        value
    }

    fn worked_out(&mut self, formula: &'a Expr) -> Worked {
        match formula {
            Expr::Number(n) => Ok(Value::Number(*n)),
            Expr::Text(text) => Ok(Value::Text(text.clone())),
            Expr::Bool(yes) => Ok(Value::Bool(*yes)),
            Expr::Nothing => Ok(Value::Nothing),
            Expr::Column(name) => (self.cells)(name).ok_or_else(|| Wrong::NoColumn(name.clone())),
            Expr::Formula(name) => self.formula(name),
            Expr::Not(of) => Ok(Value::Bool(!self.is_true(of, "!")?)),
            Expr::Minus(of) => match self.value(of)? {
                Value::Number(n) => number(-n),
                _ => Err(Wrong::Kind("-".into())),
            },
            Expr::Two(left, Sign::And, right) => {
                Ok(Value::Bool(self.is_true(left, "&&")? && self.is_true(right, "&&")?))
            }
            Expr::Two(left, Sign::Or, right) => {
                Ok(Value::Bool(self.is_true(left, "||")? || self.is_true(right, "||")?))
            }
            Expr::Two(left, sign, right) => {
                let left = self.value(left)?;
                joined(left, *sign, self.value(right)?)
            }
            Expr::Call(name, arguments) => self.called(name, arguments),
            Expr::Part(of, name) => part(&self.value(of)?, name),
            Expr::Method(of, name, arguments) => {
                let of = self.value(of)?;
                let arguments: Vec<_> = arguments.iter().map(|a| self.value(a)).collect::<Result<_, _>>()?;
                method(&of, name, &arguments, self.view.now)
            }
        }
    }

    fn is_true(&mut self, formula: &'a Expr, asked_by: &str) -> Result<bool, Wrong> {
        match self.value(formula)? {
            Value::Bool(yes) => Ok(yes),
            _ => Err(Wrong::Kind(asked_by.into())),
        }
    }

    pub(crate) fn formula(&mut self, name: &'a PropertyName) -> Worked {
        match self.known.get(name) {
            Some(Some(known)) => return known.clone(),
            Some(None) => return Err(Wrong::Circle(name.clone())),
            None => {}
        }
        let formula = self.view.formulas.get(name).ok_or_else(|| Wrong::NoFormula(name.clone()))?;
        self.known.insert(name, None);
        let value = match formula {
            Ok(formula) => self.value(formula),
            Err(mistake) => Err(Wrong::Unread(mistake.clone())),
        };
        self.known.insert(name, Some(value.clone()));
        value
    }

    fn called(&mut self, name: &str, arguments: &'a [Expr]) -> Worked {
        match (name, arguments) {
            ("if", [condition, then, otherwise]) => {
                let chosen = if self.is_true(condition, "if")? { then } else { otherwise };
                self.value(chosen)
            }
            ("isEmpty", [of]) => Ok(Value::Bool(match self.value(of)? {
                Value::Nothing => true,
                Value::Text(text) => text.is_empty(),
                Value::List(all) => all.is_empty(),
                _ => false,
            })),
            ("today", []) => Ok(Value::Date { at: midnight(self.view.now), has_time: false }),
            ("now", []) => Ok(Value::Date { at: self.view.now, has_time: true }),
            ("if" | "isEmpty" | "today" | "now", _) => Err(Wrong::Kind(name.into())),
            _ => Err(Wrong::NoFunction(name.into())),
        }
    }
}

fn midnight(moment: Moment) -> Moment {
    Moment { hour: 0, minute: 0, second: 0, ..moment }
}

/// To fifteen digits, so that 0.1 + 0.2 is 0.3.
pub(crate) fn rounded(n: f64) -> f64 {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        return n + 0.0;
    }
    format!("{n:.14e}").parse().unwrap_or(n)
}

/// Never `-0`, which nobody would understand.
fn number(n: f64) -> Worked {
    if n.is_finite() { Ok(Value::Number(n + 0.0)) } else { Err(Wrong::TooLarge) }
}

fn text(text: String) -> Worked {
    if text.len() <= LONGEST { Ok(Value::Text(text)) } else { Err(Wrong::TooLarge) }
}

/// All but `&&` and `||`, which may leave the right side alone.
fn joined(left: Value, sign: Sign, right: Value) -> Worked {
    use Value::{Date, Number, Text};
    match (sign, left, right) {
        (Sign::Same, a, b) => Ok(Value::Bool(is_same(&a, &b))),
        (Sign::Differs, a, b) => Ok(Value::Bool(!is_same(&a, &b))),
        (Sign::Less, a, b) => compared(&a, &b, "<", Ordering::is_lt),
        (Sign::LessOrSame, a, b) => compared(&a, &b, "<=", Ordering::is_le),
        (Sign::More, a, b) => compared(&a, &b, ">", Ordering::is_gt),
        (Sign::MoreOrSame, a, b) => compared(&a, &b, ">=", Ordering::is_ge),
        (Sign::Plus, Number(a), Number(b)) => number(rounded(a + b)),
        (Sign::Plus, Text(a), Text(b)) => text(a + &b),
        (Sign::Plus, Date { at, has_time }, Text(span)) => later(at, has_time, &span, 1),
        (Sign::Minus, Number(a), Number(b)) => number(rounded(a - b)),
        (Sign::Minus, Date { at, has_time }, Text(span)) => later(at, has_time, &span, -1),
        (Sign::Times, Number(a), Number(b)) => number(rounded(a * b)),
        (Sign::By | Sign::Rest, Number(_), Number(0.0)) => Err(Wrong::DividedByZero),
        (Sign::By, Number(a), Number(b)) => number(rounded(a / b)),
        (Sign::Rest, Number(a), Number(b)) => number(rounded(a % b)),
        (sign, ..) => Err(Wrong::Kind(
            match sign {
                Sign::Plus => "+",
                Sign::Minus => "-",
                Sign::Times => "*",
                Sign::By => "/",
                _ => "%",
            }
            .into(),
        )),
    }
}

fn is_same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Date { at: a, .. }, Value::Date { at: b, .. }) => a == b,
        _ => a == b,
    }
}

/// Texts as in a dictionary: letter case and accents tell only those apart that are the same otherwise.
fn compared(a: &Value, b: &Value, sign: &str, fits: fn(Ordering) -> bool) -> Worked {
    let order = match (a, b) {
        (Value::Nothing, _) | (_, Value::Nothing) => None,
        (Value::Number(a), Value::Number(b)) => a.partial_cmp(b),
        (Value::Text(a), Value::Text(b)) => Some(fold(a, false).cmp(&fold(b, false)).then_with(|| a.cmp(b))),
        (Value::Date { at: a, .. }, Value::Date { at: b, .. }) => Some(a.cmp(b)),
        (Value::Bool(a), Value::Bool(b)) => Some(a.cmp(b)),
        _ => return Err(Wrong::Kind(sign.into())),
    };
    Ok(Value::Bool(order.is_some_and(fits)))
}

/// A span is a whole number and `s`, `m`, `h`, `d`, `w`, `M` or `y`; a day with hours added has a time.
fn later(at: Moment, has_time: bool, span: &str, forwards: i64) -> Worked {
    let wrong = || Wrong::NoSpan(span.into());
    let unit = span.chars().last().ok_or_else(wrong)?;
    let digits = &span[..span.len() - unit.len_utf8()];
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(wrong());
    }
    let times = |n: i64| digits.parse::<i64>().ok()?.checked_mul(n * forwards);
    let on_day = |day| Some(Moment { day, ..at });
    let there = match unit {
        's' => times(1).and_then(|n| at.later(n)),
        'm' => times(60).and_then(|n| at.later(n)),
        'h' => times(3600).and_then(|n| at.later(n)),
        'd' => times(1).and_then(|n| at.day.later(n)).and_then(on_day),
        'w' => times(7).and_then(|n| at.day.later(n)).and_then(on_day),
        'M' => times(1).and_then(|n| at.day.months_later(n)).and_then(on_day),
        'y' => times(12).and_then(|n| at.day.months_later(n)).and_then(on_day),
        _ => return Err(wrong()),
    };
    let at = there.ok_or(Wrong::TooLarge)?;
    Ok(Value::Date { at, has_time: has_time || matches!(unit, 's' | 'm' | 'h') })
}

fn part(of: &Value, name: &str) -> Worked {
    match (of, name) {
        (Value::Text(text), "length") => number(text.chars().count() as f64),
        (Value::List(all), "length") => number(all.len() as f64),
        (Value::Date { at, .. }, "year") => number(at.day.year.into()),
        (Value::Date { at, .. }, "month") => number(at.day.month.into()),
        (Value::Date { at, .. }, "day") => number(at.day.day.into()),
        (Value::Nothing, "length" | "year" | "month" | "day") => Ok(Value::Nothing),
        (_, "length" | "year" | "month" | "day") => Err(Wrong::Kind(format!(".{name}"))),
        _ => Err(Wrong::NoFunction(format!(".{name}"))),
    }
}

fn method(of: &Value, name: &str, arguments: &[Value], now: Moment) -> Worked {
    use Value::{Bool, Date, List, Number, Text};
    match (of, name, arguments) {
        (Value::Nothing, "contains", [_]) => Ok(Bool(false)),
        (Value::Nothing, "lower" | "trim" | "round" | "floor" | "ceil" | "abs" | "relative", [])
        | (Value::Nothing, "join" | "format" | "toFixed", [_])
        | (Value::Nothing, "replace", [_, _]) => Ok(Value::Nothing),
        (Text(of), "contains", [Text(part)]) => Ok(Bool(of.contains(part.as_str()))),
        (Text(of), "lower", []) => text(of.to_lowercase()),
        (Text(of), "trim", []) => text(of.trim().to_owned()),
        (Text(of), "replace", [Text(old), Text(new)]) => text(of.replacen(old.as_str(), new, 1)),
        (Number(n), "round", []) => number(n.round()),
        (Number(n), "floor", []) => number(n.floor()),
        (Number(n), "ceil", []) => number(n.ceil()),
        (Number(n), "abs", []) => number(n.abs()),
        (Number(n), "toFixed", [Number(digits)]) if (0.0..=100.0).contains(digits) && digits.fract() == 0.0 => {
            Ok(Text(fixed(*n, *digits as usize)))
        }
        (Date { at, .. }, "format", [Text(pattern)]) => text(as_said(*at, pattern)),
        (Date { at, .. }, "relative", []) => Ok(Text(match at.day.days_since(now.day) {
            0 => "today".into(),
            days @ 1.. => format!("in {days}d"),
            days => format!("{}d ago", -days),
        })),
        (List(all), "join", [Text(between)]) => text(all.join(between)),
        (List(all), "contains", [sought]) => Ok(Bool(matches!(sought, Text(sought) if all.contains(sought)))),
        (
            _,
            "contains" | "lower" | "trim" | "replace" | "round" | "floor" | "ceil" | "abs" | "toFixed" | "format"
            | "relative" | "join",
            _,
        ) => Err(Wrong::Kind(format!(".{name}"))),
        _ => Err(Wrong::NoFunction(format!(".{name}"))),
    }
}

/// Round the decimal spelling. The binary value can lie just below a written half (1.005).
fn fixed(n: f64, digits: usize) -> String {
    let written = n.abs().to_string();
    let (whole, fraction) = written.split_once('.').unwrap_or((&written, ""));
    let mut places = whole.as_bytes().to_vec();
    places.extend(fraction.bytes().take(digits));
    places.resize(whole.len() + digits, b'0');
    if fraction.as_bytes().get(digits).is_some_and(|&next| next >= b'5') {
        if let Some(i) = places.iter().rposition(|&p| p != b'9') {
            places[i] += 1;
            places[i + 1..].fill(b'0');
        } else {
            places.fill(b'0');
            places.insert(0, b'1');
        }
    }
    if n < 0.0 && places.iter().any(|&p| p != b'0') {
        places.insert(0, b'-');
    }
    if digits > 0 {
        places.insert(places.len() - digits, b'.');
    }
    String::from_utf8(places).expect("decimal digits")
}

fn as_said(at: Moment, pattern: &str) -> String {
    let parts = [
        ("YYYY", format!("{:04}", at.day.year)),
        ("MM", format!("{:02}", at.day.month)),
        ("DD", format!("{:02}", at.day.day)),
        ("HH", format!("{:02}", at.hour)),
        ("mm", format!("{:02}", at.minute)),
    ];
    let mut said = String::new();
    let mut rest = pattern;
    while let Some(first) = rest.chars().next() {
        let (len, part) = match parts.iter().find(|(sign, _)| rest.starts_with(sign)) {
            Some((sign, part)) => (sign.len(), part.as_str()),
            None => (first.len_utf8(), &rest[..first.len_utf8()]),
        };
        said.push_str(part);
        rest = &rest[len..];
    }
    said
}
