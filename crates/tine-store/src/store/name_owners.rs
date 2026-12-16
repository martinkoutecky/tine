//! Which page a name opens: the view's resolver ([`WholeGraph::resolve`])
//! backed by `tine_names::Inventory` over captured `Claims`.
use super::*;
use tine_names::{Address, ClaimsOverlay, Day, IndexedEntries, Proposal, PublishedTitle, Target};

impl WholeGraph {
    /// The file a name opens in this view, if any. Cost as [`Self::resolve`],
    /// with no document or disk read.
    pub fn page_owner(&self, address: &Address<'_>) -> Option<PageId> {
        self.names().resolve(address).file().cloned()
    }

    /// Published addresses are emitted from a particular document's title.
    /// One exact physical title identifies that document. For ambiguous
    /// titles, other spellings and aliases use the ordinary written request.
    pub fn published_page(&self, title: &str) -> Option<&PageEntry> {
        let target = self.names().published(PublishedTitle::new(title));
        let id = target.file()?;
        let (_, (entry, _)) = self.graph.parsed_page(id.as_str())?;
        Some(entry)
    }

    /// The simulated post-rename owner overlay for `name`, replacing public
    /// `NameOwners` literals.
    pub fn name_owners(&self, name: &str) -> ClaimsOverlay {
        self._snapshot
            .names
            .simulate_owners(name, |day, lookup_name| {
                crate::query::journal_spelling_keys(&self.journal_format, day, lookup_name)
            })
    }

    /// Resolve a typed [`Address`] in this captured view.
    pub fn resolve(&self, address: &Address<'_>) -> Target<'_> {
        self.names().resolve(address)
    }

    /// What written text opens and the day it reads as, even if the day has
    /// no file. Cost as [`Self::resolve`], with no document or disk read.
    pub fn resolve_written(&self, text: &str) -> Target<'_> {
        self.names().resolve(&tine_names::written(text))
    }

    /// Path this captured day can create. A round-tripping journal filename
    /// is vacant when its day has no indexed claimant. A lossy filename can
    /// instead be occupied by another day, including an unreadable file.
    pub fn vacant_journal_proposal(&self, day: Day) -> Option<Proposal> {
        self.names().vacant_journal_proposal(day)
    }

    /// The display title for a journal ordinal under this publication's format.
    pub fn journal_title(&self, day: Day) -> String {
        self.journal_format.title(day.date())
    }
}

impl IndexedEntries for Snapshot {
    fn by_day(&self, day: Day) -> Option<&PageEntry> {
        self.list.get_day(day.ordinal())
    }

    fn by_file(&self, id: &PageId) -> Option<&PageEntry> {
        let slot = *self.graph.physical_pages.positions.get(id.as_str())?;
        self.graph.physical_pages.get(slot).map(|(entry, _)| entry)
    }
}

impl WholeGraph {
    /// Borrow the names owner's [`tine_names::Inventory`] for this captured view.
    pub fn names(&self) -> tine_names::Inventory<'_> {
        tine_names::Inventory::with_indexed(&self._snapshot.names, self._snapshot.as_ref())
    }
}
