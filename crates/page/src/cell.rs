//! One field of a block or a page, for whoever shows it in a cell and changes it there (chapter 09; design/24, TB2).
use crate::links::{names_at, other_name, plain_name};
use crate::meaning::{Property, between, meaning, print, whole_lines};
use crate::names::{name_key, tag_to};
use crate::patch::{Patch, set_property};
use crate::{DateKind, Field, How, Kind, Meaning, Print, PropertyLinks, PropertyName, lines_of_page, links_in};
use rules::{Block, Page};
use serde::{Deserialize, Serialize};
use std::ops::Range;
use ts_rs::TS;

/// What stands in the field, as one writes it there; a cell shows it without brackets, and cut when it is long.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct InCell {
    pub text: String,
    /// Of every line and sign in which the field stands, also of those that don't count: whoever changes it replaces them all.
    pub was: Print,
}

impl Field {
    /// It is something that a user can say of a block or a page, not what somebody else works out or keeps.
    pub fn is_writable(&self, of_page: bool) -> bool {
        match self {
            Field::Due | Field::Page | Field::Formula(_) => false,
            Field::Property(name) => !name.is_bookkeeping() && !name.as_page().starts_with("tine."),
            Field::Tags => true,
            Field::Title | Field::State | Field::Priority | Field::Scheduled | Field::Deadline => !of_page,
        }
    }
}

/// `None`: nobody can write there.
pub fn written(block: &Block, kind: Kind, field: &Field, properties: &PropertyLinks) -> Option<InCell> {
    if !field.is_writable(false) {
        return None;
    }
    let (text, said) = (block.text(), meaning(block, kind));
    let date = |which: DateKind| said.dates.iter().filter(|d| d.name == which.as_property()).collect::<Vec<_>>();
    let of_dates = |all: Vec<&Property>| {
        let words = all.first().and_then(|d| Some(text[d.parts_of_date(text)?.1].trim_matches(['<', '>']).to_owned()));
        written_as(words.unwrap_or_default(), all.iter().map(|d| &text[d.line.clone()]))
    };
    Some(match field {
        Field::Title => {
            let words = words_of(text, &beside_words(&said, text, |_| false));
            written_as(words.trim().to_owned(), [&*words])
        }
        Field::State => {
            let word = said.state.as_ref().map_or("", |(_, part)| &text[part.clone()]);
            written_as(word.to_owned(), [word])
        }
        Field::Priority => {
            let sign = said.priority.clone().map_or("", |part| &text[part]);
            written_as(sign.trim_matches(['[', '#', ']']).to_owned(), [sign])
        }
        Field::Scheduled => of_dates(date(DateKind::Scheduled)),
        Field::Deadline => of_dates(date(DateKind::Deadline)),
        Field::Tags => {
            let (names, signs) = tags(block, kind, properties);
            let lines =
                lines_of(&said.properties, &PropertyName::TAGS).map(|p| &text[p.line.clone()]).collect::<Vec<_>>();
            written_as(as_list(&names), signs.into_iter().map(|part| &text[part]).chain(lines))
        }
        Field::Property(name) => of_property(&said.properties, name),
        Field::Due | Field::Page | Field::Formula(_) => return None,
    })
}

/// The same of a page.
pub fn written_of_page(page: &Page, field: &Field) -> Option<InCell> {
    let name = match field {
        Field::Tags => &PropertyName::TAGS,
        Field::Property(name) if field.is_writable(true) => name,
        _ => return None,
    };
    Some(of_property(&lines_of_page(page), name))
}

/// How the name is spelled is no change of the value: what one writes in the cell stays right when the column is renamed.
fn of_property(all: &[Property], name: &PropertyName) -> InCell {
    let value = lines_of(all, name).last().map_or("", |p| p.value.trim());
    written_as(value.to_owned(), lines_of(all, name).map(|p| &*p.value))
}

/// Does a line of the block say this, also an empty one? `row`: the place of the block; 0: it is the page that says it.
pub fn has_property(page: &Page, row: usize, name: &PropertyName) -> bool {
    meaning(&page.row()[row], page.kind()).properties.iter().any(|p| p.name == *name)
}

