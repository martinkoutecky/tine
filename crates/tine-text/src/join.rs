//! The join of a page: what you wrote and what another program wrote, both on the same older text, as one page. The rule
//! is `plain-join.md`; `Join.lean` proves that no text goes, whatever [`kept`] pairs.
//!
//! A page is a list of blocks with depth and text; the text before the first bullet is its first one, at depth 0.
//! Costs one diff of the blocks a side; the parser reads only blocks that both changed, and those with an `id`.

use crate::block_regions;
use crate::block_text::text_format;
use crate::diff::kept;
use crate::{doc, render, BlockText, DocBlock, Document};
use lsdoc::ast::{Inline, Span};
use std::borrow::Cow;
use std::collections::HashSet;
use std::{iter::Peekable, vec::IntoIter};
use tine_base::property_key::fold_property_key;

/// A page with both changes. In its lists, 0 is the text before the first bullet, and the blocks follow in order.
#[derive(Default)]
pub struct Joined {
    pub document: Document,
    /// The block of your page that each one is.
    pub mine: Vec<Option<usize>>,
    /// Where the notice leads: a second version, a block that one side had removed, text under another bullet.
    pub look: Vec<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Block<'a> {
    depth: usize,
    raw: &'a str,
}

/// The block of a page that each old one is now.
type Now = Vec<Option<usize>>;

/// What one side (0 you, 1 the program) made of the older page.
struct Side<'a> {
    page: Vec<Block<'a>>,
    /// The block that each old one is now, and the old one that each block was.
    now: Vec<Option<usize>>,
    was: Vec<Option<usize>>,
    up: Vec<Option<usize>>,
    /// The side wrote something under this block.
    under: Vec<bool>,
}

struct Out<'a> {
    depth: usize,
    raw: Cow<'a, str>,
    /// The block of each side that it is.
    at: [Option<usize>; 2],
    /// The program's version, where both stand: after what stands under this one.
    second: Option<Cow<'a, str>>,
    look: bool,
}

/// `mine` and `theirs`, both made from `old`, as one page. Without `old` the page was begun in two places, on an
/// empty text.
pub fn join_page(old: Option<&Document>, mine: &Document, theirs: &Document) -> Joined {
    let (org, begun, pages) = (theirs.org, old.is_none(), [flat(mine), flat(theirs)]);
    let old = old.map_or_else(|| vec![Block { depth: 0, raw: "" }], flat);
    let plain = [0, 1].map(|s| Side::new(&old, &pages[s], kept(&old, &pages[s]), None));
    let sides =
        [0, 1].map(|s| Side::new(&old, &pages[s], plain[s].now.clone(), Some(&plain[1 - s])));
    let mut out = blocks(&old, &sides, org, begun);
    if sides[0].page != old {
        one_id(&mut out, &sides[0].page, org);
    }
    elsewhere(&mut out, &sides, org);
    let mut joined = Joined::default();
    joined.document.org = org;
    // The text before the first bullet has all bullets under it, so its second version is the last one.
    let mut all = tree(&mut out.into_iter().peekable(), 0, &mut joined).into_iter();
    let mut first = all.next().unwrap_or_else(|| DocBlock::new(""));
    joined.document.pre_block = Some(first.raw().to_owned()).filter(|raw| !raw.is_empty());
    let under = std::mem::take(&mut first.children);
    joined.document.roots = under.into_iter().chain(all).collect();
    joined
}

fn flat(page: &Document) -> Vec<Block<'_>> {
    let raw = page.pre_block.as_deref().unwrap_or_default();
    let mut out = vec![Block { depth: 0, raw }];
    let mut open: Vec<_> = page.roots.iter().rev().map(|b| (1, b)).collect();
    while let Some((depth, block)) = open.pop() {
        let raw = block.raw();
        out.push(Block { depth, raw });
        open.extend(block.children.iter().rev().map(|b| (depth + 1, b)));
    }
    out
}

/// The blocks from `depth` on, with what stands under them.
fn tree(out: &mut Peekable<IntoIter<Out>>, depth: usize, to: &mut Joined) -> Vec<DocBlock> {
    let mut list = Vec::new();
    while let Some(o) = out.next_if(|o| o.depth >= depth) {
        to.look.extend(o.look.then_some(to.mine.len()));
        to.mine.push(o.at[0]);
        let mut block = DocBlock::new(o.raw);
        block.children = tree(out, o.depth + 1, to);
        list.push(block);
        if let Some(raw) = o.second {
            to.look.push(to.mine.len());
            to.mine.push(None);
            list.push(DocBlock::new(raw));
        }
    }
    list.iter_mut()
        .for_each(|block| block.set_org(to.document.org));
    list
}

