//! Which block of a page is which block of the page as it was: the one answer,
//! for the keys blocks keep and for changes made in another program's page.

use crate::authored::AuthoredId;
use crate::doc::{DocBlock, Document};
use crate::text_merge::{is_word, running, said};
use std::borrow::Cow;
use std::collections::HashMap;

/// The block a block was ([`same_blocks`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Was {
    /// Its number in the page as it was, in page order; 0 is the page itself.
    pub line: usize,
    /// Whether a change of the one may be made in the other. Else only its
    /// place says so: enough for what shows the block.
    pub sure: bool,
}

/// The page itself, whose text is the one before its first bullet, or a block
/// of it, in page order.
#[derive(Default)]
pub(crate) struct Line<'a> {
    pub depth: usize,
    pub parent: usize,
    pub children: Vec<usize>,
    /// After the last line under it.
    end: usize,
    pub raw: &'a str,
    /// One number for one text, whatever its layout.
    pub text: usize,
    /// What it is called: its `id::` (`named`), else its text.
    pub name: usize,
    pub named: bool,
    /// One number for one text with the same below it.
    pub whole: usize,
    pub block: Option<&'a DocBlock>,
}

/// What stands in the pages compared, each with its number.
#[derive(Default)]
pub(crate) struct Names<'a> {
    texts: HashMap<Cow<'a, str>, usize>,
    wholes: HashMap<(usize, Vec<usize>), usize>,
}

/// A text without the blanks at its lines' ends: two that differ in them only
/// differ in layout.
pub(crate) fn without_layout(raw: &str) -> Cow<'_, str> {
    let text = raw.trim_end();
    if !text
        .split('\n')
        .any(|line| line.ends_with(char::is_whitespace))
    {
        return text.into();
    }
    let lines: Vec<_> = text.split('\n').map(str::trim_end).collect();
    lines.join("\n").into()
}

