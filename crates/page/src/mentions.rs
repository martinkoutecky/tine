//! Where a text says the name of a page without linking to it (chapter 04: unlinked references).
use crate::alike::Folded;
use crate::card::said_by;
use crate::{
    Day, Directory, Kind, Mark, MarkKind, PropertyName, Settings, SlotKind, fold, is_address, link_to, links_in,
    links_in_values, meaning, name_key, paint, queries, slots,
};
use rules::Block;
use std::collections::BTreeSet;
use std::ops::Range;

/// One place where the page is named, in bytes of the block's text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mention {
    pub part: Range<usize>,
    /// Brackets round it make a link there and change nothing else.
    pub can_link: bool,
}

/// All names of a page, as they are sought in texts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named {
    /// Folded, the longest first.
    sought: Vec<String>,
    keys: BTreeSet<String>,
    days: BTreeSet<Day>,
}

impl Named {
    pub fn of(name: &str, directory: &Directory, settings: &Settings) -> Self {
        let mut names = directory.names_of(name);
        // another name of it that has a file of its own leads to that, so it says another page
        let page = directory.page_named(name);
        names.retain(|other| directory.page_named(other) == page);
        let keys = names.iter().map(|n| name_key(n)).collect();
        let days: BTreeSet<Day> = names.iter().filter_map(|n| Day::named(n, &settings.day_title)).collect();
        names.extend(days.iter().flat_map(|day| day.spellings(&settings.day_title)));
        let folded = names.iter().filter_map(|n| String::from_utf8(fold(n.trim(), settings.accents_count)).ok());
        let mut sought: Vec<String> = folded.filter(|n| !n.is_empty()).collect();
        sought.sort_by(|a, b| b.len().cmp(&a.len()).then(a.cmp(b)));
        sought.dedup();
        Named { sought, keys, days }
    }

    /// A text that names the page holds one of these, when it is folded (`fold`).
    pub fn sought(&self) -> &[String] {
        &self.sought
    }

    /// Would a link with these words lead to the page?
    fn is_meant(&self, words: &str, settings: &Settings) -> bool {
        self.keys.contains(&name_key(words))
            || !self.days.is_empty()
                && Day::named(words, &settings.day_title).is_some_and(|day| self.days.contains(&day))
    }

    pub fn is_in(&self, block: &Block, kind: Kind, settings: &Settings) -> bool {
        !self.places(block, kind, settings).is_empty()
    }

    pub fn in_block(&self, block: &Block, kind: Kind, settings: &Settings) -> Vec<Mention> {
        let places = self.places(block, kind, settings);
        let links = self.links(block, kind, settings, &places);
        places.into_iter().map(|part| Mention { can_link: links.contains(&part), part }).collect()
    }

    /// In order; of two that overlap the longer one that begins first. What a user never sees, and what leads somewhere already,
    /// says no name; nor does a part of a word.
    fn places(&self, block: &Block, kind: Kind, settings: &Settings) -> Vec<Range<usize>> {
        let text = block.text();
        let folded = Folded::of(text, settings.accents_count);
        let all = self.sought.iter().flat_map(|name| folded.places(name));
        let may_be =
            |part: &Range<usize>| is_whole(text, part, |_| true) && self.is_meant(&text[part.clone()], settings);
        let mut found: Vec<Range<usize>> = all.filter(may_be).collect();
        if found.is_empty() {
            return vec![]; // most blocks need not be read
        }
        let mut marks = paint(block, kind);
        marks.extend(links_in_values(block, kind, &settings.properties));
        let taken = taken(block, kind, settings, &marks);
        let is_sign = |at| marks.iter().any(|m| m.kind == MarkKind::Sign && (m.from..m.to).contains(&at));
        found.retain(|part| is_whole(text, part, is_sign) && !taken.iter().any(|t| meet(t, part)));
        found.sort_by_key(|part| (part.start, std::cmp::Reverse(part.end)));
        let mut end = 0;
        found.retain(|part| {
            let is_free = part.start >= end;
            end = if is_free { part.end } else { end };
            is_free
        });
        found
    }

    /// Those in whose place a link would stand, and all else would read as before. Nobody lists where that is not so (code,
    /// formulas, tags of HTML, other brackets): the text is read with the brackets in it, and that says it.
    fn links(&self, block: &Block, kind: Kind, settings: &Settings, places: &[Range<usize>]) -> Vec<Range<usize>> {
        let mut left = places.to_vec();
        left.retain(|part| !is_for_others(block, kind, part));
        // one that is no link or spoils something leaves, and the others are tried without it
        while !left.is_empty() {
            let (before, after) =
                (Read::of(block, kind, settings, &left, false), Read::of(block, kind, settings, &left, true));
            let gone = before.things.iter().filter(|thing| !after.things.contains(thing));
            let come = after.things.iter().filter(|thing| !before.things.contains(thing));
            let changed: Vec<&Range<usize>> = gone.chain(come).map(|(part, _)| part).collect();
            let is_link = |part: &Range<usize>| {
                let names = after.links.iter().filter(|(at, _)| at == part);
                names.into_iter().any(|(_, name)| self.is_meant(name, settings))
            };
            let all = left.len();
            left.retain(|part| is_link(part) && !changed.iter().any(|c| meet(c, part)));
            if left.len() == all {
                return if changed.is_empty() && before.itself == after.itself { left } else { vec![] };
            }
        }
        left
    }
}

fn meet(a: &Range<usize>, b: &Range<usize>) -> bool {
    a.start < b.end && b.start < a.end
}

