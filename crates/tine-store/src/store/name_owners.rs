//! Which page a name opens: the view's resolver ([`WholeGraph::resolve`])
//! that feeds the name's real-file claimants and its alias declarers to the
//! one owner rule (`tine_names`). A reader that knows how a planned request
//! changes those inputs (a rename's moved files, a merge's removed source,
//! dropped declarations) patches a [`WholeGraph::name_owners`] answer and
//! asks the same rule, so it cannot disagree with the resolver.
use super::*;
use tine_names::{claims::ClaimLookup, NameRead};

struct CapturedNames<'a>(&'a WholeGraph);

impl WholeGraph {
    /// The file a name opens in this view, if any. A journal link can name
    /// its journal by an ordinary alias. At most two resolver calls and
    /// one indexed kind check, with no document or disk read.
    pub fn page_owner(&self, name: &str, kind: PageKind) -> Option<PageId> {
        let journal = kind == PageKind::Journal;
        if let Some(id) = self.resolve(name, journal).page_owner() {
            return Some(id.clone());
        }
        if !journal || self.journal_format.absent_link_is_journal(name) {
            return None;
        }
        let resolved = self.resolve(name, false);
        let Resolved::Alias { .. } = resolved else {
            return None;
        };
        let id = resolved.page_owner()?;
        let slot = *self.graph.pages.positions.get(id.as_str())?;
        let (entry, _) = self.graph.pages.get(slot)?;
        (entry.kind == PageKind::Journal).then(|| id.clone())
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
        let read = CapturedNames(self);
        NameOwners {
            claimants: tine_names::claimants(&read, &lookup),
            declarers: read.alias_declarers(name, day),
            spellings,
            journals_dir: self.config.config.journals_dir.clone(),
        }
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
        tine_names::resolve_name(
            &CapturedNames(self),
            &self.config.config,
            &self.journal_format,
            name,
            is_journal,
        )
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

impl NameRead for CapturedNames<'_> {
    fn name_bucket(&self, lookup: &ClaimLookup<'_>) -> Vec<PageEntry> {
        self.0.name_claimants(&lookup.name, lookup.kind)
    }

    fn both_name_buckets(&self, name: &str) -> Vec<PageEntry> {
        self.0.all_name_claimants(name)
    }

    fn alias_declarers(&self, name: &str, day: Option<JournalDate>) -> Vec<PageId> {
        self.0
            .graph
            .alias_owner_paths(&tine_names::page_key(name), day)
            .map(|paths| paths.into_iter().map(PageId::from).collect())
            .unwrap_or_default()
    }
}
