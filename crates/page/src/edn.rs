//! Reads the language of `logseq/config.edn`, as far as settings need it, and changes one entry of it.
use std::ops::Range;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Edn {
    Map(Vec<(Edn, Edn)>),
    /// A vector, list or set.
    Row(Vec<Edn>),
    Text(String),
    /// Without the colon.
    Key(String),
    /// Numbers, symbols, characters.
    Word(String),
}

impl Edn {
    pub(crate) fn get(&self, key: &str) -> Option<&Edn> {
        let Edn::Map(entries) = self else { return None };
        entries.iter().find(|(k, _)| matches!(k, Edn::Key(k) if k == key)).map(|(_, v)| v)
    }
    pub(crate) fn text(&self) -> Option<&str> {
        match self {
            Edn::Text(text) => Some(text),
            _ => None,
        }
    }
    /// A text, or a number or the like.
    pub(crate) fn word(&self) -> Option<&str> {
        match self {
            Edn::Text(word) | Edn::Word(word) => Some(word),
            _ => None,
        }
    }
    pub(crate) fn key(&self) -> Option<&str> {
        match self {
            Edn::Key(key) => Some(key),
            _ => None,
        }
    }
    pub(crate) fn number(&self) -> Option<usize> {
        match self {
            Edn::Word(word) => word.parse().ok(),
            _ => None,
        }
    }
    pub(crate) fn yes(&self) -> Option<bool> {
        match self {
            Edn::Word(word) if word == "true" => Some(true),
            Edn::Word(word) if word == "false" => Some(false),
            _ => None,
        }
    }
}

/// The first form of a text; `None` if it is not whole. A text without one is an empty map.
pub(crate) fn read(text: &str) -> Option<Edn> {
    let mut reader = Reader::of(text);
    reader.skip()?;
    if reader.rest.is_empty() { Some(Edn::Map(vec![])) } else { reader.form(0) }
}

/// One form and nothing else: not empty, not cut off, and not two that were written into each other.
pub(crate) fn is_one(text: &str) -> bool {
    let mut reader = Reader::of(text);
    let is_there = reader.skip().is_some() && !reader.rest.is_empty();
    is_there && reader.form(0).is_some() && reader.skip().is_some() && reader.rest.is_empty()
}

/// It can be read.
pub fn is_whole(text: &str) -> bool {
    read(text).is_some()
}

/// The text of a map with this value at the key, or without the key; all else stays as it is, and a comment inside what goes
/// stands in its place. `None`: it is not whole, or no map.
pub fn with(text: &str, key: &str, value: Option<&str>) -> Option<String> {
    let mut reader = Reader::of(text);
    reader.skip()?;
    if reader.rest.is_empty() {
        let Some(value) = value else { return Some(text.to_owned()) };
        // it would become part of the comment before it
        let before = if text.is_empty() || text.ends_with('\n') { "" } else { "\n" };
        return Some(format!("{text}{before}{{:{key} {value}}}\n"));
    }
    let Places { entries, end } = places(text)?;
    let entry = entries.iter().find(|e| e.is_at(key));
    let (place, new) = match (entry, value) {
        (Some(entry), Some(value)) => (entry.value.clone(), on_lines(text, &entry.in_value, entry.start) + value),
        (Some(entry), None) => {
            let remarks = [&entry.before_value[..], &entry.in_value].concat();
            if remarks.is_empty() {
                (whole_lines(text, entry.start..entry.value.end), String::new())
            } else {
                let remarks = on_lines(text, &remarks, entry.start);
                let ends_line = text[entry.value.end..].starts_with(['\r', '\n']);
                let remarks = if ends_line { remarks.trim_end().to_owned() } else { remarks };
                (entry.start..entry.value.end, remarks)
            }
        }
        (None, Some(value)) => added(text, &entries, end, &format!(":{key} {value}")),
        (None, None) => (0..0, String::new()),
    };
    Some([&text[..place.start], &new, &text[place.end..]].concat())
}

/// The same with an entry of a map that is itself the value at a key. A map that says nothing more goes.
pub(crate) fn within(text: &str, map: &str, key: &str, value: Option<&str>) -> Option<String> {
    let inner = self::value(text, map).filter(|inner| *inner != "nil");
    let new = with(inner.unwrap_or("{}"), key, value)?;
    let is_empty = !new.contains([';', '#']) && read(&new) == Some(Edn::Map(vec![]));
    match inner {
        Some(_) if !is_empty => {
            let place = places(text)?.entries.into_iter().find(|e| e.is_at(map))?.value;
            Some([&text[..place.start], &new, &text[place.end..]].concat())
        }
        _ => with(text, map, Some(&*new).filter(|_| !is_empty)),
    }
}

