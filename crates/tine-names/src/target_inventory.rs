//! Borrowed publication resolver (`Inventory`), cold listing (`Listing`), and provisional answers.
use super::*;
use std::collections::{BTreeMap, HashSet};

/// Borrowed resolver over one captured publication's [`Claims`].
#[derive(Clone, Copy)]
pub struct Inventory<'g> {
    claims: &'g Claims,
    indexed: Option<&'g dyn IndexedEntries>,
}

impl<'g> Inventory<'g> {
    /// Create an inventory view over captured [`Claims`].
    pub fn new(claims: &'g Claims) -> Self {
        Self {
            claims,
            indexed: None,
        }
    }

    /// Create an inventory view with direct physical entry lookups (for `Day`
    /// and `File` addresses backed by parsed pages).
    pub fn with_indexed(claims: &'g Claims, indexed: &'g dyn IndexedEntries) -> Self {
        Self {
            claims,
            indexed: Some(indexed),
        }
    }

    /// Resolve any [`Address`] to a sealed [`Target`].
    #[inline(never)]
    pub fn resolve(&self, address: &Address<'_>) -> Target {
        #[cfg(feature = "test-faults")]
        if matches!(address.0, Origin::Written(_)) {
            tine_base::cost_counters::written_name_request();
        }
        match address.0 {
            Origin::Day(day) => {
                #[cfg(feature = "test-faults")]
                tine_base::cost_counters::name_index_read();
                let entry = match self.indexed {
                    Some(rows) => rows.by_day(day).filter(|row| row.rel_path.is_some()),
                    None => self
                        .claims
                        .physical
                        .day_winner_in_bucket(&self.claims.format.title(day.date()), day),
                };
                match entry {
                    Some(entry) => self.resolve_day_hit(day, entry),
                    None => {
                        let proposal = propose_day(self.claims.config(), self.claims.format(), day);
                        Target::of(Choice::Absent { proposal }, Some(day), true)
                    }
                }
            }
            Origin::File(id) => {
                #[cfg(feature = "test-faults")]
                tine_base::cost_counters::name_index_read();
                let entry = match self.indexed {
                    Some(rows) => rows.by_file(id),
                    None => self.claims.claimant_by_id(id),
                };
                match entry {
                    Some(entry) => {
                        let day = entry.date_key.and_then(|d| Day::from_ordinal(d).ok());
                        let choice = Choice::Existing {
                            id: entry.rel_path.clone().unwrap_or_else(|| id.clone()),
                            others: Vec::new(),
                        };
                        Target::of(choice, day, entry.kind == PageKind::Journal)
                    }
                    None => {
                        let mut target = Target::of(Choice::Unavailable, None, false);
                        target.diagnostic = self
                            .claims
                            .unreadable_reason(id.as_str())
                            .map(str::to_owned);
                        target
                    }
                }
            }
            Origin::Written(text) | Origin::CliHandle(text) => {
                if let Some(date) = self.claims.format().parse_written(text) {
                    let day = Day::from_date(date);
                    if let Some(entry) = self
                        .indexed
                        .and_then(|rows| rows.by_day(day))
                        .filter(|row| row.rel_path.is_some())
                    {
                        return self.resolve_day_hit(day, entry);
                    }
                    let lookup = day_lookup(self.claims.format(), Some(date)).unwrap();
                    return self.resolve_lookup(&lookup, text, true);
                }
                let lookup = ClaimLookup {
                    name: text.trim().into(),
                    kind: None,
                    day: None,
                };
                self.resolve_lookup(&lookup, text, false)
            }
            _ => match named_lookup(self.claims.format(), address) {
                Some((lookup, name, asks_journal)) => {
                    self.resolve_lookup(&lookup, name, asks_journal)
                }
                None => Target::of(Choice::Unavailable, None, false),
            },
        }
    }

