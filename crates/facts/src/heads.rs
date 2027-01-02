//! What each page says of itself by its properties. Follows by the pages that differ, like the other lists (F2), but only when a
//! question needs it.
use crate::lists::{Turn, key_of};
use crate::walk::{Stop, walk};
use page::{PropertyName, Said, Settings, Snapshot, said_by_page};
use rules::{Page, PageId, Pages};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

#[derive(Debug, Default)]
pub(crate) struct Heads {
    of: Pages,
    settings: Arc<Settings>,
    pub(crate) turn: Turn,
    /// Only pages that say something.
    pages: HashMap<PageId, Vec<Said>>,
}

/// The pages that differ, and what they say now.
pub(crate) struct Read {
    touched: BTreeSet<PageId>,
    now: HashMap<PageId, Vec<Said>>,
}

impl Heads {
    /// What the pages say that differ. `None`: stopped.
    pub(crate) fn read(&self, graph: &Snapshot, stop: &Stop, meanwhile: &mut dyn FnMut()) -> Option<Read> {
        let of = if self.settings == graph.settings { &self.of } else { &Pages::default() };
        let gone = of.differing(&graph.pages);
        let touched: BTreeSet<PageId> = graph.pages.differing(of).into_iter().chain(gone).collect();
        let pages: Vec<&Arc<Page>> = touched.iter().filter_map(|p| graph.pages.get(*p)).collect();
        let on_page = |page: &Arc<Page>, found: &mut Vec<(PageId, Vec<Said>)>| {
            found.push((page.id, said_by_page(page, &graph.settings.properties)));
        };
        let mut now = HashMap::new();
        let take = |found: Vec<(PageId, Vec<Said>)>| {
            now.extend(found.into_iter().filter(|(_, said)| !said.is_empty()));
            meanwhile();
        };
        (pages.is_empty() || walk(&pages, stop, on_page, take)).then_some(Read { touched, now })
    }

    pub(crate) fn follow(&mut self, graph: &Snapshot, Read { touched, mut now }: Read) {
        if self.settings != graph.settings {
            *self = Heads { settings: graph.settings.clone(), ..Heads::default() };
        }
        for page in &touched {
            let said = now.remove(page);
            if self.pages.get(page) != said.as_ref() {
                self.turn.turns();
            }
            self.pages.remove(page);
            self.pages.extend(said.map(|said| (*page, said)));
        }
        self.of = graph.pages.clone();
    }

    pub(crate) fn of(&self, page: PageId) -> &[Said] {
        self.pages.get(&page).map_or(&[], Vec::as_slice)
    }

    /// The names that stand in some page's `tags`, by `key_of`.
    pub(crate) fn tags(&self) -> HashSet<String> {
        let tags = self.pages.values().flatten().filter(|said| said.name == PropertyName::TAGS);
        tags.flat_map(|said| &said.names).map(|name| key_of(name, &self.settings)).collect()
    }
}
