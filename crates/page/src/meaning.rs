use crate::dates::dates;
use crate::head;
use crate::html::Ground;
use crate::record::{Clock, clocks, open_last};
use crate::{GivenId, Kind, Mark, MarkKind, OwnLine, PropertyName, Quiet, Slot, SlotKind, State, paint, slots, words};
use lsdoc::Thing;
use lsdoc::ast::{self, Span};
use rules::{Block, Page};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::ops::Range;
use std::sync::Arc;
use ts_rs::TS;

/// What the text of one block says (P5). All ranges are bytes of the text; those of lines are without the last line end.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Meaning {
    /// The word at the start of the first line, without the blank behind it.
    pub state: Option<(State, Range<usize>)>,
    /// `[#A]`.
    pub priority: Option<Range<usize>>,
    /// Number of `#` of a heading.
    pub heading: Option<u8>,
    /// Where the text begins behind all of these.
    pub title: usize,
    /// Each line; what one of them says, `value` answers.
    pub(crate) properties: Vec<Property>,
    /// The lines of the properties, where they stand together.
    pub drawers: Vec<Drawer>,
    /// One that has its signs, and among its lines one that says nothing: so for the parser none of them does.
    pub(crate) broken: Vec<Drawer>,
    /// Scheduled, deadline and when it was closed, each with its whole line.
    pub dates: Vec<Property>,
    /// The time records; there should be one, and a line more goes into the last.
    pub records: Vec<Range<usize>>,
    pub clocks: Vec<Clock>,
    pub code: Vec<Code>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Property {
    pub name: PropertyName,
    /// The name as it stands there.
    pub spelled: String,
    pub value: String,
    pub line: Range<usize>,
}

/// How a block looks by its properties, whatever its words are.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub struct BlockLook {
    pub ground: Option<Ground>,
    /// The size of a heading without signs; 0: by its depth.
    pub heading: Option<u8>,
}

/// Lines that say something of a block or a page, with what stands around them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Drawer {
    pub lines: Range<usize>,
    /// `:PROPERTIES:` and `:END:`, which Org needs and Markdown may have, also around some of the lines; each its whole line.
    /// Or both lines `---`.
    pub signs: Vec<(Range<usize>, Range<usize>)>,
}

impl Drawer {
    fn of(text: &str, lines: Range<usize>, signs: &[ast::DrawerSpan]) -> Self {
        let line = |span: Span| without_end(text, own(span));
        Drawer { lines: without_end(text, lines), signs: signs.iter().map(|s| (line(s.open), line(s.close))).collect() }
    }
    /// The line that opens it, if it begins with one.
    pub fn opens(&self) -> Option<&Range<usize>> {
        self.signs.first().map(|(open, _)| open).filter(|open| open.start == self.lines.start)
    }
    /// The line that closes it, if it ends with one.
    pub fn closes(&self) -> Option<&Range<usize>> {
        self.signs.last().map(|(_, close)| close).filter(|close| close.end == self.lines.end)
    }
    /// Between its signs: the lines there without the last line's end. `None`: this place is not there.
    pub(crate) fn inside(&self, at: usize) -> Option<Range<usize>> {
        let within = self.signs.iter().map(|(open, close)| open.end..close.start.saturating_sub(1).max(open.end));
        within.into_iter().find(|inside| inside.start <= at && at <= inside.end)
    }
}

/// A code block; also one that is not closed yet, up to the end of the text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Code {
    pub lines: Range<usize>,
    /// Between its first and its last line.
    pub body: Range<usize>,
}

/// A fingerprint of the words a user sees in a block, not of its hidden lines (C5). Fits a number of JavaScript.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub struct Print(pub u64);

/// The bullet that is put in front of a text to read it alone.
pub(crate) fn alone(text: &str, kind: Kind) -> String {
    let bullet = if kind == Kind::Org { "* " } else { "- " };
    format!("{bullet}{text}")
}
pub(crate) const BULLET: usize = 2;

/// The parts of a block's text. In the head the lines that say something of the page stand behind all others, as properties.
pub(crate) fn parts_of(block: &Block, kind: Kind) -> Vec<ast::Block> {
    let (of_page, rest) = head_and_rest(block, kind);
    let mut all = parts(&rest, kind);
    all.extend(of_page.groups);
    all
}

