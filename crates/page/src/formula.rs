//! The language of formulas and filters (chapter 09): what a text says, how it stands in a file, a name in it changed.
//! What comes out is worked out in `facts`.
use crate::PropertyName;
use std::ops::Range;
use unicode_normalization::char::is_combining_mark;

/// A formula that could be read. Columns and formulas are called as properties are.
#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Number(f64),
    Text(String),
    Bool(bool),
    Nothing,
    Column(PropertyName),
    /// `formula.total`
    Formula(PropertyName),
    Not(Box<Expr>),
    Minus(Box<Expr>),
    Two(Box<Expr>, Sign, Box<Expr>),
    /// `today()`
    Call(String, Vec<Expr>),
    /// `due.year`
    Part(Box<Expr>, String),
    /// `cost.toFixed(2)`
    Method(Box<Expr>, String, Vec<Expr>),
}

/// What stands between two values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    Or,
    And,
    Same,
    Differs,
    Less,
    LessOrSame,
    More,
    MoreOrSame,
    Plus,
    Minus,
    Times,
    By,
    Rest,
}

/// Why a text can't be read as a formula.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, ts_rs::TS)]
pub enum Mistake {
    Empty,
    TooLong,
    /// The number has more digits than a number can.
    TooLarge,
    /// A `(` or a quote that nothing closes.
    NotClosed(Range<usize>),
    /// Something that can't stand here; the end of the text if nothing is there.
    Unexpected(Range<usize>),
}

/// Bytes, and names, values and signs together, which bounds how deep they can stand within each other: so nobody waits, and
/// the stack holds.
const LONGEST: usize = 20_000;
const MOST: usize = 500;

/// Each with its rank: a higher one binds tighter.
const BETWEEN: [(&str, Sign, u8); 13] = [
    ("||", Sign::Or, 1),
    ("&&", Sign::And, 2),
    ("==", Sign::Same, 3),
    ("!=", Sign::Differs, 3),
    ("<", Sign::Less, 4),
    ("<=", Sign::LessOrSame, 4),
    (">", Sign::More, 4),
    (">=", Sign::MoreOrSame, 4),
    ("+", Sign::Plus, 5),
    ("-", Sign::Minus, 5),
    ("*", Sign::Times, 6),
    ("/", Sign::By, 6),
    ("%", Sign::Rest, 6),
];

/// As it was typed; what stands in a file goes through `from_stored` first.
pub fn read(text: &str) -> Result<Expr, Mistake> {
    if text.len() > LONGEST {
        return Err(Mistake::TooLong);
    }
    let (tokens, mistake) = tokens(text);
    match mistake {
        Some(mistake) => return Err(mistake),
        None if tokens.is_empty() => return Err(Mistake::Empty),
        None if tokens.len() > MOST => return Err(Mistake::TooLong),
        None => {}
    }
    let mut reader = Reader { tokens: &tokens, end: text.len() };
    let expr = reader.expr(0)?;
    if reader.tokens.is_empty() { Ok(expr) } else { Err(reader.unexpected()) }
}

/// Whose name changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Named {
    Column,
    Formula,
}

/// Columns that every table has; a bare name never means a property of that name.
const BUILT_IN: [&str; 6] = ["state", "priority", "scheduled", "deadline", "tags", "page"];

/// What a new computed column can be called, of what was typed.
pub fn name(typed: &str) -> Option<PropertyName> {
    let name = PropertyName::of(typed);
    let fits = |c: u8| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-';
    (!name.is_empty() && name.as_page().bytes().all(fits)).then_some(name)
}

/// What a bare name means; `title` is a property here.
pub fn field(name: &PropertyName) -> crate::Field {
    if BUILT_IN.contains(&name.as_page()) {
        crate::Field::named(name.as_page()).expect("a built-in")
    } else {
        crate::Field::Property(name.clone())
    }
}

