//! A sum as it is written, read into the steps that work it out, in their order. Nothing here computes, and nothing
//! calls itself: brackets wait in a list, however many there are.

use super::NoResult;
use std::ops::Range;
use unicode_normalization::char::is_combining_mark;

/// The numbers, names and signs a line may have.
const PARTS: usize = 500;

pub(super) enum Step<'a> {
    /// Digits of `radix` before and behind the point, maybe with commas.
    Number {
        radix: u32,
        whole: &'a str,
        part: &'a str,
        exponent: i64,
        percent: bool,
    },
    /// `2 1/2`: the whole, what is above and what is below.
    Mixed([&'a str; 3]),
    Name(Range<usize>),
    Negate,
    Factorial,
    Binary(Binary),
    Call(Function),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Binary {
    Plus,
    Minus,
    Times,
    Divided,
    Modulo,
    Power,
}

impl Binary {
    fn binds(self) -> u8 {
        match self {
            Binary::Plus | Binary::Minus => 1,
            Binary::Times | Binary::Divided | Binary::Modulo => 2,
            Binary::Power => 4,
        }
    }
}

/// How fast a minus before a number binds: more than `*`, less than `^`.
const NEGATE: u8 = 3;

#[derive(Clone, Copy)]
pub(super) enum Function {
    Abs,
    Sqrt,
    /// Worked out as `f64` works it out.
    Float(fn(f64) -> f64),
}

fn function(name: &str) -> Option<Function> {
    Some(match name {
        "abs" => Function::Abs,
        "sqrt" => Function::Sqrt,
        "log" => Function::Float(f64::log10),
        "ln" => Function::Float(f64::ln),
        "exp" => Function::Float(f64::exp),
        "sin" => Function::Float(f64::sin),
        "cos" => Function::Float(f64::cos),
        "tan" => Function::Float(f64::tan),
        "asin" => Function::Float(f64::asin),
        "acos" => Function::Float(f64::acos),
        "atan" => Function::Float(f64::atan),
        _ => return None,
    })
}

/// What waits for the number to its right.
enum Waiting {
    Bracket(Option<Function>),
    Negate,
    Binary(Binary),
}

pub(super) struct Sum<'a> {
    /// The name that is given the value.
    pub(super) target: Option<Range<usize>>,
    pub(super) steps: Vec<Step<'a>>,
}

/// How long the name is with which the text begins: underscores, a letter, then letters, digits, underscores.
fn name_length(text: &str) -> usize {
    let Some(first) = text.trim_start_matches('_').chars().next().filter(|c| c.is_alphabetic()) else {
        return 0;
    };
    let after = text.len() - text.trim_start_matches('_').len() + first.len_utf8();
    let goes_on = |c: char| c.is_alphabetic() || c.is_ascii_digit() || c == '_' || is_combining_mark(c);
    after + text[after..].find(|c| !goes_on(c)).unwrap_or(text.len() - after)
}

/// The digits of `radix` with which the text begins; a comma between two of them belongs to them.
fn digits(text: &str, radix: u32) -> &str {
    let bytes = text.as_bytes();
    let digit = |at: usize| bytes.get(at).is_some_and(|b| char::from(*b).is_digit(radix));
    let mut at = 0;
    while digit(at) || at > 0 && bytes.get(at) == Some(&b',') && digit(at + 1) {
        at += 1;
    }
    &text[..at]
}

/// Is every comma where one stands between thousands? Half of Europe writes three and a half `3,5`.
fn parts_thousands(digits: &str) -> bool {
    let mut groups = digits.split(',');
    let first = groups.next().unwrap_or_default();
    first == digits || first.len() <= 3 && !first.starts_with('0') && groups.all(|g| g.len() == 3)
}

/// The same without commas: what stands behind a point, and above and below in `2 1/2`.
fn plain_digits(text: &str, radix: u32) -> &str {
    &text[..text.find(|c: char| !c.is_digit(radix)).unwrap_or(text.len())]
}

/// Does a number begin here? A digit, or a point with a digit behind it.
fn begins_number(text: &str, radix: u32) -> bool {
    let mut chars = text.chars();
    match chars.next() {
        Some('.') => chars.next().is_some_and(|c| c.is_digit(radix)),
        first => first.is_some_and(|c| c.is_digit(radix)),
    }
}

struct Reader<'a> {
    line: &'a str,
    at: usize,
    parts: usize,
}