/// The same, also behind a line that would begin another block.
pub(crate) fn all_parts(block: &Block, kind: Kind) -> Vec<ast::Block> {
    read(&head_and_rest(block, kind).1, kind)
}

fn read(text: &str, kind: Kind) -> Vec<ast::Block> {
    lsdoc::parse_with_source_parts(&alone(text, kind), kind.name())
}

pub(crate) fn head_and_rest(block: &Block, kind: Kind) -> (head::OfPage, Cow<'_, str>) {
    if !block.is_head() || block.text().is_empty() {
        return (head::OfPage::default(), block.text().into());
    }
    let (of_page, rest) = head::read(block.text(), kind);
    (of_page, rest.into())
}

/// The parts of a text that is no block of a page, up to a line that would begin another block.
pub(crate) fn parts(text: &str, kind: Kind) -> Vec<ast::Block> {
    first_of(read(text, kind))
}

fn first_of(mut parts: Vec<ast::Block>) -> Vec<ast::Block> {
    let begins = |b: &ast::Block| matches!(b, ast::Block::Bullet { .. } | ast::Block::Heading { .. });
    let others = parts.iter().skip(1).position(begins).map_or(parts.len(), |i| i + 1);
    parts.truncate(others);
    parts
}

/// A range of the text, from one of the text with its bullet.
pub(crate) fn own(span: Span) -> Range<usize> {
    span.0.saturating_sub(BULLET)..span.1.saturating_sub(BULLET)
}

/// `[#A]` is a priority behind the state or at the beginning, and mere text elsewhere (chapter 06); lsdoc, as Logseq, reads a
/// tag `A]` there.
pub(crate) fn is_priority(text: &str, tag: &Range<usize>) -> bool {
    let sign = tag.start.checked_sub(1).and_then(|from| text.get(from..tag.end));
    matches!(sign, Some("[#A]" | "[#B]" | "[#C]"))
}

impl Property {
    pub(crate) fn new(spelled: String, value: String, line: Range<usize>) -> Self {
        Property { name: PropertyName::of(&spelled), spelled, value, line }
    }
}

/// Of the head too: there its properties are those of the page, in whichever form they stand (`head`).
pub fn meaning(block: &Block, kind: Kind) -> Meaning {
    let text = block.text();
    let mut found = Meaning::default();
    let (of_page, rest) = head_and_rest(block, kind);
    let all = read(&rest, kind);
    // code is code also behind a line that will begin another block once the cursor leaves
    found.code = code_in(text, &all).into_iter().chain(open_code(&rest, kind, &all)).collect();
    found.broken.extend(of_page.broken);
    for part in first_of(all).into_iter().chain(of_page.groups) {
        match part {
            ast::Block::Bullet { marker, size, head, .. } => {
                found.heading = size.map(|s| s.min(6) as u8);
                if let Some(head) = head {
                    let word = marker.as_deref().and_then(State::of_word);
                    found.state = word.zip(head.marker.map(own));
                    found.priority = head.priority.map(own);
                    found.title = own(head.title).start;
                }
            }
            ast::Block::Properties { entries, span, drawers, .. } => {
                let said = |part: Span| text[own(part)].to_owned();
                let line = |e: &ast::EntrySpan| without_end(text, own(e.line));
                found.properties.extend(entries.iter().map(|e| Property::new(said(e.key), said(e.value), line(e))));
                found.drawers.extend(span.map(|s| Drawer::of(text, own(s), &drawers)));
            }
            ast::Block::Drawer { name, span: Some(span), .. } if name.eq_ignore_ascii_case("logbook") => {
                let record = without_end(text, own(span));
                found.clocks.extend(clocks(text, record.clone()));
                found.records.push(record);
            }
            ast::Block::Drawer { name, span: Some(span), open: Some(open), close: Some(close) }
                if name.eq_ignore_ascii_case("properties") =>
            {
                let broken = Drawer::of(text, own(span), &[ast::DrawerSpan { open, close }]);
                if !found.broken.contains(&broken) {
                    found.broken.push(broken); // the head has told of its own
                }
            }
            ast::Block::Paragraph { inline, .. } => found.dates.extend(dates(text, &inline)),
            _ => {}
        }
    }
    crate::hidden::say(block, kind, &mut found);
    if found.state.as_ref().is_some_and(|s| s.0.is_running()) {
        open_last(&mut found.clocks).into_iter().for_each(|clock| clock.runs = true);
    }
    found.code.sort_by_key(|code| code.lines.start);
    found.properties.sort_by_key(|p| p.line.start);
    found.drawers.sort_by_key(|d| d.lines.start);
    if found.drawers.first().is_some_and(|d| d.lines.start == 0) {
        found.title = 0;
    }
    found
}