/// Every line of this property gets the other name, and its value keeps its letters. `None`: the file would say something else
/// then, or the block has the other one too.
pub fn rename_property(page: &Page, row: usize, old: &PropertyName, new: &PropertyName) -> Option<Vec<Patch>> {
    let (text, kind) = (page.row()[row].text(), page.kind());
    let lines = meaning(&page.row()[row], kind).properties;
    let part = |p: &Property| {
        let line = &text[p.line.clone()];
        let name = line.trim_start();
        let name = name.strip_prefix("#+").or(name.strip_prefix(':').filter(|_| kind == Kind::Org)).unwrap_or(name);
        let from = p.line.start + line.len() - name.len();
        let part = from..from + p.spelled.len();
        (text.get(part.clone()).map(PropertyName::of).as_ref() == Some(old)).then_some(part)
    };
    let patch = |p| Some(Patch { part: part(p)?, text: new.as_page().to_owned() });
    let patches = lines.iter().filter(|p| p.name == *old).map(patch).collect::<Option<Vec<_>>>()?;
    let mut renamed = text.to_owned();
    patches.iter().rev().for_each(|p| renamed.replace_range(p.part.clone(), &p.text));
    let now = meaning(&page.row()[row].saying(renamed), kind).properties;
    let said = |p: &Property| (if p.name == *old { new.clone() } else { p.name.clone() }, p.value.clone());
    let is_as_wanted = now.iter().map(said).eq(lines.iter().map(said));
    (is_as_wanted && !lines.iter().any(|p| p.name == *new)).then_some(patches)
}
fn lines_of<'a>(all: &'a [Property], name: &'a PropertyName) -> impl Iterator<Item = &'a Property> {
    all.iter().filter(move |p| p.name == *name)
}
fn written_as<'a>(text: String, parts: impl IntoIterator<Item = &'a str>) -> InCell {
    InCell { text, was: print(parts.into_iter().flat_map(|part| [part.as_bytes(), b"\0"])) }
}

/// What of a text is not the block's own words, as another field shows it or nobody does; in order, without touching.
/// `is_typed`: this part was just written among the words, so it is seen there.
pub fn beside_words(said: &Meaning, text: &str, is_typed: impl Fn(Range<usize>) -> bool) -> Vec<Range<usize>> {
    let with_blank = |part: &Range<usize>| part.start..part.end + usize::from(text[part.end..].starts_with(' '));
    // it is the name that makes a line a property
    let name =
        |line: &Range<usize>| line.start..text[line.clone()].find("::").map_or(line.end, |at| line.start + at + 2);
    let lines = said.properties.iter().map(|p| p.line.clone());
    let (words, lines): (Vec<_>, Vec<_>) = lines.partition(|line| is_typed(name(line)));
    let mut beside = said.hidden(text);
    beside.extend(said.state.iter().map(|(_, part)| with_blank(part)));
    beside.extend(said.priority.iter().map(with_blank));
    beside.extend(said.own_lines(text));
    beside.retain(|part| !is_typed(part.clone()) && !words.iter().any(|line| line.contains(&part.start)));
    beside.extend(whole_lines(text, lines));
    beside.sort_by_key(|part| part.start);
    let mut apart: Vec<Range<usize>> = Vec::with_capacity(beside.len());
    for part in beside.into_iter().filter(|part| !part.is_empty()) {
        match apart.last_mut().filter(|last| part.start <= last.end) {
            Some(last) => last.end = last.end.max(part.end),
            None => apart.push(part),
        }
    }
    apart
}

fn words_of(text: &str, beside: &[Range<usize>]) -> String {
    between(text.len(), beside).into_iter().map(|part| &text[part]).collect()
}

/// Other words, and all that stands beside them stays.
pub fn set_words(block: &Block, kind: Kind, to: &str) -> Vec<Patch> {
    let (text, said) = (block.text(), meaning(block, kind));
    let mut parts = between(text.len(), &beside_words(&said, text, |_| false)).into_iter();
    let old = parts.next();
    let first = old.filter(|part| !text[part.clone()].starts_with('\n') || text[..part.start].is_empty());
    let others = parts.map(|part| Patch { part, text: String::new() });
    match first {
        Some(part) => {
            // a line end behind them belongs to what follows
            let end = part.start + text[part.clone()].trim_end_matches('\n').len();
            [Patch { part: part.start..end, text: to.to_owned() }].into_iter().chain(others).collect()
        }
        None => {
            let at = said.words_from(text);
            let before = if at > 0 && !text[..at].ends_with([' ', '\n']) { " " } else { "" };
            let behind = if text[at..].is_empty() || text[at..].starts_with('\n') { "" } else { "\n" };
            let new = Patch { part: at..at, text: format!("{before}{to}{behind}") };
            let old = between(text.len(), &beside_words(&said, text, |_| false));
            let old = old.into_iter().map(|part| Patch { part, text: String::new() });
            [new].into_iter().chain(old).filter(|p| !p.part.is_empty() || !p.text.is_empty()).collect()
        }
    }
}

/// The pages a block is tagged with, each once.
pub fn tags_of(block: &Block, kind: Kind, properties: &PropertyLinks) -> Vec<String> {
    tags(block, kind, properties).0
}

/// `#x`, and what the `tags` name; each once. And where the first stand.
fn tags(block: &Block, kind: Kind, properties: &PropertyLinks) -> (Vec<String>, Vec<Range<usize>>) {
    let text = block.text();
    let mut names: Vec<String> = Vec::new();
    let mut signs = Vec::new();
    if text.contains(['#', ':']) {
        for link in links_in(block, kind, properties).into_iter().filter(|link| link.how == How::Tag) {
            signs.push(link.at);
            names.push(link.name);
        }
    }
    if let Some(value) = meaning(block, kind).value(&PropertyName::TAGS) {
        names.extend(names_at(value).into_iter().map(|part| plain_name(&value[part]).to_owned()));
    }
    let mut known = Vec::new();
    names.retain(|name| {
        let key = name_key(name);
        let is_new = !known.contains(&key);
        known.push(key);
        is_new
    });
    (names, signs)
}

