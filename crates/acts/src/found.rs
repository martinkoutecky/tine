use page::{Kind, Meaning, Quiet, meaning};
use rules::{Block, BlockId, Letters, Page, Run, Spot, Stamp};
use std::ops::Range;
use std::sync::Arc;

/// A block that stands on a page.
#[derive(Clone)]
pub(crate) struct Found {
    pub(crate) page: Arc<Page>,
    pub(crate) position: usize,
}

impl Found {
    pub(crate) fn block(&self) -> &Arc<Block> {
        &self.page.row()[self.position]
    }
    pub(crate) fn id(&self) -> BlockId {
        self.block().id
    }
    pub(crate) fn is_head(&self) -> bool {
        self.position == 0
    }
    pub(crate) fn kind(&self) -> Kind {
        self.page.kind()
    }
    pub(crate) fn meaning(&self) -> Meaning {
        meaning(self.block(), self.kind())
    }
    /// The lines of it that no row shows, where the block stands open.
    pub(crate) fn unseen(&self, quiet: &Quiet) -> Vec<Range<usize>> {
        self.meaning().hidden_with(self.block().text(), |p| quiet.holds(&p.name))
    }
    /// Its text without these.
    pub(crate) fn seen(&self, quiet: &Quiet) -> String {
        let mut text = self.block().text().to_owned();
        self.unseen(quiet).into_iter().rev().for_each(|part| text.replace_range(part, ""));
        text
    }
    pub(crate) fn letters(&self, part: Range<usize>) -> Letters {
        self.these(self.block().letters(part))
    }
    pub(crate) fn these(&self, runs: Vec<Run>) -> Letters {
        Letters { page: self.page.id, block: self.id(), runs }
    }
    pub(crate) fn spot(&self, at: usize) -> Spot {
        Spot { page: self.page.id, block: self.id(), behind: self.block().behind(at) }
    }
    /// From the first to the last of these letters that still stand here.
    pub(crate) fn part(&self, runs: &[Run]) -> Option<Range<usize>> {
        page::place_of(self.block(), runs)
    }
    fn at(&self, position: usize) -> Found {
        Found { page: self.page.clone(), position }
    }
    pub(crate) fn parent_found(&self) -> Option<Found> {
        self.page.parent(self.position).map(|i| self.at(i))
    }
    pub(crate) fn parent(&self) -> Option<BlockId> {
        self.page.parent(self.position).map(|i| self.page.row()[i].id)
    }
    pub(crate) fn grandparent(&self) -> Option<BlockId> {
        self.parent_found()?.parent()
    }
    pub(crate) fn sister_above(&self) -> Option<Found> {
        self.page.sister_above(self.position).map(|i| self.at(i))
    }
    pub(crate) fn sister_below(&self) -> Option<Found> {
        self.page.sister_below(self.position).map(|i| self.at(i))
    }
    /// The blocks right under it.
    pub(crate) fn children(&self) -> Vec<BlockId> {
        let depth = self.block().depth + 1;
        let under = &self.page.row()[self.position + 1..self.page.end_of(self.position)];
        under.iter().filter(|b| b.is_here() && b.depth == depth).map(|b| b.id).collect()
    }
    /// The sisters below it.
    pub(crate) fn followers(&self) -> Vec<BlockId> {
        let depth = self.block().depth;
        let below = self.page.row()[self.position + 1..].iter().filter(|b| b.is_here());
        below.take_while(|b| b.depth >= depth).filter(|b| b.depth == depth).map(|b| b.id).collect()
    }
}

/// Which letters stand where in the text of a block, for whoever asks at many places.
pub(crate) struct Row {
    runs: Vec<Run>,
    /// Where in the text each of them begins.
    starts: Vec<usize>,
}

impl Row {
    pub(crate) fn of(block: &Block) -> Self {
        let runs = block.letters(0..block.text().len());
        let starts = runs.iter().scan(0, |at, run| Some(std::mem::replace(at, *at + run.len as usize)));
        Row { starts: starts.collect(), runs }
    }
    /// The letter in front of a point of the text; `None` at its start.
    pub(crate) fn behind(&self, at: usize) -> Option<Stamp> {
        self.letters(at.checked_sub(1)?..at).first().map(|r| r.first)
    }
    pub(crate) fn letters(&self, part: Range<usize>) -> Vec<Run> {
        let first = self.starts.partition_point(|start| *start <= part.start).saturating_sub(1);
        let here = self.starts[first..].iter().zip(&self.runs[first..]).take_while(|(start, _)| **start < part.end);
        let common = |(start, run): (&usize, &Run)| {
            let (from, to) = (part.start.max(*start), part.end.min(start + run.len as usize));
            (from < to).then(|| Run::new(run.first.plus((from - start) as u32), (to - from) as u32))
        };
        here.filter_map(common).collect()
    }
}
