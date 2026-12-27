//! What the user did to a page, made in the page another program wrote.
//!
//! The file's page is taken whole. The user's changes are a list by key, read
//! off the page they typed on and the page they have; each is made where its
//! block is found ([`crate::same_blocks`]). What cannot be placed for certain
//! is a question about one closed place, never a guess.

use crate::block_id::BlockId;
use crate::block_regions;
use crate::doc::{parse_page, DocBlock, Document, SerializeOpts};
use crate::layout_retention::save_page;
use crate::same_blocks::{half, without_layout, Line, Names, Was};
use crate::text_merge::{is_word, join_text, lcs_matches, running, Piece};
use crate::vcs_markers::vcs_conflict_markers;
use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, HashSet};
use tine_base::format::Format;

/// A page file's text, and its page with the keys of its blocks where they are known.
#[derive(Clone, Copy)]
pub struct Keyed<'a> {
    pub text: &'a str,
    pub page: Option<&'a Document>,
}

/// A page joined ([`join_files`]): its text, the page that is, every block with
/// its key, what it asks, and the file's page, with keys when it asks nothing.
pub struct Joined {
    pub text: String,
    pub page: Document,
    pub file: Document,
    pub asks: Option<Question>,
}

/// The file `theirs` with the places in question as they were before, and the
/// keys of the blocks in question there; the empty key is the text before the
/// first bullet. The user's new ones that may be a new block of the file are
/// among them: nothing there says that they ask.
pub struct Question {
    pub text: String,
    pub page: Document,
    pub blocks: Vec<BlockId>,
}

/// Make in `theirs` what `mine` changed since `before`.
///
/// Another program may change, move or remove all that the user did not touch.
/// A change asks when its block, or the parent it needs, is not found there, or
/// when both sides changed one block in ways [`join_text`] cannot join. The
/// question is the whole place between the nearest found blocks the user did
/// not touch, and there the page is as in `mine`. `asked` ([`Question::blocks`])
/// goes on asking until `theirs` has there what `before` has, or is `mine`.
///
/// The question holds only text that stands in `filed` too, a file's: a block
/// is blank there else, which no file answers for the user. Text that was in no
/// file would count as taken out by the program whose file lacks it.
///
/// Which block is which is told by the keys of two pages, else by their texts,
/// and then asks more often. A text with merge markers, and a page
/// that would not read back as it was joined, are one question about all of it.
/// A block whose key nobody knows gets a `new_key`. O(pages), and a parse of
/// each block both changed.
pub fn join_files(
    format: Format,
    before: Keyed,
    mine: Keyed,
    theirs: Keyed,
    filed: Keyed,
    asked: &[BlockId],
    new_key: &mut dyn FnMut() -> BlockId,
) -> Joined {
    let read = |side: Keyed| {
        let page = side.page.cloned();
        page.unwrap_or_else(|| parse_page(format, side.text, false).0)
    };
    let (mut old, mut own, mut file) = (read(before), read(mine), read(theirs));
    let known = [before, mine, theirs].map(|side| side.page.is_some());
    let theirs = theirs.text;
    let other = (filed.text != before.text).then(|| read(filed));
    let mut names = Names::default();
    let lines = [&old, &own, &file].map(|page| names.lines(page));
    let had = other.as_ref().map(|other| names.lines(other));
    let had = had.as_ref().unwrap_or(&lines[WAS]).iter();
    let had: HashSet<_> = had.map(|line| line.text).collect();
    let asks: HashSet<_> = asked.iter().collect();
    let mut join = Join::new(
        [&old, &own, &file],
        &lines,
        &names,
        known,
        had,
        &asks,
        new_key,
    );
    let marked = |text| !vcs_conflict_markers(text, format).is_empty();
    // The user's page is the file's but for layout: the file stands as it is.
    let same = lines[MINE][0].whole == lines[FILE][0].whole;
    let made = (!same && !marked(mine.text) && !marked(theirs)).then(|| {
        join.make_changes(&asks);
        join.close_places();
        join.key_file(new_key);
        let page = join.page(false).0;
        (page, join.asks().then(|| join.page(true)))
    });
    let keys = join.keys;
    drop(lines);
    let file_keys = &keys[if same { MINE } else { FILE }];
    for (page, keys) in [
        (&mut old, &keys[WAS]),
        (&mut own, &keys[MINE]),
        (&mut file, file_keys),
    ] {
        give(&mut page.roots, &mut keys.iter().skip(1));
    }
    if same {
        return Joined {
            text: theirs.to_owned(),
            page: file.clone(),
            file,
            asks: None,
        };
    }
    let opts = parse_page(format, theirs, true).1.unwrap_or_default();
    let write = |page| written(page, theirs, &file, &opts);
    let joined = made.and_then(|(page, left)| {
        let asks = match left {
            None => None,
            Some((left, blocks)) => {
                let (text, page) = write(left)?;
                Some(Question { text, page, blocks })
            }
        };
        let (text, page) = write(page)?;
        Some((text, page, asks))
    });
    let (text, page, asks) = joined.unwrap_or_else(|| {
        let (text, page) = match other {
            None => (before.text.to_owned(), old),
            Some(_) => Default::default(),
        };
        let whole = Question {
            text,
            page,
            blocks: asked.to_vec(),
        };
        (mine.text.to_owned(), own, Some(whole))
    });
    Joined {
        text,
        page,
        file,
        asks,
    }
}

