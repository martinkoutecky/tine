//! What one block says, as the join compares it: its id, the things that stand once in it, and the rest of its text as
//! words; and the block written back with some of these changed. The parser says where each of them is.

use crate::block_regions::{self, parse_document, BlockRegions, Edit, Property, Range};
use crate::block_text::text_format;
use crate::{doc, BlockText, DocBlock, Document};
use lsdoc::ast::{Block as Node, Inline, Span};
use std::cell::OnceCell;
use tine_base::format::Format;
use tine_base::property_key::fold_property_key;

/// Something of which a block has one.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum Thing {
    State,
    Priority,
    /// `Scheduled`, `Deadline` or `Closed`.
    Date(String),
    /// Under its folded name.
    Property(String),
}

/// What a thing says, and the name it is written under.
#[derive(Clone, Debug)]
pub(crate) struct Said {
    name: String,
    pub value: String,
}

impl PartialEq for Said {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

/// The source of one block, or of the text before the first bullet (`first`). Its parts are read when they are asked
/// for: most blocks of a page are the same on all sides.
pub(crate) struct Leaf<'a> {
    pub raw: &'a str,
    pub org: bool,
    pub first: bool,
    parts: OnceCell<Parts>,
}

pub(crate) struct Parts {
    pub id: Option<String>,
    pub once: Vec<(Thing, Said)>,
    /// The source without what stands once.
    pub text: String,
    /// The words of `text`, and the blanks between them, one after the other.
    words: Vec<std::ops::Range<usize>>,
    /// Where each piece of `text` starts, in it and in the source.
    pieces: Vec<(usize, usize)>,
}

impl<'a> Leaf<'a> {
    pub fn new(raw: &'a str, org: bool, first: bool) -> Self {
        let parts = OnceCell::new();
        Leaf {
            raw,
            org,
            first,
            parts,
        }
    }

    pub fn parts(&self) -> &Parts {
        self.parts.get_or_init(|| Parts::read(self))
    }

    pub fn words(&self) -> Vec<&str> {
        let parts = self.parts();
        parts.words.iter().map(|r| &parts.text[r.clone()]).collect()
    }

    /// The source without its `id`.
    pub fn without_id(&self) -> String {
        let regions = block_regions::parse(self.raw, self.org);
        let edit = property("id".into(), None);
        regions
            .apply(self.raw, self.org, edit)
            .unwrap_or_else(|_| self.raw.to_owned())
    }

    /// This source saying `text`, `once` and `id` instead, or None when the parser does not read it so, or not as one
    /// block: then nothing was joined.
    pub fn saying(
        &self,
        text: &[&str],
        once: &[(Thing, Said)],
        id: Option<&str>,
    ) -> Option<String> {
        let said = self.try_saying(text, once, id);
        #[cfg(test)]
        super::rule_tests::parser(said.is_some());
        said
    }

    fn try_saying(
        &self,
        text: &[&str],
        once: &[(Thing, Said)],
        id: Option<&str>,
    ) -> Option<String> {
        let mut raw = self.retold(text);
        for thing in self.parts().once.iter().chain(once).map(|(thing, _)| thing) {
            let said = |once: &[(Thing, Said)]| {
                (once.iter().find(|(t, _)| t == thing)).map(|(_, said)| said.clone())
            };
            let now = Leaf::new(&raw, self.org, self.first);
            let new = said(once);
            if said(&now.parts().once) != new {
                raw = now.with(thing, new)?;
            }
        }
        let now = Leaf::new(&raw, self.org, self.first);
        if now.parts().id.as_deref() != id {
            let edit = property("id".into(), id.map(str::to_owned));
            raw = (block_regions::parse(&raw, self.org).apply(&raw, self.org, edit)).ok()?;
        }
        let now = Leaf::new(&raw, self.org, self.first);
        let parts = now.parts();
        let same_once =
            parts.once.len() == once.len() && once.iter().all(|o| parts.once.contains(o));
        let right = parts.id.as_deref() == id && same_once && parts.text == text.concat();
        (right && now.is_one_block()).then_some(raw)
    }