impl<'a> Names<'a> {
    pub fn lines(&mut self, page: &'a Document) -> Vec<Line<'a>> {
        let mut page_line = Line::default();
        page_line.raw = page.pre_block.as_deref().unwrap_or_default();
        let mut out = Vec::new();
        self.walk(page_line, &page.roots, &mut out);
        out
    }

    fn walk(&mut self, mut line: Line<'a>, under: &'a [DocBlock], out: &mut Vec<Line<'a>>) {
        let (at, depth) = (out.len(), line.depth + 1);
        let id = match line.block {
            Some(block) => AuthoredId::of_doc_block(block).map(|id| id.folded_key()),
            None => line.raw.is_empty().then(String::new),
        };
        line.text = self.text(without_layout(line.raw));
        line.named = id.is_some();
        line.name = id.map_or(line.text, |id| self.text(["\0", &id].concat().into()));
        out.push(line);
        for block in under {
            let child = out.len();
            out[at].children.push(child);
            let line = Line {
                depth,
                parent: at,
                raw: block.raw(),
                block: Some(block),
                ..Line::default()
            };
            self.walk(line, &block.children, out);
        }
        let below = out[at].children.iter().map(|child| out[*child].whole);
        let (whole, next) = ((out[at].text, below.collect()), self.wholes.len());
        out[at].whole = *self.wholes.entry(whole).or_insert(next);
        out[at].end = out.len();
    }

    fn text(&mut self, text: Cow<'a, str>) -> usize {
        let next = self.texts.len();
        *self.texts.entry(text).or_insert(next)
    }
}

/// Whether two texts share half the words of the longer one, their states,
/// dates and properties aside.
pub(crate) fn half(a: &str, b: &str, org: bool) -> bool {
    let words = |text| -> Vec<&str> {
        let words = said(text, org).into_iter().flat_map(running);
        words.filter(|word| is_word(word)).collect()
    };
    let (a, mut b) = (words(a), words(b));
    let longer = a.len().max(b.len());
    let shared = a.iter().filter(|word| {
        let at = b.iter().position(|other| other == *word);
        at.map(|at| b.swap_remove(at)).is_some()
    });
    longer > 0 && 2 * shared.count() >= longer
}

/// For the page itself and each block of `now`, in page order: the one of `was`
/// it is. It is surely the same
/// - by its `id::`, or, without one, its text, not blank, when that stands once in both;
/// - in the unchanged runs at the top and the bottom of the page, with all its children, when no block with its
///   text stands in the changed part of either page;
/// - when it stands between the same two of the blocks found so far (or an end), under the same one, and all that
///   stands there now, with everything below, is what stood there; or, but for its place, when it alone stood and
///   stands there and shares half its words.
///
/// By its place alone it is the same when as many others stand there as before and nothing tells the two apart:
/// the texts are equal, or neither stands in the other page and not both have an `id::`; and something found stands
/// under both, or nothing found under one of them stands, or stood, under another block that is not found.
///
/// The text before the first bullet is a text of the page too. O(page bytes), and two parses of a block that alone
/// changed in its place.
pub fn same_blocks(was: &Document, now: &Document) -> Vec<Option<Was>> {
    let mut names = Names::default();
    let [before, after] = [was, now].map(|page| names.lines(page));
    names.same_lines([was, now], [&before, &after])
}

impl Names<'_> {
    /// [`same_blocks`] of two pages whose lines these are.
    pub fn same_lines(&self, docs: [&Document; 2], pages: [&[Line]; 2]) -> Vec<Option<Was>> {
        let [was, now] = pages;
        let same = |(a, b): &(&Line, &Line)| a.depth == b.depth && a.text == b.text;
        let top = 1 + was[1..].iter().zip(&now[1..]).take_while(same).count();
        let left = was.len().min(now.len()) - top;
        let ends = was.iter().rev().zip(now.iter().rev());
        let bottom = ends.take(left).take_while(same).count();
        // How often a name stands in each page, where it stood last, and whether it stands in the
        // changed part of one: such a block may have come from a run.
        let mut names = vec![([0; 2], 0, false); self.texts.len()];
        for page in [1, 0] {
            for (at, line) in pages[page].iter().enumerate() {
                let (times, place, moved) = &mut names[line.name];
                (times[page], *place) = (times[page] + 1, at);
                *moved |= at >= top && at + bottom < pages[page].len();
            }
        }
        // For each line of a page, the one it is in the other.
        let mut found = [vec![None; was.len()], vec![None; now.len()]];
        let mut sure = vec![false; now.len()];
        sure[0] = true;
        (found[0][0], found[1][0]) = (Some(0), Some(0));
        for (at, line) in now.iter().enumerate().skip(1) {
            let (times, place, moved) = names[line.name];
            let once = times == [1, 1] && (line.named || !line.raw.trim().is_empty());
            let run = !moved && !line.named && (line.end <= top || at + bottom >= now.len());
            let old = match once {
                true => place,
                _ if line.end <= top => at,
                _ => (at + was.len()).saturating_sub(now.len()),
            };
            if old > 0 && (once || run && was[old].end - old == line.end - at) {
                (found[1][at], found[0][old]) = (Some(old), Some(at));
                sure[at] = once;
            }
        }
        // The blocks under a line. A first bullet that is the other page's text before its first bullet, or has
        // page properties alone where the other has such a text, is none: a save makes the one into the other.
        let blocks = |page: usize, at: usize| {
            let (lines, other) = (&pages[page], &pages[1 - page][0]);
            let first = lines[at].children.first().map(|first| &lines[*first]);
            let head =
                first.filter(|_| at == 0 && lines[0].raw.is_empty() && !other.raw.is_empty());
            let head =
                head.filter(|f| f.name == other.name || docs[page].roots[0].is_header_root());
            &lines[at].children[usize::from(head.is_some_and(|first| first.children.is_empty()))..]
        };
        for at in 0..now.len() {
            let Some(old) = found[1][at] else { continue };
            // Those of a run: when what they stand under is the same too.
            for &b in &now[at].children {
                sure[b] |= sure[at] && found[1][b].is_some_and(|a| was[a].parent == old);
            }
            let (olds, news) = (blocks(0, old), blocks(1, at));
            let (mut o, mut n) = (0, 0);
            while n < news.len() {
                let lost = |page: usize, all: &[usize]| {
                    (all.iter().take_while(|at| found[page][**at].is_none())).count()
                };
                let old = &olds[o..][..lost(0, &olds[o..])];
                let new = &news[n..][..lost(1, &news[n..])];
                let next = news.get(n + new.len()).copied();
                let ends = olds.get(o + old.len()).map(|at| found[0][*at]) == next.map(Some);
                let pairs = usize::from(ends && old.len() == new.len()) * new.len();
                let all = old.iter().zip(new).take(pairs);
                let equal = all.clone().all(|(a, b)| was[*a].whole == now[*b].whole);
                for (&a, &b) in all {
                    let told = was[a].text != now[b].text
                        && (names[was[a].name].0[1] + names[now[b].name].0[0] > 0
                            || was[a].named && now[b].named);
                    // Where the lines found under a line of `page` stand in the other.
                    let under = |page: usize, at: usize| {
                        found[page][at + 1..pages[page][at].end].iter().flatten()
                    };
                    let astray = |page: usize, at: usize| {
                        let mut over = under(page, at).map(|at| pages[1 - page][*at].parent);
                        over.any(|over| found[1 - page][over].is_none())
                    };
                    let shared = under(0, a).any(|at| (b..now[b].end).contains(at));
                    if equal || !told && (shared || !astray(0, a) && !astray(1, b)) {
                        let other = was[a].text != now[b].text;
                        let alone =
                            || pairs == 1 && other && half(was[a].raw, now[b].raw, docs[1].org);
                        sure[b] = sure[at] && (equal || alone());
                        (found[1][b], found[0][a]) = (Some(a), Some(b));
                    }
                }
                n += new.len() + 1;
                let after = next.and_then(|next| olds.binary_search(&found[1][next]?).ok());
                o = after.map_or(olds.len(), |at| at + 1);
            }
        }
        let was = found[1].iter().zip(sure);
        was.map(|(line, sure)| line.map(|line| Was { line, sure }))
            .collect()
    }
}
