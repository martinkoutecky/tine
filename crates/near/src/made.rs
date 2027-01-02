//! Of what the rows of a column's section were made. Whoever draws makes only that again which has changed since: where nothing
//! but words has, the rows of those blocks; and nothing where all is as it was (12, C18).
use crate::RowState;
use crate::Rows;
use crate::near::Near;
use crate::rows::{Line, above};
use crate::utf16::Said;
use page::Source;
use rules::{BlockId, Page, PageId};
use std::sync::Arc;

/// Where that is which a source names; `None`: nowhere.
type Found = Option<(PageId, Option<BlockId>)>;

pub(crate) struct Made {
    /// `None`: it was on its way.
    pub(crate) pages: Vec<(PageId, Option<Arc<Page>>)>,
    pub(crate) sources: Vec<(Source, Option<Found>)>,
    /// The section and all in it.
    pub(crate) used: Vec<u32>,
    /// Places only. A change between plain text, query and table makes all rows anew (see is_table in other_words).
    pub(crate) queries: Vec<usize>,
    /// For the offer to carry tasks from this day. Belongs to the section's own page in pages.
    pub(crate) open_tasks: std::cell::OnceCell<bool>,
    pub(crate) by: By,
    /// The cursor's row is there although its block is not: what it says can change without any of these.
    pub(crate) is_kept: bool,
}

/// What else decides how they read.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct By {
    /// The section and the row of the cursor, if it is there.
    cursor: Option<(u32, BlockId)>,
    composing: Option<(u32, BlockId)>,
    first_lines: bool,
}

impl Near {
    pub(crate) fn made_by(&self, number: u32) -> By {
        let in_it = |section: u32| self.stands_in(section, number);
        let composing = self.composing.as_ref().map(|c| (c.section, c.said.block.id));
        By {
            cursor: self.cursor.map(|c| (c.section, c.row)).filter(|c| in_it(c.0)),
            composing: composing.filter(|c| in_it(c.0)),
            first_lines: self.sayings.1,
        }
    }

    /// The rows of the column in which this section stands are to be made again, whatever has changed.
    pub(crate) fn anew(&mut self, section: u32) {
        let around = self.way_out(section).last().map(|(n, _)| n);
        if let Some(section) = around.and_then(|n| self.sections.get_mut(&n)) {
            section.made = None;
        }
    }

    pub(crate) fn all_anew(&mut self) {
        self.sections.values_mut().for_each(|s| s.made = None);
    }

    /// The blocks whose words have changed since the rows of this section were made. `None`: more has.
    pub(crate) fn changed_since(&self, number: u32) -> Option<Vec<(PageId, usize)>> {
        let made = self.sections.get(&number)?.made.as_ref().filter(|m| !m.is_kept)?;
        let now = self.made_by(number);
        let is_same = (made.by.composing, made.by.first_lines) == (now.composing, now.first_lines)
            && made.sources.iter().all(|(source, was)| self.sources.get(source) == was.as_ref())
            && self.is_cursor_alike(number, made.by.cursor, now.cursor);
        if !is_same {
            return None;
        }
        let mut changed = Vec::new();
        for (id, was) in &made.pages {
            match (was, self.held.there(*id)) {
                (None, None) => {}
                (Some(was), Some(now)) => {
                    if !Arc::ptr_eq(was, now) {
                        changed.extend(other_words(was, now)?.into_iter().map(|at| (*id, at)));
                    }
                    let touched = self.touched.iter().filter_map(|b| now.remembered_position(*b));
                    changed.extend(touched.map(|at| (*id, at)));
                }
                _ => return None,
            }
        }
        // of a folded block that shows its first line only, and which it is, `lines` says
        let is_folded = |(id, at): &(PageId, usize)| {
            let block = self.held.shown.get(*id).map(|p| &p.row()[*at]);
            block.is_some_and(|b| self.is_ever_folded(made, b.id) || self.sayings.last(b.id).is_none_or(|s| s.folded))
        };
        (!now.first_lines || !changed.iter().any(is_folded)).then_some(changed)
    }
    fn is_ever_folded(&self, made: &Made, block: BlockId) -> bool {
        made.used.iter().filter_map(|n| self.sections.get(n)).any(|s| s.look.folds.contains_key(&block))
    }

