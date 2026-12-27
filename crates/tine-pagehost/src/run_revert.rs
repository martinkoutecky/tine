//! Undoing a command-line run on one page (CLI slice 3, D-20261019-CL3).
//!
//! The page's versions stand in time (before the run, after each step, before
//! the next one, now), and each is compared once with the next. That gives
//! every block one history ([`Life`]), in which each change is the run's or
//! the user's; the undo reads it and compares nothing again.
//!
//! - From one version to the next a block is the same block when it has the
//!   same `id::`, else the same text, else a similar one: in its place first,
//!   then anywhere on the page. Among equal blocks the user's own is taken to
//!   have stayed. One block left over on each side at one place in a step of
//!   the run is one block, rewritten.
//! - A new block that says what a block said before the run took it away, or
//!   that the user gave the text the run had rewritten, is that block, put
//!   back; a rewrite still there is then a block of the run's own.
//! - A block's text, its place and its `id::` each go back to what the user
//!   last made of them, or to what they were before the run. A block of the
//!   run's own that the user changed is the user's from then on.
//! - What a step otherwise took away and put in at one place is one
//!   replacement ([`Replacement`]): it goes back whole or, once the user
//!   changed any of the new blocks, stays whole.
//! - What cannot go back stays as it is now: a block whose old parent is not
//!   on the page, a block of the run's own with one below it that stays, an
//!   `id::` that now stands on another block.
//! - [`RevertedPage::kept`] names every block where something of the run
//!   stays or an old text did not come back.
//!
//! The page's properties are the text of the page itself. The caller saves
//! [`RevertedPage::doc`] through the guarded save once per page.

use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};

use crate::sync_diff;
use tine_base::format::Format;
use tine_index::model::PageDto;
use tine_names::PageId;
use tine_store::Store;
use tine_text::block_regions::{self, Edit};
use tine_text::doc::{parse_page, DocBlock, Document};

/// One agent commit's effect on the page: its text before and after.
/// An absent side (the commit created or deleted the file) is empty text.
pub struct RevertStep<'a> {
    pub before: &'a str,
    pub after: &'a str,
}

/// A block that was not settled, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptBlock {
    /// The block's first line (or the page properties).
    pub text: String,
    pub reason: KeptReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeptReason {
    /// The agent changed it and the user changed it since.
    ChangedSince,
    /// The run's own block, which stays: something of the user's is below it,
    /// or it stands where a block stood that did not come back.
    NoBase,
    /// A block from before the run that did not come back: the user changed
    /// or removed what the run made of it, or the block it was below. `text`
    /// is the old first line.
    Unclear,
}

impl KeptReason {
    pub fn code(self) -> &'static str {
        match self {
            Self::ChangedSince => "changed-since",
            Self::NoBase => "no-base",
            Self::Unclear => "unclear",
        }
    }
}

pub struct RevertedPage {
    pub doc: PageDto,
    /// True when the revert changes the page at all.
    pub changed: bool,
    pub kept: Vec<KeptBlock>,
}

