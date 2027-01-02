//! Brackets, words, texts and names, as Logseq's simple language has them (Clojure's, with `[[Name]]` and `#name`).
use crate::{NotRun, WhyNotRun};
use std::ops::Range;

/// A part of the text, and where it stands there.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Part {
    pub(super) form: Form,
    pub(super) at: Range<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Form {
    /// `(…)`
    List(Vec<Part>),
    /// `[…]`, `#{…}`: only a choice of words.
    Choice(Vec<Part>),
    /// `[[Name]]`, `#name`, also in quotes.
    Name(String),
    Text(String),
    Word(String),
}

const DEEPEST: usize = 100;

pub(super) struct Reader<'a> {
    pub(super) text: &'a str,
    pub(super) at: usize,
}

impl<'a> Reader<'a> {
    pub(super) fn rest(&self) -> &'a str {
        &self.text[self.at..]
    }

    pub(super) fn skip(&mut self) {
        let rest = self.rest().trim_start_matches(|c: char| c.is_whitespace() || c == ',');
        self.at = self.text.len() - rest.len();
    }

    /// The next one. `None`: there is none.
    pub(super) fn part(&mut self) -> Result<Option<Part>, NotRun> {
        self.skip();
        if self.rest().is_empty() { Ok(None) } else { self.next(0).map(Some) }
    }

    fn next(&mut self, depth: usize) -> Result<Part, NotRun> {
        let (from, rest) = (self.at, self.rest());
        if depth > DEEPEST {
            return Err(self.refused(from, WhyNotRun::TooDeep));
        }
        let form = if let Some(len) = name_at(rest) {
            self.at += len;
            Form::Name(name_in(&rest[..len]))
        } else if rest.starts_with("[[") && !rest.contains("]]") {
            return Err(self.refused(from, WhyNotRun::NotWhole));
        } else if rest.starts_with('"') {
            self.quoted()?
        } else if rest.starts_with('(') {
            Form::List(self.until(1, ')', depth)?)
        } else if rest.starts_with('[') {
            Form::Choice(self.until(1, ']', depth)?)
        } else if rest.starts_with("#{") {
            Form::Choice(self.until(2, '}', depth)?)
        } else {
            let len = word_len(rest).max(rest.chars().next().map_or(0, char::len_utf8));
            self.at += len;
            Form::Word(rest[..len].to_owned())
        };
        Ok(Part { form, at: from..self.at })
    }

    fn until(&mut self, begin: usize, end: char, depth: usize) -> Result<Vec<Part>, NotRun> {
        let from = self.at;
        self.at += begin;
        let mut found = Vec::new();
        loop {
            self.skip();
            match self.rest().chars().next() {
                None => return Err(self.refused(from, WhyNotRun::NotWhole)),
                Some(c) if c == end => {
                    self.at += 1;
                    return Ok(found);
                }
                Some(')' | ']' | '}') => return Err(self.refused(from, WhyNotRun::NotWhole)),
                Some(_) => found.push(self.next(depth + 1)?),
            }
        }
    }

    fn quoted(&mut self) -> Result<Form, NotRun> {
        let from = self.at;
        let mut text = String::new();
        let mut signs = self.rest()[1..].char_indices();
        loop {
            match signs.next() {
                Some((i, '"')) => {
                    self.at += i + 2;
                    let is_name = name_at(&text) == Some(text.len()) && text.starts_with("[[");
                    return Ok(if is_name { Form::Name(name_in(&text)) } else { Form::Text(text) });
                }
                Some((_, '\\')) => match signs.next() {
                    Some((_, 'n')) => text.push('\n'),
                    Some((_, 't')) => text.push('\t'),
                    Some((_, c)) => text.push(c),
                    None => {}
                },
                Some((_, c)) => text.push(c),
                None => return Err(self.refused(from, WhyNotRun::NotWhole)),
            }
        }
    }

    fn refused(&self, from: usize, why: WhyNotRun) -> NotRun {
        NotRun { part: excerpt(&self.text[from..]), why }
    }
}

/// So many letters of a part are enough to find it by.
const LONGEST: usize = 200;

pub(super) fn excerpt(part: &str) -> String {
    let end = part.char_indices().nth(LONGEST).map_or(part.len(), |(at, _)| at);
    if end < part.len() { format!("{}…", &part[..end]) } else { part.to_owned() }
}

fn word_len(text: &str) -> usize {
    let ends = |c: char| c.is_whitespace() || ",\"()[]{}".contains(c);
    text.find(ends).unwrap_or(text.len())
}

/// How long the name is that stands at the beginning, with its signs.
pub(super) fn name_at(text: &str) -> Option<usize> {
    let signs = usize::from(text.starts_with('#'));
    if !text[signs..].starts_with("[[") {
        return Some(signs + word_len(&text[signs..])).filter(|len| signs == 1 && *len > 1);
    }
    let (mut at, mut depth) = (signs, 0);
    while at < text.len() {
        let rest = &text[at..];
        if rest.starts_with("[[") {
            depth += 1;
            at += 2;
        } else if rest.starts_with("]]") {
            depth -= 1;
            at += 2;
            if depth == 0 {
                return Some(at);
            }
        } else {
            at += rest.chars().next().map_or(1, char::len_utf8);
        }
    }
    None
}

pub(super) fn name_in(signs: &str) -> String {
    let name = signs.strip_prefix('#').unwrap_or(signs);
    name.strip_prefix("[[").and_then(|n| n.strip_suffix("]]")).unwrap_or(name).trim().to_owned()
}