/// The block that each one stands under.
fn parents(depths: impl Iterator<Item = usize>) -> Vec<Option<usize>> {
    let mut open = Vec::<(usize, usize)>::new();
    let up = depths.enumerate().map(|(at, depth)| {
        while open.pop_if(|(d, _)| *d >= depth).is_some() {}
        let up = open.last().map(|(_, at)| *at);
        open.extend((depth > 0).then_some((depth, at)));
        up
    });
    up.collect()
}

impl<'a> Side<'a> {
    /// Without `other` only what is plain on this page alone: no more blocks stand than there were.
    fn new(old: &[Block], page: &[Block<'a>], mut now: Now, other: Option<&Side>) -> Self {
        // Where blocks were replaced, the first old one is the first new one, the second the second, and so on; where on
        // both pages more stand than there were, what both wrote alike replaces none.
        let other = other.map(|side| side.page.iter().zip(&side.was).collect::<HashSet<_>>());
        let (mut o, mut n) = (0, 0);
        for end in 0..=old.len() {
            if let Some(next) = now.get(end).map_or(Some(page.len()), |n| *n) {
                let new = (n..next).filter(|x| match &other {
                    None => next - n <= end - o,
                    Some(other) => !other.contains(&(&page[*x], &None)),
                });
                (o..end).zip(new).for_each(|(o, n)| now[o] = Some(n));
                (o, n) = (end + 1, next + 1);
            }
        }
        let mut was = vec![None; page.len()];
        for (o, n) in now.iter().enumerate().filter_map(|(o, n)| Some((o, (*n)?))) {
            was[n] = Some(o);
        }
        let up = parents(page.iter().map(|b| b.depth));
        let mut under = vec![false; page.len()];
        for at in (0..page.len()).rev() {
            let wrote = was[at].is_none_or(|o| old[o].raw != page[at].raw);
            if let Some(up) = up[at] {
                under[up] |= wrote || under[at];
            }
        }
        Side {
            page: page.to_vec(),
            now,
            was,
            up,
            under,
        }
    }
}

/// Rules 1 to 4: what the sides wrote before each old block, yours first, and what became of it.
fn blocks<'a>(old: &[Block<'a>], sides: &[Side<'a>; 2], org: bool, begun: bool) -> Vec<Out<'a>> {
    let one = |b: Block<'a>, at, look| Out {
        depth: b.depth,
        raw: Cow::Borrowed(b.raw),
        at,
        second: None,
        look,
    };
    let (mut out, mut from) = (Vec::<Out>::new(), [0, 0]);
    // The block of the program's page that each of yours is.
    let twin = sides[0].was.iter().map(|o| sides[1].now[(*o)?]);
    let mut twin: Vec<_> = twin.collect();
    for o in 0..=old.len() {
        let new = [0, 1].map(|s| {
            let new = &sides[s].was[from[s]..];
            from[s]..from[s] + new.iter().take_while(|was| was.is_none()).count()
        });
        let [mine, theirs] = [0, 1].map(|s| &sides[s].page[new[s].clone()]);
        let (same, mut next) = (kept(mine, theirs), new[1].start);
        for x in new[0].start..=new[0].end {
            // What both wrote in the same order is one block, if it stands under one block.
            let there = match same.get(x - new[0].start) {
                None => Some(new[1].end),
                Some(t) => t.map(|t| new[1].start + t).filter(|t| {
                    let up = sides[0].up[x].map(|up| twin[up]);
                    up == sides[1].up[*t].map(Some)
                }),
            };
            if let Some(there) = there {
                // In a page begun in two places the program's has the notice where yours has something too.
                let look = begun && out.last().is_some_and(|o| o.at[1].is_none());
                out.extend((next..there).map(|t| one(sides[1].page[t], [None, Some(t)], look)));
                next = there + 1;
            }
            if x < new[0].end {
                twin[x] = there;
                out.push(one(sides[0].page[x], [Some(x), there], false));
            }
        }
        from = new.map(|new| new.end);
        let Some(was) = old.get(o) else { break };
        let now = [0, 1].map(|s| sides[s].now[o]);
        let block = |s: usize| now[s].map(|x| sides[s].page[x]);
        if let (Some(mine), Some(theirs)) = (block(0), block(1)) {
            let depth = [mine.depth, theirs.depth][usize::from(mine.depth == was.depth)];
            let mut first = one(Block { depth, ..mine }, now, false);
            if mine.raw == was.raw {
                first.raw = Cow::Borrowed(theirs.raw);
            } else if theirs.raw != was.raw && theirs.raw != mine.raw {
                match both([was.raw, mine.raw, theirs.raw], org, o == 0) {
                    Some(raw) => first.raw = Cow::Owned(raw),
                    None => first.second = Some(Cow::Borrowed(theirs.raw)),
                }
            }
            out.push(first);
        } else if let Some(s) = (0..2).find(|s| now[*s].is_some()) {
            // The other side removed it: it stays, with the notice, if this one changed what it says or wrote under it.
            let (x, b) = (now[s].unwrap_or_default(), block(s).unwrap_or(*was));
            if b.raw != was.raw || sides[s].under[x] {
                out.push(one(b, now, true));
            }
        }
        from = [0, 1].map(|s| now[s].map_or(from[s], |x| x + 1));
    }
    out
}