/// Undo `steps` (newest first) on the page whose current text is `current`.
pub fn revert_page(
    store: &Store,
    page: &PageId,
    current: &str,
    steps: &[RevertStep<'_>],
) -> RevertedPage {
    let fmt = Format::from_path(page.as_str().as_ref());
    let (doc, changed, kept) = revert_doc(current, steps, fmt);
    RevertedPage {
        doc: store.host_seam().page_dto_for_document(page, doc),
        changed,
        kept,
    }
}

/// [`revert_page`] on documents: the page as it should be, whether it differs
/// from `current`, and the blocks that were not settled.
fn revert_doc(
    current: &str,
    steps: &[RevertStep<'_>],
    fmt: Format,
) -> (Document, bool, Vec<KeptBlock>) {
    // The versions, oldest first, each with whether the run made it.
    let mut texts: Vec<(&str, bool)> = Vec::new();
    let sides = (steps.iter().rev()).flat_map(|s| [(s.before, false), (s.after, true)]);
    for (text, by_run) in sides.chain([(current, false)]) {
        if texts.last().is_none_or(|(last, _)| *last != text) {
            texts.push((text, by_run));
        }
    }
    let parsed = |(text, _): &(&str, bool)| parse_page(fmt, text, false).0;
    let docs: Vec<Document> = texts.iter().map(parsed).collect();
    let mut keys = HashMap::new();
    let mut history = History::default();
    for (doc, (_, by_run)) in docs.iter().zip(&texts) {
        history.add(nodes_of(doc, &mut keys), *by_run);
    }
    let (doc, kept) = history.reverted(fmt == Format::Org);
    let changed = docs
        .last()
        .is_none_or(|now| norm_pre(now) != norm_pre(&doc) || now.roots != doc.roots);
    (doc, changed, kept)
}

fn norm_pre(doc: &Document) -> &str {
    doc.pre_block.as_deref().map_or("", str::trim_end)
}

/// One block of one version, in document order; the first is the page itself,
/// whose text is its properties.
#[derive(Default)]
struct Node<'a> {
    raw: &'a str,
    /// `raw` without its `id::`.
    text: Cow<'a, str>,
    id: Option<String>,
    /// Its first line as the similarity check reads it, once read.
    line: OnceCell<String>,
    /// The same number for two blocks that are equal with all below them.
    whole: usize,
    block: Option<&'a DocBlock>,
    parent: usize,
    children: Vec<usize>,
}

fn nodes_of<'a>(
    doc: &'a Document,
    keys: &mut HashMap<(&'a str, Vec<usize>), usize>,
) -> Vec<Node<'a>> {
    fn add<'a>(blocks: &'a [DocBlock], parent: usize, nodes: &mut Vec<Node<'a>>) {
        for block in blocks {
            let (raw, at) = (block.raw(), nodes.len());
            let mut node = Node {
                raw,
                text: raw.into(),
                block: Some(block),
                parent,
                ..Node::default()
            };
            // Reading an id parses the body; most bodies cannot hold one.
            if raw.to_ascii_lowercase().contains("id:") {
                node.id = block.property("id");
                node.text = block
                    .projection()
                    .regions
                    .strip_primary_id(raw, block.is_org())
                    .into();
            }
            nodes[parent].children.push(at);
            nodes.push(node);
            add(&block.children, at, nodes);
        }
    }
    let raw = doc.pre_block.as_deref().unwrap_or("");
    let mut nodes = vec![Node {
        raw,
        text: norm_pre(doc).into(),
        ..Node::default()
    }];
    add(&doc.roots, 0, &mut nodes);
    for at in (1..nodes.len()).rev() {
        let below = nodes[at].children.iter().map(|&c| nodes[c].whole).collect();
        let next = keys.len();
        nodes[at].whole = *keys.entry((nodes[at].raw, below)).or_insert(next);
    }
    nodes
}

impl Node<'_> {
    fn is_blank(&self) -> bool {
        self.text.is_empty() && self.children.is_empty()
    }
}

fn same_text(a: &Node, b: &Node) -> bool {
    a.text == b.text && (a.id.is_none() || b.id.is_none() || a.id == b.id)
}

fn similar(a: &Node, b: &Node) -> bool {
    fn line<'n>(n: &'n Node) -> &'n str {
        let read = || n.block.map(sync_diff::first_line_key).unwrap_or_default();
        n.line.get_or_init(read)
    }
    (a.id.is_none() || b.id.is_none() || a.id == b.id)
        && !line(a).is_empty()
        && sync_diff::similar(line(a), line(b))
}

/// Add the blocks below `blocks` that have no partner either.
fn with_below(blocks: &mut Vec<usize>, nodes: &[Node], partner: &[Option<usize>]) {
    let mut at = 0;
    while let Some(&block) = blocks.get(at) {
        let below = nodes[block].children.iter();
        blocks.extend(below.filter(|&&child| partner[child].is_none()));
        at += 1;
    }
}

/// Which block of one version is which block of the next.
struct Pairs<'v, 'a> {
    old: &'v [Node<'a>],
    new: &'v [Node<'a>],
    /// Whether an old block is the user's own as it stands.
    own: Vec<bool>,
    new_of: Vec<Option<usize>>,
    old_of: Vec<Option<usize>>,
    /// Whether similar blocks pair now; equal ones go first, all over the page.
    close: bool,
    /// The new blocks that kept their place among those beside them.
    stayed: HashSet<usize>,
}