impl<'a> Reader<'a> {
    fn rest(&mut self) -> &'a str {
        let rest = self.line[self.at..].trim_start();
        self.at = self.line.len() - rest.len();
        rest
    }

    fn unread(&self) -> NoResult {
        NoResult::NotRead(self.at..self.line.len())
    }

    /// Goes past a part of so many bytes.
    fn take(&mut self, length: usize) -> Result<(), NoResult> {
        self.parts += 1;
        self.at += length;
        if self.parts > PARTS { Err(NoResult::TooLarge) } else { Ok(()) }
    }

    fn number(&mut self) -> Result<Step<'a>, NoResult> {
        let text = &self.line[self.at..];
        let radix = match text.get(..2) {
            Some("0x") if begins_number(&text[2..], 16) => 16,
            Some("0o") if begins_number(&text[2..], 8) => 8,
            Some("0b") if begins_number(&text[2..], 2) => 2,
            _ => 10,
        };
        let mut after = if radix == 10 { 0 } else { 2 };
        let whole = digits(&text[after..], radix);
        after += whole.len();
        let point = text[after..].starts_with('.');
        if radix == 10 && !parts_thousands(whole) {
            let instead = (!point && whole.matches(',').count() == 1).then(|| whole.replace(',', "."));
            return Err(NoResult::Comma(instead));
        }
        let part = if point { plain_digits(&text[after + 1..], radix) } else { "" };
        after += part.len() + usize::from(point);
        // no exponent behind commas, nor behind a point with nothing after it
        let commas = whole.contains(',');
        let may_have_exponent = radix == 10 && !commas && (!point || !part.is_empty());
        let (exponent, length) = if may_have_exponent { exponent(&text[after..]) } else { (0, 0) };
        after += length;
        // blank space may stand before `%`
        let behind = text[after..].trim_start();
        let percent = length == 0 && behind.starts_with('%');
        if percent {
            after = text.len() - behind.len() + 1;
        }
        if radix == 10
            && !commas
            && !point
            && length == 0
            && !percent
            && let Some((above, below, more)) = fraction(&text[after..])
        {
            self.take(after + more)?;
            return Ok(Step::Mixed([whole, above, below]));
        }
        self.take(after)?;
        Ok(Step::Number { radix, whole, part, exponent, percent })
    }
}

/// `e+5` and its length; nothing and 0 if there is none.
fn exponent(text: &str) -> (i64, usize) {
    let Some(behind) = text.strip_prefix(['e', 'E']) else {
        return (0, 0);
    };
    let unsigned = behind.strip_prefix(['+', '-']).unwrap_or(behind);
    let length = unsigned.len() - unsigned.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if length == 0 {
        return (0, 0);
    }
    // one that does not fit is too large whatever it is
    let size = unsigned[..length].parse().unwrap_or(i64::MAX);
    let exponent = if behind.starts_with('-') { -size } else { size };
    (exponent, text.len() - unsigned.len() + length)
}

/// The ` 1/2` of a mixed number: above, below and the length.
fn fraction(text: &str) -> Option<(&str, &str, usize)> {
    let second = text.trim_start();
    let above = plain_digits(second, 10);
    let below = plain_digits(second[above.len()..].strip_prefix('/')?, 10);
    let found = second.len() < text.len() && !above.is_empty() && !below.is_empty();
    found.then(|| (above, below, text.len() - second.len() + above.len() + 1 + below.len()))
}

/// Where the name stands that an assignment gives a value to.
pub(super) fn target(line: &str) -> Option<Range<usize>> {
    let first = line.trim_start();
    let length = name_length(first);
    let start = line.len() - first.len();
    (length > 0 && first[length..].trim_start().starts_with('=')).then(|| start..start + length)
}

