//! Where a query stands in a block's text (chapter 08).
use crate::edn::{self, Edn};
use crate::paint::{LONGEST, paint};
use crate::{Kind, Looks, MarkKind, Patch, View};
use rules::{Block, BlockId, Stamp};
use serde::{Deserialize, Serialize};
use std::ops::Range;
use ts_rs::TS;

/// In what a query is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Language {
    /// Its simple language, or a map with a query in it.
    Logseq,
    /// Tine's own, `@block and task = 'TODO'`.
    Tine,
    /// Nothing is written: asked for is what stands directly under the block in which it is asked (09).
    Under,
}

impl Language {
    /// Where the map begins that says how the query is to look, or all of it. `#{…}` is a choice of words and no map.
    pub fn options(self, text: &str) -> Option<usize> {
        let (mut quote, mut escaped, mut before) = (None, false, ' ');
        for (at, c) in text.char_indices() {
            match (quote, c) {
                _ if std::mem::take(&mut escaped) => {}
                (Some(_), '\\') if self == Language::Logseq => escaped = true,
                (Some(open), c) if c == open => quote = None,
                (Some(_), _) => {}
                (None, '"') => quote = Some('"'),
                (None, '\'') if self == Language::Tine => quote = Some('\''),
                (None, '{') if before != '#' => return Some(at),
                _ => {}
            }
            before = c;
        }
        None
    }
}

/// A query as it is written in a block.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct QueryText {
    /// All of it, in bytes: `{{query …}}`, or the lines from `#+BEGIN_QUERY` to `#+END_QUERY`.
    pub part: Range<usize>,
    pub language: Language,
    /// What `Query::read` reads.
    pub text: String,
    pub title: Option<String>,
    /// It is to be folded at first.
    pub collapsed: bool,
    /// What the block's properties say of how the answer looks.
    pub looks: Looks,
    /// It speaks of the page in view, so on another page it is another question.
    pub asks_here: bool,
    /// Nobody has written yet what is to be found.
    pub asks_nothing: bool,
}

impl QueryText {
    /// Change the question, keeping its surroundings (including the spaces just inside the braces).
    /// The range is that of the block, before conversion to screen positions.
    pub fn changed(&self, block: &Block, language: Language, text: &str) -> Option<Patch> {
        let old = block.text().get(self.part.clone())?;
        let (name, _) = MACROS.into_iter().find(|(_, l)| *l == self.language)?;
        let inside = old.strip_prefix("{{")?.strip_prefix(name)?.strip_suffix("}}")?;
        let start = inside.len() - inside.trim_start().len();
        let (name, _) = MACROS.into_iter().find(|(_, l)| *l == language)?;
        let gap = if start == 0 && !text.is_empty() { " " } else { &inside[..start] };
        let tail = inside[start..].strip_prefix(&self.text)?;
        let new = format!("{{{{{name}{gap}{text}{tail}}}}}");
        let check = in_braces(&new, 0)?;
        if check.part.end != new.len() || check.text != text.trim() || old == new {
            return None;
        }
        let mut patch = where_they_differ(self.part.start, old, &new);
        // Replace needs one of the block's letters to stand on, also when only adding.
        if patch.part.is_empty() {
            let next = block.text()[patch.part.start..].chars().next()?;
            patch.part.end += next.len_utf8();
            patch.text.push(next);
        }
        Some(patch)
    }

    /// Of a text that is nothing but a query, with the signs round it or in this language without them.
    pub fn alone(text: &str, language: Language) -> Self {
        let text = text.trim();
        let written = next(text, 0).filter(|query| query.part == (0..text.len()));
        written.unwrap_or_else(|| read(0..text.len(), language, text))
    }
}

/// What is under a block that is to show it as a table (09), asked for as a query is. `None`: it stays an outline, or the block
/// has a query of its own, and the look is that one's.
pub fn table_of_children(block: &Block, kind: Kind) -> Option<QueryText> {
    if !block.whole_text().contains("view") || !queries(block, kind).is_empty() {
        return None;
    }
    let looks = Looks::read(block, kind, true);
    (looks.blocks.view == Some(View::Table))
        .then(|| QueryText { looks, ..read(0..0, Language::Under, "") })
        .map(|query| QueryText { asks_nothing: false, ..query })
}

/// Does the block show what is under it as a grid (09)? Also one with a query: that is not asked then, and its text stays.
pub fn is_grid(block: &Block, kind: Kind) -> bool {
    block.whole_text().contains("grid") && Looks::read(block, kind, true).blocks.view == Some(View::Grid)
}