/// The text, as typed or as stored, with a column or a formula under its new name and all else as it was; also a text that
/// can't be read, except inside an unfinished quote. `None`: it uses the name, and the new one can't stand in a formula.
pub fn renamed(text: &str, whose: Named, old: &str, new: &str) -> Option<String> {
    let names = |text: &str| -> Vec<(Named, PropertyName, Range<usize>)> {
        let name = |(token, at)| match token {
            Token::Value(Expr::Column(name)) => Some((Named::Column, name, at)),
            Token::Value(Expr::Formula(name)) => Some((Named::Formula, name, at)),
            _ => None,
        };
        tokens(text).0.into_iter().filter_map(name).collect()
    };
    let new = new.trim().replace(' ', "-");
    let (old_key, new_key) = (PropertyName::of(old), PropertyName::of(&new));
    let is_built_in = |key: &PropertyName| whose == Named::Column && BUILT_IN.contains(&key.as_page());
    let mut wanted = names(text);
    let mut out = text.to_owned();
    let mut is_used = false;
    for (kind, name, at) in wanted.iter_mut().rev() {
        if *kind == whose && *name == old_key && !is_built_in(&old_key) {
            out.replace_range(at.clone(), &new);
            name.clone_from(&new_key);
            is_used = true;
        }
    }
    let said = |names: Vec<(Named, PropertyName, Range<usize>)>| names.into_iter().map(|(kind, name, _)| (kind, name));
    let is_as_wanted = !is_built_in(&new_key) && said(names(&out)).eq(said(wanted));
    (!is_used || is_as_wanted).then_some(out)
}

/// As it stands in a file: on one line, and so that Logseq sees no `((` and no `#` that would begin a reference or a tag.
pub fn to_stored(text: &str) -> String {
    let mut stored = String::with_capacity(text.len());
    let mut quotes = Quotes::default();
    for c in text.chars() {
        match c {
            '(' if stored.ends_with('(') => stored.push(' '),
            '#' if quotes.is_open() && !quotes.is_escaped => stored.push('\\'),
            _ => {}
        }
        stored.push(if matches!(c, '\n' | '\r') { ' ' } else { c });
        quotes.pass(c);
    }
    stored
}

/// As it is shown and changed.
pub fn from_stored(stored: &str) -> String {
    let mut text = String::with_capacity(stored.len());
    let mut quotes = Quotes::default();
    for c in stored.chars() {
        if c == '(' && text.ends_with("( ") || c == '#' && quotes.is_open() && quotes.is_escaped {
            text.pop();
        }
        text.push(c);
        quotes.pass(c);
    }
    text
}

/// Is what comes next within quotes?
#[derive(Default)]
struct Quotes {
    open: Option<char>,
    is_escaped: bool,
}

impl Quotes {
    fn is_open(&self) -> bool {
        self.open.is_some()
    }