    fn resolve_day_hit(&self, day: Day, entry: &'g PageEntry) -> Target {
        let id = entry.rel_path.as_ref().expect("day entry has path");
        let bucket = self
            .claims
            .physical
            .bucket_raw(&entry.name, PageKind::Journal);
        let others = if bucket.len() <= 1 {
            Vec::new()
        } else {
            bucket
                .iter()
                .filter(|e| e.date_key == Some(day.ordinal()))
                .filter_map(|e| e.rel_path.as_ref().filter(|o| *o != id).cloned())
                .collect()
        };
        let choice = Choice::Existing {
            id: id.clone(),
            others,
        };
        Target::of(choice, Some(day), true)
    }

    pub(crate) fn resolve_lookup(
        &self,
        lookup: &ClaimLookup<'_>,
        name: &str,
        asks_journal: bool,
    ) -> Target {
        let day = lookup.day.and_then(|ord| Day::from_ordinal(ord).ok());
        if let Some(choice) = self.resolve_physical_choice(lookup) {
            return Target::of(choice, day, asks_journal);
        }
        if lookup.kind != Some(PageKind::Journal) || lookup.day.is_some() {
            let key = FoldedKey::new(name);
            let owners = self
                .claims
                .alias_declarers_raw(key.as_str(), day.map(Day::date));
            if !owners.is_empty() {
                return Target::of(Choice::Alias { owners }, day, asks_journal);
            }
        }
        let proposal = propose_for_lookup(self.claims.config(), self.claims.format(), lookup);
        Target::of(Choice::Absent { proposal }, day, asks_journal)
    }

    fn resolve_physical_choice(&self, lookup: &ClaimLookup<'_>) -> Option<Choice> {
        let folded = FoldedKey::new(&lookup.name);
        let key = folded.as_str();
        let dir = &self.claims.config.journals_dir;
        let phys = &self.claims.physical;
        let (first, second): (&'g [PageEntry], &'g [PageEntry]) = match lookup.kind {
            Some(kind) => {
                let typed = phys.bucket_by_key(key, kind);
                if !typed.iter().any(|e| lookup.holds(e)) {
                    return None;
                }
                let opp = PageKind::from_journal(kind != PageKind::Journal);
                let other = if lookup.day.is_none() {
                    phys.bucket_by_key(key, opp)
                } else {
                    &[]
                };
                (typed, other)
            }
            None => (
                phys.bucket_by_key(key, PageKind::Page),
                phys.bucket_by_key(key, PageKind::Journal),
            ),
        };
        let winner = [first, second]
            .into_iter()
            .filter_map(|b| b.iter().find(|e| lookup.holds(e)))
            .min_by(|a, b| compare_page_claimants(dir, a, b))?;
        let winner_id = winner.rel_path.as_ref()?;
        let others = if first.len() + second.len() <= 1 {
            Vec::new()
        } else {
            let mut rest: Vec<&PageEntry> = Vec::new();
            for e in first.iter().chain(second) {
                if lookup.holds(e) && e.rel_path.as_ref().is_some_and(|id| id != winner_id) {
                    let mut pos = rest.len();
                    while pos > 0 && compare_page_claimants(dir, e, rest[pos - 1]).is_lt() {
                        pos -= 1;
                    }
                    rest.insert(pos, e);
                }
            }
            rest.into_iter()
                .filter_map(|e| e.rel_path.clone())
                .collect()
        };
        Some(Choice::Existing {
            id: winner_id.clone(),
            others,
        })
    }

    /// Check whether `proposal` is vacant in the captured graph (neither a
    /// parsed/claimed page nor an unreadable file occupies its exact path).
    pub fn is_vacant(&self, proposal: &Proposal) -> bool {
        let path = proposal.path();
        self.entry_for_owner(path).is_none()
            && self.claims.unreadable_reason(path.as_str()).is_none()
    }

    /// Proposed path for `day` if the day has no claimant and (for lossy
    /// filename formats) the exact proposed path is vacant.
    pub fn vacant_journal_proposal(&self, day: Day) -> Option<Proposal> {
        let target = self.resolve(&crate::identity::day(day));
        let proposal = target.proposal()?.clone();
        let stem = std::path::Path::new(proposal.path().as_str())
            .file_stem()?
            .to_str()?;
        let parsed = self
            .claims
            .format()
            .parse_stem(stem)
            .map(|d| d.ordinal_key());
        if parsed == Some(day.ordinal()) || self.is_vacant(&proposal) {
            Some(proposal)
        } else {
            None
        }
    }