impl<'v, 'a> Pairs<'v, 'a> {
    /// `known` holds a life for each new block that is not to be paired.
    fn new(
        old: &'v [Node<'a>],
        new: &'v [Node<'a>],
        own: Vec<bool>,
        known: &[Option<usize>],
    ) -> Self {
        let new_of = vec![None; old.len()];
        let old_of = known.iter().map(|l| l.map(|_| usize::MAX)).collect();
        let mut pairs = Pairs {
            old,
            new,
            own,
            new_of,
            old_of,
            close: false,
            stayed: HashSet::new(),
        };
        let by_id = |nodes: &'v [Node<'a>]| {
            let mut ids: HashMap<&str, Option<usize>> = HashMap::new();
            for (at, node) in nodes.iter().enumerate() {
                if let Some(id) = &node.id {
                    // An id that stands twice tells nothing.
                    ids.entry(id).and_modify(|n| *n = None).or_insert(Some(at));
                }
            }
            ids
        };
        let (olds, news) = (by_id(old), by_id(new));
        pairs.join(0, 0);
        for (id, i) in &olds {
            if let (Some(i), Some(Some(j))) = (i, news.get(id)) {
                pairs.join(*i, *j);
            }
        }
        pairs.sweep();
        // An empty block says nothing: it is known only in its place.
        pairs.anywhere(usize::MAX, |a, b| a.whole == b.whole && !a.is_blank());
        pairs.anywhere(usize::MAX, |a, b| same_text(a, b) && !a.text.is_empty());
        pairs.close = true;
        pairs.sweep();
        pairs.anywhere(sync_diff::MAX_GAP_SIMILARITY_COMPARISONS, similar);
        pairs
            .old_of
            .iter_mut()
            .for_each(|i| *i = i.filter(|&i| i != usize::MAX));
        pairs
    }

    fn sweep(&mut self) {
        for i in 0..self.old.len() {
            if let Some(j) = self.new_of[i] {
                self.line_up(i, j);
            }
        }
    }

    fn join(&mut self, i: usize, j: usize) {
        self.new_of[i] = Some(j);
        self.old_of[j] = Some(i);
    }

    /// Pair what is left over wherever it stands, the user's own first.
    fn anywhere(&mut self, most: usize, same: impl Fn(&Node, &Node) -> bool) {
        let left = |of: &[Option<usize>]| (0..of.len()).filter(|&n| of[n].is_none()).collect();
        let (mut old, new): (Vec<usize>, Vec<usize>) = (left(&self.new_of), left(&self.old_of));
        if old.len().saturating_mul(new.len()) > most {
            return;
        }
        old.sort_by_key(|&i| !self.own[i]);
        for j in new.into_iter() {
            let fits = |&&i: &&usize| self.new_of[i].is_none() && same(&self.old[i], &self.new[j]);
            if let (None, Some(&i)) = (self.old_of[j], old.iter().find(fits)) {
                self.join(i, j);
                self.line_up(i, j);
            }
        }
    }

    /// 2 when the two are equal with all below them, 1 when they share a block.
    fn alike(&self, x: usize, y: usize) -> u32 {
        let (x, y) = (&self.old[x], &self.new[y]);
        let shared =
            |&a: &usize| (y.children.iter()).any(|&b| self.old[a].whole == self.new[b].whole);
        if x.whole == y.whole {
            return 2;
        }
        x.children.iter().any(shared).into()
    }

    /// Pair the blocks below an old and a new block in their order: the most
    /// that are alike with what is below them, then the most equal texts, the
    /// most that are the user's own, that are similar, and that stand across
    /// from each other.
    fn line_up(&mut self, i: usize, j: usize) {
        let (old, new) = (self.old, self.new);
        let (a, b) = (&old[i].children[..], &new[j].children[..]);
        let open = |x: usize, y: usize| match (self.new_of[x], self.old_of[y]) {
            (None, None) => true,
            (to, _) => to == Some(y),
        };
        let equal =
            |(&x, &y): &(&usize, &usize)| self.own[x] && old[x].whole == new[y].whole && open(x, y);
        let head = a.iter().zip(b).take_while(equal).count();
        let (a_rest, b_rest) = (&a[head..], &b[head..]);
        let tail = a_rest
            .iter()
            .rev()
            .zip(b_rest.iter().rev())
            .take_while(equal)
            .count();
        let (rows, width) = (a_rest.len() - tail, b_rest.len() - tail + 1);
        let mut same: Vec<(usize, usize)> = (0..head).map(|n| (a[n], b[n])).collect();
        same.extend((1..=tail).map(|n| (a[a.len() - n], b[b.len() - n])));
        if rows.saturating_mul(width) <= sync_diff::MAX_LCS_COMPARISONS {
            let mut best = vec![[0u32; 5]; width];
            // For each cell: pair the two, or leave out the old or the new one.
            let mut how = vec![(false, false); (rows + 1) * width];
            for r in 1..=rows {
                let (x, mut corner) = (a_rest[r - 1], best[0]);
                for c in 1..width {
                    let y = b_rest[c - 1];
                    let score = if self.new_of[x] == Some(y) || same_text(&old[x], &new[y]) {
                        [self.alike(x, y), 1, self.own[x].into(), 0, 0]
                    } else {
                        let close = self.close && similar(&old[x], &new[y]);
                        [0, 0, 0, close.into(), (!close).into()]
                    };
                    let paired = std::array::from_fn(|k| corner[k] + score[k]);
                    let skipped = best[c].max(best[c - 1]);
                    let pair = open(x, y) && paired >= skipped;
                    how[r * width + c] = (pair, best[c] >= best[c - 1]);
                    corner = std::mem::replace(&mut best[c], if pair { paired } else { skipped });
                }
            }
            let (mut r, mut c) = (rows, width - 1);
            while r > 0 && c > 0 {
                let (x, y) = (a_rest[r - 1], b_rest[c - 1]);
                let (pair, up) = how[r * width + c];
                if pair
                    && (self.new_of[x] == Some(y)
                        || same_text(&old[x], &new[y])
                        || self.close && similar(&old[x], &new[y]))
                {
                    same.push((x, y));
                }
                r -= usize::from(pair || up);
                c -= usize::from(pair || !up);
            }
        }
        b.iter().for_each(|y| _ = self.stayed.remove(y));
        for (x, y) in same {
            self.stayed.insert(y);
            if self.new_of[x].is_none() {
                self.join(x, y);
                self.line_up(x, y);
            }
        }
    }

    /// The old and the new blocks without a partner at each place below a
    /// pair: between two blocks that stayed.
    fn left_over(&self, i: usize, j: usize) -> Vec<(Vec<usize>, Vec<usize>)> {
        let mut places: Vec<(Vec<usize>, Vec<usize>)> = vec![Default::default()];
        let mut old = self.old[i].children.iter();
        for &y in &self.new[j].children {
            if self.stayed.contains(&y) {
                let before = old.by_ref().take_while(|&&x| self.old_of[y] != Some(x));
                places.last_mut().unwrap().0.extend(before);
                places.push(Default::default());
            } else if self.old_of[y].is_none() {
                places.last_mut().unwrap().1.push(y);
            }
        }
        places.last_mut().unwrap().0.extend(old);
        for (gone, _) in &mut places {
            gone.retain(|&x| self.new_of[x].is_none());
        }
        places
    }
}

