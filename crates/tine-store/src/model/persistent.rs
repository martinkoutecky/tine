//! Structurally shared collections for captured pages and listing rows.
use super::{Document, PageEntry};
use std::sync::Arc;
use tine_base::persistent::Iter;
pub(crate) use tine_base::persistent::Map;
pub(crate) type Page = (PageEntry, Arc<Document>);
/// Stable slots retain the original iteration order through deletion. New
/// pages append; removed slots disappear without shifting any survivor/index.
#[derive(Clone, Default)]
pub(crate) struct Pages {
    rows: Map<usize, Page>,
    next: usize,
    pub(crate) positions: Arc<Map<String, usize>>,
}
impl Pages {
    pub(crate) fn len(&self) -> usize {
        self.rows.len()
    }
    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
    pub(crate) fn iter(&self) -> impl Iterator<Item = &Page> {
        self.rows.values()
    }
    pub(crate) fn slots(&self) -> impl Iterator<Item = (usize, &Page)> {
        self.rows.iter().map(|(&i, p)| (i, p))
    }
    pub(crate) fn get(&self, slot: usize) -> Option<&Page> {
        self.rows.get(&slot)
    }
    pub(crate) fn get_mut(&mut self, slot: usize) -> Option<&mut Page> {
        #[cfg(feature = "test-faults")]
        tine_base::cost_counters::cache_page_copies(1);
        self.rows.get_mut(&slot)
    }
    pub(crate) fn push(&mut self, page: Page) -> usize {
        let slot = self.next;
        self.next += 1;
        Arc::make_mut(&mut self.positions).insert(page.0.rel_path_str().to_owned(), slot);
        self.rows.insert(slot, page);
        slot
    }
    pub(crate) fn remove(&mut self, slot: usize) {
        if let Some(page) = self.rows.get(&slot) {
            Arc::make_mut(&mut self.positions).remove(page.0.rel_path_str());
        }
        self.rows.remove(&slot);
    }
    /// Retain a physical page's stable slot in a semantic projection.
    pub(crate) fn set(&mut self, slot: usize, page: Page) {
        self.next = self.next.max(slot + 1);
        Arc::make_mut(&mut self.positions).insert(page.0.rel_path_str().to_owned(), slot);
        self.rows.insert(slot, page);
    }
}
impl Pages {
    /// The next free slot (the checkpoint keeps slots stable across a reload).
    pub(crate) fn next_slot(&self) -> usize {
        self.next
    }
    /// Pages at their recorded slots, as a launch checkpoint stored them.
    pub(crate) fn from_slots(rows: Vec<(usize, Page)>, next: usize) -> Self {
        Self {
            positions: Arc::new(
                rows.iter()
                    .map(|(slot, p)| (p.0.rel_path_str().to_owned(), *slot))
                    .collect(),
            ),
            rows: rows.into_iter().collect(),
            next,
        }
    }
}
impl From<Vec<Page>> for Pages {
    fn from(pages: Vec<Page>) -> Self {
        Self {
            next: pages.len(),
            positions: Arc::new(
                pages
                    .iter()
                    .enumerate()
                    .map(|(i, p)| (p.0.rel_path_str().to_owned(), i))
                    .collect(),
            ),
            rows: pages.into_iter().enumerate().collect(),
        }
    }
}
impl std::ops::Index<usize> for Pages {
    type Output = Page;
    fn index(&self, i: usize) -> &Page {
        self.get(i).expect("live page slot")
    }
}
impl<'a> IntoIterator for &'a Pages {
    type Item = &'a Page;
    type IntoIter = std::iter::Map<Iter<'a, usize, Page>, fn((&'a usize, &'a Page)) -> &'a Page>;
    fn into_iter(self) -> Self::IntoIter {
        self.rows.iter().map(|(_, p)| p)
    }
}
/// Snapshot page listings keep their order without copying the whole list when
/// one path moves. The legacy Vec result is materialized only by an explicit read.
#[derive(Default)]
pub(crate) struct EntryList {
    rows: Map<usize, PageEntry>,
    paths: Map<std::path::PathBuf, usize>,
    days: Map<i64, usize>,
    next: usize,
    projected: std::sync::OnceLock<Arc<Vec<PageEntry>>>,
}
impl Clone for EntryList {
    fn clone(&self) -> Self {
        Self {
            rows: self.rows.clone(),
            paths: self.paths.clone(),
            days: self.days.clone(),
            next: self.next,
            projected: std::sync::OnceLock::new(),
        }
    }
}
impl EntryList {
    pub(crate) fn get_path(&self, path: &std::path::Path) -> Option<&PageEntry> {
        self.paths.get(path).and_then(|slot| self.rows.get(slot))
    }
    /// The journal listed for `day`: one per day, the claimant order's first.
    pub(crate) fn get_day(&self, day: i64) -> Option<&PageEntry> {
        self.days.get(&day).and_then(|slot| self.rows.get(slot))
    }
    pub(crate) fn iter(&self) -> impl Iterator<Item = &PageEntry> {
        self.rows.values()
    }
    pub(crate) fn remove_path(&mut self, path: &std::path::Path) {
        if let Some(slot) = self.paths.get(path).copied() {
            if let Some(day) = self.rows.get(&slot).and_then(|e| e.date_key) {
                if self.days.get(&day) == Some(&slot) {
                    self.days.remove(&day);
                }
            }
            self.rows.remove(&slot);
            self.paths.remove(path);
            self.projected.take();
        }
    }
    /// One journal entry per day, ascending by day. O(J) to iterate.
    #[cfg(any(test, feature = "test-faults"))]
    pub(crate) fn journal_days(&self) -> impl Iterator<Item = &PageEntry> {
        self.days
            .iter()
            .inspect(|_| {
                #[cfg(feature = "test-faults")]
                tine_base::cost_counters::journal_day_visit();
            })
            .filter_map(|(_, slot)| self.rows.get(slot))
    }
    /// A descending day window: O(log J) seek plus O(log P) slot lookup per day.
    pub(crate) fn journal_days_before(&self, before: i64) -> impl Iterator<Item = &PageEntry> {
        self.days
            .rev_before(&before)
            .inspect(|_| {
                #[cfg(feature = "test-faults")]
                tine_base::cost_counters::journal_day_visit();
            })
            .filter_map(|(_, slot)| self.rows.get(slot))
    }
    pub(crate) fn remove_day(&mut self, day: i64) {
        if let Some(path) = self
            .days
            .get(&day)
            .and_then(|slot| self.rows.get(slot))
            .map(|e| e.path.clone())
        {
            self.remove_path(&path);
        }
    }
    pub(crate) fn push(&mut self, entry: PageEntry) {
        let slot = self.next;
        self.next += 1;
        self.paths.insert(entry.path.clone(), slot);
        if entry.kind == super::PageKind::Journal {
            if let Some(day) = entry.date_key {
                self.days.insert(day, slot);
            }
        }
        self.rows.insert(slot, entry);
        self.projected.take();
    }
    pub(crate) fn materialize(&self) -> Arc<Vec<PageEntry>> {
        Arc::clone(
            self.projected
                .get_or_init(|| Arc::new(self.iter().cloned().collect())),
        )
    }
}
/// An `EntryList`'s fields, as the launch checkpoint stores them (entry
/// paths are rebuilt from their graph-relative identity on load).
#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct EntryListParts {
    pub(crate) rows: Map<usize, PageEntry>,
    pub(crate) paths: Map<std::path::PathBuf, usize>,
    pub(crate) days: Map<i64, usize>,
    pub(crate) next: usize,
}
impl EntryList {
    pub(crate) fn to_parts(&self) -> EntryListParts {
        EntryListParts {
            rows: self.rows.clone(),
            paths: self.paths.clone(),
            days: self.days.clone(),
            next: self.next,
        }
    }
    pub(crate) fn from_parts(parts: EntryListParts) -> Self {
        Self {
            rows: parts.rows,
            paths: parts.paths,
            days: parts.days,
            next: parts.next,
            projected: std::sync::OnceLock::new(),
        }
    }
}
impl From<&[PageEntry]> for EntryList {
    fn from(entries: &[PageEntry]) -> Self {
        Self {
            rows: entries.iter().cloned().enumerate().collect(),
            paths: entries
                .iter()
                .enumerate()
                .map(|(i, e)| (e.path.clone(), i))
                .collect(),
            days: entries
                .iter()
                .enumerate()
                .filter_map(|(i, e)| {
                    (e.kind == super::PageKind::Journal)
                        .then_some(e.date_key)
                        .flatten()
                        .map(|d| (d, i))
                })
                .collect(),
            next: entries.len(),
            projected: std::sync::OnceLock::new(),
        }
    }
}