/// Each on a line of its own as far as it needs the end of one, with the blanks that `at` has before it.
fn on_lines(text: &str, remarks: &[&str], at: usize) -> String {
    let before = &text[text[..at].rfind('\n').map_or(0, |i| i + 1)..at];
    let blanks = if before.trim().is_empty() { before } else { " " };
    let line_end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let with_end = |remark: &&str| match remark.starts_with(';') {
        true => format!("{remark}{line_end}{blanks}"),
        false => format!("{remark} "),
    };
    remarks.iter().map(with_end).collect()
}

/// A text as it is written.
pub(crate) fn quoted(text: &str) -> String {
    let mut quoted = String::from('"');
    for c in text.chars() {
        match c {
            '"' | '\\' => quoted.extend(['\\', c]),
            '\n' => quoted.push_str("\\n"),
            c => quoted.push(c),
        }
    }
    quoted + "\""
}

/// The value as it is written there.
pub fn value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let entry = places(text)?.entries.into_iter().find(|e| e.is_at(key))?;
    Some(&text[entry.value])
}

/// What stands in a vector, list or set, each as it is written there, without comments and what is discarded. `None`: it is none
/// of them, or not whole.
pub(crate) fn elements(text: &str) -> Option<Vec<&str>> {
    let mut reader = Reader::of(text);
    reader.skip()?;
    let end =
        [("#{", '}'), ("[", ']'), ("(", ')')].into_iter().find_map(|(sign, end)| reader.take(sign).then_some(end))?;
    let mut found = Vec::new();
    loop {
        reader.skip()?;
        if reader.rest.starts_with(end) {
            return Some(found);
        }
        let from = text.len() - reader.rest.len();
        reader.form(1)?;
        found.push(&text[from..text.len() - reader.rest.len()]);
    }
}

struct Places<'a> {
    entries: Vec<Entry<'a>>,
    /// Of the bracket that ends the map.
    end: usize,
}
struct Entry<'a> {
    key: Edn,
    start: usize,
    value: Range<usize>,
    /// Comments and discarded forms.
    before_value: Vec<&'a str>,
    in_value: Vec<&'a str>,
}
impl Entry<'_> {
    fn is_at(&self, key: &str) -> bool {
        self.key.key() == Some(key)
    }
}

fn places(text: &str) -> Option<Places<'_>> {
    let mut reader = Reader::of(text);
    reader.skip()?;
    if !reader.take("{") {
        return None;
    }
    let mut entries = Vec::new();
    loop {
        reader.skip()?;
        let start = text.len() - reader.rest.len();
        if reader.rest.starts_with('}') {
            return Some(Places { entries, end: start });
        }
        reader.remarks.clear();
        let key = reader.form(1)?;
        reader.skip()?;
        let before_value = std::mem::take(&mut reader.remarks);
        let begins = text.len() - reader.rest.len();
        reader.form(1)?;
        let value = begins..text.len() - reader.rest.len();
        entries.push(Entry { key, start, value, before_value, in_value: std::mem::take(&mut reader.remarks) });
    }
}

/// Where a new entry goes, and as what: last, on a line of its own as the others are.
fn added(text: &str, entries: &[Entry<'_>], end: usize, entry: &str) -> (Range<usize>, String) {
    let line = |at: usize| text[..at].rfind('\n').map_or(0, |i| i + 1);
    let indent = |at: usize| Some(&text[line(at)..at]).filter(|t| line(at) > 0 && t.trim().is_empty());
    let line_end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let blanks = entries.iter().find_map(|e| indent(e.start)).unwrap_or(" ");
    if entries.is_empty() && indent(end).is_none() {
        (end..end, entry.to_owned())
    } else if indent(end).is_some() {
        // the bracket stands alone; before it there may be a comment
        (line(end)..line(end), format!("{blanks}{entry}{line_end}"))
    } else {
        (end..end, format!("{line_end}{blanks}{entry}"))
    }
}

/// With the end of the line before, if nothing else stands on its first line; the blank before it, if anything does.
fn whole_lines(text: &str, entry: Range<usize>) -> Range<usize> {
    let before = text[..entry.start].trim_end_matches([' ', '\t', ',']);
    let before = before.strip_suffix("\r\n").or_else(|| before.strip_suffix('\n')).unwrap_or(before);
    // what follows a comment would become part of it
    let after = &text[entry.end..];
    let is_free = after.trim_start_matches([' ', '\t', ',']).starts_with(['\r', '\n']);
    if is_free { before.len()..entry.end } else { entry }
}

/// Text nodes of a hiccup title, in display order. Maps (attributes) are one opaque form.
pub(crate) fn heading(text: &str) -> Option<Vec<Range<usize>>> {
    fn visit(r: &mut Reader, len: usize, depth: usize, spans: &mut Vec<Range<usize>>) -> Option<()> {
        if r.take("[") {
            loop {
                r.skip_at(depth + 1)?;
                if r.take("]") {
                    break;
                }
                visit(r, len, depth + 1, spans)?;
            }
        } else {
            let start = len - r.rest.len();
            if matches!(r.form(depth)?, Edn::Text(_)) {
                spans.push(start..len - r.rest.len());
            }
        }
        Some(())
    }
    let mut spans = Vec::new();
    visit(&mut Reader::of(text), text.len(), 0, &mut spans)?;
    Some(spans)
}

struct Reader<'a> {
    rest: &'a str,
    /// The comments and discarded forms it went past.
    remarks: Vec<&'a str>,
}