/// What stands before the first block beside the properties of the page, as a block.
pub fn words_of_head(page: &Page) -> Block {
    words_in_head(page.head(), page.kind())
}
pub(crate) fn words_in_head(head: &Block, kind: Kind) -> Block {
    let mut words = head.text().to_owned();
    let own = whole_lines(&words, meaning(head, kind).drawers.into_iter().map(|d| d.lines).collect());
    own.into_iter().rev().for_each(|part| words.replace_range(part, ""));
    Block::new(head.id, 0, words.trim().to_owned(), head.id.0)
}

/// Of each name the line that counts, which is the last; in order.
pub(crate) fn that_count(all: &[Property]) -> impl Iterator<Item = &Property> {
    all.iter().enumerate().filter(|(i, p)| !all[i + 1..].iter().any(|later| later.name == p.name)).map(|(_, p)| p)
}

impl Meaning {
    /// The one that counts, which is the last of its name (05).
    pub fn property(&self, name: &PropertyName) -> Option<&Property> {
        self.properties.iter().rfind(|p| p.name == *name)
    }
    /// What it says, without the blanks around it.
    pub fn value(&self, name: &PropertyName) -> Option<&str> {
        self.property(name).map(|p| p.value.trim())
    }
    /// What its properties say, each once.
    pub fn values(&self) -> impl Iterator<Item = &Property> {
        that_count(&self.properties)
    }
    /// Every line, for whoever carries them to another block, also those that don't count.
    pub fn property_lines(&self) -> &[Property] {
        &self.properties
    }
    /// In the head, the lines between two `---`, with these.
    pub(crate) fn front_matter(&self, text: &str) -> Option<&Range<usize>> {
        let first =
            self.drawers.first().filter(|d| d.opens().is_some_and(|open| text[open.clone()].starts_with("---")));
        first.map(|d| &d.lines)
    }
    /// In the head, where the properties at its top end, and one more is put: at 0 if it begins with something else. But what
    /// another program has put between two lines `---` stays whole and the first in its file: then it is behind that, where
    /// Logseq reads it as well (questions/Q-FRONT-MATTER.md).
    pub(crate) fn end_of_top(&self, text: &str) -> usize {
        let follows = |end: usize, d: &Range<usize>| end <= d.start && text[end..d.start].trim().is_empty();
        let from = self.broken.iter().find(|d| d.lines.start == 0).map_or(0, |d| d.lines.end);
        self.drawers.iter().fold(from, |end, d| if follows(end, &d.lines) { d.lines.end } else { end })
    }
    /// `:PROPERTIES:` stands there.
    pub fn has_drawer(&self, text: &str) -> bool {
        self.drawers.iter().any(|d| d.opens().is_some_and(|open| text[open.clone()].trim_start().starts_with(':')))
    }
    pub fn date(&self, name: &PropertyName) -> Option<&Property> {
        self.dates.iter().find(|d| d.name == *name)
    }
    /// The lines of its properties and time records, each with its signs.
    pub fn own_ranges(&self) -> impl Iterator<Item = &Range<usize>> {
        self.drawers.iter().map(|d| &d.lines).chain(&self.records)
    }
    /// Whose words they are (P9).
    pub fn author(&self) -> Option<&str> {
        self.value(&PropertyName::AUTHOR).filter(|name| !name.is_empty())
    }
    pub fn id(&self) -> Option<GivenId> {
        self.value(&PropertyName::ID).map(GivenId::of)
    }
    pub fn look(&self) -> BlockLook {
        let heading = self.value(&PropertyName::HEADING).filter(|_| self.heading.is_none());
        BlockLook {
            ground: self.value(&PropertyName::BACKGROUND).and_then(Ground::of_block),
            heading: heading
                .and_then(|h| if h == "true" { Some(0) } else { h.parse().ok().filter(|n| (1..=6).contains(n)) }),
        }
    }
    /// Between the first and the last line of a code block.
    pub fn is_in_code(&self, at: usize) -> bool {
        self.code.iter().any(|c| c.body.start <= at + 1 && at <= c.body.end)
    }
    /// A point of a numbered list (chapter 02).
    pub fn is_numbered(&self) -> bool {
        self.value(&PropertyName::NUMBERED) == Some("number")
    }
    pub fn folded(&self) -> bool {
        self.value(&PropertyName::COLLAPSED) == Some("true")
    }
    /// What a row does not show: what programs keep for themselves, and the time record (P9); in order, each with the line end before it
    /// (the first line of a text: behind it).
    pub fn hidden(&self, text: &str) -> Vec<Range<usize>> {
        self.hidden_with(text, |p| p.name.is_bookkeeping())
    }

