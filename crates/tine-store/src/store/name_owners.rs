//! Which page a name opens: the view's resolver ([`WholeGraph::resolve`])
//! that feeds the name's real-file claimants and its alias declarers to the
//! one owner rule (`tine_names`). A reader that knows how a planned request
//! changes those inputs (a rename's moved files, a merge's removed source,
//! dropped declarations) patches a [`WholeGraph::name_owners`] answer and
//! asks the same rule, so it cannot disagree with the resolver.
use super::*;
use tine_names::{Request, Target};

impl WholeGraph {
    /// The exact file holding the indexed block, including physical twins.
    pub fn block_source_file(&self, id: &str) -> Option<&PageId> {
        let (_, (entry, _)) = self.graph.block_owner_page(id, false)?;
        entry.rel_path.as_ref()
    }

    /// Resolve within the same publication that serves body reads.
    pub fn resolve_target(&self, request: Request<'_>) -> Option<Target> {
        self._snapshot.names.resolve(request)
    }

    /// The inputs [`Self::resolve`] decides `name` from (as an ordinary
    /// name), the declarers included even when a file claims it. Cost: as
    /// `resolve`, plus the alias lookup and the day's spellings.
    pub fn name_owners(&self, name: &str) -> NameOwners {
        let lookup = claims::claim_lookup(&self.journal_format, name, PageKind::Page);
        let day = lookup.day.map(JournalDate::from_ordinal);
        let spellings = match day {
            Some(day) => {
                let mut keys =
                    crate::query::journal_spelling_keys(&self.journal_format, day, &lookup.name);
                keys.push(tine_names::page_key(name));
                let mut seen = HashSet::new();
                keys.retain(|key| seen.insert(key.clone()));
                keys
            }
            None => vec![tine_names::page_key(name)],
        };
        let read = &self._snapshot.names;
        NameOwners {
            claimants: tine_names::claimants(read, &lookup),
            declarers: read.alias_declarers(name, day),
            spellings,
            journals_dir: self.config.config.journals_dir.clone(),
        }
    }

    /// Resolve a written name from the matching claims in this captured view.
    pub fn resolve(&self, name: &str) -> Resolved {
        self.resolve_target(Request::Name(name)).unwrap().into_answer()
    }

    /// Resolve a held title with its kind using the same captured publication.
    pub(crate) fn resolve_held(&self, name: &str, kind: PageKind) -> Resolved {
        self.resolve_target(Request::held(name, kind)).unwrap().into_answer()
    }

    /// The file a new page `name` is created as ([`Self::resolve`]'s absent
    /// answer), whatever claims or declares the name now: for a name a
    /// helper frees first (a released alias). O(name bytes), no I/O.
    pub fn proposed_file(&self, name: &str, is_journal: bool) -> PageId {
        tine_names::proposed_file(&self.config.config, &self.journal_format, name, is_journal)
    }

    /// The proposed file for an exact day, before considering any claimant.
    /// O(path bytes), with no index or disk read.
    fn proposed_journal_file(&self, day: Day) -> PageId {
        let day = JournalDate::from_ordinal(day.0);
        tine_names::proposed_day_file(&self.config.config, &self.journal_format, day)
    }

    /// Path this captured day can create. A round-tripping journal filename
    /// is vacant when its day has no indexed claimant. A lossy filename can
    /// instead be occupied by another day, including an unreadable file.
    pub fn vacant_journal_proposal(&self, day: Day) -> Option<PageId> {
        if self.journal_file_id(day).is_some() {
            return None;
        }
        let path = self.proposed_journal_file(day);
        let stem = std::path::Path::new(path.as_str()).file_stem()?.to_str()?;
        let parsed = self.journal_format.parse(stem).map(|d| d.ordinal_key());
        (parsed == Some(day.0)
            || (self.graph.parsed_page(path.as_str()).is_none()
                && self.unreadable_file_reason(path.as_str()).is_none()))
        .then_some(path)
    }

    /// The display title for a journal ordinal under this publication's format.
    pub fn journal_title(&self, day: Day) -> String {
        self.journal_format.title(JournalDate::from_ordinal(day.0))
    }
}