const DEEPEST: usize = 200;

impl<'a> Reader<'a> {
    fn of(text: &'a str) -> Self {
        Reader { rest: text, remarks: Vec::new() }
    }

    fn take(&mut self, start: &str) -> bool {
        let rest = self.rest.strip_prefix(start);
        self.rest = rest.unwrap_or(self.rest);
        rest.is_some()
    }

    /// Goes past blanks, commas, comments and discarded forms.
    fn skip(&mut self) -> Option<()> {
        self.skip_at(0)
    }

    /// What is discarded counts to the depth: else a file could nest it without end.
    fn skip_at(&mut self, depth: usize) -> Option<()> {
        if depth > DEEPEST {
            return None;
        }
        loop {
            self.rest = self.rest.trim_start_matches(|c: char| c.is_whitespace() || c == ',' || c == '\u{feff}');
            let (all, known) = (self.rest, self.remarks.len());
            if self.rest.starts_with(';') {
                let (remark, rest) = self.rest.split_once('\n').unwrap_or((self.rest, ""));
                self.remarks.push(remark.trim_end());
                self.rest = rest;
            } else if self.take("#_") {
                self.skip_at(depth + 1)?;
                self.form(depth + 1)?;
                self.remarks.truncate(known);
                self.remarks.push(&all[..all.len() - self.rest.len()]);
            } else {
                return Some(());
            }
        }
    }

    fn form(&mut self, depth: usize) -> Option<Edn> {
        if depth > DEEPEST {
            return None;
        }
        if self.take("#{") {
            return self.until('}', depth).map(Edn::Row);
        }
        match self.rest.chars().next()? {
            '{' => {
                self.take("{");
                let mut all = self.until('}', depth)?.into_iter();
                let mut entries = Vec::new();
                while let Some(key) = all.next() {
                    entries.push((key, all.next()?));
                }
                Some(Edn::Map(entries))
            }
            '[' => {
                self.take("[");
                self.until(']', depth).map(Edn::Row)
            }
            '(' => {
                self.take("(");
                self.until(')', depth).map(Edn::Row)
            }
            '"' => self.text(),
            '#' => {
                self.word(); // a tag: what it stands before counts
                self.skip_at(depth + 1)?;
                self.form(depth + 1)
            }
            // no more than what it stands before, as Clojure reads it
            '\'' => {
                self.take("'");
                self.skip_at(depth + 1)?;
                self.form(depth + 1)
            }
            // a character: whatever it is, it begins nothing
            '\\' => {
                let first = self.rest[1..].chars().next().filter(|c| !c.is_whitespace())?.len_utf8();
                let (_, behind) = self.rest.split_at(1 + first);
                let more = behind.find(|c: char| !c.is_alphanumeric()).unwrap_or(behind.len());
                let (word, rest) = self.rest.split_at(1 + first + more);
                self.rest = rest;
                Some(Edn::Word(word.to_owned()))
            }
            '}' | ']' | ')' => None,
            ':' => Some(Edn::Key(self.word()[1..].to_owned())),
            _ => Some(Edn::Word(self.word())),
        }
    }

    fn until(&mut self, end: char, depth: usize) -> Option<Vec<Edn>> {
        let mut found = Vec::new();
        loop {
            self.skip_at(depth + 1)?;
            if self.rest.starts_with(end) {
                self.rest = &self.rest[1..];
                return Some(found);
            }
            found.push(self.form(depth + 1)?);
        }
    }

    fn word(&mut self) -> String {
        let ends = |(i, c): (usize, char)| i > 0 && (c.is_whitespace() || ",;\"(){}[]".contains(c));
        let len = self.rest.char_indices().find(|&at| ends(at)).map_or(self.rest.len(), |(i, _)| i);
        let word = self.rest[..len].to_owned();
        self.rest = &self.rest[len..];
        word
    }

    fn text(&mut self) -> Option<Edn> {
        let mut text = String::new();
        let mut signs = self.rest[1..].char_indices();
        loop {
            match signs.next()? {
                (i, '"') => {
                    self.rest = &self.rest[i + 2..];
                    return Some(Edn::Text(text));
                }
                (_, '\\') => text.push(match signs.next()?.1 {
                    'n' => '\n',
                    't' => '\t',
                    'r' => '\r',
                    'b' => '\u{8}',
                    'f' => '\u{c}',
                    'u' => {
                        let code: String = (0..4).map_while(|_| signs.next()).map(|(_, c)| c).collect();
                        char::from_u32(u32::from_str_radix(&code, 16).ok().filter(|_| code.len() == 4)?)?
                    }
                    same @ ('"' | '\\') => same,
                    _ => return None, // none that there is
                }),
                (_, c) => text.push(c),
            }
        }
    }
}