    /// Does all but the cursor's own row read the same with the cursor there as with it here?
    fn is_cursor_alike(&self, number: u32, was: Option<(u32, BlockId)>, now: Option<(u32, BlockId)>) -> bool {
        let is_near = was.map(|c| c.0) == now.map(|c| c.0) || was.iter().chain(&now).all(|c| c.0 == number);
        was == now || is_near && was.iter().chain(&now).all(|c| self.is_plain(*c))
    }
    /// The row is there with the cursor in it or not, says the same, and is in no fold.
    fn is_plain(&self, (section, row): (u32, BlockId)) -> bool {
        let Some(section) = self.sections.get(&section) else { return false };
        let Some(page) = self.held.shown.get(section.page) else { return false };
        let Some(at) = page.position(row).filter(|at| *at > 0) else { return false };
        let is_open = |b: BlockId| {
            let said = self.sayings.last(b);
            !section.look.folds.contains_key(&b) && said.is_some_and(|s| !s.folded)
        };
        // its row stands there only as long as the cursor is in it
        let is_table = |b: BlockId| self.is_table(b) == Some(true);
        section.look.root != Some(row)
            && self.sayings.last(row).is_some_and(|s| s.embeds.is_empty())
            && is_open(row)
            && above(page, at).into_iter().all(|b| is_open(b) && !is_table(b))
    }

    /// Makes the rows of these blocks again, wherever they stand in this section.
    pub(crate) fn rewrite(&mut self, number: u32, blocks: &[(PageId, usize)]) -> Vec<Rows> {
        let mut said: Vec<(BlockId, Arc<Said>)> = Vec::new();
        let is_words = self.is_words(number);
        for (page, at) in blocks {
            let Some(page) = self.held.shown.get(*page) else { continue };
            let block = &page.row()[*at];
            if block.is_here() {
                said.push((block.id, self.sayings.of(block, page, is_words)));
            }
        }
        let composing = self.composing.as_ref().map(|c| ((c.section, c.said.block.id), c.said.text.clone()));
        let Some(section) = self.sections.get_mut(&number) else { return vec![] };
        let Some(made) = section.made.as_mut() else { return vec![] };
        for (id, page) in &mut made.pages {
            let next = self.held.there(*id);
            // other_words has checked that the outline and kind stand. Only a change of task or template
            // can now affect has_open_tasks, including a template above a task that was not itself touched.
            if *id == section.page
                && made.open_tasks.get().is_some()
                && let (Some(was), Some(now)) = (page.as_ref(), next)
            {
                let kind = now.kind();
                let says = |b| (page::is_open_task(b, kind), page::template_name(b, kind).is_some());
                if blocks.iter().any(|(p, at)| p == id && says(&was.row()[*at]) != says(&now.row()[*at])) {
                    made.open_tasks.take();
                }
            }
            *page = next.cloned();
        }
        let used = if said.is_empty() { vec![] } else { made.used.clone() };
        let mut changed = Vec::new();
        for n in used {
            let Some(section) = self.sections.get_mut(&n) else { continue };
            for (at, line) in section.lines.iter_mut().enumerate().rev() {
                let Some((_, said)) = said.iter().find(|(b, _)| *b == line.block) else { continue };
                let own = composing.as_ref().filter(|(place, _)| *place == (line.section, line.block));
                let text = own.map_or_else(|| said.text.clone(), |(_, text)| text.clone());
                let id = said.id.clone().filter(|_| line.state == RowState::Block);
                let new = Line { text, look: said.look.clone(), worked: said.worked.clone(), id, ..line.clone() };
                self.rows_made += 1;
                if new == *line {
                    continue;
                }
                *line = new;
                if n == number {
                    changed.push(Rows { section: number, at, gone: 1, rows: vec![line.row()] });
                }
            }
        }
        let by = self.made_by(number);
        if let Some(made) = self.sections.get_mut(&number).and_then(|s| s.made.as_mut()) {
            made.by = by;
        }
        changed
    }

    /// For the tests: how many rows were made until now.
    pub fn rows_made(&self) -> usize {
        self.rows_made
    }
    /// For the tests: what would differ if all rows were made again from nothing. It has to be nothing.
    pub fn wrongly_kept(&mut self) -> Vec<Rows> {
        self.all_anew();
        self.redraw()
    }
}

/// The places of the blocks that say something else than before, if nothing but words differs: none is folded, numbered,
/// written by somebody, a table or shows others where it did not before.
fn other_words(was: &Page, now: &Page) -> Option<Vec<usize>> {
    let kind = now.kind();
    let differing = now.differing(was)?;
    let is_alike = |at: &usize| {
        let (a, b) = (&was.row()[*at], &now.row()[*at]);
        if a == b {
            return true;
        }
        let (a, b) = (Said::of(a, kind), Said::of(b, kind));
        *at > 0
            && (a.folded, a.is_numbered, &a.author, &a.embeds, a.is_embed(), a.is_table())
                == (b.folded, b.is_numbered, &b.author, &b.embeds, b.is_embed(), b.is_table())
    };
    differing.iter().all(is_alike).then_some(differing)
}