    /// Published link target: if exactly one physical claimant has an exact
    /// literal title match across both kinds, select that physical file;
    /// otherwise fall back to written resolution. Never used to choose a write.
    pub fn published(&self, address: PublishedTitle<'_>) -> Target {
        let title = address.as_str();
        if let Some(id) = self.claims.exact_unique_physical_title(title) {
            return self.resolve(&crate::identity::file(id));
        }
        self.resolve(&crate::identity::written(title))
    }

    /// What a `[[name]]` link opens in this captured view: derived from the
    /// single owner resolve (`resolve(&written(name))`), preserving a safe
    /// opening spelling when an absent day's title is masked by another file.
    pub fn link_destination(&self, name: &str) -> LinkDestination {
        let target = self.resolve(&crate::identity::written(name));
        if let Some(entry) = self.opened_entry(&target) {
            return LinkDestination {
                name: entry.name.clone(),
                is_journal: entry.kind == PageKind::Journal,
            };
        }
        if let Some(p) = target.proposal().filter(|p| p.kind() == PageKind::Journal) {
            let masked = self
                .claims
                .opening_real_entry(page_key(p.name()).as_str())
                .is_some();
            return LinkDestination {
                name: if masked { name } else { p.name() }.to_owned(),
                is_journal: true,
            };
        }
        LinkDestination {
            name: name.to_owned(),
            is_journal: false,
        }
    }