    fn pass(&mut self, c: char) {
        match self.open {
            Some(_) if self.is_escaped => self.is_escaped = false,
            Some(_) if c == '\\' => self.is_escaped = true,
            Some(quote) if c == quote => self.open = None,
            None if matches!(c, '\'' | '"') => self.open = Some(c),
            _ => {}
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    /// All that is a value by itself, columns and formulas too; of a formula, only its name is the place.
    Value(Expr),
    /// The name of a function, or what stands behind a point.
    Word(String),
    Sign(&'static str),
}

type Placed = (Token, Range<usize>);

/// The longer ones first.
const SIGNS: [&str; 18] =
    ["||", "&&", "==", "!=", "<=", ">=", "<", ">", "+", "-", "*", "/", "%", "!", "(", ")", ".", ","];

/// All of it, with the first mistake: what stands behind that is read on, for `renamed`.
fn tokens(text: &str) -> (Vec<Placed>, Option<Mistake>) {
    let mut error = None;
    let mut found: Vec<Placed> = Vec::new();
    let mut at = 0;
    loop {
        at += text[at..].len() - text[at..].trim_start().len();
        let rest = &text[at..];
        let Some(first) = rest.chars().next() else { return (found, error) };
        let read = match first {
            '-' | '0'..='9' if matches!(found.as_slice(), [.., (Token::Word(w), _), (Token::Sign("."), dot)] if w == "formula" && dot.end == at) => {
                Ok(word(rest, &mut found))
            }
            '\'' | '"' => quoted(rest, first),
            '0'..='9' => number(rest),
            '_' => Ok(word(rest, &mut found)),
            _ if first.is_alphabetic() => Ok(word(rest, &mut found)),
            _ => match SIGNS.into_iter().find(|sign| rest.starts_with(sign)) {
                Some(sign) => Ok((Token::Sign(sign), sign.len())),
                None => Err(Mistake::Unexpected(0..first.len_utf8())),
            },
        };
        match read {
            Ok((token, len)) => {
                found.push((token, at..at + len));
                at += len;
            }
            Err(mistake) => {
                error.get_or_insert_with(|| mistake.further(at));
                if matches!(first, '\'' | '"') {
                    let mut quotes = Quotes::default();
                    for c in rest.chars() {
                        quotes.pass(c);
                        at += c.len_utf8();
                        if !quotes.is_open() {
                            break;
                        }
                    }
                } else {
                    at += if first.is_ascii_digit() {
                        rest.bytes().take_while(u8::is_ascii_digit).count()
                    } else {
                        first.len_utf8()
                    };
                }
            }
        }
    }
}

impl Mistake {
    fn further(self, by: usize) -> Self {
        match self {
            Mistake::NotClosed(at) => Mistake::NotClosed(at.start + by..at.end + by),
            Mistake::Unexpected(at) => Mistake::Unexpected(at.start + by..at.end + by),
            other => other,
        }
    }
}

fn quoted(rest: &str, quote: char) -> Result<(Token, usize), Mistake> {
    let mut text = String::new();
    let mut signs = rest.char_indices().skip(1);
    while let Some((at, c)) = signs.next() {
        match c {
            '\\' => match signs.next() {
                Some((_, c @ ('\'' | '"' | '\\' | '#'))) => text.push(c),
                Some((next, c)) => return Err(Mistake::Unexpected(at..next + c.len_utf8())),
                None => break,
            },
            _ if c == quote => return Ok((Token::Value(Expr::Text(text)), at + 1)),
            _ => text.push(c),
        }
    }
    Err(Mistake::NotClosed(0..1))
}

/// A point belongs to it only before another digit: `5.round()`.
fn number(rest: &str) -> Result<(Token, usize), Mistake> {
    let digits = |from: usize| rest[from..].bytes().take_while(u8::is_ascii_digit).count();
    let whole = digits(0);
    let part = if rest[whole..].starts_with('.') { digits(whole + 1) } else { 0 };
    let len = if part > 0 { whole + 1 + part } else { whole };
    let number = rest[..len].parse::<f64>().ok().filter(|n| n.is_finite()).ok_or(Mistake::TooLarge)?;
    Ok((Token::Value(Expr::Number(number)), len))
}

/// What it is, is told by what stands round it.
fn word(rest: &str, before: &mut Vec<Placed>) -> (Token, usize) {
    // Persian joins the parts of a word with U+200C
    let belongs = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '\u{200c}') || is_combining_mark(c);
    let len = rest.find(|c| !belongs(c)).unwrap_or(rest.len());
    let word = &rest[..len];
    let next = rest[len..].trim_start();
    let token = match before.as_slice() {
        [.., (Token::Word(object), _), (Token::Sign("."), _)] if object == "formula" => {
            before.truncate(before.len() - 2);
            Token::Value(Expr::Formula(PropertyName::of(word)))
        }
        [.., (Token::Sign("."), _)] => Token::Word(word.to_owned()),
        _ if next.starts_with('(') || word == "formula" && next.starts_with('.') => Token::Word(word.to_owned()),
        _ => Token::Value(match word {
            "true" => Expr::Bool(true),
            "false" => Expr::Bool(false),
            "null" => Expr::Nothing,
            _ => Expr::Column(PropertyName::of(word)),
        }),
    };
    (token, len)
}

struct Reader<'a> {
    /// Those still to be read.
    tokens: &'a [Placed],
    end: usize,
}

impl Reader<'_> {
    /// Is this sign next? Then goes on behind it.
    fn passes(&mut self, sign: &str) -> bool {
        let [(Token::Sign(next), _), rest @ ..] = self.tokens else { return false };
        if *next == sign {
            self.tokens = rest;
        }
        *next == sign
    }