/// A block in a version: (version, node).
type At = (usize, usize);

/// One thing about a block: as it is now, as the user last made it (or it was
/// before the run), and as it was before the run first changed it, if it did.
#[derive(Default)]
struct Was {
    now: Option<At>,
    back: Option<At>,
    before_run: Option<Option<At>>,
}

/// One block's whole history: the versions whose text, id and place it has.
#[derive(Default)]
struct Life {
    text: Was,
    id: Was,
    /// `None` while it is not on the page.
    place: Was,
    /// The user changed it after the run last did.
    since: bool,
}

impl Life {
    fn set(&mut self, part: fn(&mut Life) -> &mut Was, now: Option<At>, by_run: bool) {
        self.since = !by_run;
        let part = part(self);
        if by_run {
            part.before_run.get_or_insert(part.now);
        } else {
            part.back = now;
        }
        part.now = now;
        // A block of the run's own that the user changed is the user's.
        if !by_run && self.place.back.is_none() {
            self.place.back = now;
        }
    }
}

/// Blocks a step took away and blocks it put in at the same place, each with
/// what was below it.
struct Replacement {
    old: Vec<usize>,
    new: Vec<usize>,
}

#[derive(Default)]
struct History<'a> {
    versions: Vec<Vec<Node<'a>>>,
    /// For each version, whose life each node is.
    lives_of: Vec<Vec<usize>>,
    /// The first is the page itself.
    lives: Vec<Life>,
    replaced: Vec<Replacement>,
}

impl<'a> History<'a> {
    fn text(&self, at: Option<At>) -> Option<&str> {
        at.map(|(version, node)| self.versions[version][node].text.as_ref())
    }

    fn id(&self, at: Option<At>) -> Option<&str> {
        at.and_then(|(version, node)| self.versions[version][node].id.as_deref())
    }

    /// The block a place is below.
    fn above(&self, (version, node): At) -> usize {
        self.lives_of[version][self.versions[version][node].parent]
    }