fn as_list(names: &[String]) -> String {
    let has_comma = |name: &str| name.contains([',', '\u{ff0c}']);
    let all: Vec<_> =
        names.iter().map(|name| if has_comma(name) { format!("[[{name}]]") } else { name.clone() }).collect();
    all.join(", ")
}
fn names_of(list: &str) -> Vec<String> {
    names_at(list).into_iter().map(|part| plain_name(&list[part]).to_owned()).collect()
}
/// Do two lists name the same?
pub fn are_same_names(one: &str, other: &str) -> bool {
    let keys = |list: &str| names_of(list).iter().map(|name| name_key(name)).collect::<std::collections::BTreeSet<_>>();
    keys(one) == keys(other)
}

/// The tags of the block are these: those that it has and that are not named go, and new ones come, to its `tags` if it has
/// some, else to the end of the first line of its words, else to new `tags`. `None`: one that goes stands inside the text, and what is left would say
/// something else (S154).
pub fn set_tags(block: &Block, kind: Kind, to: &str, properties: &PropertyLinks) -> Option<Vec<Patch>> {
    let (text, said) = (block.text(), meaning(block, kind));
    let (now, signs) = tags(block, kind, properties);
    let wanted = names_of(to);
    let is_in = |all: &[String], name: &str| all.iter().any(|one| name_key(one) == name_key(name));
    let mut comes: Vec<&String> = wanted.iter().filter(|name| !is_in(&now, name)).collect();
    comes.dedup_by_key(|name| name_key(name));
    let goes: Vec<&String> = now.iter().filter(|name| !is_in(&wanted, name)).collect();
    let mut patches = Vec::new();
    // the signs with their brackets, as they stand in the text
    let whole = |at: &Range<usize>| -> Option<Range<usize>> {
        let has_brackets = text[..at.start].ends_with("#[[") && text[at.end..].starts_with("]]");
        let part = if has_brackets { at.start - 3..at.end + 2 } else { at.start.checked_sub(1)?..at.end };
        text[part.clone()].starts_with('#').then_some(part)
    };
    let links = links_in(block, kind, properties);
    for link in
        links.iter().filter(|link| link.how == How::Tag && goes.iter().any(|g| name_key(g) == name_key(&link.name)))
    {
        let part = whole(&link.at)?;
        let mut end = part.end;
        // behind it only other tags, up to the end of the line
        loop {
            let rest = &text[end..];
            let rest = rest.trim_start_matches(' ');
            let at = text.len() - rest.len();
            if rest.is_empty() || rest.starts_with('\n') {
                break;
            }
            end = signs.iter().filter_map(&whole).find(|sign| sign.start == at)?.end;
        }
        let before = text[..part.start].trim_end_matches(' ').len();
        let is_first = before == 0 || text[..before].ends_with('\n');
        let blank = text[part.end..].len() - text[part.end..].trim_start_matches(' ').len();
        patches.push(if is_first { part.start..part.end + blank } else { before..part.end });
    }
    let mut patches: Vec<Patch> = patches.into_iter().map(|part| Patch { part, text: String::new() }).collect();
    let line = said.value(&PropertyName::TAGS);
    if let Some(value) = line {
        let mut value =
            goes.iter().fold(value.to_owned(), |value, name| other_name(&value, name, None).unwrap_or(value));
        for name in &comes {
            value += if value.is_empty() { "" } else { ", " };
            value += &as_list(std::slice::from_ref(*name));
        }
        let new = Some(&*value).filter(|value| !value.is_empty());
        patches.extend(set_property(block, kind, &PropertyName::TAGS, new));
    } else if let Some(line) = Some(first_of_words(&said, text)).filter(|_| !comes.is_empty()) {
        let Some(line) = line else {
            let names: Vec<String> = comes.into_iter().cloned().collect();
            patches.extend(set_property(block, kind, &PropertyName::TAGS, Some(&as_list(&names))));
            return Some(patches);
        };
        let first = line.start + text[line].trim_end_matches(' ').len();
        let all: String = comes.iter().map(|name| format!(" {}", tag_to(name))).collect();
        patches.push(Patch { part: first..first, text: if first == 0 { all.trim_start().to_owned() } else { all } });
    }
    patches.sort_by_key(|patch| (patch.part.start, patch.part.end));
    Some(patches)
}

/// The first line of its words; it may be an empty one only where the text begins.
fn first_of_words(said: &Meaning, text: &str) -> Option<Range<usize>> {
    let first = text.lines().next().unwrap_or_default();
    if first.trim().is_empty() {
        return Some(0..first.len());
    }
    let mut lines = said.words(text, 0).into_iter().flat_map(|part| {
        crate::lines::lines_of(&text[part.clone()]).map(move |l| part.start + l.start..part.start + l.end)
    });
    lines.find(|line| !text[line.clone()].trim().is_empty())
}