    /// The source with `thing` saying `new`, or gone.
    fn with(&self, thing: &Thing, new: Option<Said>) -> Option<String> {
        let (raw, org) = (self.raw, self.org);
        let value = new.as_ref().map(|said| said.value.clone());
        let regions = || block_regions::parse(raw, org);
        match thing {
            Thing::State | Thing::Priority => {
                let title = Title::of(raw, &BlockText::titled(raw, text_format(org)));
                let mark = [&title.state, &title.priority][usize::from(*thing == Thing::Priority)];
                let (at, blank) = match mark {
                    Some(mark) if value.is_some() => (mark.token, ""),
                    Some(mark) => (mark.whole, ""),
                    None if *thing == Thing::State => (Range(title.start, title.start), " "),
                    None => (Range(title.text, title.text), " "),
                };
                let value = value.map(|v| v + blank).unwrap_or_default();
                Some([&raw[..at.0], &value, &raw[at.1..]].concat())
            }
            Thing::Date(which) => {
                let which = which.clone();
                let edit = Edit::Planning { which, value };
                regions().apply(raw, org, edit).ok()
            }
            Thing::Property(folded) => {
                let name = new.map_or_else(|| folded.clone(), |said| said.name);
                if self.first {
                    let set = block_regions::set_page_properties;
                    let parts = set(&[raw.to_owned()], org, &name, value.as_deref()).ok()?;
                    return parts.into_iter().next();
                }
                regions().apply(raw, org, property(name, value)).ok()
            }
        }
    }

    /// The source with the words of its text changed to `new`; what stands once stays where it is.
    fn retold(&self, new: &[&str]) -> String {
        let parts = self.parts();
        let old = self.words();
        let (mut out, mut from, mut a, mut b) = (String::new(), 0, 0, 0);
        let mut pairs = crate::diff::pairs(&old, new).0;
        pairs.push((old.len(), new.len()));
        let at = |word: usize| parts.words.get(word).map_or(parts.text.len(), |r| r.start);
        for (i, j) in pairs {
            let (gone, word) = (at(a)..at(i), new[b..j].concat());
            if !gone.is_empty() || !word.is_empty() {
                let start = parts.source(gone.start, !gone.is_empty() || word.starts_with('\n'));
                out.push_str(&self.raw[from..start]);
                out.push_str(&word);
                from = start;
                // Of what goes, what stands once between it stays.
                for (piece, (text, raw)) in parts.pieces.iter().enumerate() {
                    let end = parts
                        .pieces
                        .get(piece + 1)
                        .map_or(parts.text.len(), |p| p.0);
                    let (start, end) = (gone.start.max(*text), gone.end.min(end));
                    if start < end {
                        out.push_str(&self.raw[from..raw + (start - text)]);
                        from = raw + (end - text);
                    }
                }
            }
            (a, b) = (i + 1, j + 1);
        }
        out + &self.raw[from..]
    }

    fn is_one_block(&self) -> bool {
        let block = || DocBlock::new(self.raw);
        let mut page = Document {
            org: self.org,
            ..Document::default()
        };
        if self.first {
            page.pre_block = Some(self.raw.to_owned()).filter(|raw| !raw.is_empty());
            // A line that starts a block shows only before one.
            page.roots = vec![DocBlock::new("x")];
        } else {
            page.roots = vec![block(), DocBlock::new("x")];
        }
        let text = if self.org {
            crate::org::serialize_org(&page)
        } else {
            doc::serialize_with(&page, &doc::SerializeOpts::default())
        };
        let read = doc::parse_page(
            [Format::Md, Format::Org][usize::from(self.org)],
            &text,
            false,
        )
        .0;
        read == page
    }
}

fn property(key: String, value: Option<String>) -> Edit {
    Edit::Property {
        key,
        value,
        exact: true,
    }
}

/// A task state or a priority: itself, and with the blanks after it.
struct Mark {
    token: Range,
    whole: Range,
}

/// Where the title of a block has its task state, its priority and its text.
struct Title {
    state: Option<Mark>,
    priority: Option<Mark>,
    /// Where a state would stand.
    start: usize,
    text: usize,
}

impl Title {
    fn of(raw: &str, text: &BlockText) -> Self {
        let positions = text.positions();
        let lead = positions.content_start();
        let head = match text.tree().first() {
            Some(Node::Bullet { head, .. } | Node::Heading { head, .. }) => head.as_deref(),
            _ => None,
        };
        let cut = |span: Span| positions.cut(span).filter(|r| raw.get(r.clone()).is_some());
        let part = |span: Option<Span>| cut(span?);
        let text = head.and_then(|h| cut(h.title)).map_or(lead, |r| r.start);
        let after = |at: usize| raw[at..].len() - raw[at..].trim_start_matches([' ', '\t']).len();
        let mark = |r: std::ops::Range<usize>| Mark {
            token: Range(r.start, r.end),
            whole: Range(r.start, r.end + after(r.end)),
        };
        let state = part(head.and_then(|h| h.marker)).map(mark);
        let priority = part(head.and_then(|h| h.priority)).map(mark);
        // The title of a block whose first line is empty is there, not on the next line.
        let line = raw.find('\n').unwrap_or(raw.len());
        let there = |mark: &Option<Mark>| mark.as_ref().is_none_or(|mark| mark.token.0 <= line);
        let text = if there(&state) && there(&priority) {
            text.min(line)
        } else {
            text
        };
        let start = priority.as_ref().map_or(text, |p| p.token.0);
        Title {
            state,
            priority,
            start,
            text,
        }
    }
}

