//! Which page a name opens: the view's resolver ([`WholeGraph::resolve`])
//! that feeds the name's real-file claimants and its alias declarers to the
//! one owner rule (`tine_names`). A reader that knows how a planned request
//! changes those inputs (a rename's moved files, a merge's removed source,
//! dropped declarations) patches a [`WholeGraph::name_owners`] answer and
//! asks the same rule, so it cannot disagree with the resolver.
use super::*;

impl WholeGraph {
    /// The file a name opens in this view, if any. Cost as [Self::resolve],
    /// with no document or disk read.
    pub fn page_owner(&self, request: Request<'_>) -> Option<PageId> {
        self.names().resolve(request).file().cloned()
    }

    /// Published addresses are emitted from a particular document's title.
    /// One exact physical title identifies that document. For ambiguous
    /// titles, other spellings and aliases use the ordinary written request.
    pub fn published_page(&self, title: &str) -> Option<&PageEntry> {
        let mut exact = [PageKind::Page, PageKind::Journal]
            .into_iter()
            .flat_map(|kind| self._snapshot.names.bucket(title, kind))
            .filter(|entry| entry.name == title)
            .filter_map(|entry| entry.rel_path.as_ref());
        let id = match (exact.next(), exact.next()) {
            (Some(id), None) => id,
            _ => &self.page_owner(Request::Written(title))?,
        };
        let (_, (entry, _)) = self.graph.parsed_page(id.as_str())?;
        Some(entry)
    }

    /// The inputs [`Self::resolve`] decides `name` from (as an ordinary
    /// name), the declarers included even when a file claims it. Cost: as
    /// `resolve`, plus the alias lookup and the day's spellings.
    pub fn name_owners(&self, name: &str) -> NameOwners {
        self._snapshot
            .names
            .rewrite_owners(name, |day, lookup_name| {
                crate::query::journal_spelling_keys(&self.journal_format, day, lookup_name)
            })
    }

    /// Resolve a named request in this captured view (a day or a file
    /// request panics). A name that reads as a date is that day
    /// (CM SPEC §2.1, CM-DATE), held by its files in any
    /// directory, and a day with no file proposes one in the journals
    /// directory (CM-DAYFILE). A legacy non-date journal request may propose
    /// a new journal file. Real files win over aliases
    /// ([`NameOwners::opens`], the one owner rule).
    /// Claimants rank the journals directory first, then unsigned UTF-8
    /// graph-relative paths (SPEC §2.2); the extension and matching filename
    /// have no separate rank.
    /// Ordinary page claims use a preamble `title::` or Org title
    /// directive when present, then the decoded filename. After a
    /// journal-format change, a new view uses the new title format for date
    /// claims; the parser still tries its documented fallback formats. Old
    /// custom-format links are not rewritten. If an old title no longer parses
    /// under the configured or fallback formats, resolving it as an ordinary
    /// page can propose a new page rather than the former journal. Cost
    /// O(1) indexed lookup after the snapshot's one-time O(all aliases)
    /// alias-key build when no real file wins.
    pub fn resolve(&self, request: Request<'_>) -> Resolved {
        let answer = self.names().resolve(request).into_named();
        answer.expect("a named request").0
    }

    /// What written text opens and the day it reads as, even if the day has
    /// no file. Cost as [Self::resolve], with no document or disk read.
    pub fn resolve_written(&self, text: &str) -> (Resolved, Option<Day>) {
        let (answer, day) = self
            .names()
            .resolve(Request::Written(text))
            .into_named()
            .expect("a written request");
        (answer, day.map(Day))
    }

    /// The file a new page is created as ([`Self::resolve`]'s absent answer
    /// to the named `request`), whatever claims or declares the name now:
    /// for a name a helper frees first (a released alias). O(name bytes),
    /// no I/O.
    pub fn proposed_file(&self, request: Request<'_>) -> PageId {
        let (config, format) = (&self.config.config, &self.journal_format);
        tine_names::proposed_file(config, format, request).expect("a named request")
    }

    /// The proposed file for an exact day, before considering any claimant.
    /// O(path bytes), with no index or disk read.
    pub fn proposed_journal_file(&self, day: Day) -> PageId {
        let day = JournalDate::from_ordinal(day.0);
        tine_names::proposed_day_file(&self.config.config, &self.journal_format, day)
    }

    /// Path this captured day can create. A round-tripping journal filename
    /// is vacant when its day has no indexed claimant. A lossy filename can
    /// instead be occupied by another day, including an unreadable file.
    pub fn vacant_journal_proposal(&self, day: Day) -> Option<PageId> {
        let path = self
            .names()
            .resolve(tine_names::Request::Day(day.0))
            .day_proposal()?;
        let stem = std::path::Path::new(path.as_str()).file_stem()?.to_str()?;
        let parsed = self
            .journal_format
            .parse_stem(stem)
            .map(|d| d.ordinal_key());
        (parsed == Some(day.0) || self.vacant_page_path(&path)).then_some(path)
    }

    /// Whether this exact proposed path has neither a parsed page nor a
    /// diagnostic in the captured graph. Two indexed reads, no disk check.
    pub fn vacant_page_path(&self, path: &PageId) -> bool {
        self.graph.parsed_page(path.as_str()).is_none()
            && self.unreadable_file_reason(path.as_str()).is_none()
    }

    /// The display title for a journal ordinal under this publication's format.
    pub fn journal_title(&self, day: Day) -> String {
        self.journal_format.title(JournalDate::from_ordinal(day.0))
    }
}

impl tine_names::IndexedEntries for Snapshot {
    fn by_day(&self, day: i64) -> Option<&PageEntry> {
        self.list.get_day(day)
    }

    fn by_file(&self, id: &PageId) -> Option<&PageEntry> {
        let slot = *self.graph.physical_pages.positions.get(id.as_str())?;
        self.graph.physical_pages.get(slot).map(|(entry, _)| entry)
    }
}

impl WholeGraph {
    pub(super) fn names(&self) -> tine_names::Inventory<'_> {
        tine_names::Inventory::Captured(&self._snapshot.names, Some(self._snapshot.as_ref()))
    }
}