    /// The same, where these are the properties that are not to be seen.
    pub fn hidden_with(&self, text: &str, is_quiet: impl Fn(&Property) -> bool) -> Vec<Range<usize>> {
        let quiet: Vec<_> =
            self.properties.iter().filter(|p| is_quiet(p) && !p.line.is_empty()).map(|p| p.line.clone()).collect();
        let is_in = |line: &Range<usize>, drawer: &Range<usize>| drawer.start <= line.start && line.end <= drawer.end;
        let mut lines: Vec<_> = self.records.clone();
        for drawer in self.drawers.iter().map(|d| &d.lines) {
            let all = self.properties.iter().filter(|p| is_in(&p.line, drawer)).all(&is_quiet);
            if all {
                lines.push(drawer.clone());
            } else {
                lines.extend(quiet.iter().filter(|l| is_in(l, drawer)).cloned());
            }
        }
        whole_lines(text, lines)
    }

    /// Where one sees its end, and the next letter breaks nothing: before the last hidden lines, and where an Org drawer ends it
    /// behind the last property seen there, as with a letter behind `:END:` it would be no drawer any more.
    pub fn end_seen(&self, text: &str, quiet: &Quiet) -> usize {
        let hidden = self.hidden_with(text, |p| quiet.holds(&p.name));
        let end = hidden.iter().rev().fold(text.len(), |end, part| if part.end == end { part.start } else { end });
        let drawer = self.drawers.iter().filter(|d| d.closes().is_some()).map(|d| &d.lines);
        let seen = drawer.into_iter().find(|d| d.end == end).and_then(|d| {
            let lines = self.properties.iter().filter(|p| d.start <= p.line.start && p.line.end <= d.end);
            lines.filter(|p| !quiet.holds(&p.name)).map(|p| p.line.end).max()
        });
        seen.unwrap_or(end)
    }

    /// The lines that belong to the block and not to its words: properties, dates, time record. As `hidden`.
    pub fn own_lines(&self, text: &str) -> Vec<Range<usize>> {
        let dates = self.dates.iter().map(|d| &d.line);
        whole_lines(text, self.own_ranges().chain(dates).cloned().collect())
    }

    /// The parts of the text from there on that are the block's words, in order: all but its own lines. A line end that belongs to
    /// one of those is in none.
    pub fn words(&self, text: &str, from: usize) -> Vec<Range<usize>> {
        let parts = between(text.len(), &self.own_lines(text)).into_iter().map(|part| part.start.max(from)..part.end);
        parts.filter(|part| part.start < part.end).collect()
    }

    /// Behind the last of them, where more words go.
    pub fn end_of_words(&self, text: &str) -> usize {
        self.words(text, 0).last().map_or(0, |last| last.end)
    }