/// `page` as a save writes it over the file `theirs`; `None` when it would not
/// read back as it is.
fn written(
    mut page: Document,
    theirs: &str,
    file: &Document,
    opts: &SerializeOpts,
) -> Option<(String, Document)> {
    fn same(page: &[DocBlock], read: &mut [DocBlock]) -> bool {
        page.len() == read.len()
            && page.iter().zip(read).all(|(block, read)| {
                read.uuid = block.uuid.clone();
                without_layout(block.raw()) == without_layout(read.raw())
                    && same(&block.children, &mut read.children)
            })
    }
    let org = page.org;
    let (text, mut read) = save_page(&mut page, org, Some((theirs, file, opts))).ok()?;
    let head = |page: &Document| {
        let head = page.pre_block.as_deref().unwrap_or_default();
        without_layout(head).into_owned()
    };
    let as_it_is = head(&page) == head(&read) && same(&page.roots, &mut read.roots);
    as_it_is.then_some((text, read))
}

/// Give the blocks, in page order, these keys.
fn give<'k>(blocks: &mut [DocBlock], keys: &mut impl Iterator<Item = &'k BlockId>) {
    for block in blocks {
        block.uuid.clone_from(keys.next().unwrap());
        give(&mut block.children, keys);
    }
}

// The pages a place is closed over: as it was, the user's, the file's, and the
// file's with the user's changes made in it.
const WAS: usize = 0;
const MINE: usize = 1;
const FILE: usize = 2;
const MADE: usize = 3;

/// What stands under one found block between two of its bounds (or an end):
/// that block's number before, and the number of bounds before the place.
type Place = (usize, usize);

/// A block of the page made: first the file's own, then the user's new ones.
struct Node<'a> {
    raw: Cow<'a, str>,
    parent: usize,
    children: Vec<usize>,
    /// The user's new block it is.
    mine: Option<usize>,
    gone: bool,
}

struct Join<'a, 'l> {
    org: bool,
    lines: &'l [Vec<Line<'a>>; 3],
    /// The texts (`Line::text`) that a file is known to have had.
    had: HashSet<usize>,
    keys: [Vec<BlockId>; 3],
    /// The user's new blocks are told by their words too: they came without keys,
    /// as after a crash, or some ask already.
    by_words: bool,
    /// The blocks that are new in the file, by key, and by the words of each.
    new: Vec<usize>,
    new_keys: HashMap<BlockId, usize>,
    /// The blocks whose `id::` is new in the file.
    new_ids: HashMap<usize, usize>,
    new_words: HashMap<&'a str, Vec<usize>>,
    /// The user's blocks that may be one of those, which that may be.
    alike: HashMap<usize, Vec<usize>>,
    /// For each block of the file, the one before it is.
    file_was: Vec<Option<Was>>,
    /// For each of the user's, by key; and the reverse of both, sure ones only.
    mine_was: Vec<Option<usize>>,
    kept: Vec<Option<usize>>,
    found: Vec<Option<usize>>,
    /// The blocks before that the user changed, or that ask already.
    touched: Vec<bool>,
    made: Vec<Node<'a>>,
    /// Where each of the user's blocks stands in the page made.
    at: Vec<Option<usize>>,
    /// The page and the line of each change that could not be made.
    open: Vec<(usize, usize)>,
    /// The text before the first bullet asks.
    head: bool,
    place: [Vec<Option<Place>>; 4],
    /// The question each block is in, and each place; and of each question the
    /// one it became part of, and whether the file has there what was there
    /// before.
    inside: [Vec<Option<usize>>; 4],
    places: HashMap<Place, usize>,
    part_of: Vec<usize>,
    settled: Vec<bool>,
}

/// The longest part of `all` that is in order.
fn in_order(all: &[usize]) -> Vec<usize> {
    if all.is_sorted() {
        return all.to_vec();
    }
    let mut sorted = all.to_vec();
    sorted.sort_unstable();
    let same = lcs_matches(&sorted, all).unwrap_or_default();
    same.into_iter().map(|(at, _)| sorted[at]).collect()
}

/// One block's text when `mine` and `theirs` both changed it; `None` asks.
/// Blanks alone are layout: the file's stand, unless only the user has any.
fn both(was: &str, mine: &str, theirs: &str, org: bool) -> Option<String> {
    if theirs == was {
        return Some(mine.to_owned());
    }
    let parts = |raw: &'_ str| raw.trim_end().len();
    let [(was, blank), (mine, typed), (theirs, there)] =
        [was, mine, theirs].map(|raw| raw.split_at(parts(raw)));
    let [a, b, c] = [was, mine, theirs].map(without_layout);
    let mut text = String::new();
    if b == c || a == b {
        text.push_str(theirs);
    } else if a == c {
        text.push_str(mine);
    } else {
        for piece in join_text(was, mine, theirs, org) {
            match piece {
                Piece::Settled(piece) => text.push_str(&piece),
                Piece::Disputed { .. } => return None,
            }
        }
    }
    Some(text + if there == blank { typed } else { there })
}

