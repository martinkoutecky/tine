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
    pub fn page_owner(&self, name: &str, kind: PageKind) -> Option<PageId> {
        self.resolve(name, kind == PageKind::Journal)
            .page_owner()
            .cloned()
    }

    /// The inputs [`Self::resolve`] decides `name` from (as an ordinary
    /// name), the declarers included even when a file claims it. Cost: as
    /// `resolve`, plus the alias lookup and the day's spellings.
    pub fn name_owners(&self, name: &str) -> NameOwners {
        let spellings = match self.journal_format.parse(name) {
            Some(day) => {
                let title = self.journal_format.title(day);
                let mut keys =
                    crate::query::journal_spelling_keys(&self.journal_format, day, &title);
                keys.push(tine_core::refs::page_key(name));
                let mut seen = HashSet::new();
                keys.retain(|key| seen.insert(key.clone()));
                keys
            }
            None => vec![tine_core::refs::page_key(name)],
        };
        NameOwners {
            claimants: self.claimants_of(name, PageKind::Page),
            declarers: self.declarers_of(name),
            spellings,
            journals_dir: self.config.config.journals_dir.clone(),
        }
    }

    /// The real files claiming `name` asked as `kind`, in claimant order.
    fn claimants_of(&self, name: &str, kind: PageKind) -> Vec<PageEntry> {
        tine_names::claimants(
            &self.journal_format,
            name,
            kind,
            |name, kind| self.name_claimants(name, kind),
            |name| self.all_name_claimants(name),
        )
    }

    /// The pages declaring `name` as an alias, in path order.
    fn declarers_of(&self, name: &str) -> Vec<PageId> {
        let day = self.journal_format.parse(name);
        (self.graph)
            .alias_owner_paths(&tine_core::refs::page_key(name), day)
            .map(|paths| paths.into_iter().map(PageId::from).collect())
            .unwrap_or_default()
    }

    /// Resolve a name in this captured view. The caller supplies whether the
    /// name is a journal title; a name that parses as a date is that day
    /// whatever the caller says (CM SPEC §2.1, D-20261110-CM CM-DATE), held
    /// by its files in any directory, and a day with no file proposes one in
    /// the journals directory (CM-DAYFILE). A non-date name the caller calls
    /// a journal may propose a new journal file. Real files win over aliases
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
    /// page can propose a new page rather than the former journal. To classify a clicked journal
    /// title, use the current `JournalFormat::parse`, which tries configured
    /// formats and fallbacks, then pass that result as `is_journal`. Cost
    /// O(1) indexed lookup after the snapshot's one-time O(all aliases)
    /// alias-key build when no real file wins.
    pub fn resolve(&self, name: &str, is_journal: bool) -> Resolved {
        let kind = if is_journal {
            PageKind::Journal
        } else {
            PageKind::Page
        };
        let dir = &self.config.config.journals_dir;
        if let Some(found) = Resolved::claimed(dir, &self.claimants_of(name, kind)) {
            return found;
        }
        let aliased = !is_journal || self.journal_format.parse(name).is_some();
        match aliased.then(|| Resolved::declared(self.declarers_of(name))) {
            Some(Some(found)) => found,
            _ => Resolved::absent(&self.config.config, &self.journal_format, name, is_journal),
        }
    }

    /// The file a new page `name` is created as ([`Self::resolve`]'s absent
    /// answer), whatever claims or declares the name now: for a name a
    /// helper frees first (a released alias). O(name bytes), no I/O.
    pub fn proposed_file(&self, name: &str, is_journal: bool) -> PageId {
        tine_names::proposed_file(&self.config.config, &self.journal_format, name, is_journal)
    }

    /// The proposed file for an exact day, before considering any claimant.
    /// O(path bytes), with no index or disk read.
    pub fn proposed_journal_file(&self, day: Day) -> PageId {
        let day = JournalDate::from_ordinal(day.0);
        tine_names::proposed_day_file(&self.config.config, &self.journal_format, day)
    }
}