    /// What a block keeps that gets a text with this other meaning: the properties and dates which that does not name, and
    /// the time record if it has none (chapter 16); not the words behind a date. What must stay together is one.
    pub fn kept_beside(&self, new: &Meaning, text: &str) -> Vec<(OwnLine, Range<usize>)> {
        let is_kept = |p: &&Property| new.property(&p.name).is_none();
        let records = self.records.iter().filter(|_| new.records.is_empty());
        let mut kept: Vec<_> = records.map(|r| (OwnLine::Record, r.clone())).collect();
        for with_signs in self.drawers.iter().filter(|d| !self.records.contains(&d.lines)) {
            let drawer = &with_signs.lines;
            let inside = || self.properties.iter().filter(|p| drawer.start <= p.line.start && p.line.end <= drawer.end);
            // a drawer stays whole only if the new text has none
            if with_signs.opens().is_some() && new.drawers.is_empty() {
                kept.push((OwnLine::Record, drawer.clone()));
            } else {
                kept.extend(inside().filter(is_kept).map(|p| (p.own_line(text), p.line.clone())));
            }
        }
        for date in self.dates.iter().filter(|d| new.date(&d.name).is_none()) {
            let Some((part, _)) = date.parts_of_date(text) else { continue };
            // both may stand in one line
            match kept.last_mut().filter(|(_, last)| last.end == text[..part.start].trim_end_matches(' ').len()) {
                Some((_, last)) => last.end = part.end,
                None => kept.push((date.own_line(text), part)),
            }
        }
        kept.sort_by_key(|(_, lines)| lines.start);
        kept
    }

    /// Where its words begin, or would: where there are none the title begins before the blank.
    pub fn words_from(&self, text: &str) -> usize {
        self.title + usize::from(text[self.title..].starts_with(' '))
    }

    /// What the block begins with must stay at the beginning of a line: a code block, or a line that is the block's own.
    pub fn begins_with_line(&self) -> bool {
        let is_first = |line: &Range<usize>| line.start == self.title;
        self.code.iter().any(|c| is_first(&c.lines))
            || self.own_ranges().chain(self.dates.iter().chain(&self.properties).map(|p| &p.line)).any(is_first)
    }

    /// Where a line is put that belongs to the block: behind its dates and properties, else behind its first line; `0`
    /// if it must stand before that, as a code block or the time record begins there.
    pub fn end_of_own(&self, text: &str) -> usize {
        let lines = self.drawers.iter().map(|d| &d.lines).chain(self.dates.iter().map(|d| &d.line));
        let first = text.find('\n').unwrap_or(text.len());
        let is_record = self.records.first().is_some_and(|r| r.start < first);
        let is_before = is_record || self.code.first().is_some_and(|c| c.lines.start <= first);
        lines.map(|l| l.end).max().unwrap_or(if is_before { 0 } else { first })
    }
}

/// These lines, each with a line end, so that they can be taken away; those that touch as one.
pub fn whole_lines(text: &str, mut lines: Vec<Range<usize>>) -> Vec<Range<usize>> {
    lines.sort_by_key(|l| l.start);
    let mut whole: Vec<Range<usize>> = Vec::new();
    for line in lines {
        let line = match line.start {
            0 if text[line.end..].starts_with('\n') => 0..line.end + 1,
            // a second date in its line is no line
            start if text[..start].ends_with('\n') => start - 1..line.end,
            _ => line,
        };
        match whole.last_mut() {
            Some(last) if last.end >= line.start => last.end = last.end.max(line.end),
            _ => whole.push(line),
        }
    }
    // several at the very top, as one alone
    if let Some(first) =
        whole.first_mut().filter(|w| w.start == 0 && !text.starts_with('\n') && !text[..w.end].ends_with('\n'))
    {
        first.end += usize::from(text[first.end..].starts_with('\n'));
    }
    whole
}

/// What stands between these parts of a text of this length.
pub(crate) fn between(len: usize, parts: &[Range<usize>]) -> Vec<Range<usize>> {
    let ends = parts.iter().map(|part| part.start).chain([len]);
    let begins = [0].into_iter().chain(parts.iter().map(|part| part.end));
    begins.zip(ends).map(|(from, to)| from..to).filter(|part| !part.is_empty()).collect()
}

pub(crate) fn without_end(text: &str, line: Range<usize>) -> Range<usize> {
    let end = line.end.min(text.len());
    line.start..line.start + text[line.start..end].trim_end_matches('\n').len()
}