impl Parts {
    fn read(leaf: &Leaf) -> Self {
        let (raw, org) = (leaf.raw, leaf.org);
        let mut read = if leaf.first {
            BlockText::untitled(raw, text_format(org))
        } else {
            BlockText::titled(raw, text_format(org))
        };
        let (mut once, mut cuts) = (Vec::new(), Vec::new());
        let regions = if leaf.first {
            parse_document(raw, org)
        } else {
            let title = Title::of(raw, &read);
            for (thing, mark) in [
                (Thing::State, title.state),
                (Thing::Priority, title.priority),
            ] {
                if let Some(Mark { token, whole }) = mark {
                    once.push((thing, said("", token.slice(raw))));
                    cuts.push(whole);
                }
            }
            block_regions::from_blocks(raw, org, &read)
        };
        let id = regions.id.as_ref().map(|p| p.value.clone());
        if !regions.quarantined {
            dates(raw, &regions, &mut once, &mut cuts);
            properties(leaf, &regions, &mut once, &mut cuts);
        }
        let (text, pieces) = cut(raw, cuts);
        let mut parts = Parts {
            id,
            once,
            text,
            words: Vec::new(),
            pieces,
        };
        parts.words = parts.split(&read_whole(raw, &regions, &mut read));
        parts
    }

    /// The byte of the source at `at` of the text. Between two pieces it is the start of the second for `after`, or when
    /// a line starts there; else the end of the first.
    fn source(&self, at: usize, after: bool) -> usize {
        let after = after || at == 0 || self.text[..at].ends_with('\n');
        let starts = |(text, _): &(usize, usize)| if after { *text <= at } else { *text < at };
        let (text, raw) = self.pieces[self.pieces.partition_point(starts).saturating_sub(1)];
        raw + (at - text)
    }

    /// The text as words and the blanks between them: each of `whole` is one, and each sign of a script written without
    /// blanks.
    fn split(&self, whole: &[Range]) -> Vec<std::ops::Range<usize>> {
        let text = &self.text;
        let (mut out, mut at) = (Vec::new(), 0);
        let mut whole = whole.iter().flat_map(|r| self.shown(*r)).peekable();
        while let Some(first) = text[at..].chars().next() {
            while whole.next_if(|r| r.end <= at).is_some() {}
            let next = whole.peek().map_or(text.len(), |r| r.start);
            let end = if next <= at {
                whole.next().map_or(text.len(), |r| r.end)
            } else {
                let rest = &text[at..next];
                let stop = |(i, c): &(usize, char)| {
                    *i > 0 && (c.is_whitespace() != first.is_whitespace() || alone(*c))
                };
                let end = rest.char_indices().find(stop).map_or(rest.len(), |x| x.0);
                at + if alone(first) { first.len_utf8() } else { end }
            };
            out.push(at..end);
            at = end;
        }
        out
    }

    /// The parts of the text that stand at `r` of the source.
    fn shown(&self, r: Range) -> impl Iterator<Item = std::ops::Range<usize>> + '_ {
        let from = self
            .pieces
            .partition_point(|p| p.1 <= r.0)
            .saturating_sub(1);
        let pieces = self.pieces[from..].iter().enumerate();
        let within = pieces.take_while(move |(_, p)| p.1 < r.1);
        within.filter_map(move |(i, (text, raw))| {
            let end = (self.pieces.get(from + i + 1)).map_or(self.text.len(), |p| p.0);
            let start = text + r.0.saturating_sub(*raw);
            let end = end.min(text + (r.1 - raw));
            (start < end).then_some(start..end)
        })
    }
}

fn said(name: &str, value: &str) -> Said {
    let (name, value) = (name.to_owned(), value.to_owned());
    Said { name, value }
}

/// A date the block has one of, with its line.
fn dates(raw: &str, r: &BlockRegions, once: &mut Vec<(Thing, Said)>, cuts: &mut Vec<Range>) {
    for date in &r.planning {
        if r.planning.iter().filter(|d| d.kind == date.kind).count() == 1 {
            let stamp = date.timestamp.slice(raw);
            let stamp = stamp.split_once(':').map_or(stamp, |(_, stamp)| stamp);
            once.push((Thing::Date(date.kind.clone()), said("", stamp.trim())));
            cuts.push(BlockRegions::planning_removal(raw, date));
        }
    }
}