    /// Look up the indexed physical [`PageEntry`] for `target`'s opened file on demand.
    pub fn opened_entry(&self, target: &Target) -> Option<&'g PageEntry> {
        target.file().and_then(|id| self.entry_for_owner(id))
    }

    fn entry_for_owner(&self, id: &PageId) -> Option<&'g PageEntry> {
        match self.indexed {
            Some(rows) => rows.by_file(id).or_else(|| self.claims.claimant_by_id(id)),
            None => self.claims.claimant_by_id(id),
        }
    }

    /// Construct a sealed inventory [`Row`] for `subject` (without link/tree enrichment).
    pub fn row(&self, subject: Subject<'g>) -> Row {
        self.build_row(subject, false)
    }

    /// Construct a full inventory [`Row`] with its link redirect and namespace
    /// tree parent candidate computed by the owner.
    pub fn full_row(&self, subject: Subject<'g>) -> Row {
        self.build_row(subject, true)
    }

    fn build_row(&self, subject: Subject<'g>, enrich: bool) -> Row {
        let fmt = self.claims.format();
        let mut row = match subject {
            Subject::Physical(entry) => {
                let choice = match entry.rel_path.as_ref() {
                    Some(id) => Choice::Existing {
                        id: id.clone(),
                        others: Vec::new(),
                    },
                    None => Choice::Unavailable,
                };
                let day = entry.date_key.and_then(|d| Day::from_ordinal(d).ok());
                let j = entry.kind == PageKind::Journal;
                Row::new(entry.name.clone(), Target::of(choice, day, j), j, day)
            }
            Subject::FileEntry(entry) => {
                let day = entry.date_key.and_then(|d| Day::from_ordinal(d).ok());
                let target = self.resolve(&crate::identity::subject(entry));
                Row::new(
                    entry.name.clone(),
                    target,
                    entry.kind == PageKind::Journal,
                    day,
                )
            }
            Subject::ClaimedSpelling { spelling, entry } => {
                let target = self.resolve(&crate::identity::subject(entry));
                let opened = target
                    .claimant()
                    .and_then(|id| self.entry_for_owner(id))
                    .unwrap_or(entry);
                let is_journal = opened.kind == PageKind::Journal;
                let day = opened
                    .date_key
                    .or(entry.date_key)
                    .and_then(|d| Day::from_ordinal(d).ok());
                Row::new(spelling.to_owned(), target, is_journal, day)
            }
            Subject::Named(name) => {
                let day = fmt.parse_written(name).map(Day::from_date);
                let addr = if day.is_some() {
                    crate::identity::persisted_journal(name)
                } else {
                    crate::identity::persisted_page(name)
                };
                Row::new(name.to_owned(), self.resolve(&addr), day.is_some(), day)
            }
            Subject::DeclaredAlias { spelling, day } => {
                let key = FoldedKey::new(spelling);
                let resolved_day = day
                    .or_else(|| {
                        self.claims
                            .aliases
                            .date(key.as_str())
                            .and_then(|ord| Day::from_ordinal(ord).ok())
                    })
                    .or_else(|| fmt.parse_written(spelling).map(Day::from_date));
                let display = resolved_day.map_or_else(
                    || spelling.to_owned(),
                    |d| self.claims.format().title(d.date()),
                );
                let lookup_key = if resolved_day.is_some() {
                    FoldedKey::new(&display)
                } else {
                    key
                };
                let owners = self
                    .claims
                    .alias_declarers_raw(lookup_key.as_str(), resolved_day.map(Day::date));
                let choice = if owners.is_empty() {
                    Choice::Unavailable
                } else {
                    Choice::Alias { owners }
                };
                let target = Target::of(choice, resolved_day, resolved_day.is_some());
                Row::new(display, target, resolved_day.is_some(), resolved_day)
            }
            Subject::Fileless {
                spelling,
                namespace_parent,
            } => {
                let parsed_day = fmt.parse_written(spelling).map(Day::from_date);
                let (display_name, opening_name) = match parsed_day {
                    Some(d) => {
                        let title = self.claims.format().title(d.date());
                        let title_key = page_key(&title);
                        let masked = self
                            .claims
                            .opening_real_entry(title_key.as_str())
                            .is_some_and(|e| e.kind != PageKind::Journal);
                        (title, masked.then(|| spelling.to_owned()))
                    }
                    None => (spelling.to_owned(), None),
                };
                let resolve_name = opening_name.as_deref().unwrap_or(&display_name);
                let addr = if parsed_day.is_some() {
                    crate::identity::persisted_journal(resolve_name)
                } else {
                    crate::identity::persisted_page(resolve_name)
                };
                let target = self.resolve(&addr);
                let mut row = Row::new(display_name, target, parsed_day.is_some(), parsed_day);
                row.link = opening_name.map(|name| LinkDestination {
                    name,
                    is_journal: true,
                });
                row.namespace_parent = namespace_parent;
                row
            }
            Subject::ReferencedDay(day) => {
                let name = self.claims.format().title(day.date());
                let target = self.resolve(&crate::identity::persisted_journal(&name));
                Row::new(name, target, true, Some(day))
            }
        };

        if enrich && !row.target.is_unavailable() {
            self.apply_link(&mut row);
            self.apply_tree_place(&mut row);
        }
        row
    }

    fn apply_link(&self, row: &mut Row) {
        if row.target.is_existing() && !row.name.bytes().any(|b| b.is_ascii_digit()) {
            return;
        }
        let alias = row
            .target
            .is_alias()
            .then(|| {
                row.target
                    .file()
                    .and_then(|id| self.entry_for_owner(id))
                    .map(|e| LinkDestination {
                        name: e.name.clone(),
                        is_journal: e.kind == PageKind::Journal,
                    })
            })
            .flatten();
        let link = row
            .link
            .take()
            .or(alias)
            .unwrap_or_else(|| self.link_destination(&row.name));
        if link.is_journal != row.is_journal || link.name != row.name {
            row.link = Some(link);
        }
    }

    fn apply_tree_place(&self, row: &mut Row) {
        let own = page_key(&row.name);
        let mut prefixes = ancestors(&row.name)
            .map(|p| (p, page_key(p)))
            .filter(|(_, k)| !k.is_empty())
            .peekable();
        row.namespace_day = row.is_journal && prefixes.peek().is_some();
        row.parent = prefixes
            .filter(|(_, k)| *k != own)
            .last()
            .and_then(|(prefix, _)| {
                let resolved = self.resolve(&crate::identity::written(prefix));
                let target = resolved
                    .claimant()
                    .and_then(|id| self.entry_for_owner(id))
                    .map(|p| LinkDestination {
                        name: p.name.clone(),
                        is_journal: p.kind == PageKind::Journal,
                    })
                    .unwrap_or_else(|| {
                        let day = self.claims.format().parse_written(prefix);
                        LinkDestination {
                            name: day.map_or_else(
                                || prefix.to_owned(),
                                |d| self.claims.format().title(d),
                            ),
                            is_journal: day.is_some(),
                        }
                    });
                let tkey = page_key(&target.name);
                let itself = target.is_journal == row.is_journal && tkey == own;
                (!itself && tkey.as_str().split('/').count() < own.as_str().split('/').count())
                    .then_some(target)
            });
    }

    fn resolve_page_or_journal(&self, name: &str) -> Target {
        let target = self.resolve(&crate::identity::persisted_page(name));
        if target.is_absent() {
            self.resolve(&crate::identity::persisted_journal(name))
        } else {
            target
        }
    }

    /// Resolve a typed write/read operation to a sealed [`Target`] or typed [`Refusal`].
    pub fn destination(&self, op: &Operation<'_>) -> Result<Target, Refusal> {
        match *op {
            Operation::GeneratedGuide { title } => {
                let target = self.resolve(&crate::identity::generated_guide(title));
                Ok(if target.is_existing() {
                    target
                } else {
                    let proposal = propose(
                        self.claims.config(),
                        self.claims.format(),
                        ProposalOp::Guide(title),
                    );
                    Target::of(Choice::Absent { proposal }, None, false)
                })
            }
            Operation::Rescue { name, format } => {
                if let Some(id) = self
                    .resolve(&crate::identity::persisted_page(name))
                    .claimant()
                {
                    return Err(Refusal::AlreadyExists(id.clone()));
                }
                let proposal = propose(
                    self.claims.config(),
                    self.claims.format(),
                    ProposalOp::Rescue { name, format },
                );
                Ok(Target::of(Choice::Absent { proposal }, None, false))
            }
            Operation::RenameSource {
                name,
                expected_path,
            } => {
                let target = self.resolve_page_or_journal(name);
                validate_claimants(&target.all_claimants(), expected_path)?;
                Ok(if target.is_existing() {
                    target
                } else {
                    Target::of(Choice::Unavailable, None, false)
                })
            }
            Operation::CliWrite { name } => {
                let target = self.resolve_page_or_journal(name);
                if target.is_absent() {
                    return Err(Refusal::NotFound);
                }
                self.single_owner_target(target)
            }
            Operation::CliWriteOrCreate { name } => {
                self.single_owner_target(self.resolve(&crate::identity::persisted_page(name)))
            }
            Operation::CliRead { name } => {
                let target = self.resolve_page_or_journal(name);
                if target.is_existing() {
                    Ok(target)
                } else if target.is_alias() {
                    let owners = target.alias_owners();
                    if owners.len() > 1 {
                        return Err(Refusal::AmbiguousAliases(owners.to_vec()));
                    }
                    Ok(target)
                } else {
                    Err(Refusal::NotFound)
                }
            }
            Operation::CliJournalWrite { day } => {
                self.single_owner_target(self.resolve(&crate::identity::day(day)))
            }
        }
    }

    /// Confirmed named deletion decision.
    pub fn deletion(&self, op: &Deletion<'_>) -> Result<Target, Refusal> {
        let (address, expected_path) = match *op {
            Deletion::ConfirmedPage {
                name,
                expected_path,
            } => (crate::identity::persisted_page(name), expected_path),
            Deletion::ConfirmedJournal {
                name,
                expected_path,
            } => (crate::identity::persisted_journal(name), expected_path),
        };
        let target = self.resolve(&address);
        let expected_path = expected_path.filter(|path| !path.trim().is_empty());
        let existing_path = expected_path.filter(|_| target.is_existing());
        let ids = target.all_claimants();
        validate_claimants(&ids, existing_path)?;
        match ids.into_iter().next() {
            Some(id) if expected_path.is_none() => Err(Refusal::StaleExpectedPath {
                expected: None,
                actual: Some(id),
            }),
            Some(_) => Ok(target),
            None => Ok(Target::of(Choice::Unavailable, None, false)),
        }
    }

    fn single_owner_target(&self, target: Target) -> Result<Target, Refusal> {
        if target.is_existing() && !target.alternates().is_empty() {
            return Err(Refusal::AmbiguousClaimants(target.all_claimants()));
        }
        if target.is_alias() && target.alias_owners().len() > 1 {
            return Err(Refusal::AmbiguousAliases(target.alias_owners().to_vec()));
        }
        Ok(target)
    }

    fn has_opening_journal(&self, key: &str) -> bool {
        self.claims
            .opening_real_entry(key)
            .is_some_and(|e| e.kind == PageKind::Journal)
    }

    /// Sort inventory rows by folded page key, breaking ties by display name.
    pub fn sort_rows(entries: &mut [Row]) {
        #[cfg(feature = "test-faults")]
        tine_base::cost_counters::inventory_sort();
        entries.sort_by_cached_key(|e| (page_key(&e.name).into_string(), e.name.clone()));
    }

    /// One row per distinct spelling of `page`'s claimant bucket.
    pub fn claimed_rows(&self, page: &PageEntry, full: bool) -> Vec<Row> {
        let target = self.resolve(&subject(page));
        let Some(winner_id) = target.claimant() else {
            return Vec::new();
        };
        let mut names = Vec::new();
        for id in std::iter::once(winner_id).chain(target.alternates()) {
            if let Some(c) = self.claims.claimant_by_id(id) {
                if !names.contains(&c.name) {
                    names.push(c.name.clone());
                }
            }
        }
        if names.is_empty() {
            names.push(page.name.clone());
        }
        names
            .into_iter()
            .filter_map(|spelling| {
                let row = self.build_row(
                    Subject::ClaimedSpelling {
                        spelling: &spelling,
                        entry: page,
                    },
                    full,
                );
                row.target.is_existing().then_some(row)
            })
            .collect()
    }

    fn claimed_rows_if_new(
        &self,
        visited: &mut HashSet<String>,
        page: &PageEntry,
        full: bool,
    ) -> Vec<Row> {
        match self.resolve(&subject(page)).claimant() {
            Some(id) if visited.insert(id.as_str().to_owned()) => self.claimed_rows(page, full),
            _ => Vec::new(),
        }
    }

    /// File-claimed rows whose page key equals `key` or lies under `key/`.
    pub fn files_at_or_under<'a>(
        &self,
        pages: impl IntoIterator<Item = &'a PageEntry>,
        key: &str,
    ) -> Vec<Row> {
        let prefix = format!("{key}/");
        let (mut entries, mut visited) = (Vec::new(), HashSet::new());
        for page in pages {
            let k = page_key(&page.name);
            if k.as_str() == key
                || (k.as_str().starts_with(&prefix) && crate::is_namespace_name(&page.name))
            {
                entries.extend(self.claimed_rows_if_new(&mut visited, page, false));
            }
        }
        Self::sort_rows(&mut entries);
        entries
    }

    /// Assemble the complete sorted `All` inventory from physical pages,
    /// declared aliases, reference spellings, and fileless names.
    pub fn all_rows<'a>(
        &self,
        pages: impl IntoIterator<Item = &'a PageEntry>,
        aliases: impl IntoIterator<Item = String>,
        ref_spelling: impl Fn(&str) -> Option<&'a str>,
        fileless: impl IntoIterator<Item = (String, bool)>,
    ) -> Vec<Row> {
        let (mut entries, mut visited, mut page_claimed) =
            (Vec::new(), HashSet::new(), HashSet::new());
        for page in pages {
            for entry in self.claimed_rows_if_new(&mut visited, page, true) {
                if !entry.is_journal {
                    page_claimed.insert(page_key(&entry.name).into_string());
                }
                entries.push(entry);
            }
        }
        let (mut seen_aliases, mut alias_entries) = (HashSet::new(), BTreeMap::new());
        for alias in aliases {
            let key = page_key(&alias).into_string();
            if page_claimed.contains(&key) || !seen_aliases.insert(key.clone()) {
                continue;
            }
            let spelling = ref_spelling(&key).unwrap_or(&alias);
            let mut row = self.full_row(Subject::DeclaredAlias {
                spelling,
                day: None,
            });
            if !row.target.is_alias() {
                continue;
            }
            let canonical_key = page_key(&row.name).into_string();
            if row.day.is_some() && self.has_opening_journal(&canonical_key) {
                continue;
            }
            // A date-shaped alias keeps its canonical day title rather than reference spelling.
            if row.day.is_some() && spelling != alias {
                row = self.full_row(Subject::DeclaredAlias {
                    spelling: &alias,
                    day: None,
                });
                if !row.target.is_alias() {
                    continue;
                }
            }
            alias_entries.entry(canonical_key).or_insert(row);
        }
        entries.extend(alias_entries.into_values());
        for (spelling, namespace_parent) in fileless {
            entries.push(self.full_row(Subject::Fileless {
                spelling: &spelling,
                namespace_parent,
            }));
        }
        Self::sort_rows(&mut entries);
        #[cfg(feature = "test-faults")]
        tine_base::cost_counters::name_inventory_entries(entries.len());
        entries
    }

    /// Build one alias, reference-only, or namespace-parent `All` row for `key`.
    pub fn all_row_for_key<'a>(
        &self,
        key: &str,
        day: Option<Day>,
        ref_spelling: Option<&'a str>,
        namespace_seed: impl FnOnce() -> Option<&'a str>,
        fileless_for_day: impl Fn(Day) -> Option<(String, bool)>,
    ) -> Option<Row> {
        let claimed = self.resolve(&persisted_page(key)).is_existing()
            || self.resolve(&persisted_journal(key)).is_existing();
        if day.is_none() && claimed || day.is_some() && self.has_opening_journal(key) {
            return None;
        }
        let alias = self.full_row(Subject::DeclaredAlias {
            spelling: ref_spelling.unwrap_or(key),
            day,
        });
        if alias.target.is_alias() {
            return (page_key(&alias.name).as_str() == key).then_some(alias);
        }
        let fileless_day = |day: Day| {
            let (spelling, namespace_parent) = fileless_for_day(day)?;
            let row = self.full_row(Subject::Fileless {
                spelling: &spelling,
                namespace_parent,
            });
            (page_key(&row.name).as_str() == key).then_some(row)
        };
        if let Some(day) = day {
            return fileless_day(day);
        }
        let (spelling, namespace_parent) = match ref_spelling {
            Some(spelling) => (spelling, false),
            None => (namespace_seed()?, true),
        };
        let row = self.full_row(Subject::Fileless {
            spelling,
            namespace_parent,
        });
        match row.day {
            Some(d) if !namespace_parent => (page_key(&row.name).as_str() == key)
                .then(|| fileless_day(d))
                .flatten(),
            Some(_) => None,
            None => Some(row),
        }
    }
}