    /// The next version, made by the run or by the user.
    fn add(&mut self, new: Vec<Node<'a>>, by_run: bool) {
        let version = self.versions.len();
        let page = [Node::default()];
        let old = self.versions.last().map_or(&page[..], |nodes| &nodes[..]);
        if version == 0 {
            self.lives.push(Life::default());
        }
        let was = self.lives_of.last().cloned().unwrap_or(vec![0]);
        let as_left = |life: &Life| {
            self.text(life.text.now) == self.text(life.text.back)
                && self.id(life.id.now) == self.id(life.id.back)
        };
        let own = was
            .iter()
            .map(|&l| by_run || as_left(&self.lives[l]))
            .collect();

        // A block the run took away that is put back, or one it rewrote whose
        // text the user put back: the rewrite is then a block of the run's own.
        let taken = |life: &Life| match life.place.now {
            None => life.place.back.is_some() || by_run && life.text.back.is_none(),
            // One that still has its id is known by that.
            Some(_) => {
                let id = self.id(life.id.back);
                let known = id.is_some() && id == self.id(life.id.now);
                !by_run && life.text.back.is_some() && !as_left(life) && !known
            }
        };
        let mut lost: Vec<usize> = (1..self.lives.len())
            .filter(|&l| taken(&self.lives[l]))
            .collect();
        // By its id first, whatever else it is like.
        let mut lives: Vec<Option<usize>> = vec![None; new.len()];
        for (node, life) in new
            .iter()
            .zip(&mut lives)
            .filter(|(node, _)| node.id.is_some())
        {
            let is_it = |&l: &usize| {
                let old = &self.lives[l];
                old.place.now.is_none() && self.id(old.id.back) == node.id.as_deref()
            };
            *life = lost.iter().position(is_it).map(|n| lost.remove(n));
        }
        let mut pairs = Pairs::new(old, &new, own, &lives);
        let mut runs_own = HashMap::new();
        for j in 1..new.len() {
            let is_it = |&l: &usize| {
                let (text, id) = (&self.lives[l].text, self.id(self.lives[l].id.back));
                let new_id = new[j].id.as_deref();
                let text = self.text(text.back.or(text.now)).filter(|t| !t.is_empty())
                    == Some(&new[j].text);
                id.is_some() && id == new_id || text && (id.is_none() || new_id.is_none())
            };
            if pairs.old_of[j].is_some() || lives[j].is_some() || runs_own.contains_key(&j) {
                continue;
            }
            let Some(l) = lost.iter().position(is_it).map(|n| lost.remove(n)) else {
                continue;
            };
            if let Some(i) = was.iter().position(|&w| w == l) {
                if let Some(rewrite) = pairs.new_of[i] {
                    pairs.old_of[rewrite] = None;
                    runs_own.insert(rewrite, i);
                }
                pairs.join(i, j);
            }
            lives[j] = Some(l);
        }

        let mut replaced = Vec::new();
        for j in (0..new.len()).filter(|_| by_run) {
            let Some(i) = pairs.old_of[j] else { continue };
            for (mut gone, mut put) in pairs.left_over(i, j) {
                let new_here = |y: &usize| lives[*y].is_none();
                put.retain(new_here);
                if let ([x], [y]) = (&gone[..], &put[..]) {
                    pairs.join(*x, *y);
                    pairs.line_up(*x, *y);
                    pairs.stayed.insert(*y);
                } else if !gone.is_empty() && !put.is_empty() {
                    with_below(&mut gone, old, &pairs.new_of);
                    with_below(&mut put, &new, &pairs.old_of);
                    put.retain(new_here);
                    replaced.push((gone, put));
                }
            }
        }

        let Pairs {
            new_of,
            old_of,
            stayed,
            ..
        } = pairs;
        let parts: [fn(&mut Life) -> &mut Was; 3] = [
            |life| &mut life.text,
            |life| &mut life.id,
            |life| &mut life.place,
        ];
        let mut life_of = |j: usize| {
            let mut life = Life::default();
            if let Some(&i) = runs_own.get(&j) {
                (parts.iter()).for_each(|part| life.set(*part, Some((version - 1, i)), true));
            }
            self.lives.push(life);
            self.lives.len() - 1
        };
        let lives: Vec<usize> = (old_of.iter().zip(lives).enumerate())
            .map(|(j, (i, l))| i.map(|i| was[i]).or(l).unwrap_or_else(|| life_of(j)))
            .collect();
        for (gone, put) in replaced {
            let old: Vec<usize> = gone.iter().map(|&i| was[i]).collect();
            // A block of the run's own matters only for what it replaced.
            let matters = |l: &usize| {
                self.lives[*l].place.back.is_some()
                    || self.replaced.iter().any(|r| r.new.contains(l))
            };
            if old.iter().any(matters) {
                let new = put.iter().map(|&j| lives[j]).collect();
                self.replaced.push(Replacement { old, new });
            }
        }
        for i in (0..old.len()).filter(|&i| new_of[i].is_none()) {
            self.lives[was[i]].set(|life| &mut life.place, None, by_run);
        }
        self.versions.push(new);
        self.lives_of.push(lives);
        for j in 0..self.lives_of[version].len() {
            let (at, l) = ((version, j), self.lives_of[version][j]);
            let life = &self.lives[l];
            let first = life.text.now.is_none();
            let text = first || self.text(life.text.now) != self.text(Some(at));
            let id = first || self.id(life.id.now) != self.id(Some(at));
            // A block typed again without its id did not lose it by that.
            let retyped = !first && life.place.now.is_none() && self.id(Some(at)).is_none();
            // Another order alone does not make a block of the run the user's.
            let ordered = stayed.contains(&j) || !by_run && life.place.back.is_none();
            let moved = |from| self.above(from) != self.above(at) || !ordered;
            let place = j > 0 && life.place.now.is_none_or(moved);
            // Nor did the user move what is below a rewrite they put right.
            let with_rewrite = !first && runs_own.contains_key(&self.versions[version][j].parent);
            let changes = [
                (text, by_run),
                (id, by_run || retyped),
                (place, by_run || with_rewrite),
            ];
            for (part, (_, by_run)) in parts.iter().zip(changes).filter(|(_, change)| change.0) {
                self.lives[l].set(*part, Some(at), by_run);
            }
        }
    }