impl<'a, 'l> Join<'a, 'l> {
    fn new(
        [before, own, file]: [&Document; 3],
        lines: &'l [Vec<Line<'a>>; 3],
        names: &Names,
        known: [bool; 3],
        had: HashSet<usize>,
        asked: &HashSet<&BlockId>,
        new_key: &mut dyn FnMut() -> BlockId,
    ) -> Self {
        let [was, mine, theirs] = lines;
        let reverse = |of: &[Option<usize>], len: usize| {
            let mut out = vec![None; len];
            for (line, was) in of.iter().enumerate() {
                was.map(|was| out[was] = Some(line));
            }
            out
        };
        let sure = |all: &[Option<Was>]| -> Vec<Option<usize>> {
            let sure = all.iter().map(|was| was.filter(|was| was.sure));
            sure.map(|was| was.map(|was| was.line)).collect()
        };
        let key = |line: &Line| line.block.map_or_else(BlockId::default, |b| b.uuid.clone());
        let [mut old_keys, mut own_keys, file_keys] =
            [was, mine, theirs].map(|lines| lines.iter().map(key).collect::<Vec<_>>());
        // Which one before each is: by its key when both pages have theirs. Two
        // without a key in common have them from two sources.
        let same = |page: usize, doc: &Document, keys: &[BlockId]| -> Vec<Option<Was>> {
            // The page itself is the first line of each, and has no key.
            let given = |&(line, key): &(usize, &BlockId)| line == 0 || !key.is_empty();
            let old = old_keys.iter().enumerate().filter(given);
            let old: HashMap<_, _> = old.map(|(line, key)| (key, line)).collect();
            let keys = keys.iter().enumerate();
            let was = keys.map(|line| old.get(line.1).copied().filter(|_| given(&line)));
            let was = was.map(|line| line.map(|line| Was { line, sure: true }));
            let was: Vec<_> = was.collect();
            match known[WAS] && known[page] && was[1..].iter().any(Option::is_some) {
                true => was,
                false => names.same_lines([before, doc], [&lines[WAS], &lines[page]]),
            }
        };
        let mine_was = sure(&same(MINE, own, &own_keys));
        let file_was = same(FILE, file, &file_keys);
        let kept = reverse(&mine_was, was.len());
        let mut new_words: HashMap<_, Vec<_>> = HashMap::new();
        let (mut new_keys, mut new_ids) = (HashMap::new(), HashMap::new());
        let mut added = (1..mine.len()).filter(|line| mine_was[*line].is_none());
        let by_words = !known[MINE] || added.any(|line| asked.contains(&own_keys[line]));
        let is_new = |line: &usize| file_was[*line].is_none_or(|was| !was.sure);
        let new: Vec<_> = (1..theirs.len()).filter(is_new).collect();
        for (line, is) in theirs.iter().enumerate().filter(|(_, is)| is.named) {
            // A block it had may have its `id::` since this write.
            let old = file_was[line].filter(|old| old.sure);
            if old.is_none_or(|old| was[old.line].name != is.name) {
                new_ids.insert(is.name, line);
            }
        }
        for &line in &new {
            new_keys.insert(file_keys[line].clone(), line);
            for word in running(theirs[line].raw).into_iter().filter(|_| by_words) {
                new_words.entry(word).or_default().push(line);
            }
        }
        new_keys.remove(&BlockId::default());
        for (line, key) in old_keys.iter_mut().enumerate().skip(1) {
            if key.is_empty() {
                let mine = kept[line].map(|line| own_keys[line].clone());
                *key = mine
                    .filter(|key| !key.is_empty())
                    .unwrap_or_else(&mut *new_key);
            }
        }
        for (line, key) in own_keys.iter_mut().enumerate().skip(1) {
            if key.is_empty() {
                *key = mine_was[line].map_or_else(&mut *new_key, |line| old_keys[line].clone());
            }
        }
        let node = |line: &Line<'a>| Node {
            raw: line.raw.into(),
            parent: line.parent,
            children: line.children.clone(),
            mine: None,
            gone: false,
        };
        Self {
            org: file.org,
            lines,
            had,
            keys: [old_keys, own_keys, file_keys],
            by_words,
            new,
            new_keys,
            new_ids,
            new_words,
            alike: HashMap::new(),
            kept,
            found: reverse(&sure(&file_was), was.len()),
            touched: vec![false; was.len()],
            made: theirs.iter().map(node).collect(),
            at: vec![None; mine.len()],
            open: Vec::new(),
            head: false,
            place: Default::default(),
            inside: Default::default(),
            places: HashMap::new(),
            part_of: Vec::new(),
            settled: Vec::new(),
            file_was,
            mine_was,
        }
    }

    fn make_changes(&mut self, asked: &HashSet<&BlockId>) {
        let [was, mine, theirs] = self.lines;
        for line in (1..was.len()).filter(|line| asked.contains(&self.keys[WAS][*line])) {
            self.touched[line] = true;
            self.open.push((WAS, line));
        }
        self.at[0] = Some(0);
        let [a, b, c] = [was, mine, theirs].map(|lines| &lines[0]);
        let no_key = BlockId::default();
        let head = asked.contains(&no_key);
        if a.raw != b.raw || head {
            let text = match head {
                true => (c.text == a.text || c.text == b.text).then(|| b.raw.to_owned()),
                false => both(a.raw, b.raw, c.raw, self.org),
            };
            self.head = text.is_none();
            self.made[0].raw = text.map_or(b.raw.into(), Cow::Owned);
        }
        // The blocks that stand among the others under one as they did.
        let mut steady = vec![false; was.len()];
        for over in mine {
            let old = |line: &usize| self.mine_was[*line];
            let same = |line: &usize| {
                let over = self.mine_was[mine[self.kept[*line].unwrap()].parent];
                over == Some(was[*line].parent)
            };
            let old: Vec<_> = over.children.iter().filter_map(old).filter(same).collect();
            in_order(&old)
                .into_iter()
                .for_each(|line| steady[line] = true);
        }
        for line in 1..mine.len() {
            match self.mine_was[line] {
                Some(old) => self.change(line, old, !steady[old]),
                None => self.add(line, asked.contains(&self.keys[MINE][line])),
            }
        }
        for line in 1..was.len() {
            if self.kept[line].is_some() {
                continue;
            }
            self.touched[line] = true;
            if self.kept[was[line].parent].is_none() {
                continue;
            }
            match self.found[line] {
                Some(at) if theirs[at].whole == was[line].whole => self.remove(at),
                _ => self.open.push((WAS, line)),
            }
        }
    }

    /// The user's block `line` was `old`: its new text, and its new place.
    fn change(&mut self, line: usize, old: usize, moved: bool) {
        let [was, mine, theirs] = self.lines;
        self.at[line] = self.found[old];
        let edited = mine[line].raw != was[old].raw;
        if !edited && !moved {
            return;
        }
        self.touched[old] = true;
        // An `id::` that both gave a block is one block's.
        let same = self
            .new_id(line)
            .filter(|_| mine[line].name != was[old].name);
        if let Some(other) = same.filter(|other| self.found[old] != Some(*other)) {
            self.may_be(line, vec![other]);
            return self.open.push((WAS, old));
        }
        let Some(at) = self.found[old] else {
            // Both may have written the same there. It is certain by the text alone.
            let once = |page: &[Line], text| page.iter().filter(|l| l.text == text).count() == 1;
            let sure = !mine[line].raw.trim().is_empty()
                && once(theirs, mine[line].text)
                && once(was, was[old].text);
            let over = self.at[mine[line].parent].filter(|_| sure && !moved);
            if !over.is_some_and(|over| self.twin(line, over)) {
                self.open.push((WAS, old));
            }
            return;
        };
        if edited {
            match both(was[old].raw, mine[line].raw, theirs[at].raw, self.org) {
                Some(text) => self.made[at].raw = text.into(),
                None => self.open.push((WAS, old)),
            }
        }
        if moved {
            let stands = self.found[was[old].parent] == Some(theirs[at].parent);
            let over = self.at[mine[line].parent].filter(|over| stands && !self.under(*over, at));
            let Some(over) = over else {
                return self.open.push((WAS, old));
            };
            let from = self.made[at].parent;
            self.made[from].children.retain(|child| *child != at);
            let to = self.after(line, over);
            self.made[over].children.insert(to, at);
            self.made[at].parent = over;
        }
    }

    /// Whether the file has a new block at the place of the user's `line` under
    /// `over` that reads the same: it is that one.
    fn twin(&mut self, line: usize, over: usize) -> bool {
        let [_, mine, theirs] = self.lines;
        let to = self.after(line, over);
        let new = |at: &&usize| {
            self.file_was
                .get(**at)
                .is_none_or(|was| !was.is_some_and(|w| w.sure))
        };
        let mut there = self.made[over].children[to..].iter().take_while(new);
        let twin = there.find(|at| {
            let file = theirs.get(**at).filter(|_| self.made[**at].mine.is_none());
            file.is_some_and(|file| file.whole == mine[line].whole)
        });
        let mut pairs: Vec<_> = twin.map(|twin| (line, *twin)).into_iter().collect();
        let is_there = !pairs.is_empty();
        while let Some((one, twin)) = pairs.pop() {
            let new = one == line || self.mine_was[one].is_none();
            if new && self.was(FILE, twin).is_none() {
                (self.at[one], self.made[twin].mine) = (Some(twin), Some(one));
                let below = mine[one].children.iter().zip(&theirs[twin].children);
                pairs.extend(below.map(|(a, b)| (*a, *b)));
            }
        }
        is_there
    }

    /// The user's new block `line`, which `asks` already or not; one the file has
    /// at its place too stays once.
    fn add(&mut self, line: usize, asks: bool) {
        let mine = &self.lines[MINE];
        if self.at[line].is_some() {
            return;
        }
        let over = self.at[mine[line].parent];
        if over.is_some_and(|over| self.twin(line, over)) {
            return;
        }
        let other = self.elsewhere(line).map(|other| vec![other]);
        // The one it asks about may read otherwise by now.
        if let Some(others) = other.or_else(|| asks.then(|| self.new.clone())) {
            self.may_be(line, others);
            return self.open.push((MINE, line));
        }
        let Some(over) = over else {
            return self.open.push((MINE, line));
        };
        let (to, at) = (self.after(line, over), self.made.len());
        self.at[line] = Some(at);
        self.made[over].children.insert(to, at);
        self.made.push(Node {
            raw: mine[line].raw.into(),
            parent: over,
            children: Vec::new(),
            mine: Some(line),
            gone: false,
        });
    }

    /// The new block of the file that may be the user's new one: it has its key
    /// or its `id::`, or, for text from before a crash, half its words. It may be
    /// in the file already, by a save of Tine's, and changed on both sides since.
    fn elsewhere(&self, line: usize) -> Option<usize> {
        if let Some(same) = self.new_keys.get(&self.keys[MINE][line]) {
            return Some(*same);
        }
        if let Some(same) = self.new_id(line) {
            return Some(same);
        }
        let raw = self.lines[MINE][line].raw;
        let words: HashSet<_> = running(raw).into_iter().filter(|w| is_word(w)).collect();
        let there = words.iter().filter_map(|word| self.new_words.get(word));
        let there: BTreeSet<_> = there.flatten().copied().collect();
        let mut there = there.into_iter();
        there.find(|at| half(raw, self.lines[FILE][*at].raw, self.org))
    }

    /// The user's `line` may be one of `others` in the file, which so are in question.
    fn may_be(&mut self, line: usize, others: Vec<usize>) {
        for other in &others {
            if let Some(old) = self.was(FILE, *other) {
                self.touched[old] = true;
            }
        }
        self.alike.insert(line, others);
    }

    /// The block of the file that has the `id::` of the user's `line` since this write.
    fn new_id(&self, line: usize) -> Option<usize> {
        let mine = &self.lines[MINE][line];
        self.new_ids.get(&mine.name).copied().filter(|_| mine.named)
    }

    /// The place under `over` right after the nearest block before `line` that
    /// stands there, else the first.
    fn after(&self, line: usize, over: usize) -> usize {
        let mine = &self.lines[MINE];
        let before = mine[mine[line].parent].children.iter();
        let mut before: Vec<_> = before.take_while(|other| **other != line).collect();
        before.reverse();
        let there = before.into_iter().find_map(|other| {
            let at = self.at[*other].filter(|at| self.made[*at].parent == over)?;
            self.made[over]
                .children
                .iter()
                .position(|child| *child == at)
        });
        there.map_or(0, |at| at + 1)
    }

    fn under(&self, mut line: usize, over: usize) -> bool {
        while line != over && line != 0 {
            line = self.made[line].parent;
        }
        line == over
    }

    fn remove(&mut self, at: usize) {
        let over = self.made[at].parent;
        self.made[over].children.retain(|child| *child != at);
        let mut all = vec![at];
        while let Some(at) = all.pop() {
            self.made[at].gone = true;
            all.extend(&self.made[at].children);
        }
    }

    fn children(&self, page: usize, line: usize) -> &[usize] {
        match self.lines.get(page) {
            Some(lines) => &lines[line].children,
            None => &self.made[line].children,
        }
    }

    /// The block before that `line` of a page is.
    fn was(&self, page: usize, line: usize) -> Option<usize> {
        match page {
            WAS => Some(line),
            MINE => self.mine_was[line],
            _ => Some((*self.file_was.get(line)?).filter(|was| was.sure)?.line),
        }
    }

    /// Where the block `line` of a page stands in each page.
    fn stands(&self, page: usize, line: usize) -> [Option<usize>; 4] {
        let was = self.was(page, line);
        let made = match (was, page) {
            (Some(was), _) => self.found[was],
            (None, MINE) => self.at[line],
            _ => Some(line),
        };
        let mine = match (was, page) {
            (Some(was), _) => self.kept[was],
            (None, MINE) => Some(line),
            _ => self.made[line].mine,
        };
        let file = made.filter(|line| *line < self.lines[FILE].len());
        [was, mine, file, made.filter(|line| !self.made[*line].gone)]
    }

    /// The block `line` before in each page, when it is found and still there.
    fn found_in_all(&self, line: usize) -> Option<[usize; 4]> {
        let file = self.found[line]?;
        Some([line, self.kept[line]?, file, file])
    }

    /// Divide the pages into places, and close each one with an open change:
    /// a block that stands inside a question on one page and outside it on
    /// another brings its other place into it, until nothing changes.
    fn close_places(&mut self) {
        if self.open.is_empty() {
            return;
        }
        let [was, mine, theirs] = self.lines;
        let sizes = [was.len(), mine.len(), theirs.len(), self.made.len()];
        self.place = sizes.map(|size| vec![None; size]);
        self.inside = sizes.map(|size| vec![None; size]);
        for (line, over) in was.iter().enumerate() {
            let Some(all) = self.found_in_all(line) else {
                continue;
            };
            // What the user did not touch, under it on every page, in one order.
            let bound = over.children.iter().filter_map(|&child| {
                let [_, own, file, _] = self.found_in_all(child)?;
                let under = mine[own].parent == all[MINE] && theirs[file].parent == all[FILE];
                (under && !self.touched[child]).then_some(file)
            });
            let mut bounds = vec![false; over.children.len()];
            for file in in_order(&bound.collect::<Vec<_>>()) {
                let old = self.was(FILE, file).unwrap();
                bounds[over.children.binary_search(&old).unwrap()] = true;
            }
            for (page, at) in all.into_iter().enumerate() {
                let mut before = 0;
                for child in self.children(page, at).to_vec() {
                    let old = self.was(page, child);
                    let old = old.and_then(|old| over.children.binary_search(&old).ok());
                    match old.is_some_and(|old| bounds[old]) {
                        true => before += 1,
                        false => self.place[page][child] = Some((line, before)),
                    }
                }
            }
        }
        for (question, (page, line)) in std::mem::take(&mut self.open).into_iter().enumerate() {
            self.part_of.push(question);
            self.close(question, self.nearest(page, line));
        }
        self.settle();
    }

    /// The place the block `line` of a page stands in, or the one it is under.
    fn nearest(&self, page: usize, mut line: usize) -> Place {
        while line != 0 {
            if let Some(place) = self.place[page][line] {
                return place;
            }
            line = match self.lines.get(page) {
                Some(lines) => lines[line].parent,
                None => self.made[line].parent,
            };
        }
        unreachable!("a bound of the page itself is on every page and in no place")
    }

    fn close(&mut self, question: usize, place: Place) {
        let mut places = vec![place];
        let lost = |line: &usize| {
            self.found[*line].is_none() && self.kept[*line].is_some() && !self.touched[*line]
        };
        let lost = (1..self.lines[WAS].len()).filter(lost);
        let mut lost: Vec<_> = lost.map(|line| self.nearest(WAS, line)).collect();
        while let Some(place) = places.pop() {
            if let Some(&other) = self.places.get(&place) {
                self.unite(other, question);
                continue;
            }
            self.places.insert(place, question);
            for page in [WAS, MINE, FILE, MADE] {
                let mut all = self.lines_in(page, place);
                while let Some(line) = all.pop() {
                    if let Some(other) = self.inside[page][line] {
                        self.unite(other, question);
                        continue;
                    }
                    self.inside[page][line] = Some(question);
                    // A new block here may be one of those not found elsewhere:
                    // with the user's version of this place alone it is gone.
                    if page == FILE && self.was(FILE, line).is_none() {
                        places.append(&mut lost);
                    }
                    let others = self.alike.get(&line).filter(|_| page == MINE);
                    for other in others.into_iter().flatten() {
                        places.push(self.nearest(FILE, *other));
                    }
                    all.extend(self.children(page, line));
                    for (page, line) in self.stands(page, line).into_iter().enumerate() {
                        let Some(line) = line else { continue };
                        match self.inside[page][line] {
                            Some(other) => self.unite(other, question),
                            None => places.push(self.nearest(page, line)),
                        }
                    }
                }
            }
        }
    }

    fn unite(&mut self, a: usize, b: usize) {
        let (a, b) = (self.question(a), self.question(b));
        self.part_of[a.max(b)] = a.min(b);
    }

    fn question(&self, mut question: usize) -> usize {
        while self.part_of[question] != question {
            question = self.part_of[question];
        }
        question
    }

    fn lines_in(&self, page: usize, place: Place) -> Vec<usize> {
        let over = self.found_in_all(place.0).unwrap()[page];
        let here = |line: &usize| self.place[page][*line] == Some(place);
        let lines = self.children(page, over).iter().copied();
        lines.filter(here).collect()
    }

    /// A question is none when the file has there what was there before.
    fn settle(&mut self) {
        let mut settled = vec![true; self.part_of.len()];
        for (place, question) in &self.places {
            let [was, file] = [WAS, FILE].map(|page| {
                let lines = self.lines_in(page, *place).into_iter();
                lines
                    .map(|line| self.lines[page][line].whole)
                    .collect::<Vec<_>>()
            });
            settled[self.question(*question)] &= was == file;
        }
        let all = 0..settled.len();
        self.settled = all
            .map(|question| settled[self.question(question)])
            .collect();
    }

    /// Give the file's blocks their keys: those of the blocks they are, the
    /// user's for a new one both have, and a new one where none is known. One found by its place
    /// alone keeps its key only where the user's own block does not need it.
    fn key_file(&mut self, new_key: &mut dyn FnMut() -> BlockId) {
        let keys = (0..self.lines[FILE].len()).map(|line| {
            if let Some(mine) = self.made[line].mine {
                return self.keys[MINE][mine].clone();
            }
            if !self.keys[FILE][line].is_empty() {
                return self.keys[FILE][line].clone();
            }
            let free = |was: usize| {
                !self.touched[was]
                    && self.inside[WAS]
                        .get(was)
                        .is_none_or(|inside| inside.is_none())
            };
            let was = self.file_was[line].filter(|was| was.sure || free(was.line));
            was.map_or_else(&mut *new_key, |was| self.keys[WAS][was.line].clone())
        });
        self.keys[FILE] = keys.collect();
    }

    fn from_a_file(&self, line: &Line<'a>) -> &'a str {
        let known = self.had.contains(&line.text);
        known.then_some(line.raw).unwrap_or_default()
    }

    fn asks(&self) -> bool {
        self.head || self.settled.contains(&false)
    }

    /// The page made, with the user's version of each place in question. `left`:
    /// the file's page, with the version before of each one that still asks.
    /// And the keys of the blocks there.
    fn page(&self, left: bool) -> (Document, Vec<BlockId>) {
        let head = match left {
            true if self.head => self.from_a_file(&self.lines[WAS][0]),
            true => self.lines[FILE][0].raw,
            false => &self.made[0].raw,
        };
        let mut writer = Writer {
            join: self,
            left,
            copied: (self.head && left)
                .then(BlockId::default)
                .into_iter()
                .collect(),
        };
        let page = Document {
            pre_block: (!head.is_empty()).then(|| head.to_owned()),
            roots: writer.under(0),
            org: self.org,
        };
        let mut asks = writer.copied;
        for (line, question) in self.inside[MINE].iter().enumerate() {
            let new = self.by_words && self.mine_was[line].is_none();
            let new = new || self.alike.contains_key(&line);
            if new && question.is_some_and(|question| !self.settled[question]) {
                asks.push(self.keys[MINE][line].clone());
            }
        }
        (page, asks)
    }
}

