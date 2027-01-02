//! The parts that a query text is made of: words, signs, texts, names, `-- ` lines; and which bracket closes which.
use crate::reader::{excerpt, name_at, name_in};
use crate::{NotRun, WhyNotRun};
use std::ops::Range;

/// So many parts a query can have, and so deep they can be nested.
const MOST: usize = 1000;
pub(super) const DEEPEST: usize = 50;

#[derive(Clone, PartialEq)]
pub(super) enum Kind {
    /// A word of the language or the name of a field, in small letters.
    Word(String),
    /// What begins with a digit, or a sign and a digit: `5`, `-7d`, `2026-01-31`.
    Numeral,
    /// `'…'` or `"…"`, without the quotes.
    Text(String),
    /// `[[Page]]`, `#tag`.
    Name(String),
    /// `<% current page %>`
    Here,
    Open,
    Close,
    Comma,
    /// A line that begins with `-- `.
    Comment,
    /// Anything else: `=`, `<=`, `+`.
    Sign,
}

struct Sign {
    kind: Kind,
    at: Range<usize>,
}

/// The parts of a text, and the place up to which they are read.
pub(super) struct Signs<'a> {
    text: &'a str,
    all: Vec<Sign>,
    /// For each `(`, where its `)` is.
    closes: Vec<usize>,
    pub(super) at: usize,
}

impl<'a> Signs<'a> {
    /// Refused if a quote or a bracket is not closed, and if there is too much of it.
    pub(super) fn cut(text: &'a str) -> Result<Self, NotRun> {
        let (signs, wrong) = Self::as_far(text);
        wrong.map_or(Ok(signs), Err)
    }

    /// All up to what can't be read, and what is wrong there or with the brackets.
    pub(super) fn as_far(text: &'a str) -> (Self, Option<NotRun>) {
        let refused = |from: usize, why| Some(NotRun { part: excerpt(&text[from..]), why });
        let (mut all, mut at, mut line_begins) = (Vec::<Sign>::new(), 0, true);
        let mut wrong = None;
        loop {
            let rest = text[at..].trim_start();
            let blank = text.len() - at - rest.len();
            line_begins |= text[at..at + blank].contains('\n');
            at += blank;
            if rest.is_empty() {
                break;
            }
            let is_comment = |behind: &str| behind.is_empty() || behind.starts_with(char::is_whitespace);
            let (kind, len) = if line_begins && rest.strip_prefix("--").is_some_and(is_comment) {
                (Kind::Comment, rest.find('\n').unwrap_or(rest.len()))
            } else {
                match first(rest) {
                    Ok(sign) => sign,
                    Err(why) => {
                        wrong = refused(at, why);
                        break;
                    }
                }
            };
            line_begins = false;
            all.push(Sign { kind, at: at..at + len });
            if all.len() > MOST {
                wrong = refused(at, WhyNotRun::TooDeep);
                break;
            }
            at += len;
        }
        let (mut closes, mut open) = (vec![0; all.len()], Vec::new());
        for (i, sign) in all.iter().enumerate() {
            if sign.kind == Kind::Open {
                open.push(i);
                if open.len() > DEEPEST {
                    wrong = wrong.or_else(|| refused(sign.at.start, WhyNotRun::TooDeep));
                }
            } else if sign.kind == Kind::Close {
                match open.pop() {
                    Some(opened) => closes[opened] = i,
                    None => wrong = wrong.or_else(|| refused(sign.at.start, WhyNotRun::NotWhole)),
                }
            }
        }
        let not_closed = open.last().and_then(|&i| refused(all[i].at.start, WhyNotRun::NotWhole));
        (Signs { text, all, closes, at: 0 }, wrong.or(not_closed))
    }

    /// The one so far ahead.
    pub(super) fn ahead(&self, n: usize) -> Option<&Kind> {
        self.kind(self.at + n)
    }

    /// Is this word so far ahead?
    pub(super) fn is(&self, n: usize, word: &str) -> bool {
        matches!(self.ahead(n), Some(Kind::Word(this)) if this == word)
    }

    /// Goes past this word, if it comes next.
    pub(super) fn take(&mut self, word: &str) -> bool {
        let is = self.is(0, word);
        self.at += usize::from(is);
        is
    }

    /// Goes past this sign, if it comes next.
    pub(super) fn pass(&mut self, sign: &Kind) -> bool {
        let is = self.ahead(0) == Some(sign);
        self.at += usize::from(is);
        is
    }

