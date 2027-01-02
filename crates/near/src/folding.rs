//! What a command that folds or opens is to fold and open: it is found here, where the section and its folds are known,
//! and the wish names the blocks as the user saw them (chapter 02, Folding).
use crate::Near;
use acts::{Fold, What};
use page::Kind;
use rules::{Block, BlockId, Page};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// What is asked of some blocks and all that is under them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Folding {
    /// The blocks themselves are folded, or opened.
    Shut,
    Open,
    /// The deepest level that one sees open is folded.
    ShutLevel,
    /// The uppermost level that one sees folded is opened.
    OpenLevel,
    /// So many levels under each are open and what is deeper is folded; 1: the children and no more. `None`: all are.
    Depth(Option<u16>),
    /// The blocks and all under them are folded.
    ShutAll,
    /// As a click on a guide line: if anything under them is folded it is all opened, else all of it is folded and they
    /// themselves stay open.
    Under,
}

/// A block with something under it, or one that says it is folded, in what was asked about.
struct One {
    block: BlockId,
    /// Levels below the block that was asked about.
    level: u16,
    has_children: bool,
    folded: bool,
    /// Under none that is folded.
    seen: bool,
}

impl Near {
    /// The wish that does this to these blocks; to the whole section if none are named. `None`: nothing would change.
    /// `shuts_root`: in a list of what refers to a page; elsewhere the root of a section is always open (W3, W11).
    pub fn folding(&self, section: u32, blocks: &[BlockId], how: Folding, shuts_root: bool) -> Option<What> {
        let shown = self.sections.get(&section)?;
        let page = self.held.shown.get(shown.page)?;
        let kind = page.kind();
        let part = shown.look.part(page)?;
        let root = shown.look.root;
        // folded, but open as long as something is sought: he sees it open, and may fold it
        let for_find = self.opened_for_find(section, page);
        let is_folded = |b: &Block| {
            if for_find.contains(&b.id) {
                return false;
            }
            let folds = shown.look.folds.get(&b.id).copied();
            folds.unwrap_or_else(|| (shown.look.keeps_fold || Some(b.id) != root) && page::is_folded(b, kind))
        };
        let mut asked: Vec<(usize, u16)> = blocks
            .iter()
            .filter_map(|b| page.position(*b))
            .filter(|at| *at > 0 && part.contains(at))
            .map(|at| (at, 0))
            .collect();
        if blocks.is_empty() {
            match shown.look.root {
                Some(_) => asked.push((part.start, 0)),
                None => asked.extend(tops(page).map(|at| (at, 1))),
            }
        }
        asked.sort_unstable();
        let mut scope = Vec::new();
        let mut done = 0;
        for (at, level) in asked {
            if at >= done {
                done = page.end_of(at);
                walk((page, kind), at..done, level, &is_folded, &mut scope);
            }
        }
        let (mut shut, open) = chosen(&scope, how);
        if !shuts_root {
            shut.retain(|block| Some(*block) != root);
        }
        let page = page.id;
        (!shut.is_empty() || !open.is_empty()).then_some(What::Fold(Fold { page, shut, open }))
    }
}

/// The blocks on the top level.
fn tops(page: &Page) -> impl Iterator<Item = usize> {
    let row = page.row();
    let here = || (1..row.len()).filter(|at| row[*at].is_here());
    let top = here().map(|at| row[at].depth).min();
    here().filter(move |at| Some(row[*at].depth) == top)
}

/// One block with all under it, from the top.
fn walk(
    (page, kind): (&Page, Kind),
    part: std::ops::Range<usize>,
    level: u16,
    is_folded: &dyn Fn(&Block) -> bool,
    scope: &mut Vec<One>,
) {
    let here: Vec<&std::sync::Arc<Block>> = page.row()[part].iter().filter(|b| b.is_here()).collect();
    let Some(top) = here.first().map(|b| b.depth) else { return };
    let mut hidden_below: Option<u16> = None;
    for (i, block) in here.iter().enumerate() {
        let seen = hidden_below.is_none_or(|depth| block.depth <= depth);
        if seen {
            hidden_below = None;
        }
        let has_children = here.get(i + 1).is_some_and(|b| b.depth > block.depth) || page::has_more_under(block, kind);
        let folded = is_folded(block);
        if has_children || folded {
            let level = level + (block.depth - top);
            scope.push(One { block: block.id, level, has_children, folded, seen });
        }
        if seen && folded && has_children {
            hidden_below = Some(block.depth);
        }
    }
}

/// Those to fold and those to open.
fn chosen(scope: &[One], how: Folding) -> (Vec<BlockId>, Vec<BlockId>) {
    let parents = || scope.iter().filter(|one| one.has_children);
    let ids = |which: &dyn Fn(&One) -> bool| parents().filter(|one| which(one)).map(|one| one.block).collect();
    let opened = |which: &dyn Fn(&One) -> bool| {
        scope.iter().filter(|one| one.folded && which(one)).map(|one| one.block).collect()
    };
    let least = scope.iter().map(|one| one.level).min().unwrap_or(0);
    match how {
        Folding::Shut => (ids(&|one| one.level == least && !one.folded), vec![]),
        Folding::Open => (vec![], opened(&|one| one.level == least)),
        Folding::ShutAll => (ids(&|one| !one.folded), vec![]),
        Folding::ShutLevel => {
            let deepest = parents().filter(|one| one.seen && !one.folded).map(|one| one.level).max();
            (ids(&|one| one.seen && !one.folded && Some(one.level) == deepest), vec![])
        }
        Folding::OpenLevel => {
            let first = parents().filter(|one| one.seen && one.folded).map(|one| one.level).min();
            (vec![], opened(&|one| one.seen && Some(one.level) == first))
        }
        Folding::Depth(None) => (vec![], opened(&|_| true)),
        Folding::Depth(Some(levels)) => {
            (ids(&|one| one.level >= levels && !one.folded), opened(&|one| one.level < levels))
        }
        Folding::Under => {
            if scope.iter().any(|one| one.folded && one.has_children) {
                (vec![], opened(&|_| true))
            } else {
                (ids(&|one| one.level > 0), vec![]) // of a page also its top blocks: they stand at 1
            }
        }
    }
}