/// The sum of a line, or the assignment. `line` ends where the sum does.
pub(super) fn read(line: &str) -> Result<Sum<'_>, NoResult> {
    let mut reader = Reader { line, at: 0, parts: 0 };
    let mut sum = Sum { target: None, steps: Vec::new() };
    if let Some(name) = target(line) {
        reader.rest();
        sum.target = Some(name.clone());
        reader.take(name.len())?;
        reader.rest();
        reader.take(1)?;
    }
    let mut waiting = Vec::new();
    loop {
        operand(&mut reader, &mut waiting, &mut sum.steps)?;
        if !operator(&mut reader, &mut waiting, &mut sum.steps)? {
            return Ok(sum);
        }
    }
}

/// Reads up to the next number or name, with the minus signs and brackets before it.
fn operand<'a>(reader: &mut Reader<'a>, waiting: &mut Vec<Waiting>, steps: &mut Vec<Step<'a>>) -> Result<(), NoResult> {
    let mut negated = false;
    loop {
        let rest = reader.rest();
        if begins_number(rest, 10) {
            steps.push(reader.number()?);
            return Ok(());
        }
        let name = name_length(rest);
        if name > 0 {
            let start = reader.at;
            reader.take(name)?;
            // a function's name is one only right before a bracket
            let Some(f) = function(&rest[..name]).filter(|_| rest[name..].starts_with('(')) else {
                steps.push(Step::Name(start..start + name));
                return Ok(());
            };
            reader.take(1)?;
            waiting.push(Waiting::Bracket(Some(f)));
            negated = false;
        } else if rest.starts_with('(') {
            reader.take(1)?;
            waiting.push(Waiting::Bracket(None));
            negated = false;
        } else if rest.starts_with('-') && !negated {
            reader.take(1)?;
            waiting.push(Waiting::Negate);
            negated = true;
        } else {
            return Err(reader.unread());
        }
    }
}

/// Reads what follows a number: `!`, closing brackets, then an operator (`true`) or the end.
fn operator(reader: &mut Reader, waiting: &mut Vec<Waiting>, steps: &mut Vec<Step>) -> Result<bool, NoResult> {
    let mut factorial = false;
    loop {
        let rest = reader.rest();
        let (binary, length) = match rest.chars().next() {
            None => {
                return if settle(0, waiting, steps).is_some() { Err(reader.unread()) } else { Ok(false) };
            }
            Some('+') => (Binary::Plus, 1),
            Some('-') => (Binary::Minus, 1),
            Some('*') => (Binary::Times, 1),
            Some('/') => (Binary::Divided, 1),
            Some('m') if rest.starts_with("mod") => (Binary::Modulo, 3),
            // nothing but an operator or a bracket follows `!`, and not `^`
            Some('^') if !factorial => (Binary::Power, 1),
            Some('!') if !factorial => {
                reader.take(1)?;
                steps.push(Step::Factorial);
                factorial = true;
                continue;
            }
            Some(')') => {
                let Some(function) = settle(0, waiting, steps) else {
                    return Err(reader.unread());
                };
                reader.take(1)?;
                waiting.pop();
                steps.extend(function.map(Step::Call));
                factorial = false;
                continue;
            }
            _ => return Err(reader.unread()),
        };
        reader.take(length)?;
        // from the left: what binds as fast goes first; `^` from the right
        let binds = binary.binds() + u8::from(binary == Binary::Power);
        settle(binds, waiting, steps);
        waiting.push(Waiting::Binary(binary));
        return Ok(true);
    }
}

/// Moves what binds at least as fast as `binds` from those waiting to the steps. Gives the bracket that then waits.
fn settle(binds: u8, waiting: &mut Vec<Waiting>, steps: &mut Vec<Step>) -> Option<Option<Function>> {
    loop {
        let step = match waiting.last()? {
            Waiting::Bracket(function) => return Some(*function),
            Waiting::Negate if NEGATE >= binds => Step::Negate,
            Waiting::Binary(binary) if binary.binds() >= binds => Step::Binary(*binary),
            _ => return None,
        };
        steps.push(step);
        waiting.pop();
    }
}