/// An `id::` stands once: what comes from the program loses it if another block has the same.
fn one_id(out: &mut [Out], mine: &[Block], org: bool) {
    let id = |raw: &str| {
        let mut parts = raw.as_bytes().windows(3);
        let may = parts.any(|part| part.eq_ignore_ascii_case(b"id:"));
        let id = may.then(|| block_regions::parse(raw, org).id)??;
        Some((id.value, id.primary))
    };
    let yours =
        |o: &Out| o.at[0].is_some_and(|x| mine[x].raw == o.raw || id(mine[x].raw) == id(&o.raw));
    let own = out.iter().filter(|o| yours(o));
    let mut seen: HashSet<_> = own.filter_map(|o| Some(id(&o.raw)?.0)).collect();
    for o in out {
        let first = (!yours(o)).then_some(&mut o.raw);
        for raw in first.into_iter().chain(&mut o.second) {
            // Again, for a second line of it. One in an old kind of drawer cannot be taken out.
            while id(raw).is_some_and(|(id, own)| !seen.insert(id) && own) {
                *raw = Cow::Owned(block_regions::parse(raw, org).strip_primary_id(raw, org));
            }
        }
    }
}

/// Whether no word of `old` is left in `new`: another bullet. A state, a priority, the sign of a heading or a list, a
/// property and a drawer are no words here; the parser says what is.
fn another(old: &str, new: &str, org: bool) -> bool {
    let [old, new] = [old, new].map(|raw| {
        let text = BlockText::titled(raw, text_format(org));
        render::flatten_search_blocks(text.tree(), |_, link, out| out.push_str(link))
    });
    let new: HashSet<_> = new.split(' ').collect();
    !old.is_empty() && !old.split(' ').any(|word| new.contains(word))
}

/// Rule 5: marks what stands under a bullet where neither side had it.
fn elsewhere(out: &mut [Out], sides: &[Side; 2], org: bool) {
    let up = parents(out.iter().map(|o| o.depth));
    for at in 0..out.len() {
        let there = |s: usize| {
            out[at].at[s].is_some_and(|x| match (up[at], sides[s].up[x]) {
                (Some(u), Some(p)) => {
                    let (old, new) = (sides[s].page[p].raw, &out[u].raw);
                    out[u].at[s] == Some(p) && (old == new || !another(old, new, org))
                }
                (u, p) => u == p,
            })
        };
        out[at].look |= !there(0) && !there(1);
    }
}

/// Rules 2 and 6: both changes of one text, or none where it is not plain.
fn both(texts: [&str; 3], org: bool, first: bool) -> Option<String> {
    let [old, mine, theirs] = texts.map(|raw| Read::new(raw, org));
    let words = join_words(&old.words, &mine.words, &theirs.words)?;
    let raw = words.concat();
    let now = Read::new(&raw, org);
    // Neither side made another bullet of it; the parser reads the words that were put together, nothing stands more
    // often than on a side, and it is one block.
    let count = |read: &Read, x| read.once.iter().filter(|y| *y == x).count();
    let right = !texts[1..].iter().any(|new| another(texts[0], new, org))
        && solid(&now.words) == solid(&words)
        && (now.once.iter()).all(|x| count(&now, x) <= count(&mine, x).max(count(&theirs, x)))
        && is_one_block(&raw, org, first);
    right.then_some(raw)
}

/// Both changes of one text, where an untouched word stands between them. Whole lines that one side added go after what
/// the other made of the text, the program's after yours.
fn join_words<'a>(old: &[&'a str], mine: &[&'a str], theirs: &[&'a str]) -> Option<Vec<&'a str>> {
    let now = [mine, theirs].map(|new| kept(old, new));
    let (mut out, mut from) = (Vec::new(), (0, 0, 0));
    for at in 0..=old.len() {
        let (x, y) = match old.get(at) {
            None => (mine.len(), theirs.len()),
            Some(word) => match (now[0][at], now[1][at]) {
                (Some(x), Some(y)) if is_word(word) => (x, y),
                _ => continue,
            },
        };
        let (o, m, t) = (&old[from.0..at], &mine[from.1..x], &theirs[from.2..y]);
        let lines = |new: &[&'a str]| {
            let added = new.strip_prefix(o)?;
            (solid(added).first() == Some(&"\n")).then(|| added.to_vec())
        };
        // Blanks alone are no change beside another one.
        let [was, yours, program] = [o, m, t].map(solid);
        if m != o && (program == was || program == yours) {
            out.extend(m);
        } else if yours == was {
            out.extend(t);
        } else if let Some(lines) = lines(t) {
            out.extend(m.iter().copied().chain(lines));
        } else {
            out.extend(t.iter().copied().chain(lines(m)?));
        }
        out.extend(old.get(at));
        from = (at + 1, x + 1, y + 1);
    }
    Some(out)
}