struct Writer<'j, 'a, 'l> {
    join: &'j Join<'a, 'l>,
    left: bool,
    copied: Vec<BlockId>,
}

impl Writer<'_, '_, '_> {
    /// Whether `place` is not as in the page written, but as in the other one.
    fn taken(&self, place: Place) -> bool {
        let question = self.join.places.get(&place);
        question.is_some_and(|question| !self.left || !self.join.settled[*question])
    }

    fn under(&mut self, over: usize) -> Vec<DocBlock> {
        let join = self.join;
        let (page, other) = [(MADE, MINE), (FILE, WAS)][usize::from(self.left)];
        let old = join.was(page, over);
        let old = old.filter(|old| join.found_in_all(*old).is_some() && !join.places.is_empty());
        let (mut out, mut before) = (Vec::new(), 0);
        for &child in join.children(page, over) {
            match join.place[page].get(child).copied().flatten() {
                Some(place) if self.taken(place) => continue,
                None if old.is_some() => {
                    self.take(other, (old.unwrap(), before), &mut out);
                    before += 1;
                }
                _ => {}
            }
            let (raw, key) = match page {
                FILE => (join.lines[FILE][child].raw, &join.keys[FILE][child]),
                _ => {
                    let mine = join.made[child].mine.map(|line| &join.keys[MINE][line]);
                    let key = mine.unwrap_or_else(|| &join.keys[FILE][child]);
                    (&*join.made[child].raw, key)
                }
            };
            out.push(self.block(raw, key, |writer| writer.under(child)));
        }
        if let Some(old) = old {
            self.take(other, (old, before), &mut out);
        }
        out
    }

    fn take(&mut self, page: usize, place: Place, out: &mut Vec<DocBlock>) {
        if self.taken(place) {
            for line in self.join.lines_in(page, place) {
                out.push(self.copy(page, line));
            }
        }
    }

    fn copy(&mut self, page: usize, line: usize) -> DocBlock {
        let join = self.join;
        let (key, from) = (&join.keys[page][line], &join.lines[page][line]);
        self.copied.push(key.clone());
        let raw = match self.left {
            true => join.from_a_file(from),
            false => from.raw,
        };
        self.block(raw, key, |writer| {
            from.children
                .iter()
                .map(|line| writer.copy(page, *line))
                .collect()
        })
    }

    fn block(
        &mut self,
        raw: &str,
        key: &BlockId,
        below: impl FnOnce(&mut Self) -> Vec<DocBlock>,
    ) -> DocBlock {
        let mut block = DocBlock::new(raw);
        block.set_org(self.join.org);
        block.uuid = key.clone();
        block.children = below(self);
        block
    }
}

