//! Where names are used, for an act that changes them. The core looks for them beside, through all pages (T4).
use page::{Kind, Trace, name_key};
use queries::Rename;
use rules::{Block, Page, PageId, Pages};
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

/// What an act asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seek {
    pub rename: Arc<Rename>,
    /// The names that pages would get.
    names: HashSet<String>,
    /// A block without any of these uses none of the names, and isn't read.
    traces: Vec<Trace>,
}

/// What was found.
#[derive(Clone, Debug)]
pub struct Uses {
    pub seek: Seek,
    /// On which a name to be changed is used.
    pub pages: Vec<PageId>,
    /// So many links use one of the new names already, on these pages.
    pub leads: u32,
    pub leads_on: Vec<PageId>,
    by_page: BTreeMap<PageId, (bool, u32)>,
}

impl Seek {
    pub fn new<'n>(rename: Rename, names: impl Iterator<Item = &'n str>) -> Self {
        let names: HashSet<String> = names.map(name_key).collect();
        // in one order, as one `Seek` is compared with another
        let mut sorted: Vec<&str> = names.iter().map(String::as_str).collect();
        sorted.sort_unstable();
        let traces = Trace::of(rename.said_before().chain(sorted));
        Seek { rename: Arc::new(rename), names, traces }
    }

    /// The blocks of the page in which a name may stand; the others need no reading.
    pub(crate) fn blocks<'p>(&self, page: &'p Page) -> impl Iterator<Item = &'p Arc<Block>> {
        page.with_head().filter(|b| self.traces.iter().any(|t| t.may_be_in(&b.whole_text())))
    }

    fn on(&self, page: &Page) -> (bool, u32) {
        let kind: Kind = page.kind();
        let each = self.blocks(page).map(|b| self.rename.uses(b, kind, &self.names));
        each.fold((false, 0), |(is, n), (also, more)| (is || also, n + more))
    }

    /// Through all pages: slow.
    pub fn everywhere(self, pages: &Pages) -> Uses {
        let mut uses = Uses { seek: self, pages: vec![], leads: 0, leads_on: vec![], by_page: BTreeMap::new() };
        uses.look_at(pages.iter().map(|p| p.id).collect(), pages);
        uses
    }
}

impl Uses {
    /// The same for these pages, of which only a few are otherwise than `before`.
    pub fn on(&mut self, before: &Pages, pages: &Pages) {
        self.look_at(pages.differing(before), pages);
    }

    fn look_at(&mut self, these: Vec<PageId>, pages: &Pages) {
        for page in these.into_iter().filter_map(|p| pages.get(p)) {
            match self.seek.on(page) {
                (false, 0) => self.by_page.remove(&page.id),
                found => self.by_page.insert(page.id, found),
            };
        }
        self.pages = self.by_page.iter().filter(|(_, found)| found.0).map(|(page, _)| *page).collect();
        self.leads = self.by_page.values().map(|found| found.1).sum();
        self.leads_on = self.by_page.iter().filter(|(_, found)| found.1 > 0).map(|(page, _)| *page).collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_asked_for_twice_is_the_same() {
        let names: Vec<String> = ('a'..='z').map(|c| format!("{c}{c}{c}")).collect();
        let seek = || {
            Seek::new(
                Rename::new("Old", "New", &page::Settings::default().properties),
                names.iter().map(String::as_str),
            )
        };
        assert!((0..20).all(|_| seek() == seek()), "else the core looks through all pages again and again");
    }
}
