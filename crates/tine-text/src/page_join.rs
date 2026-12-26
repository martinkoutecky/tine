//! What two sides did to one page, joined: a page is a list of blocks, each
//! with its depth and its text, and is joined as Git joins lines. Inside a
//! block both sides changed, [`join_text`] joins the words.
//!
//! What cannot be joined for certain is a question, never a guess: there is no
//! search for a moved block, and no block gets a key here.

use crate::doc::{parse_page, DocBlock, Document};
use crate::layout_retention::save_page;
use crate::text_merge::{gaps, is_word, join_text, running, said, Piece};
use crate::vcs_markers::vcs_conflict_markers;
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use tine_base::format::Format;

/// Two sides of a page, joined ([`join_pages`]).
pub struct Joined {
    /// The page. Where a side has to give way, it is as `mine` has it.
    pub page: Document,
    /// When both changed one place: the page `theirs` with only the places in
    /// question as they were before, so joining from it asks about them again
    /// and about nothing else.
    pub before: Option<Document>,
}

/// A block of the list. The first row is the text before the first bullet.
struct Row<'a> {
    depth: usize,
    /// The text and the blank rest that follows it.
    text: &'a str,
    rest: &'a str,
    /// The text without the blanks at its lines' ends: two rows of one name
    /// differ in layout only.
    name: String,
    /// The row it is under.
    under: usize,
    org: bool,
    /// The words it says, without its state, dates and properties.
    says: OnceCell<Vec<&'a str>>,
}

/// One side's rows beside those before: which each one was, and the reverse.
struct Side<'a> {
    rows: Vec<Row<'a>>,
    /// For each row before, the row it is now.
    now: Vec<Option<usize>>,
    /// The reverse.
    was: Vec<Option<usize>>,
    /// For each row before, and the end: the rows that are new there.
    new: Vec<Range<usize>>,
}

/// A row of the result: what it says and which row of each side it is.
struct Out {
    depth: usize,
    raw: String,
    /// The slot it stands in: `2 * row + 1` for a row that was, and for the
    /// new rows before it `2 * row`.
    slot: usize,
    mine: Option<usize>,
    theirs: Option<usize>,
}

/// [`join_pages`] on page files. What changed is written as the file `theirs`
/// lays its blocks out ([`save_page`]). `before` is `None` when it is settled.
/// A file with merge markers, and a page that would not read back as it was
/// joined, are one question about all of it.
pub fn join_files(
    format: Format,
    before: &str,
    mine: &str,
    theirs: &str,
) -> (String, Option<String>) {
    let read = |text: &str| parse_page(format, text, true);
    let whole = || (mine.to_owned(), Some(before.to_owned()));
    let marked = |text| !vcs_conflict_markers(text, format).is_empty();
    if marked(mine) || marked(theirs) {
        return whole();
    }
    let ((old, _), (own, _), (file, opts)) = (read(before), read(mine), read(theirs));
    let joined = join_pages(&old, &own, &file);
    let write = |page: &Document| {
        let opts = opts.clone().unwrap_or_default();
        let made = save_page(&mut page.clone(), page.org, Some((theirs, &file, &opts)));
        let text = made.ok()?.0;
        same_but_layout(&read(&text).0, page).then_some(text)
    };
    let left = match &joined.before {
        None => None,
        Some(left) if *left == old => Some(before.to_owned()),
        Some(left) => match write(left) {
            Some(left) => Some(left),
            None => return whole(),
        },
    };
    if left.is_some() && joined.page == own {
        return (mine.to_owned(), left);
    }
    write(&joined.page).map_or_else(whole, |page| (page, left))
}

/// What a page file lost ([`words_that_went`]).
pub struct Lost {
    /// The blocks that lost words, as they were saved, in page order.
    pub blocks: Vec<String>,
    /// The page as it was saved, with those blocks as they were before: joining
    /// from it puts back these words and nothing else.
    pub before: String,
}