/// What a page file lost ([`words_that_went`]).
pub struct Lost {
    /// The blocks that lost words, as they were saved, in page order.
    pub blocks: Vec<String>,
    /// The words each of them lost.
    pub words: Vec<String>,
    /// The page as it was saved, with those blocks as they were before: what was
    /// changed from it to the page saved is these words and nothing else.
    pub before: String,
}

/// The words of a block's text, without the names of its properties: many blocks
/// have the same.
fn own_words(raw: &str, org: bool) -> Vec<&str> {
    let regions = block_regions::parse(raw, org);
    let named = |at: usize| {
        let mut values = regions.properties.iter().map(|row| row.value_range);
        let mut all = regions.property_regions.iter();
        all.any(|all| all.contains(at)) && !values.any(|value| value.contains(at))
    };
    let mut end = 0;
    let words = running(raw).into_iter().filter(|word| {
        end += word.len();
        is_word(word) && !named(end - word.len())
    });
    words.collect()
}

/// The words that blocks of the page file `saved` gained since `before` and that
/// are not there `now`. A block that only moved lost none.
pub fn words_that_went(format: Format, before: &str, saved: &str, now: &str) -> Option<Lost> {
    let pages = [before, saved, now].map(|text| parse_page(format, text, false).0);
    let [was, page, now] = &pages;
    let mut names = Names::default();
    let [old, saved, new] = [was, page, now].map(|page| names.lines(page));
    let was_old = names.same_lines([was, page], [&old, &saved]);
    let new_was = names.same_lines([page, now], [&saved, &new]);
    // The place alone does not say that its words are not in another block.
    let sure = |was: Option<Was>| was.filter(|was| was.sure).map(|was| was.line);
    let mut is_new = vec![None; saved.len()];
    for (line, was) in new_was.iter().enumerate() {
        if let Some(was) = sure(*was) {
            is_new[was] = Some(line);
        }
    }
    let count = |lines: &[Line], at: &mut dyn Iterator<Item = usize>| {
        let mut words: HashMap<String, usize> = HashMap::new();
        at.for_each(|at| {
            for word in running(lines[at].raw) {
                *words.entry(word.to_owned()).or_default() += 1;
            }
        });
        words
    };
    // A block that is not there: its words may stand in others that are new.
    let stays: HashSet<_> = was_old.iter().filter_map(|was| sure(*was)).collect();
    let other_old = count(&old, &mut (0..old.len()).filter(|at| !stays.contains(at)));
    let other_new = (0..new.len()).filter(|at| sure(new_was[*at]).is_none());
    let other_new = count(&new, &mut { other_new });
    let went = |at: usize| -> Vec<&str> {
        let raw = saved[at].raw;
        let one = |lines: &[Line], at: Option<usize>| Some(count(lines, &mut [at?].into_iter()));
        let (before, now) = (one(&old, sure(was_old[at])), one(&new, is_new[at]));
        let mine = one(&saved, Some(at)).unwrap();
        let mut words = own_words(raw, page.org);
        let (old, new) = (
            before.as_ref().unwrap_or(&other_old),
            now.as_ref().unwrap_or(&other_new),
        );
        let less = |there: &HashMap<_, _>, word| there.get(word) < mine.get(word);
        // A word that stood in another block, which is not there any more, is no new one.
        let gained = |word| less(old, word) && (before.is_none() || less(&other_old, word));
        words.retain(|word| gained(*word) && less(new, *word));
        words
    };
    let words: Vec<_> = (0..saved.len()).map(went).collect();
    let lost: Vec<_> = (0..saved.len())
        .filter(|at| !words[*at].is_empty())
        .collect();
    let words = lost.iter().map(|at| words[*at].join(" ")).collect();
    let blocks: Vec<_> = lost
        .iter()
        .map(|at| saved[*at].raw.trim_end().to_owned())
        .collect();
    if lost.is_empty() {
        return None;
    }
    let text = |at: usize| match lost.binary_search(&at) {
        Ok(_) => sure(was_old[at]).map(|was| old[was].raw),
        Err(_) => Some(saved[at].raw),
    };
    /// What stands under a line, a block that has no text left out.
    fn under<'t>(
        lines: &[Line],
        at: usize,
        text: &impl Fn(usize) -> Option<&'t str>,
        org: bool,
    ) -> Vec<DocBlock> {
        let mut out = Vec::new();
        for &child in &lines[at].children {
            let below = under(lines, child, text, org);
            let Some(raw) = text(child) else {
                out.extend(below);
                continue;
            };
            let mut block = DocBlock::new(raw);
            block.set_org(org);
            block.children = below;
            out.push(block);
        }
        out
    }
    let mut before = Document {
        pre_block: text(0).filter(|text| !text.is_empty()).map(str::to_owned),
        roots: under(&saved, 0, &text, page.org),
        org: page.org,
    };
    let before = save_page(&mut before, page.org, None).ok()?.0;
    Some(Lost {
        blocks,
        words,
        before,
    })
}