/// What a reader makes of a text, to be compared with the same text in which some parts stand in brackets.
struct Read {
    /// All that lies in none of these parts, by its place in the text without the brackets.
    things: Vec<(Range<usize>, Thing)>,
    links: Vec<(Range<usize>, String)>,
    /// What the block says of itself: the name of a template or of its page, its `id::`.
    itself: (crate::card::Said, Option<String>),
}

#[derive(PartialEq)]
enum Thing {
    Mark(MarkKind),
    Slot(SlotKind),
}

impl Read {
    fn of(block: &Block, kind: Kind, settings: &Settings, parts: &[Range<usize>], in_brackets: bool) -> Self {
        let mut text = block.text().to_owned();
        for part in parts.iter().rev().filter(|_| in_brackets) {
            text.replace_range(part.clone(), &link_to(&block.text()[part.clone()]));
        }
        let block = &block.saying(text);
        // the brackets before and behind each part take no place
        let signs = parts.iter().flat_map(|part| [part.start, part.end]).enumerate().map(|(i, at)| at + 2 * i);
        let signs: Vec<usize> = if in_brackets { signs.collect() } else { vec![] };
        let was = |at: usize| at - signs.iter().map(|sign| at.saturating_sub(*sign).min(2)).sum::<usize>();
        let mut marks = paint(block, kind);
        marks.extend(links_in_values(block, kind, &settings.properties));
        let marks = marks.into_iter().map(|m| (was(m.from)..was(m.to), Thing::Mark(m.kind)));
        let slots = slots(block, kind).into_iter().map(|s| (was(s.from)..was(s.to), Thing::Slot(s.what)));
        let is_in_part = |at: &Range<usize>| parts.iter().any(|part| part.start <= at.start && at.end <= part.end);
        let links = links_in(block, kind, &settings.properties).into_iter().filter(|link| link.how.is_link());
        let title = meaning(block, kind).value(&PropertyName::TITLE).map(str::to_owned);
        Read {
            things: marks.chain(slots).filter(|(at, _)| !is_in_part(at)).collect(),
            links: links.map(|link| (was(link.at.start)..was(link.at.end), link.name)).collect(),
            itself: (said_by(block, kind), title),
        }
    }
}

/// Tine would read a link there, but to other programs the brackets would spoil something: in front matter they make a list, and
/// an address or a tag of HTML is no text.
fn is_for_others(block: &Block, kind: Kind, part: &Range<usize>) -> bool {
    let text = block.text();
    let ends = |c: char| c.is_whitespace() || "<>()[]\"'".contains(c);
    let from = text[..part.start].rfind(ends).map_or(0, |at| at + text[at..].chars().next().map_or(1, char::len_utf8));
    let to = text[part.end..].find(ends).map_or(text.len(), |at| part.end + at);
    let word = &text[from..to];
    let is_host = word.get(..4).is_some_and(|www| www.eq_ignore_ascii_case("www."));
    let tag = text[..part.start]
        .rfind(['<', '>'])
        .filter(|at| text[*at..].starts_with('<') && text[part.end..].contains('>'));
    let is_tag = tag.is_some_and(|at| text[at + 1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '/'));
    is_tag
        || is_host
        || is_address(word)
        || meaning(block, kind).front_matter(text).is_some_and(|front| meet(front, part))
}

/// What is hidden, and what leads somewhere.
fn taken(block: &Block, kind: Kind, settings: &Settings, marks: &[Mark]) -> Vec<Range<usize>> {
    let mut taken = meaning(block, kind).hidden(block.text());
    taken.extend(links_in(block, kind, &settings.properties).into_iter().map(|link| link.at));
    taken.extend(queries(block, kind).into_iter().map(|query| query.part));
    let leads = |m: &&Mark| {
        use MarkKind::{Address, BlockLink, Footnote, PageLink, PropertyName, State, Tag};
        matches!(
            m.kind,
            PageLink(_)
                | BlockLink(_)
                | Tag(_)
                | Address(_)
                | State(_)
                | PropertyName
                | Footnote
                | MarkKind::Date { .. }
        )
    };
    taken.extend(marks.iter().filter(leads).map(|m| m.from..m.to));
    let shown = slots(block, kind).into_iter().filter(|s| !matches!(s.what, SlotKind::Formula { .. }));
    taken.extend(shown.map(|s| s.from..s.to));
    taken
}

/// No letter, digit or `_` goes on beside it, but in a script that writes no blanks between words. A `_` that is a sign of the
/// markup (`is_sign`) is none of the word.
fn is_whole(text: &str, part: &Range<usize>, is_sign: impl Fn(usize) -> bool) -> bool {
    let word = &text[part.clone()];
    let goes_on = |beside: Option<char>, end: Option<char>, at: usize| {
        let is_of_word = |c: char| (c.is_alphanumeric() || c == '_' && !is_sign(at)) && !has_no_blanks(c);
        beside.is_some_and(is_of_word) && !end.is_some_and(has_no_blanks)
    };
    !part.is_empty()
        && !goes_on(text[..part.start].chars().next_back(), word.chars().next(), part.start.saturating_sub(1))
        && !goes_on(text[part.end..].chars().next(), word.chars().next_back(), part.end)
}

/// Chinese, Japanese, and the scripts of Thailand, Laos, Burma and Cambodia.
fn has_no_blanks(c: char) -> bool {
    matches!(c, '\u{0e00}'..='\u{0eff}' | '\u{1000}'..='\u{109f}' | '\u{1780}'..='\u{17ff}' | '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{3ffff}')
}