    fn unexpected(&self) -> Mistake {
        Mistake::Unexpected(self.tokens.first().map_or(self.end..self.end, |(_, at)| at.clone()))
    }

    /// Values with signs of this rank or a higher one between them.
    fn expr(&mut self, least: u8) -> Result<Expr, Mistake> {
        let mut left = self.single()?;
        while let [(Token::Sign(next), _), rest @ ..] = self.tokens
            && let Some((_, sign, rank)) = BETWEEN.into_iter().find(|(sign, _, rank)| sign == next && *rank >= least)
        {
            self.tokens = rest;
            left = Expr::Two(Box::new(left), sign, Box::new(self.expr(rank + 1)?));
        }
        Ok(left)
    }

    /// One value, with what stands before it and what is asked of it behind a point.
    fn single(&mut self) -> Result<Expr, Mistake> {
        if self.passes("!") {
            return Ok(Expr::Not(Box::new(self.single()?)));
        }
        if self.passes("-") {
            return Ok(Expr::Minus(Box::new(self.single()?)));
        }
        let mut value = self.bare()?;
        while self.passes(".") {
            let [(Token::Word(name), _), rest @ ..] = self.tokens else { return Err(self.unexpected()) };
            self.tokens = rest;
            value = match self.arguments()? {
                Some(arguments) => Expr::Method(Box::new(value), name.clone(), arguments),
                None => Expr::Part(Box::new(value), name.clone()),
            };
        }
        Ok(value)
    }

    fn bare(&mut self) -> Result<Expr, Mistake> {
        let [(token, at), rest @ ..] = self.tokens else { return Err(self.unexpected()) };
        match token {
            Token::Value(value) => {
                self.tokens = rest;
                Ok(value.clone())
            }
            Token::Sign("(") => {
                self.tokens = rest;
                let value = self.expr(0)?;
                self.closes(at)?;
                Ok(value)
            }
            Token::Word(name) => {
                self.tokens = rest;
                if name == "formula" {
                    self.passes("."); // what is missing is the name behind it
                }
                self.arguments()?.map(|arguments| Expr::Call(name.clone(), arguments)).ok_or_else(|| self.unexpected())
            }
            Token::Sign(_) => Err(self.unexpected()),
        }
    }

    /// `(a, b)`; `None`: no parenthesis is next.
    fn arguments(&mut self) -> Result<Option<Vec<Expr>>, Mistake> {
        let Some((_, at)) = self.tokens.first() else { return Ok(None) };
        if !self.passes("(") {
            return Ok(None);
        }
        let mut all = Vec::new();
        if self.passes(")") {
            return Ok(Some(all));
        }
        loop {
            all.push(self.expr(0)?);
            if !self.passes(",") {
                self.closes(at)?;
                return Ok(Some(all));
            }
        }
    }

    /// The parenthesis opened there.
    fn closes(&mut self, open: &Range<usize>) -> Result<(), Mistake> {
        match self.passes(")") {
            true => Ok(()),
            false if self.tokens.is_empty() => Err(Mistake::NotClosed(open.clone())),
            false => Err(self.unexpected()),
        }
    }
}