/// Validate physical claimants against uniqueness and an optional expected path.
/// Matches develop's `validate_target`: refuses duplicate files and refuses a
/// non-blank expected path when absent or pointing elsewhere.
pub fn validate_claimants(ids: &[PageId], expected_path: Option<&str>) -> Result<(), Refusal> {
    if ids.len() > 1 {
        return Err(Refusal::AmbiguousClaimants(ids.to_vec()));
    }
    if let Some(expected) = expected_path.filter(|path| !path.trim().is_empty()) {
        if ids.first().is_none_or(|id| id.as_str() != expected) {
            return Err(Refusal::StaleExpectedPath {
                expected: Some(PageId::from(expected)),
                actual: ids.first().cloned(),
            });
        }
    }
    Ok(())
}

/// Provisional answer returned by [`Listing::probe`] during cold startup or
/// after a failed initial parse. Cannot answer alias absence or authorize creation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Provisional {
    file: Option<PageId>,
    day: Option<Day>,
    asks_journal: bool,
    inconclusive: bool,
}

impl Provisional {
    /// Physical file discovered for the request, if any.
    pub fn file(&self) -> Option<&PageId> {
        self.file.as_ref()
    }

    /// The journal day the request names, if any.
    pub fn day(&self) -> Option<Day> {
        self.day
    }