    /// The page with the run undone, and what was not settled.
    fn reverted(&self, org: bool) -> (Document, Vec<KeptBlock>) {
        let last = self.versions.len() - 1;
        let mut here = vec![None; self.lives.len()];
        for (at, &l) in self.lives_of[last].iter().enumerate() {
            here[l] = Some((last, at));
        }
        // Where each block goes: back, until it turns out that it cannot.
        let mut place: Vec<Option<At>> = self.lives.iter().map(|life| life.place.back).collect();
        let mut left = vec![false; self.lives.len()];
        loop {
            let mut stay = Vec::new();
            for r in &self.replaced {
                let changed = |&l: &usize| {
                    left[l] || self.lives[l].since || self.lives[l].place.back.is_some()
                };
                let gone = || r.old.iter().filter(|&&l| here[l].is_none());
                if gone().next().is_some()
                    && (r.new.iter().any(changed) || gone().any(|&l| left[l]))
                {
                    stay.extend(gone().chain(&r.new));
                }
            }
            for l in 1..self.lives.len() {
                let above = place[l].map(|at| self.above(at));
                // The block above would leave, or is not there.
                if let Some(above) = above.filter(|&a| a != 0 && place[a].is_none()) {
                    stay.push(if here[above].is_some() { above } else { l });
                }
            }
            if stay.iter().all(|&l| left[l]) {
                // The run can have moved a block out from below one that the
                // user then put below it.
                let above = |at: Option<At>| at.map(|at| self.above(at));
                let lost = |&l: &usize| {
                    above(place[l]) != above(here[l])
                        && std::iter::successors(Some(l), |&l| above(place[l]))
                            .take(place.len() + 1)
                            .all(|l| l != 0)
                        && place[l].is_some()
                };
                match (1..place.len()).find(lost) {
                    Some(l) => stay = vec![l],
                    None => break,
                }
            }
            for l in stay {
                (left[l], place[l]) = (true, here[l]);
            }
        }
        // An id that stands on another block now cannot go back either.
        let mut ids = vec![None; place.len()];
        let mut held = HashSet::new();
        for stands in [true, false] {
            for l in (1..place.len()).filter(|&l| place[l].is_some()) {
                let id = self.id_after(l);
                if let Some(id) = id.filter(|_| (id == self.id(here[l])) == stands) {
                    if held.insert(id) || stands {
                        ids[l] = Some(id);
                    }
                }
            }
        }
        (
            self.page(&place, &ids, org),
            self.report(&place, &left, &ids),
        )
    }

    /// The text a block goes back to.
    fn text_after(&self, l: usize) -> At {
        let text = &self.lives[l].text;
        text.back.or(text.now).expect("every block has a text")
    }

    /// The id a block goes back to. One that the run gave it stays while the
    /// block stays as the user or the run left it.
    fn id_after(&self, l: usize) -> Option<&str> {
        let life = &self.lives[l];
        let kept = life.since || life.id.back.is_none();
        self.id(life.id.back)
            .or(self.id(life.id.now).filter(|_| kept))
    }

    /// The blocks put where `place` says, oldest version first: each goes
    /// after the block that stood before it there.
    fn page(&self, place: &[Option<At>], ids: &[Option<&str>], org: bool) -> Document {
        let (mut first, mut next) = (vec![None; place.len()], vec![None; place.len()]);
        let mut placed = vec![false; place.len()];
        for (version, nodes) in self.versions.iter().enumerate() {
            for (node, &parent) in nodes.iter().zip(&self.lives_of[version]) {
                let mut before: Option<usize> = None;
                for &child in &node.children {
                    let l = self.lives_of[version][child];
                    if !placed[l] && place[l] == Some((version, child)) {
                        let slot = before.map_or(&mut first[parent], |before| &mut next[before]);
                        next[l] = slot.replace(l);
                        placed[l] = true;
                    }
                    if placed[l] && place[l].is_some_and(|at| self.above(at) == parent) {
                        before = Some(l);
                    }
                }
            }
        }
        let (version, page) = self.text_after(0);
        let pre = self.versions[version][page].raw;
        Document {
            pre_block: (!pre.is_empty()).then(|| pre.to_string()),
            roots: self.below(0, &first, &next, ids, org),
            org,
        }
    }