/// A line end is a word; blanks are none.
fn is_word(word: &str) -> bool {
    word == "\n" || !word.trim().is_empty()
}

fn solid<'a>(words: &[&'a str]) -> Vec<&'a str> {
    words.iter().copied().filter(|w| is_word(w)).collect()
}

/// What the parser says of one text.
pub(crate) struct Read<'a> {
    /// Its words, line ends and blanks, one after the other.
    pub(crate) words: Vec<&'a str>,
    /// What may stand once: its properties, kinds of date and drawers.
    once: Vec<String>,
}

impl<'a> Read<'a> {
    pub(crate) fn new(raw: &'a str, org: bool) -> Self {
        let mut text = BlockText::titled(raw, text_format(org));
        let regions = block_regions::from_blocks(raw, org, &text);
        let properties = regions.properties.iter().map(|p| fold_property_key(&p.key));
        let dates = regions.planning.iter().map(|p| format!("{}:", p.kind));
        let drawers = regions.drawers.iter().map(|d| d.name.to_uppercase());
        let mut once: Vec<_> = properties.chain(dates).chain(drawers).collect();
        // One word: a link, a macro, code, a date and the like; and a line of a property, a drawer or a code block.
        let mut whole = Vec::new();
        let mut lines = regions.literals.clone();
        lines.extend(&regions.property_regions);
        lines.extend(regions.drawers.iter().map(|d| d.range));
        for line in (lines.iter()).flat_map(|r| block_regions::line_ranges(raw, *r)) {
            whole.push(line.0..line.0 + line.slice(raw).trim_end_matches('\n').len());
        }
        let positions = text.positions();
        let _ = render::walk_inlines_mut(text.tree_mut(), |inlines| {
            let spans = inlines.iter().filter_map(one_word);
            whole.extend(spans.map(|span| positions.covers(span)));
            Ok::<_, ()>(())
        });
        whole.retain(|r| r.start < r.end && raw.get(r.clone()).is_some());
        whole.sort_by_key(|r| (r.start, std::cmp::Reverse(r.end)));
        let (mut words, mut at, mut whole) = (Vec::new(), 0, whole.into_iter().peekable());
        while at < raw.len() {
            while whole.next_if(|r| r.start < at).is_some() {}
            let end = match whole.peek() {
                Some(r) if r.start == at => r.end,
                next => at + word_len(&raw[at..next.map_or(raw.len(), |r| r.start)]),
            };
            words.push(&raw[at..end]);
            at = end;
        }
        let drawers = words.iter().map(|w| w.to_uppercase());
        once.extend(drawers.filter(|w| w == ":PROPERTIES:"));
        Read { words, once }
    }
}

/// The first word of `text`, its blanks or its line end. Scripts written without blanks: each sign is a word.
fn word_len(text: &str) -> usize {
    let alone = |c: char| matches!(c as u32, 0xa | 0x3040..=0x30ff | 0x3400..=0x9fff | 0xf900..=0xfaff | 0x20000..=0x3ffff);
    let first = text.chars().next().unwrap_or(' ');
    let ends = |c: char| alone(first) || alone(c) || c.is_whitespace() != first.is_whitespace();
    let next = text.char_indices().skip(1).find(|(_, c)| ends(*c));
    next.map_or(text.len(), |(at, _)| at)
}

fn one_word(inline: &Inline) -> Option<Span> {
    use Inline::*;
    match inline {
        Code { span, .. } | Verbatim { span, .. } | Latex { span, .. } | Tag { span, .. } => *span,
        Link { span, .. } | NestedLink { span, .. } | Macro { span, .. } => *span,
        Timestamp { span, .. } | Target { span, .. } | Fnref { span, .. } => *span,
        Cookie { span, .. } | Email { span, .. } | Hiccup { span, .. } => *span,
        ExportSnippet { span, .. } | InlineHtml { span, .. } => *span,
        _ => None,
    }
}

/// Written into a page and read again, `raw` is itself, and what follows it is a block of its own.
fn is_one_block(raw: &str, org: bool, first: bool) -> bool {
    let mut roots = vec![DocBlock::new(raw), DocBlock::new("x")];
    let pre_block = first.then(|| roots.remove(0).raw().to_owned());
    let page = Document {
        pre_block,
        roots,
        org,
    };
    if org {
        page == crate::org::parse_org(&crate::org::serialize_org(&page))
    } else {
        page == doc::parse(&doc::serialize(&page))
    }
}
