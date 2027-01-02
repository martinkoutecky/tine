//! What stands before the first block: the lines that say something of the page, and its text. In Markdown `name:: value`, or
//! `name: value` between two lines `---` at the very beginning; in Org `#+name: value` or a drawer (chapter 13).
//! `meaning::parts_of` asks here when the block is the head; nobody else has to know.
use crate::Kind;
use crate::meaning::{BULLET, Drawer, meaning, without_end};
use lsdoc::ast::{self, EntrySpan, EntrySyntax, Span};
use rules::Block;
use std::ops::Range;

/// What the head says of the page.
#[derive(Default)]
pub(crate) struct OfPage {
    /// The lines that do, each group as the properties of a block would be given: counted with a bullet before the text.
    pub(crate) groups: Vec<ast::Block>,
    /// What has the signs for it, and a line that says nothing.
    pub(crate) broken: Vec<Drawer>,
}

/// With the text, which has blanks in the place of what says something, so that every other letter stands where it stood.
pub(crate) fn read(text: &str, kind: Kind) -> (OfPage, String) {
    let mut rest = text.to_owned();
    let mut found = OfPage::default();
    if let Some(front) = front_matter(text).filter(|_| kind == Kind::Markdown) {
        let lines = 0..front.closes.end;
        if front.is_whole {
            blank(&mut rest, lines.clone());
            let signs =
                ast::DrawerSpan { open: Span(0, "---".len()), close: Span(front.closes.start, front.closes.end) };
            found.groups.push(group(lines, front.entries, vec![signs]));
        } else {
            found.broken.push(Drawer { lines, signs: vec![(0.."---".len(), front.closes)] });
        }
    }
    for part in lsdoc::parse_with_source_parts(&rest, kind.name()) {
        let (lines, entries, signs) = match part {
            ast::Block::Properties { entries, span: Some(span), drawers, .. } => (span, entries, drawers),
            ast::Block::Directive { span: Some(span), key: Some(key), value_span: Some(value), line, .. } => (
                line.unwrap_or(span),
                vec![EntrySpan { line: line.unwrap_or(span), key, value, syntax: EntrySyntax::Directive }],
                vec![],
            ),
            ast::Block::Drawer { name, open: Some(open), close: Some(close), .. }
                if name.eq_ignore_ascii_case("properties") =>
            {
                let line = |span: Span| without_end(text, span.0..span.1);
                let (open, close) = (line(open), line(close));
                found.broken.push(Drawer { lines: open.start..close.end, signs: vec![(open, close)] });
                continue;
            }
            _ => continue,
        };
        found.groups.push(group(without_end(text, lines.0..lines.1), entries, signs));
        blank(&mut rest, lines.0..lines.1.min(text.len()));
    }
    (found, rest)
}

/// What stands between two lines `---` at the beginning. Logseq's parser ends it at any `---`, also within a value; here it
/// takes a line of its own, so that no value is cut off.
struct Front {
    entries: Vec<EntrySpan>,
    /// Something stands there, and each line says something; else all of it is text.
    is_whole: bool,
    closes: Range<usize>,
}

fn front_matter(text: &str) -> Option<Front> {
    let is_fence = |line: &str| line.trim_end() == "---";
    let mut lines = crate::lines::lines_of(text);
    lines.next().filter(|first| is_fence(&text[first.clone()]))?;
    let (mut entries, mut is_whole) = (Vec::new(), true);
    for line in lines {
        let said = &text[line.clone()];
        if is_fence(said) {
            let closes = line.start..line.start + "---".len();
            return Some(Front { is_whole: is_whole && !entries.is_empty(), entries, closes });
        }
        let Some(sign) = said.find(':').filter(|at| *at > 0).map(|at| line.start + at) else {
            is_whole = false;
            continue;
        };
        let behind = &text[sign + 1..line.end];
        let value = line.end - behind.trim_start().len();
        entries.push(EntrySpan {
            line: Span(line.start, line.end),
            key: Span(line.start, sign),
            value: Span(value, line.end),
            syntax: EntrySyntax::Directive,
        });
    }
    None
}

/// Where the second of the two lines `---` ends with which a text begins, whatever stands between them.
pub(crate) fn end_of_front(text: &str) -> Option<usize> {
    front_matter(text).map(|front| front.closes.end)
}

/// The name in front of this place between two lines `---`, also where the second is not written yet.
pub(crate) fn name_in_front(head: &Block, at: usize) -> Option<Range<usize>> {
    let text = head.text();
    let end = text[at..].find('\n').map_or(text.len(), |n| at + n);
    let begun = format!("{}\n---", &text[..end]);
    let front = front_matter(text).filter(|front| at < front.closes.start).or_else(|| front_matter(&begun))?;
    let here = |e: &&EntrySpan| e.line.0 <= at && at <= e.line.1 && e.key.1 < at;
    let is_there = head.is_head() && front.is_whole && at < front.closes.start;
    front.entries.iter().find(here).filter(|_| is_there).map(|e| e.key.0..e.key.1)
}

/// What stands in the head among the lines that say something of the page, or right under them, and says nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Astray {
    /// Each such line, or words of several lines under a property.
    pub places: u32,
    /// With it none of the others counts: between two lines `---`, and in a drawer, each has to say something.
    pub breaks_all: bool,
}

/// Who adds to these lines took what he wrote for a property, perhaps: he is told (05).
pub fn astray(block: &Block, kind: Kind) -> Astray {
    let text = block.text();
    if !block.is_head() || text.is_empty() {
        return Astray::default();
    }
    let said = meaning(block, kind);
    let lines: Vec<Range<usize>> = crate::lines::lines_of(text).collect();
    if let Some(broken) = said.broken.iter().find(|d| d.lines.start == 0)
        && let Some(last) = lines.iter().position(|l| l.start <= broken.lines.end && broken.lines.end <= l.end)
        && let Some(inside) = lines.get(1..last).filter(|inside| !inside.is_empty())
    {
        let says = |l: &&Range<usize>| {
            let line =
                if kind == Kind::Org { text[(*l).clone()].trim().strip_prefix(':') } else { text.get((*l).clone()) };
            line.and_then(|line| line.find(':')).is_some_and(|at| at > 0)
        };
        return Astray { places: inside.iter().filter(|l| !says(l)).count() as u32, breaks_all: true };
    }
    let is_own = |l: &Range<usize>| said.drawers.iter().any(|d| d.lines.start <= l.start && l.end <= d.lines.end);
    let begins_words =
        |pair: &&[Range<usize>]| is_own(&pair[0]) && !is_own(&pair[1]) && !text[pair[1].clone()].trim().is_empty();
    Astray { places: lines.windows(2).filter(begins_words).count() as u32, breaks_all: false }
}

fn group(lines: Range<usize>, mut entries: Vec<EntrySpan>, mut signs: Vec<ast::DrawerSpan>) -> ast::Block {
    let moved = |part: Span| Span(part.0 + BULLET, part.1 + BULLET);
    for e in &mut entries {
        *e = EntrySpan { line: moved(e.line), key: moved(e.key), value: moved(e.value), ..*e };
    }
    for s in &mut signs {
        *s = ast::DrawerSpan { open: moved(s.open), close: moved(s.close) };
    }
    let span = Some(moved(Span(lines.start, lines.end)));
    ast::Block::Properties { props: vec![], span, drawers: signs, entries }
}

fn blank(text: &mut String, part: Range<usize>) {
    let blanks: String = text[part.clone()].bytes().map(|b| if b == b'\n' { '\n' } else { ' ' }).collect();
    text.replace_range(part, &blanks);
}