/// The words that blocks of the page file `saved` gained since `before` and that
/// are not there `now`. A block that only moved lost none, nor, with `read`, did
/// a new one that is there with other words: who wrote them had read it.
pub fn words_that_went(
    format: Format,
    before: &str,
    saved: &str,
    now: &str,
    read: bool,
) -> Option<Lost> {
    let [was, page, now] = [before, saved, now].map(|text| parse_page(format, text, false).0);
    let saved = rows(&page);
    let sides = [&was, &now].map(|page| Side::new(&saved, rows(page)));
    fn count(rows: &[&Row], word: &str) -> usize {
        let words = rows.iter().flat_map(|row| running(row.text));
        words.filter(|other| *other == word).count()
    }
    // A block that is not there: its words may stand in others that are new.
    let new = [0, 1].map(|side: usize| -> Vec<_> {
        let side = &sides[side];
        let new = (0..side.rows.len()).filter(|at| side.was[*at].is_none());
        new.map(|at| &side.rows[at]).collect()
    });
    let lost = |at: &usize| {
        let [before, now] = [0, 1].map(|side: usize| {
            let row = sides[side].now[*at].map(|row| vec![&sides[side].rows[row]]);
            (row.is_some(), row.unwrap_or_else(|| new[side].clone()))
        });
        let is = |word: &str| count(&[&saved[*at]], word);
        let mut words = running(saved[*at].text)
            .into_iter()
            .filter(|word| is_word(word));
        (before.0 || !now.0 || !read)
            && words.any(|word| count(&before.1, word).max(count(&now.1, word)) < is(word))
    };
    let lost: Vec<_> = (0..saved.len()).filter(lost).collect();
    if lost.is_empty() {
        return None;
    }
    let as_was = (0..saved.len()).filter_map(|at| {
        let row = match lost.contains(&at) {
            true => &sides[0].rows[sides[0].now[at]?],
            false => &saved[at],
        };
        Some((saved[at].depth, [row.text, row.rest].concat()))
    });
    let mut before = document(as_was, page.org);
    let before = save_page(&mut before, page.org, None).ok()?.0;
    let blocks = lost.iter().map(|at| saved[*at].text.to_owned()).collect();
    Some(Lost { blocks, before })
}

/// Join what `mine` and `theirs` each made of `before`.
///
/// What one side changed is taken. New blocks at one place both stay, `mine`
/// first; the same new block is taken once. Both sides changed one block: its
/// words are joined where an untouched word stands between. Everything else is
/// a question ([`Joined::before`]): one removed what the other changed or wrote
/// under, one block changed by both in one place or replaced by both, a block that ends up under
/// another one than its writer put it, or more often than either has it.
///
/// O(page), one search for the differences of each side, and a parse of each
/// block both changed.
pub fn join_pages(before: &Document, mine: &Document, theirs: &Document) -> Joined {
    let join = Join::new(before, mine, theirs);
    let mut asks = join.disputed();
    // A question grows over what cannot stand without it. Each round adds a
    // place, and most pages need none.
    let page = loop {
        let page = join.rows(&asks);
        let stray = join.stray(&page, &asks);
        if stray.is_empty() {
            break page;
        }
        asks.extend(stray);
    };
    let write = |rows: Vec<Out>| {
        let rows = rows.into_iter().map(|row| (row.depth, row.raw));
        document(rows, join.is_org)
    };
    Joined {
        page: write(page),
        before: (!asks.is_empty()).then(|| write(join.before(&asks))),
    }
}

/// Whether two pages differ in nothing but blanks at the ends of lines and
/// blank lines after a block.
pub fn same_but_layout(a: &Document, b: &Document) -> bool {
    let (a, b) = (rows(a), rows(b));
    a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| a.is(b))
}

impl<'a> Row<'a> {
    fn says(&self) -> &[&'a str] {
        self.says.get_or_init(|| {
            let words = said(self.text, self.org).into_iter().flat_map(running);
            words.filter(|word| is_word(word)).collect()
        })
    }

    fn is(&self, other: &Row) -> bool {
        self.depth == other.depth && self.name == other.name
    }
}

fn without_layout(raw: &str) -> String {
    let lines: Vec<_> = raw.trim_end().split('\n').map(str::trim_end).collect();
    lines.join("\n")
}

fn rows(page: &Document) -> Vec<Row<'_>> {
    fn row<'a>(raw: &'a str, depth: usize, under: usize, org: bool) -> Row<'a> {
        let (text, rest) = raw.split_at(raw.trim_end().len());
        Row {
            depth,
            text,
            rest,
            name: without_layout(text),
            under,
            org,
            says: OnceCell::new(),
        }
    }
    fn walk<'a>(
        blocks: &'a [DocBlock],
        depth: usize,
        under: usize,
        org: bool,
        out: &mut Vec<Row<'a>>,
    ) {
        for block in blocks {
            let at = out.len();
            out.push(row(block.raw(), depth, under, org));
            walk(&block.children, depth + 1, at, org, out);
        }
    }
    let mut out = vec![row(
        page.pre_block.as_deref().unwrap_or_default(),
        0,
        0,
        page.org,
    )];
    walk(&page.roots, 1, 0, page.org, &mut out);
    out
}