/// More in one block stay as they are written.
const MOST: usize = 20;
const MACROS: [(&str, Language); 2] = [("query", Language::Logseq), ("tine-query", Language::Tine)];
const BEGIN: &str = "#+begin_query";
const END: &str = "#+end_query";

/// In order; none lies in another, and none in code.
pub fn queries(block: &Block, kind: Kind) -> Vec<QueryText> {
    let text = block.text();
    if text.len() > LONGEST || !may_hold(text) {
        return vec![];
    }
    let marks = paint(block, kind);
    // Literal bodies and lines omitted from display (including comments and exports) cannot ask questions.
    let is_literal = |at: usize| {
        let holds = |m: &crate::Mark| {
            matches!(m.kind, MarkKind::Code | MarkKind::CodeBlock | MarkKind::Fence) && (m.from..m.to).contains(&at)
        };
        marks.iter().any(holds)
    };
    let (mut found, mut at) = (Vec::new(), 0);
    // those in code are looked at too, but not without end
    for _ in 0..10 * MOST {
        let Some(query) = next(text, at).filter(|_| found.len() < MOST) else { break };
        at = query.part.end;
        if !is_literal(query.part.start) {
            found.push(query);
        }
    }
    if !found.is_empty() {
        let looks = Looks::of(block, kind);
        found.iter_mut().for_each(|query| query.looks = looks.clone());
    }
    found
}

/// The same of a text that stands in no block.
pub fn queries_in(text: &str, kind: Kind) -> Vec<QueryText> {
    let none = Stamp::new(0, 0);
    queries(&Block::new(BlockId(none), 0, text.to_owned(), none), kind)
}

/// The first query of the block gets this title, or none if it is empty; all else of it stays as it is written. `None`: it has it
/// already, or its map can't be read.
pub fn set_query_title(block: &Block, kind: Kind, title: &str) -> Option<Patch> {
    let title = title.split_whitespace().collect::<Vec<_>>().join(" "); // a macro stands on one line
    let query = queries(block, kind).into_iter().next()?;
    if query.text.is_empty() || query.title.as_deref().unwrap_or("") == title {
        return None;
    }
    let from = query.part.start + block.text()[query.part.clone()].rfind(&query.text)?;
    let text = with_title(&query, &title)?;
    Some(where_they_differ(from, &query.text, &text))
}

/// All that both have in common stays, so that a long query takes no more letters than a short one.
fn where_they_differ(from: usize, old: &str, new: &str) -> Patch {
    let same = |(a, b): &(char, char)| a == b;
    let begin: usize = old.chars().zip(new.chars()).take_while(same).map(|(c, _)| c.len_utf8()).sum();
    let (old, new) = (&old[begin..], &new[begin..]);
    let end: usize = old.chars().rev().zip(new.chars().rev()).take_while(same).map(|(c, _)| c.len_utf8()).sum();
    let from = from + begin;
    Patch { part: from..from + old.len() - end, text: new[..new.len() - end].to_owned() }
}

fn with_title(query: &QueryText, title: &str) -> Option<String> {
    let text = &query.text;
    let new = edn::quoted(title);
    let Some(at) = query.language.options(text) else { return Some(format!("{text} {{:title {new}}}")) };
    let (asked, map) = text.split_at(at);
    let Edn::Map(_) = edn::read(map)? else { return None };
    if title.is_empty() {
        let map = edn::with(map, "title", None)?;
        let is_empty = edn::read(&map)? == Edn::Map(vec![]);
        return Some(if is_empty { asked.trim_end().to_owned() } else { format!("{asked}{map}") });
    }
    let Some(old) = edn::value(map, "title") else {
        let rest = &map[1..];
        let blank = match rest {
            _ if rest.starts_with(|c: char| c.is_whitespace() || c == '}') => "",
            _ if rest.contains('\n') => "\n ",
            _ => " ",
        };
        return Some(format!("{asked}{{:title {new}{blank}{rest}"));
    };
    let new = if old.starts_with('[') {
        let spans = edn::heading(old)?;
        let mut heading = old.to_owned();
        if spans.is_empty() {
            heading.insert_str(old.len() - 1, &format!(" {new}"));
        }
        for (i, span) in spans.into_iter().enumerate().rev() {
            heading.replace_range(span, if i == 0 { &new } else { "\"\"" });
        }
        heading
    } else {
        new
    };
    Some(format!("{asked}{}", edn::with(map, "title", Some(&new))?))
}