    /// Whether the request asks a journal.
    pub fn asks_journal(&self) -> bool {
        self.asks_journal
    }

    /// Whether config shifted across discovery so the probe could not settle
    /// coherently (caller should retry or wait for Ready).
    pub fn is_inconclusive(&self) -> bool {
        self.inconclusive
    }
}

/// Cold discovery listing resolver (replaces `Inventory::Listing`, `opening_file`,
/// `Store::page_named_from_files`, and `link_target_may_exist`).
pub struct Listing<'g> {
    format: &'g JournalFormat,
    config: &'g dyn Fn() -> Arc<Config>,
    discover: &'g dyn Fn(&str, PageKind) -> Vec<PageEntry>,
}

impl<'g> Listing<'g> {
    /// Construct a listing probe over live discovery callbacks.
    pub fn new(
        format: &'g JournalFormat,
        config: &'g dyn Fn() -> Arc<Config>,
        discover: &'g dyn Fn(&str, PageKind) -> Vec<PageEntry>,
    ) -> Self {
        Self {
            format,
            config,
            discover,
        }
    }

    /// Probe cold physical discoveries using the exact same claimant order as
    /// [`Inventory::resolve`], verifying config coherence across discovery.
    pub fn probe(&self, request: &Address<'_>) -> Provisional {
        let answer = |file, day: Option<i64>, asks_journal, inconclusive| Provisional {
            file,
            day: day.and_then(|key| Day::from_ordinal(key).ok()),
            asks_journal,
            inconclusive,
        };
        #[cfg(feature = "test-faults")]
        if matches!(request.0, Origin::Written(_)) {
            tine_base::cost_counters::written_name_request();
        }
        if let Origin::File(id) = request.0 {
            return answer(Some(id.clone()), None, false, false);
        }
        let (lookup, asks_journal) = match request.0 {
            Origin::Day(day) => (day_lookup(self.format, Some(day.date())).unwrap(), true),
            _ => match named_lookup(self.format, request) {
                Some((lookup, _, asks_journal)) => (lookup, asks_journal),
                None => return answer(None, None, false, true),
            },
        };
        for _ in 0..2 {
            let before = (self.config)();
            let both = || {
                let mut entries = (self.discover)(&lookup.name, PageKind::Page);
                entries.extend((self.discover)(&lookup.name, PageKind::Journal));
                entries.sort_by(|a, b| compare_page_claimants(&before.journals_dir, a, b));
                entries
            };
            let entries = match (lookup.day, lookup.kind) {
                (None, Some(kind)) => {
                    select_claimants_from(&lookup, || (self.discover)(&lookup.name, kind), both)
                }
                _ => select_claimants_from(&lookup, both, Vec::new),
            };
            let after = (self.config)();
            if before.journals_dir == after.journals_dir
                && before.journal_file_name_format == after.journal_file_name_format
                && before.journal_page_title_format == after.journal_page_title_format
            {
                let file = rank_owner(&after.journals_dir, &entries, &[]).cloned();
                return answer(file, lookup.day, asks_journal, false);
            }
        }
        answer(None, None, asks_journal, true)
    }
}

/// The journal day `request` names under `format`, if any, computed from
/// [`named_lookup`] with no filesystem discovery (H9 gate before cold listing).
pub fn requested_day(format: &JournalFormat, request: &Address<'_>) -> Option<Day> {
    match request.0 {
        Origin::Day(day) => Some(day),
        Origin::File(_) => None,
        _ => named_lookup(format, request).and_then(|(l, _, _)| Day::from_ordinal(l.day?).ok()),
    }
}