    /// Does the condition, or the part of it in brackets, end here?
    pub(super) fn nothing_comes(&self) -> bool {
        matches!(self.ahead(0), None | Some(Kind::Close | Kind::Comma)) || self.is(0, "and") || self.is(0, "or")
    }

    /// As it is written.
    pub(super) fn written(&self, i: usize) -> &'a str {
        self.all.get(i).map_or("", |sign| &self.text[sign.at.clone()])
    }

    /// Each `#name`, without its sign.
    pub(super) fn tags(&self) -> Vec<Range<usize>> {
        let is_tag = |sign: &&Sign| {
            let written = &self.text[sign.at.clone()];
            matches!(sign.kind, Kind::Name(_)) && written.starts_with('#') && !written.starts_with("#[[")
        };
        self.all.iter().filter(is_tag).map(|sign| sign.at.start + 1..sign.at.end).collect()
    }

    pub(super) fn place(&self, i: usize) -> Range<usize> {
        self.all.get(i).map_or(0..0, |sign| sign.at.clone())
    }

    /// From one to another, both with them.
    pub(super) fn between(&self, from: usize, to: usize) -> &'a str {
        match (self.all.get(from), self.all.get(to)) {
            (Some(from), Some(to)) => &self.text[from.at.start..to.at.end],
            _ => "",
        }
    }

    /// Of a `(`: where its `)` is.
    pub(super) fn closing(&self, open: usize) -> usize {
        self.closes.get(open).copied().unwrap_or(open)
    }

    pub(super) fn kind(&self, i: usize) -> Option<&Kind> {
        self.all.get(i).map(|sign| &sign.kind)
    }

    pub(super) fn len(&self) -> usize {
        self.all.len()
    }
}

/// What the text begins with, and how long that is.
fn first(rest: &str) -> Result<(Kind, usize), WhyNotRun> {
    let run =
        |goes_on: fn(char) -> bool| rest.char_indices().skip(1).find(|(_, c)| !goes_on(*c)).map_or(rest.len(), |c| c.0);
    let c = rest.chars().next().unwrap_or_default();
    let digit_at = |at: usize| rest.as_bytes().get(at).is_some_and(u8::is_ascii_digit);
    // asked only of what may be a name: it looks as far as the name goes
    if let Some(len) = Some(rest).filter(|rest| rest.starts_with(['#', '['])).and_then(name_at) {
        return Ok((Kind::Name(name_in(&rest[..len])), len));
    }
    Ok(match c {
        '\'' | '"' => quoted(rest, c).ok_or(WhyNotRun::NotWhole)?,
        '(' => (Kind::Open, 1),
        ')' => (Kind::Close, 1),
        ',' => (Kind::Comma, 1),
        _ if rest.starts_with("[[") || rest.starts_with("#[[") => return Err(WhyNotRun::NotWhole),
        _ if rest.starts_with("<%") => {
            let (inside, _) = rest[2..].split_once("%>").ok_or(WhyNotRun::NotWhole)?;
            let is_here = inside.trim().eq_ignore_ascii_case("current page");
            (if is_here { Kind::Here } else { Kind::Sign }, inside.len() + 4)
        }
        _ if c.is_ascii_digit() || matches!(c, '+' | '-' | '.') && digit_at(1) => {
            (Kind::Numeral, run(|c| c.is_alphanumeric() || "._-".contains(c)))
        }
        _ if c.is_alphabetic() || c == '_' || c == '@' => {
            let len = run(|c| c.is_alphanumeric() || "._".contains(c));
            (Kind::Word(rest[..len].to_lowercase()), len)
        }
        _ => {
            let two = ["<=", ">=", "!=", "==", "<>", "<<", ">>", "||"].iter().any(|sign| rest.starts_with(sign));
            (Kind::Sign, if two { 2 } else { c.len_utf8() })
        }
    })
}

/// A quote in it is written twice.
fn quoted(rest: &str, quote: char) -> Option<(Kind, usize)> {
    let (mut text, mut signs) = (String::new(), rest.char_indices().skip(1).peekable());
    while let Some((at, c)) = signs.next() {
        if c != quote || signs.next_if(|next| next.1 == quote).is_some() {
            text.push(c);
        } else {
            return Some((Kind::Text(text), at + 1));
        }
    }
    None
}