/// How many words two blocks share, if at least half of the longer one's.
fn alike(a: &Row, b: &Row) -> usize {
    let (mut words, mut shared, mut len) = (HashMap::new(), 0, 0);
    for word in a.says() {
        *words.entry(word).or_insert(0) += 1;
        len += 1;
    }
    let mut other = 0;
    for word in b.says() {
        other += 1;
        if let Some(left) = words.get_mut(word).filter(|left| **left > 0) {
            *left -= 1;
            shared += 1;
        }
    }
    if shared * 2 >= len.max(other) {
        shared
    } else {
        0
    }
}

/// Stretches with more pairs than this are not searched: their blocks are
/// taken as removed and new.
const MAX_PAIRS: usize = 10_000;

/// The rows of one changed stretch that are the same block, in order: the
/// choice that shares the most words.
fn alike_rows(was: &[Row], now: &[Row]) -> Vec<(usize, usize)> {
    let (n, m) = (was.len(), now.len());
    if n * m > MAX_PAIRS {
        return Vec::new();
    }
    let mut best = vec![vec![0; m + 1]; n + 1];
    let mut score = vec![vec![0; m]; n];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            score[i][j] = alike(&was[i], &now[j]);
            let pair = match score[i][j] {
                0 => 0,
                shared => shared + best[i + 1][j + 1],
            };
            best[i][j] = pair.max(best[i + 1][j]).max(best[i][j + 1]);
        }
    }
    let (mut out, mut i, mut j) = (Vec::new(), 0, 0);
    while i < n && j < m {
        if score[i][j] > 0 && best[i][j] == score[i][j] + best[i + 1][j + 1] {
            out.push((i, j));
            (i, j) = (i + 1, j + 1);
        } else if best[i][j] == best[i + 1][j] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

impl<'a> Side<'a> {
    fn new(was: &[Row<'a>], rows: Vec<Row<'a>>) -> Self {
        let mut names = HashMap::new();
        let mut keys = |rows: &[Row]| -> Vec<usize> {
            let key = |row: &Row| {
                let next = names.len();
                *names.entry((row.depth, row.name.clone())).or_insert(next)
            };
            rows[1..].iter().map(key).collect()
        };
        let (a, b) = (keys(was), keys(&rows));
        let changed = gaps(&a, &b).unwrap_or_else(|| vec![(0..a.len(), 0..b.len())]);
        let mut now = vec![None; was.len()];
        now[0] = Some(0);
        let (mut i, mut j, mut like) = (1, 1, Vec::new());
        for (old, new) in changed
            .into_iter()
            .map(|(old, new)| (old.start + 1..old.end + 1, new.start + 1..new.end + 1))
            .chain([(was.len()..was.len(), rows.len()..rows.len())])
        {
            while i < old.start {
                now[i] = Some(j);
                (i, j) = (i + 1, j + 1);
            }
            for (x, y) in alike_rows(&was[old.clone()], &rows[new.clone()]) {
                now[old.start + x] = Some(new.start + y);
                like.push((old.start + x, new.start + y));
            }
            (i, j) = (old.end, new.end);
        }
        // Two blocks are not the same when one that is gone or new elsewhere is
        // as much like either: which of them it is nobody can say.
        if !like.is_empty() {
            let kept: HashSet<_> = now.iter().flatten().copied().collect();
            let new: Vec<_> = (0..rows.len()).filter(|at| !kept.contains(at)).collect();
            let gone: Vec<_> = (0..was.len()).filter(|at| now[*at].is_none()).collect();
            let few = like.len() * (new.len() + gone.len()) <= MAX_PAIRS;
            for (old, at) in like {
                let shares = alike(&was[old], &rows[at]);
                let rival = |a: &Row, b: &Row| alike(a, b) >= shares;
                if few
                    && (new.iter().any(|new| rival(&was[old], &rows[*new]))
                        || gone.iter().any(|gone| rival(&was[*gone], &rows[at])))
                {
                    now[old] = None;
                }
            }
        }
        // Nor are two of several equal blocks when they stand under others.
        let mut times: HashMap<&str, [usize; 2]> = HashMap::new();
        for (side, rows) in [was, &rows].into_iter().enumerate() {
            for row in rows {
                times.entry(&row.name).or_default()[side] += 1;
            }
        }
        for old in 1..was.len() {
            let Some(at) = now[old] else { continue };
            let several = times[&*was[old].name].iter().any(|times| *times > 1);
            if several && now[was[old].under] != Some(rows[at].under) {
                now[old] = None;
            }
        }
        // New rows stand right after the row before them.
        let (mut new, mut back) = (vec![0..0; was.len() + 1], vec![None; rows.len()]);
        let mut end = rows.len();
        for old in (0..was.len()).rev() {
            if let Some(at) = now[old] {
                new[old + 1] = at + 1..end;
                back[at] = Some(old);
                end = at;
            }
        }
        Self {
            rows,
            now,
            was: back,
            new,
        }
    }

    /// Where the rows under row `at` end.
    fn end(&self, at: usize) -> usize {
        let deeper = |row: &&Row| row.depth > self.rows[at].depth;
        at + 1 + self.rows[at + 1..].iter().take_while(deeper).count()
    }
}

/// Where a side's new rows for row `row`, or before it, stand.
fn place(side: &Side, row: usize) -> usize {
    1 + (0..row).rev().find(|at| side.now[*at].is_some()).unwrap()
}

/// What a row before became: its depth and text; `None` when it is gone.
enum Became {
    Gone,
    Row(usize, String),
    Asks,
}

struct Join<'a> {
    was: Vec<Row<'a>>,
    mine: Side<'a>,
    theirs: Side<'a>,
    is_org: bool,
    /// For each new row of `theirs` that `mine` has at the same place, that one.
    twice: HashMap<usize, usize>,
    became: Vec<Became>,
}

impl<'a> Join<'a> {
    fn new(before: &'a Document, mine: &'a Document, theirs: &'a Document) -> Self {
        let was = rows(before);
        let (mine, theirs) = (Side::new(&was, rows(mine)), Side::new(&was, rows(theirs)));
        let mut join = Self {
            is_org: before.org,
            twice: HashMap::new(),
            became: Vec::new(),
            was,
            mine,
            theirs,
        };
        join.became = (0..join.was.len()).map(|row| join.became(row)).collect();
        let mut mine = HashSet::new();
        for gap in 1..=join.was.len() {
            join.find_twice(gap, &mut mine);
        }
        join
    }

    fn became(&self, at: usize) -> Became {
        let was = &self.was[at];
        let side = |side: &Side<'a>| side.now[at];
        let untouched = |side: &Side, at: usize| {
            let row = &side.rows[at];
            row.is(was) && side.was[row.under] == Some(was.under)
        };
        let (mine, theirs) = match (side(&self.mine), side(&self.theirs)) {
            (Some(mine), Some(theirs)) => (&self.mine.rows[mine], &self.theirs.rows[theirs]),
            (Some(mine), None) if untouched(&self.mine, mine) => return Became::Gone,
            (None, Some(theirs)) if untouched(&self.theirs, theirs) => return Became::Gone,
            (None, None) => return Became::Gone,
            _ => return Became::Asks,
        };
        let depth = match (mine.depth == was.depth, theirs.depth == was.depth) {
            (true, _) => theirs.depth,
            (_, true) => mine.depth,
            _ if mine.depth == theirs.depth => mine.depth,
            _ => return Became::Asks,
        };
        // Blanks alone are layout: the file's stands, unless only `mine` has any.
        let text = if mine.name == theirs.name || mine.name == was.name {
            let typed = theirs.text == was.text && mine.name == was.name;
            [theirs.text, mine.text][usize::from(typed)].to_owned()
        } else if theirs.name == was.name {
            mine.text.to_owned()
        } else {
            let mut text = String::new();
            for piece in join_text(was.text, mine.text, theirs.text, self.is_org) {
                match piece {
                    Piece::Settled(piece) => text.push_str(&piece),
                    Piece::Disputed { .. } => return Became::Asks,
                }
            }
            text
        };
        let rest = [theirs.rest, mine.rest][usize::from(theirs.rest == was.rest)];
        Became::Row(depth, text + rest)
    }

    /// The new blocks of `theirs` before row `gap` that `mine` has there too,
    /// each with all that stands under it. Rows a side removed divide its new
    /// ones from nothing: there is all of that stretch. `taken`: the blocks of
    /// `mine` that already are one of `theirs`.
    fn find_twice(&mut self, gap: usize, taken: &mut HashSet<usize>) {
        if self.theirs.new[gap].is_empty() {
            return;
        }
        let heads = |side: &Side, gap: usize| {
            let (mut out, mut at) = (Vec::new(), side.new[gap].start);
            while at < side.new[gap].end {
                let end = side.end(at).min(side.new[gap].end);
                out.push(at..end);
                at = end;
            }
            out
        };
        let kept = (gap..self.was.len()).find(|row| self.theirs.now[*row].is_some());
        let there = place(&self.mine, gap)..=kept.unwrap_or(self.was.len());
        let mine: Vec<_> = there.flat_map(|gap| heads(&self.mine, gap)).collect();
        for block in heads(&self.theirs, gap) {
            let same = |other: &&Range<usize>| {
                let (a, b) = (
                    &self.mine.rows[(*other).clone()],
                    &self.theirs.rows[block.clone()],
                );
                let under = self.name(true, a[0].under) == self.name(false, b[0].under);
                under && a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.is(b))
            };
            let free = |other: &&Range<usize>| !taken.contains(&other.start);
            if let Some(other) = mine.iter().filter(free).find(same) {
                taken.insert(other.start);
                self.twice.extend(block.zip(other.clone()));
            }
        }
    }

    /// The slots both sides changed: a row, or one each put something else for.
    fn disputed(&self) -> HashSet<usize> {
        let asks = |(_, became): &(usize, &Became)| matches!(became, Became::Asks);
        let rows = self.became.iter().enumerate().filter(asks);
        let mut out: HashSet<_> = rows.map(|(row, _)| 2 * row + 1).collect();
        let twins: HashSet<_> = self.twice.values().copied().collect();
        // Where each side's new rows for a row that is gone stand.
        let (mut a, mut b) = (1, 1);
        for row in 1..self.was.len() {
            match (self.mine.now[row], self.theirs.now[row]) {
                (None, None) => {
                    let mine = self.mine.new[a].clone().any(|at| !twins.contains(&at));
                    let mut theirs = self.theirs.new[b].clone();
                    if mine && theirs.any(|at| !self.twice.contains_key(&at)) {
                        out.extend([2 * row + 1, 2 * a, 2 * b]);
                    }
                }
                (mine, theirs) => {
                    a = mine.map_or(a, |_| row + 1);
                    b = theirs.map_or(b, |_| row + 1);
                }
            }
        }
        out
    }

    fn slots(&self) -> Range<usize> {
        1..2 * self.was.len() + 1
    }

    /// The result's rows. In the slots `asks` they are `mine`'s.
    fn rows(&self, asks: &HashSet<usize>) -> Vec<Out> {
        let mut out = Vec::new();
        let twins: HashMap<_, _> = self
            .twice
            .iter()
            .map(|(theirs, mine)| (mine, theirs))
            .collect();
        for slot in self.slots() {
            if slot % 2 == 1 && !asks.contains(&slot) {
                if let Became::Row(depth, raw) = &self.became[slot / 2] {
                    out.push(Out {
                        depth: *depth,
                        raw: raw.clone(),
                        slot,
                        mine: self.mine.now[slot / 2],
                        theirs: self.theirs.now[slot / 2],
                    });
                }
                continue;
            }
            let mut mine = self.one(slot, true);
            for row in mine.iter_mut().filter(|_| !asks.contains(&slot)) {
                // Its blanks are as in the file.
                if let Some(twin) = row.mine.and_then(|at| twins.get(&at)) {
                    let theirs = &self.theirs.rows[**twin];
                    row.raw = [theirs.text, theirs.rest].concat();
                }
            }
            out.extend(mine);
            if slot % 2 == 0 && !asks.contains(&slot) {
                let mut theirs = self.one(slot, false);
                theirs.retain(|row| !self.twice.contains_key(&row.theirs.unwrap()));
                out.extend(theirs);
            }
        }
        out
    }

    /// The page of `theirs` with the slots `asks` as they were.
    fn before(&self, asks: &HashSet<usize>) -> Vec<Out> {
        let slot = |slot: usize| match (asks.contains(&slot), slot % 2) {
            (false, _) => self.one(slot, false),
            (_, 0) => Vec::new(),
            _ => vec![self.out(&self.was[slot / 2], slot, None, None)],
        };
        self.slots().flat_map(slot).collect()
    }

    fn out(&self, row: &Row, slot: usize, mine: Option<usize>, theirs: Option<usize>) -> Out {
        Out {
            depth: row.depth,
            raw: [row.text, row.rest].concat(),
            slot,
            mine,
            theirs,
        }
    }

    /// One side's own rows in `slot`.
    fn one(&self, slot: usize, mine: bool) -> Vec<Out> {
        let side = if mine { &self.mine } else { &self.theirs };
        let rows = match slot % 2 {
            0 => side.new[slot / 2].clone(),
            _ => side.now[slot / 2].map_or(0..0, |at| at..at + 1),
        };
        let place = |at| {
            if mine {
                (Some(at), None)
            } else {
                (None, Some(at))
            }
        };
        rows.map(|at| self.out(&side.rows[at], slot, place(at).0, place(at).1))
            .collect()
    }

    /// Row `at` of a side, as a name both sides share: a row that was, or the
    /// slot and number of a new one.
    fn name(&self, mine: bool, at: usize) -> (u8, usize) {
        let side = if mine { &self.mine } else { &self.theirs };
        match (side.was[at], self.twice.get(&at)) {
            (Some(was), _) => (0, was),
            (None, Some(twin)) if !mine => (1, *twin),
            (None, _) => (2 - u8::from(mine), at),
        }
    }

    /// The slot of the row a side calls `name`.
    fn slot(&self, name: (u8, usize)) -> usize {
        let side = match name.0 {
            0 => return 2 * name.1 + 1,
            1 => &self.mine,
            _ => &self.theirs,
        };
        let before = (0..name.1).rev().find_map(|at| side.was[at]);
        2 * (before.unwrap() + 1)
    }

    /// Slots to ask about beside `asks`, because `page` cannot stay as it is
    /// there: a row is not under the one its writer put it under, or is there
    /// more often than either side has it.
    fn stray(&self, page: &[Out], asks: &HashSet<usize>) -> HashSet<usize> {
        let mut out = HashSet::new();
        let mut open: Vec<(usize, (u8, usize), usize)> = Vec::new();
        for row in page {
            let parent = |mine: bool, at: usize| {
                let side = if mine { &self.mine } else { &self.theirs };
                self.name(mine, side.rows[at].under)
            };
            let mine = row.mine.map(|at| parent(true, at));
            let theirs = row.theirs.map(|at| parent(false, at));
            let was = (0, self.was.get(row.slot / 2).map_or(0, |was| was.under));
            let wanted = match (mine, theirs) {
                (Some(mine), Some(theirs)) if mine == was => theirs,
                (Some(mine), Some(theirs)) if theirs != was && mine != theirs => {
                    out.insert(row.slot);
                    mine
                }
                (mine, theirs) => mine.or(theirs).unwrap(),
            };
            while open.last().is_some_and(|over| over.0 >= row.depth) {
                open.pop();
            }
            if row.depth > 0 {
                let over = open.last().unwrap();
                if over.1 != wanted || over.0 + 1 != row.depth {
                    out.extend([row.slot, self.slot(wanted), over.2]);
                }
            }
            let name = match (row.slot % 2, row.mine) {
                (1, _) => (0, row.slot / 2),
                (_, Some(at)) => self.name(true, at),
                _ => self.name(false, row.theirs.unwrap()),
            };
            open.push((row.depth, name, row.slot));
        }
        self.too_often(page, asks, &mut out);
        // Where the new blocks of `theirs` ask, so do those they stand for.
        let mut stands = 1;
        for (row, now) in self.theirs.now.iter().enumerate() {
            if now.is_some() {
                stands = row + 1;
            } else if asks.contains(&(2 * stands)) && !self.theirs.new[stands].is_empty() {
                out.insert(2 * row + 1);
            }
        }
        // What a side took from one place and put in another is one question:
        // when the other side removed it, and when either place asks already.
        for mine in [true, false] {
            let side = if mine { &self.mine } else { &self.theirs };
            let gone = |at: &usize| side.now[*at].is_none();
            let both = |at: usize| self.mine.now[at].is_none() && self.theirs.now[at].is_none();
            let asked = |at: &usize| both(*at) || (!mine && !asks.is_empty());
            let from: Vec<_> = (0..self.was.len()).filter(gone).filter(asked).collect();
            for (from, to) in self.moved(&from, mine) {
                if both(from / 2) || asks.contains(&from) != asks.contains(&to) {
                    out.extend([from, to]);
                }
            }
        }
        // What was asked about already and does not fit still: all around it.
        out.remove(&1);
        if !out.is_empty() && out.is_subset(asks) {
            let wider = |slot: &usize| [slot.saturating_sub(1).max(1), slot + 1];
            out = out.iter().flat_map(wider).collect();
            out.retain(|slot| self.slots().contains(slot));
            if out.is_subset(asks) {
                out = self.slots().collect();
            }
        }
        out.retain(|slot| !asks.contains(slot));
        out
    }

    /// The slots of each of the rows `gone` from a side and of each new one
    /// only that side has that says much the same.
    fn moved(&self, gone: &[usize], mine: bool) -> Vec<(usize, usize)> {
        let side = if mine { &self.mine } else { &self.theirs };
        let twins: HashSet<_> = match mine {
            true => self.twice.values().collect(),
            false => self.twice.keys().collect(),
        };
        let new = |at: &usize| side.was[*at].is_none() && !twins.contains(at);
        let new: Vec<_> = (0..side.rows.len()).filter(new).collect();
        let slots = |(from, to)| (2 * from + 1, self.slot((2 - u8::from(mine), to)));
        if gone.len() * new.len() > MAX_PAIRS {
            // Not compared: any may be any.
            let first = gone.iter().map(|from| (*from, new[0]));
            let all = first.chain(new.iter().map(|to| (gone[0], *to)));
            return all.map(slots).collect();
        }
        let pairs = gone
            .iter()
            .flat_map(|from| new.iter().map(move |to| (*from, *to)));
        pairs
            .filter(|(from, to)| alike(&self.was[*from], &side.rows[*to]) > 0)
            .map(slots)
            .collect()
    }

    /// The slots of each text that stands in `page`, outside `asks`, more often
    /// than either side has it: both put it there, in two places, or one moved
    /// a block and the other did too, or took it away.
    fn too_often(&self, page: &[Out], asks: &HashSet<usize>, out: &mut HashSet<usize>) {
        let mut times: HashMap<&str, [usize; 4]> = HashMap::new();
        let all = [&self.was, &self.mine.rows, &self.theirs.rows];
        for (side, rows) in all.into_iter().enumerate() {
            for row in rows.iter().filter(|row| !row.name.trim().is_empty()) {
                times.entry(&row.name).or_default()[side] += 1;
            }
        }
        for row in page.iter().filter(|row| !asks.contains(&row.slot)) {
            if let Some(times) = times.get_mut(without_layout(&row.raw).as_str()) {
                times[3] += 1;
            }
        }
        let over = |[was, mine, theirs, here]: [usize; 4]| {
            let explained = match mine < was && theirs < was {
                true => mine.min(theirs),
                false => mine.max(theirs),
            };
            here > explained
        };
        times.retain(|_, times| over(*times));
        if times.is_empty() {
            return;
        }
        let many = |row: &Row| times.contains_key(row.name.as_str());
        for (at, row) in self.was.iter().enumerate() {
            out.extend(many(row).then_some(2 * at + 1));
        }
        for (name, side) in [(1, &self.mine), (2, &self.theirs)] {
            for (at, row) in side.rows.iter().enumerate() {
                if many(row) {
                    out.insert(side.was[at].map_or_else(|| self.slot((name, at)), |at| 2 * at + 1));
                }
            }
        }
    }
}

/// A page of rows, each its depth and text.
fn document(rows: impl Iterator<Item = (usize, String)>, org: bool) -> Document {
    let mut page = Document {
        pre_block: None,
        roots: Vec::new(),
        org,
    };
    // The open blocks from the outermost in, each with its depth.
    let mut open: Vec<(usize, DocBlock)> = Vec::new();
    fn close(open: &mut Vec<(usize, DocBlock)>, page: &mut Document, depth: usize) {
        while open.last().is_some_and(|last| last.0 >= depth) {
            let (_, block) = open.pop().unwrap();
            match open.last_mut() {
                Some((_, over)) => over.children.push(block),
                None => page.roots.push(block),
            }
        }
    }
    for (depth, raw) in rows {
        if depth == 0 {
            page.pre_block = (!raw.is_empty()).then_some(raw);
            continue;
        }
        close(&mut open, &mut page, depth);
        let mut block = DocBlock::new(raw);
        block.set_org(org);
        open.push((depth, block));
    }
    close(&mut open, &mut page, 0);
    page
}