    fn below(
        &self,
        l: usize,
        first: &[Option<usize>],
        next: &[Option<usize>],
        ids: &[Option<&str>],
        org: bool,
    ) -> Vec<DocBlock> {
        let block = |l: usize| {
            let (version, node) = self.text_after(l);
            let node = &self.versions[version][node];
            let id = ids[l].map(str::to_string);
            let raw = if id == node.id {
                node.raw.to_string()
            } else {
                let edit = Edit::Property {
                    key: "id".into(),
                    value: id,
                    exact: true,
                };
                block_regions::edit(node.raw, org, edit).unwrap_or(node.raw.to_string())
            };
            let mut block = DocBlock::new(raw);
            block.set_org(org);
            block.children = self.below(l, first, next, ids, org);
            block
        };
        std::iter::successors(first[l], |&l| next[l])
            .map(block)
            .collect()
    }

    fn report(&self, place: &[Option<At>], left: &[bool], ids: &[Option<&str>]) -> Vec<KeptBlock> {
        let mut kept = Vec::new();
        for (l, life) in self.lives.iter().enumerate() {
            let text = self.text_after(l);
            let run_text =
                (life.text.before_run).is_some_and(|b| self.text(b) != self.text(Some(text)));
            let run_id = life.id.before_run.is_some_and(|b| self.id(b) != ids[l]);
            // The user deleted it after the run had rewritten it.
            let now = self.text(life.text.now);
            let rewritten = [life.text.back, life.text.before_run.flatten()]
                .iter()
                .any(|old| old.is_some() && self.text(*old) != now);
            let on_page = l == 0 || place[l].is_some();
            let reason = match life.text.back {
                None if on_page => KeptReason::NoBase,
                Some(_) if on_page && (run_text || run_id || left[l]) => KeptReason::ChangedSince,
                Some(_) if !on_page && (left[l] || rewritten) => KeptReason::Unclear,
                _ => continue,
            };
            let first_line = self.versions[text.0][text.1].raw.lines().next();
            let text = if l == 0 {
                "page properties"
            } else {
                first_line.unwrap_or("")
            };
            kept.push(KeptBlock {
                text: text.to_string(),
                reason,
            });
        }
        kept
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(doc: &Document) -> Vec<String> {
        fn walk(blocks: &[tine_text::doc::DocBlock], depth: usize, out: &mut Vec<String>) {
            for b in blocks {
                out.push(format!("{}{}", "  ".repeat(depth), b.raw().trim_end()));
                walk(&b.children, depth + 1, out);
            }
        }
        let mut out = Vec::new();
        walk(&doc.roots, 0, &mut out);
        out
    }

    fn revert(current: &str, steps: &[(&str, &str)]) -> (Vec<String>, bool, Vec<KeptBlock>) {
        let steps: Vec<RevertStep<'_>> = steps
            .iter()
            .map(|(before, after)| RevertStep { before, after })
            .collect();
        let (doc, changed, kept) = revert_doc(current, &steps, Format::Md);
        (texts(&doc), changed, kept)
    }

    #[test]
    fn an_untouched_agent_edit_is_undone() {
        let before = "- alpha\n- beta\n- gamma\n";
        let after = "- alpha\n- BETA by agent\n- gamma\n";
        let (rows, changed, kept) = revert(after, &[(before, after)]);
        assert_eq!(rows, ["alpha", "beta", "gamma"]);
        assert!(changed);
        assert!(kept.is_empty());
    }

    #[test]
    fn an_agent_insertion_is_removed_and_a_deletion_restored() {
        let before = "- alpha\n- beta\n";
        let after = "- alpha\n- new from agent\n";
        let (rows, _, kept) = revert(after, &[(before, after)]);
        assert_eq!(rows, ["alpha", "beta"]);
        assert!(kept.is_empty());
    }

    #[test]
    fn the_users_later_edits_elsewhere_survive() {
        let before = "- alpha\n- beta\n- gamma\n";
        let after = "- alpha\n- BETA by agent\n- gamma\n";
        let current = "- alpha typed by you\n- BETA by agent\n- gamma\n- added by you\n";
        let (rows, _, kept) = revert(current, &[(before, after)]);
        assert_eq!(
            rows,
            ["alpha typed by you", "beta", "gamma", "added by you"]
        );
        assert!(kept.is_empty());
    }

    #[test]
    fn an_unpaired_block_both_changed_loses_nothing() {
        let before = "- alpha\n- beta\n";
        let after = "- alpha\n- beta, agent\n";
        let current = "- alpha\n- beta, agent, and then you\n";
        let (rows, _, kept) = revert(current, &[(before, after)]);
        // Short texts this far apart are not paired by Concord, so "the agent
        // deleted beta" cannot be told from "the agent rewrote beta and you
        // rewrote that": your text stays, beta is not brought back, and it is
        // listed so nothing disappears silently.
        assert_eq!(rows, ["alpha", "beta, agent, and then you"]);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].text, "beta");
        assert_eq!(kept[0].reason, KeptReason::Unclear);
    }

    #[test]
    fn a_paired_block_both_changed_keeps_only_the_users_text() {
        let before = "- alpha\n- the quick brown fox jumps over the lazy dog\n";
        let after = "- alpha\n- the quick brown fox jumps over the lazy cat\n";
        let current = "- alpha\n- the quick brown fox leaps over the lazy cat\n";
        let (rows, changed, kept) = revert(current, &[(before, after)]);
        assert_eq!(
            rows,
            ["alpha", "the quick brown fox leaps over the lazy cat"]
        );
        assert!(!changed);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].text, "the quick brown fox leaps over the lazy cat");
    }

    #[test]
    fn an_unpaired_agent_rewrite_is_undone() {
        let before = "- alpha\n- short\n";
        let after = "- alpha\n- an entirely different sentence by the agent\n";
        let (rows, _, kept) = revert(after, &[(before, after)]);
        assert_eq!(rows, ["alpha", "short"]);
        assert!(kept.is_empty());
    }

    #[test]
    fn a_block_the_user_deleted_since_is_not_brought_back() {
        let before = "- alpha\n- beta\n";
        let after = "- alpha\n- beta, agent\n";
        let current = "- alpha\n";
        let (rows, _, kept) = revert(current, &[(before, after)]);
        // Unpaired (see above): the user deleted the agent's version, so the
        // old text is not restored; it is listed instead.
        assert_eq!(rows, ["alpha"]);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].text, "beta");
        assert_eq!(kept[0].reason, KeptReason::Unclear);
    }

    #[test]
    fn a_pure_agent_deletion_is_restored_when_the_users_edits_are_elsewhere() {
        let before = "- alpha\n- beta\n- gamma\n";
        let after = "- alpha\n- gamma\n";
        let current = "- alpha typed by you\n- gamma\n";
        let (rows, _, kept) = revert(current, &[(before, after)]);
        assert_eq!(rows, ["alpha typed by you", "beta", "gamma"]);
        assert!(kept.is_empty());
    }

    #[test]
    fn an_unpaired_rewrite_the_user_edited_is_kept_and_listed() {
        let before = "- alpha\n- short\n";
        let after = "- alpha\n- an entirely different sentence by the agent\n";
        let current = "- alpha\n- you replaced the agent's sentence completely\n";
        let (rows, _, kept) = revert(current, &[(before, after)]);
        assert_eq!(
            rows,
            ["alpha", "you replaced the agent's sentence completely"]
        );
        assert!(kept
            .iter()
            .any(|k| k.text == "short" && k.reason == KeptReason::Unclear));
    }

    #[test]
    fn steps_apply_newest_first() {
        let v0 = "- alpha\n";
        let v1 = "- alpha\n- one\n";
        let v2 = "- alpha\n- one\n- two\n";
        let (rows, _, kept) = revert(v2, &[(v1, v2), (v0, v1)]);
        assert_eq!(rows, ["alpha"]);
        assert!(kept.is_empty());
    }

    #[test]
    fn a_page_the_run_created_ends_empty() {
        let after = "- made by the agent\n";
        let (rows, changed, _) = revert(after, &[("", after)]);
        assert!(rows.is_empty());
        assert!(changed);
    }

    #[test]
    fn page_properties_follow_the_same_rule() {
        let before = "tags:: a\n\n- x\n";
        let after = "tags:: a, agent\n\n- x\n";
        let steps = [RevertStep { before, after }];
        let (doc, _, kept) = revert_doc(after, &steps, Format::Md);
        assert_eq!(
            doc.pre_block.as_deref().map(str::trim_end),
            Some("tags:: a")
        );
        assert!(kept.is_empty());
        let current = "tags:: mine\n\n- x\n";
        let (doc, _, kept) = revert_doc(current, &steps, Format::Md);
        assert_eq!(
            doc.pre_block.as_deref().map(str::trim_end),
            Some("tags:: mine")
        );
        assert_eq!(kept.len(), 1);
    }
}

#[cfg(test)]
#[path = "run_revert_tests.rs"]
mod held_and_random;