fn may_hold(text: &str) -> bool {
    text.contains("{{") && text.contains("query") || text.lines().any(|line| begins(line, BEGIN))
}

fn begins(line: &str, sign: &str) -> bool {
    line.trim_start().get(..sign.len()).is_some_and(|word| word.eq_ignore_ascii_case(sign))
}

/// The first one that begins at this place or behind it.
fn next(text: &str, from: usize) -> Option<QueryText> {
    let last = text.rfind("}}").unwrap_or(0); // behind it none can be whole
    let mut begins = text[from..].match_indices("{{").map(|(at, _)| from + at).take_while(|at| *at < last);
    let in_braces = begins.find_map(|at| in_braces(text, at));
    let end = in_braces.as_ref().map_or(text.len(), |query| query.part.start);
    in_lines(text, from, end).or(in_braces)
}

fn in_braces(text: &str, from: usize) -> Option<QueryText> {
    let inside = &text[from + 2..];
    let (name, language) = MACROS.into_iter().find(|(name, _)| {
        inside.starts_with(name) && inside[name.len()..].starts_with(|c: char| c.is_whitespace() || c == '}')
    })?;
    let begin = from + 2 + name.len();
    let len = end(&text[begin..], language).or_else(|| text[begin..].find("}}"))?;
    Some(read(from..begin + len + 2, language, &text[begin..begin + len]))
}

/// Where the braces close that opened before this text; those between quotes, and pairs within it, are its own.
/// Tine's own language doubles a quote in a text; the map behind it, in braces, has `\\"` as in Logseq's.
fn end(text: &str, language: Language) -> Option<usize> {
    let (mut depth, mut quote, mut escaped) = (0_usize, None, false);
    for (at, c) in text.char_indices() {
        match (quote, c) {
            _ if std::mem::take(&mut escaped) => {}
            (Some(_), '\\') if language == Language::Logseq || depth > 0 => escaped = true,
            (Some(open), c) if c == open => quote = None,
            (Some(_), _) => {}
            (None, '"') => quote = Some('"'),
            (None, '\'') if language == Language::Tine => quote = Some('\''),
            (None, '{') => depth += 1,
            (None, '}') if depth > 0 => depth -= 1,
            (None, '}') if text[at..].starts_with("}}") => return Some(at),
            _ => {}
        }
    }
    None
}

/// The lines between `#+BEGIN_QUERY` and `#+END_QUERY`, the first of them before `until`.
fn in_lines(text: &str, from: usize, until: usize) -> Option<QueryText> {
    let mut at = from;
    let mut begun: Option<(usize, usize)> = None;
    for line in text[from..].split_inclusive('\n') {
        let (start, next) = (at, at + line.len());
        at = next;
        match begun {
            None if start >= until => return None,
            None if begins(line, BEGIN) => begun = Some((start + line.len() - line.trim_start().len(), next)),
            Some((first, body)) if begins(line, END) => {
                return Some(read(first..start + line.trim_end().len(), Language::Logseq, &text[body..start]));
            }
            _ => {}
        }
    }
    None
}

fn read(part: Range<usize>, language: Language, text: &str) -> QueryText {
    let begin = language.options(text);
    let options = begin.and_then(|map| edn::read(&text[map..]));
    let option = |key: &str| options.as_ref().and_then(|map| map.get(key));
    let title = option("title").map(words).map(|title| title.trim().to_owned()).filter(|title| !title.is_empty());
    let collapsed = option("collapsed?").and_then(Edn::yes).unwrap_or(false);
    let is_blank = text[..begin.unwrap_or(text.len())].trim().is_empty();
    let asks_nothing = is_blank && option("query").is_none() && (begin.is_none() || options.is_some());
    let said = text.to_lowercase();
    let asks_here = said.contains("current page") || said.contains(":current-page") || said.contains(":query-page");
    QueryText {
        part,
        language,
        text: text.trim().to_owned(),
        title,
        collapsed,
        looks: Looks::default(),
        asks_here,
        asks_nothing,
    }
}

/// A title is a text, or `[:h2 "Open tasks"]`.
fn words(title: &Edn) -> String {
    match title {
        Edn::Text(text) => text.clone(),
        Edn::Row(parts) => parts.iter().map(words).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "),
        _ => String::new(),
    }
}
