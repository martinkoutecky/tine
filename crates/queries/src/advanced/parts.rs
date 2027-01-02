//! The text of a query cut into its parts, as Clojure writes them, each with what stands there. `edn` forgets both which
//! bracket it was and where, and a query needs both.
use crate::reader::excerpt;
use crate::{NotRun, WhyNotRun};

pub(super) struct Part<'a> {
    /// As it is written.
    pub(super) said: &'a str,
    pub(super) form: Form<'a>,
}

pub(super) enum Form<'a> {
    /// `(…)`
    List(Vec<Part<'a>>),
    /// `[…]`
    Vector(Vec<Part<'a>>),
    /// `#{…}`
    Set(Vec<Part<'a>>),
    /// `{…}`, keys and values in turn.
    Map(Vec<Part<'a>>),
    Text(String),
    Word(&'a str),
}

impl<'a> Part<'a> {
    pub(super) fn word(&self) -> Option<&'a str> {
        match self.form {
            Form::Word(word) => Some(word),
            _ => None,
        }
    }

    pub(super) fn list(&self) -> Option<&[Part<'a>]> {
        if let Form::List(all) = &self.form { Some(all) } else { None }
    }

    pub(super) fn vector(&self) -> Option<&[Part<'a>]> {
        if let Form::Vector(all) = &self.form { Some(all) } else { None }
    }

    /// What a map has at this key.
    pub(super) fn get(&self, key: &str) -> Option<&Part<'a>> {
        let Form::Map(all) = &self.form else { return None };
        all.chunks_exact(2).find(|pair| pair[0].word() == Some(key)).map(|pair| &pair[1])
    }

    pub(super) fn refuse(&self, why: WhyNotRun) -> NotRun {
        refused(self.said, why)
    }
}

pub(super) fn refused(part: &str, why: WhyNotRun) -> NotRun {
    NotRun { part: excerpt(part.trim()), why }
}

/// Limits for a text that anybody may have written.
const LONGEST: usize = 20_000;
const MOST_PARTS: usize = 2_000;
const DEEPEST: usize = 50;

/// Longer, of more parts or nested deeper than is read. Asked before anything else reads the text, so that nothing runs
/// out of stack or memory over it.
pub(crate) fn too_deep(text: &str) -> bool {
    cut(text).is_err_and(|not_run| not_run.why == WhyNotRun::TooDeep)
}

/// The one form that the text is.
pub(super) fn cut(text: &str) -> Result<Part<'_>, NotRun> {
    if text.len() > LONGEST {
        return Err(refused(text, WhyNotRun::TooDeep));
    }
    let mut cutter = Cutter { text, rest: text, parts: 0 };
    cutter.skip(0)?;
    if cutter.rest.is_empty() {
        return Err(refused(text, WhyNotRun::NotWhole));
    }
    let part = cutter.part(0)?;
    cutter.skip(0)?;
    if cutter.rest.is_empty() { Ok(part) } else { Err(refused(cutter.rest, WhyNotRun::DoesNotFit)) }
}

struct Cutter<'a> {
    text: &'a str,
    rest: &'a str,
    parts: usize,
}

impl<'a> Cutter<'a> {
    /// Goes past blanks, commas, comments and what `#_` throws away.
    fn skip(&mut self, depth: usize) -> Result<(), NotRun> {
        if depth > DEEPEST {
            return Err(refused(self.text, WhyNotRun::TooDeep));
        }
        loop {
            self.rest = self.rest.trim_start_matches(|c: char| c.is_whitespace() || c == ',' || c == '\u{feff}');
            if self.rest.starts_with(';') {
                self.rest = self.rest.split_once('\n').map_or("", |(_, rest)| rest);
            } else if let Some(rest) = self.rest.strip_prefix("#_") {
                self.rest = rest;
                self.skip(depth + 1)?;
                self.part(depth + 1)?;
            } else {
                return Ok(());
            }
        }
    }

    fn part(&mut self, depth: usize) -> Result<Part<'a>, NotRun> {
        let from = self.rest;
        self.parts += 1;
        if depth > DEEPEST || self.parts > MOST_PARTS {
            return Err(refused(self.text, WhyNotRun::TooDeep));
        }
        let form = if self.take("#{") {
            Form::Set(self.until('}', from, depth)?)
        } else if self.take("(") {
            Form::List(self.until(')', from, depth)?)
        } else if self.take("[") {
            Form::Vector(self.until(']', from, depth)?)
        } else if self.take("{") {
            Form::Map(self.until('}', from, depth)?)
        } else if self.take("\"") {
            Form::Text(self.quoted(from)?)
        } else {
            let ends = |(at, c): (usize, char)| at > 0 && (c.is_whitespace() || ",;\"()[]{}".contains(c));
            let len = from.char_indices().find(|&at| ends(at)).map_or(from.len(), |(at, _)| at);
            self.rest = &from[len..];
            if from.starts_with([')', ']', '}']) {
                return Err(refused(from, WhyNotRun::NotWhole));
            }
            Form::Word(&from[..len])
        };
        Ok(Part { said: &from[..from.len() - self.rest.len()], form })
    }

    fn take(&mut self, start: &str) -> bool {
        let rest = self.rest.strip_prefix(start);
        self.rest = rest.unwrap_or(self.rest);
        rest.is_some()
    }

    fn until(&mut self, end: char, from: &str, depth: usize) -> Result<Vec<Part<'a>>, NotRun> {
        let mut found = Vec::new();
        loop {
            self.skip(depth)?;
            if let Some(rest) = self.rest.strip_prefix(end) {
                self.rest = rest;
                return Ok(found);
            }
            if self.rest.is_empty() || self.rest.starts_with([')', ']', '}']) {
                return Err(refused(from, WhyNotRun::NotWhole));
            }
            found.push(self.part(depth + 1)?);
        }
    }

    fn quoted(&mut self, from: &str) -> Result<String, NotRun> {
        let mut text = String::new();
        let mut signs = self.rest.char_indices();
        loop {
            match signs.next() {
                Some((at, '"')) => {
                    self.rest = &self.rest[at + 1..];
                    return Ok(text);
                }
                Some((_, '\\')) => match signs.next() {
                    Some((_, 'n')) => text.push('\n'),
                    Some((_, 't')) => text.push('\t'),
                    Some((_, 'r')) => text.push('\r'),
                    Some((_, c)) => text.push(c),
                    None => {}
                },
                Some((_, c)) => text.push(c),
                None => return Err(refused(from, WhyNotRun::NotWhole)),
            }
        }
    }
}