/// Those that are closed, also in a list, a quote or a box. But whoever writes in one behind the sign of a quote or of a list
/// doesn't write in code alone.
fn code_in(text: &str, parts: &[ast::Block]) -> Vec<Code> {
    let mut found = Vec::new();
    lsdoc::walk(parts, &mut |met| {
        let lsdoc::Met::Block(ast::Block::Src { span: Some(span), literal, .. }) = met else { return };
        let mut lines = without_end(text, own(*span));
        if !is_line(text, lines.start) {
            return;
        }
        lines.start = text[..lines.start].rfind('\n').map_or(0, |end| end + 1);
        let said = &text[lines.clone()];
        let ends = || Some(lines.start + said.find('\n')? + 1..lines.start + said.rfind('\n')? + 1);
        found.extend(literal.as_ref().map(|l| own(l.body)).or_else(ends).map(|body| Code { lines, body }));
    });
    found
}

/// One that nothing closes, to the end; `parts` is what the text says. One in a quote or a list ends with that, and is none.
fn open_code(text: &str, kind: Kind, parts: &[ast::Block]) -> Option<Code> {
    const CODE: &[Thing] = &[Thing::CodeBlock, Thing::Raw];
    let found = crate::code::may_have_code(text).then(|| standing_in(text, kind, text.len(), parts, CODE))?;
    let open =
        found.iter().filter(|s| !s.is_closed && CODE.contains(&s.thing)).find(|s| is_line(text, s.span.start))?;
    let from = text[..open.span.start].rfind('\n').map_or(0, |end| end + 1);
    Some(Code { lines: from..text.len(), body: open.body.clone() })
}

/// Only blanks stand before it in its line.
fn is_line(text: &str, at: usize) -> bool {
    text[..at].rsplit('\n').next().is_some_and(|ahead| ahead.trim().is_empty())
}

/// What a place of a text stands in, in places of that text (`lsdoc::standing`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Standing {
    pub(crate) thing: Thing,
    pub(crate) span: Range<usize>,
    pub(crate) body: Range<usize>,
    pub(crate) is_closed: bool,
    /// The line that would close it, if it is one on lines of its own.
    pub(crate) closes: Option<String>,
}

/// The outermost first; of the things in `begun` also one that nothing closes.
pub(crate) fn standing(block: &Block, kind: Kind, at: usize, begun: &[Thing]) -> Vec<Standing> {
    let (_, rest) = head_and_rest(block, kind);
    standing_in(&rest, kind, at, &read(&rest, kind), begun)
}

fn standing_in(text: &str, kind: Kind, at: usize, parts: &[ast::Block], begun: &[Thing]) -> Vec<Standing> {
    let said = alone(text, kind);
    let found = lsdoc::standing(&said, kind.name(), at + BULLET, parts, begun);
    let here = |s: lsdoc::Standing| Standing {
        thing: s.thing,
        span: own(s.span),
        body: own(s.body),
        is_closed: s.is_closed,
        closes: s.closes(&said),
    };
    found.into_iter().map(here).collect()
}

/// The code blocks of a whole file.
pub(crate) fn code_ranges(source: &str, kind: Kind) -> Vec<Range<usize>> {
    let blocks = lsdoc::parse(source, kind.name());
    let code = |b: ast::Block| match b {
        ast::Block::Src { span: Some(s), .. } | ast::Block::Example { span: Some(s), .. } => Some(s.0..s.1),
        _ => None,
    };
    blocks.into_iter().filter_map(code).collect()
}

/// The text a user sees: without the hidden lines.
pub fn visible(block: &Block, kind: Kind) -> String {
    let mut text = block.text().to_owned();
    for part in meaning(block, kind).hidden(&text).into_iter().rev() {
        text.replace_range(part, "");
    }
    text
}

/// The same without the queries in it: where one stands its answer is seen.
pub fn visible_but_queries(block: &Block, kind: Kind) -> String {
    let text = block.text();
    let mut gone = meaning(block, kind).hidden(text);
    gone.extend(crate::queries(block, kind).into_iter().map(|query| query.part));
    gone.sort_by_key(|part| part.start);
    let (mut left, mut at) = (String::new(), 0);
    for part in gone {
        left += text.get(at..part.start).unwrap_or_default();
        left.push(' ');
        at = at.max(part.end);
    }
    left + &text[at..]
}