/// The properties the block has one of, each with its line; a drawer goes whole or not at all.
fn properties(
    leaf: &Leaf,
    regions: &BlockRegions,
    once: &mut Vec<(Thing, Said)>,
    cuts: &mut Vec<Range>,
) {
    let own = |p: &&Property| p.primary && p.sheet_field || leaf.first && p.directive;
    let rows: Vec<_> = (regions.properties.iter().filter(own))
        .map(|p| (fold_property_key(&p.key), p))
        .collect();
    let mut many = std::collections::HashMap::new();
    for (key, _) in &rows {
        *many.entry(key.as_str()).or_insert(0) += 1;
    }
    let drawer = |p: &Property| leaf.org && !p.directive;
    let whole = |region: usize| {
        !regions.opaque_regions.contains(&region)
            && (rows.iter().filter(|(_, p)| p.region == region))
                .all(|(key, p)| many[key.as_str()] == 1 && drawer(p))
    };
    for (key, p) in &rows {
        if if drawer(p) {
            !whole(p.region)
        } else {
            many[key.as_str()] != 1
        } {
            continue;
        }
        let cut = if drawer(p) {
            regions.property_regions[p.region]
        } else {
            p.line
        };
        if !cuts.contains(&cut) {
            cuts.push(cut);
        }
        if leaf.first || !crate::authored::is_id(key) {
            let name = p.key_range.slice(leaf.raw);
            once.push((Thing::Property(key.clone()), said(name, &p.value)));
        }
    }
}

/// `raw` without `cuts`, and where its pieces start in both.
fn cut(raw: &str, mut cuts: Vec<Range>) -> (String, Vec<(usize, usize)>) {
    cuts.sort_by_key(|r| (r.0, r.1));
    let mut merged: Vec<Range> = Vec::new();
    for r in cuts {
        match merged.last_mut().filter(|last| r.0 <= last.1) {
            Some(last) => last.1 = last.1.max(r.1),
            None => merged.push(r),
        }
    }
    // Lines that end the block go with the line end before them.
    if let Some(last) = (merged.last_mut()).filter(|r| r.1 == raw.len() && !raw.ends_with('\n')) {
        last.0 -= usize::from(raw[..last.0].ends_with('\n'));
    }
    let (mut text, mut pieces, mut at) = (String::new(), Vec::new(), 0);
    for Range(start, end) in merged.into_iter().chain([Range(raw.len(), raw.len())]) {
        pieces.push((text.len(), at));
        text.push_str(&raw[at.min(start)..start]);
        at = end;
    }
    (text, pieces)
}

/// What the parser reads as one thing in the source: a link, a tag, a macro, code or a stamp in a line; and each line of
/// a code block, of a like container and of a drawer. In order, none inside another.
fn read_whole(raw: &str, regions: &BlockRegions, read: &mut BlockText) -> Vec<Range> {
    let positions = read.positions();
    let mut out = Vec::new();
    let containers = regions.literal_blocks.iter().map(|b| b.range);
    for r in containers.chain(regions.drawers.iter().map(|d| d.range)) {
        let mut at = r.0;
        for line in r.slice(raw).split_inclusive('\n') {
            out.push(Range(at, at + line.len()));
            at += line.len();
        }
    }
    let visited = crate::render::walk_inlines_mut(read.tree_mut(), |inlines| {
        out.extend(inlines.iter().filter_map(one_word).map(|span| {
            let r = positions.covers(span);
            Range(r.start, r.end)
        }));
        Ok::<_, std::convert::Infallible>(())
    });
    let Ok(()) = visited;
    out.retain(|r| r.0 < r.1 && raw.get(r.0..r.1).is_some());
    out.sort_by_key(|r| (r.0, std::cmp::Reverse(r.1)));
    let mut end = 0;
    out.retain(|r| {
        let outer = r.0 >= end;
        end = end.max(r.1);
        outer
    });
    out
}

fn one_word(inline: &Inline) -> Option<Span> {
    match inline {
        Inline::Code { span, .. }
        | Inline::Verbatim { span, .. }
        | Inline::Link { span, .. }
        | Inline::NestedLink { span, .. }
        | Inline::Target { span, .. }
        | Inline::Tag { span, .. }
        | Inline::Macro { span, .. }
        | Inline::ExportSnippet { span, .. }
        | Inline::Latex { span, .. }
        | Inline::Timestamp { span, .. }
        | Inline::Cookie { span, .. }
        | Inline::Fnref { span, .. }
        | Inline::InlineHtml { span, .. }
        | Inline::Email { span, .. }
        | Inline::Hiccup { span, .. } => *span,
        _ => None,
    }
}

/// A script written without blanks: each sign is a word.
fn alone(c: char) -> bool {
    matches!(c as u32, 0x3040..=0x30ff | 0x3400..=0x9fff | 0xf900..=0xfaff | 0x20000..=0x3ffff)
}