/// So many letters of a block's first line name it.
const BEGINNING: usize = 80;

/// The beginning of the first line, as it reads without the cursor in it, so without signs of the markup: what the block is
/// called on a tab or on the way down to another (chapter 10).
pub fn beginning(block: &Block, kind: Kind) -> String {
    let text = block.text();
    let from = meaning(block, kind).hidden(text).first().filter(|h| h.start == 0).map_or(0, |h| h.end);
    line_as_read(text, from, &paint(block, kind), &slots(block, kind)).chars().take(BEGINNING).collect()
}

/// The name by which a block stands in a list that is sorted: its first line with words, as it reads, without what is told of
/// it: state, priority, properties, dates.
pub fn name_in_list(block: &Block, kind: Kind) -> String {
    let (text, said, marks, slots) = (block.text(), meaning(block, kind), paint(block, kind), slots(block, kind));
    let own = said.own_lines(text);
    let begins = std::iter::once(0).chain(text.match_indices('\n').map(|(at, _)| at + 1));
    let is_own = |at: usize| own.iter().any(|o| o.start <= at && at < o.end);
    let title = |from: usize| {
        if text[from..].find('\n').is_none_or(|n| said.title <= from + n) { from.max(said.title) } else { from }
    };
    let names = begins.filter(|at| !is_own(*at)).map(|at| line_as_read(text, title(at), &marks, &slots));
    names.into_iter().find(|name| !name.is_empty()).unwrap_or_default()
}

/// From there to the end of the line, without signs of the markup.
fn line_as_read(text: &str, from: usize, marks: &[Mark], slots: &[Slot]) -> String {
    let to = text[from..].find('\n').map_or(text.len(), |n| from + n);
    without_signs(text, from..to, marks, slots).trim().to_owned()
}

/// What is read of this part. Whoever asks here doesn't know what another block says, so a reference to one is `…`: nobody
/// reads an id.
pub(crate) fn without_signs(text: &str, part: Range<usize>, marks: &[Mark], slots: &[Slot]) -> String {
    let signs = marks.iter().filter(|m| m.kind == MarkKind::Sign).map(|m| (m.from, m.to, ""));
    let quotes = slots.iter().filter(|s| matches!(s.what, SlotKind::Reference(_))).map(|s| (s.from, s.to, "…"));
    let mut gone: Vec<_> = signs.chain(quotes).collect();
    gone.sort_by_key(|(from, to, _)| (*from, std::cmp::Reverse(*to)));
    let mut words = String::new();
    let mut at = part.start;
    for (from, to, instead) in gone {
        if at <= from && to <= part.end {
            words.push_str(&text[at..from]);
            words.push_str(instead);
            at = to;
        }
    }
    words.push_str(&text[at..part.end]);
    words
}

pub fn print_of(block: &Block, kind: Kind) -> Print {
    let text = visible(block, kind);
    let pieces = words(&text).into_iter().map(|r| &text[r]).filter(|w| !w.trim().is_empty());
    print(pieces.flat_map(|w| [w.as_bytes(), b" "]))
}

/// A fingerprint of everything a page says, hidden lines too, the same over restarts: the `REV` of the command line.
pub fn print_of_page(page: &Page) -> Print {
    print_of_rows(page.with_head())
}

/// The same of some of its blocks, with how they stand under each other.
pub fn print_of_rows<'a>(rows: impl Iterator<Item = &'a Arc<Block>>) -> Print {
    let depths: Vec<_> = rows.map(|b| (b.depth.to_le_bytes(), b.whole_text())).collect();
    print(depths.iter().flat_map(|(depth, text)| [&depth[..], text.as_bytes(), b"\0"]))
}

/// FNV-1a, folded to the 52 bits that every number of JavaScript holds exactly.
pub(crate) fn print<'a>(parts: impl Iterator<Item = &'a [u8]>) -> Print {
    let sum =
        parts.flatten().fold(0xcbf2_9ce4_8422_2325_u64, |sum, b| (sum ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3));
    Print((sum >> 52) ^ (sum & ((1 << 52) - 1)))
}
