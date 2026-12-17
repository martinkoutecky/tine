//! Borrowed publication resolver (`Inventory`), cold listing (`Listing`), and provisional answers.
use super::*;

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

    pub(crate) fn claims(&self) -> &'g Claims {
        self.claims
    }

    fn target(&self, choice: Choice<'g>, day: Option<Day>, asks_journal: bool) -> Target<'g> {
        Target::from_claims_choice(self.claims, choice, day, asks_journal)
    }

    /// Resolve any [`Address`] to a sealed [`Target`].
    #[inline(never)]
    pub fn resolve(&self, address: &Address<'_>) -> Target<'g> {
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
                        self.target(Choice::Absent { proposal }, Some(day), true)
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
                            id: entry.rel_path.is_none().then(|| id.clone()),
                            others: Vec::new(),
                            entry: Some(entry),
                        };
                        self.target(choice, day, entry.kind == PageKind::Journal)
                    }
                    None => {
                        let mut target = self.target(Choice::Unavailable, None, false);
                        target.diagnostic = self
                            .claims
                            .unreadable_reason(id.as_str())
                            .map(str::to_owned);
                        target
                    }
                }
            }
            Origin::Written(text) | Origin::CliHandle(text) => {
                if let Some(date) = self.claims.format().parse_written(key_boundary(text)) {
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
                None => self.target(Choice::Unavailable, None, false),
            },
        }
    }

    fn resolve_day_hit(&self, day: Day, entry: &'g PageEntry) -> Target<'g> {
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
            id: None,
            others,
            entry: Some(entry),
        };
        self.target(choice, Some(day), true)
    }

    pub(crate) fn resolve_lookup(
        &self,
        lookup: &ClaimLookup<'_>,
        name: &str,
        asks_journal: bool,
    ) -> Target<'g> {
        let day = lookup.day.and_then(|ord| Day::from_ordinal(ord).ok());
        if let Some(choice) = self.resolve_physical_choice(lookup) {
            return self.target(choice, day, asks_journal);
        }
        if lookup.kind != Some(PageKind::Journal) || lookup.day.is_some() {
            let key = FoldedKey::fold(name);
            let owners = self
                .claims
                .alias_declarers_raw(key.as_str(), day.map(Day::date));
            if !owners.is_empty() {
                return self.target(Choice::Alias { owners }, day, asks_journal);
            }
        }
        let proposal = propose_for_lookup(self.claims.config(), self.claims.format(), lookup);
        self.target(Choice::Absent { proposal }, day, asks_journal)
    }

    fn resolve_physical_choice(&self, lookup: &ClaimLookup<'_>) -> Option<Choice<'g>> {
        let folded = FoldedKey::fold(&lookup.name);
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
            id: None,
            others,
            entry: Some(winner),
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
    pub fn published(&self, address: PublishedTitle<'_>) -> Target<'g> {
        let title = address.as_str();
        if let Some(id) = self.claims.exact_unique_physical_title(title) {
            return self.resolve(&crate::identity::file(id));
        }
        self.resolve(&crate::identity::written(title))
    }

    /// Presentation metadata for an already resolved [`Target`].
    pub fn presentation(&self, target: &Target<'g>) -> Presentation {
        let title = target
            .opened_title()
            .or_else(|| target.proposal().map(Proposal::name))
            .unwrap_or("")
            .to_owned();
        let kind = target
            .opened_kind()
            .or_else(|| target.proposal().map(Proposal::kind))
            .unwrap_or_else(|| PageKind::from_journal(target.day().is_some()));
        let day = if target.file().is_some() {
            target.opened_day()
        } else {
            target
                .proposal()
                .and_then(Proposal::day)
                .or_else(|| target.day())
        };
        Presentation {
            title,
            kind,
            day,
            existing: target.is_existing() || target.is_alias(),
        }
    }

    fn parse_date_spelling(&self, name: &str) -> Option<JournalDate> {
        name.bytes()
            .any(|b| b.is_ascii_digit())
            .then(|| self.claims.format().parse_stem(name))
            .flatten()
    }

    /// What a `[[name]]` link opens in this captured view: derived from the
    /// single owner resolve (`resolve(&written(name))`), preserving a safe
    /// opening spelling when an absent day's title is masked by another file.
    pub fn link_destination(&self, name: &str) -> LinkDestination {
        let target = self.resolve(&crate::identity::written(name));
        let entry = target.entry().or_else(|| {
            target
                .is_alias()
                .then(|| target.file().and_then(|id| self.entry_for_owner(id)))
                .flatten()
        });
        if let Some(entry) = entry {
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

    fn entry_for_owner(&self, id: &PageId) -> Option<&'g PageEntry> {
        match self.indexed {
            Some(rows) => rows.by_file(id).or_else(|| self.claims.claimant_by_id(id)),
            None => self.claims.claimant_by_id(id),
        }
    }

    /// Construct a sealed inventory [`Row`] for `subject` (without link/tree enrichment).
    pub fn row(&self, subject: Subject<'g>) -> Row<'g> {
        self.build_row(subject, false)
    }

    /// Construct a full inventory [`Row`] with its link redirect and namespace
    /// tree parent candidate computed by the owner.
    pub fn full_row(&self, subject: Subject<'g>) -> Row<'g> {
        self.build_row(subject, true)
    }

    fn build_row(&self, subject: Subject<'g>, enrich: bool) -> Row<'g> {
        let mut row = match subject {
            Subject::Physical(entry) => {
                let choice = if entry.rel_path.is_some() {
                    Choice::Existing {
                        id: None,
                        others: Vec::new(),
                        entry: Some(entry),
                    }
                } else {
                    Choice::Unavailable
                };
                let day = entry.date_key.and_then(|d| Day::from_ordinal(d).ok());
                let j = entry.kind == PageKind::Journal;
                Row::new(entry.name.clone(), self.target(choice, day, j), j, day)
            }
            Subject::ClaimedSpelling { spelling, entry } => {
                let target = self.resolve(&crate::identity::subject(entry));
                let is_journal = target
                    .opened_kind()
                    .map_or(entry.kind == PageKind::Journal, |k| k == PageKind::Journal);
                let day = target
                    .opened_day()
                    .or_else(|| entry.date_key.and_then(|d| Day::from_ordinal(d).ok()));
                Row::new(spelling.to_owned(), target, is_journal, day)
            }
            Subject::DeclaredAlias { spelling, day } => {
                let key = FoldedKey::fold(spelling);
                let owners = self
                    .claims
                    .alias_declarers_raw(key.as_str(), day.map(Day::date));
                let choice = if owners.is_empty() {
                    Choice::Unavailable
                } else {
                    Choice::Alias { owners }
                };
                let target = self.target(choice, day, day.is_some());
                Row::new(spelling.to_owned(), target, day.is_some(), day)
            }
            Subject::Fileless {
                spelling,
                namespace_parent,
            } => {
                let parsed_day = self.parse_date_spelling(spelling).map(Day::from_date);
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
                row.0.link = opening_name.map(|name| LinkDestination {
                    name,
                    is_journal: true,
                });
                row.0.namespace_parent = namespace_parent;
                row
            }
            Subject::ReferencedDay(day) => {
                let name = self.claims.format().title(day.date());
                let target = self.resolve(&crate::identity::persisted_journal(&name));
                Row::new(name, target, true, Some(day))
            }
        };

        if enrich {
            self.apply_link(&mut row.0);
            self.apply_tree_place(&mut row.0);
        }
        row
    }

    fn apply_link(&self, row: &mut ListingRow<'g>) {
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

    fn apply_tree_place(&self, row: &mut ListingRow<'g>) {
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
                    .entry()
                    .filter(|_| resolved.is_existing())
                    .map(|p| LinkDestination {
                        name: p.name.clone(),
                        is_journal: p.kind == PageKind::Journal,
                    })
                    .unwrap_or_else(|| {
                        let day = self.parse_date_spelling(prefix);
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

    fn resolve_page_or_journal(&self, name: &str) -> Target<'g> {
        let target = self.resolve(&crate::identity::persisted_page(name));
        if target.is_absent() {
            self.resolve(&crate::identity::persisted_journal(name))
        } else {
            target
        }
    }

    /// Resolve a typed write/read operation to a sealed [`Destination`] or
    /// typed [`Refusal`].
    pub fn destination(&self, op: &Operation<'_>) -> Result<Destination, Refusal> {
        match *op {
            Operation::GeneratedGuide { title } => {
                let target = self.resolve(&crate::identity::generated_guide(title));
                Ok(if target.is_existing() {
                    self.target_to_destination(target)
                } else {
                    Destination(Selection::Proposed(propose(
                        self.claims.config(),
                        self.claims.format(),
                        ProposalOp::Guide(title),
                    )))
                })
            }
            Operation::GeneratedPdf { name } => {
                Ok(self.target_to_destination(self.resolve(&crate::identity::generated_pdf(name))))
            }
            Operation::Rescue { name, format } => {
                if let Some(id) = self
                    .resolve(&crate::identity::persisted_page(name))
                    .claimant()
                {
                    return Err(Refusal::AlreadyExists(id.clone()));
                }
                Ok(Destination(Selection::Proposed(propose(
                    self.claims.config(),
                    self.claims.format(),
                    ProposalOp::Rescue { name, format },
                ))))
            }
            Operation::RenameSource {
                name,
                expected_path,
            } => {
                let ids = self.resolve_page_or_journal(name).all_claimants();
                validate_rewrite_claimants(&ids, expected_path)?;
                Ok(Destination(match ids.into_iter().next() {
                    Some(id) => Selection::Existing { id },
                    None => Selection::AbsentNoop,
                }))
            }
            Operation::CliWrite { name } => {
                let target = self.resolve_page_or_journal(name);
                if target.is_absent() {
                    return Err(Refusal::NotFound);
                }
                self.single_owner_destination(target)
            }
            Operation::CliRead { name } => {
                let target = self.resolve_page_or_journal(name);
                if target.is_existing() {
                    Ok(self.target_to_destination(target))
                } else if target.is_alias() {
                    let owners = target.alias_owners();
                    if owners.len() > 1 {
                        return Err(Refusal::AmbiguousAliases(owners.to_vec()));
                    }
                    Ok(self.target_to_destination(target))
                } else {
                    Err(Refusal::NotFound)
                }
            }
            Operation::CliJournalWrite { day } => {
                self.single_owner_destination(self.resolve(&crate::identity::day(day)))
            }
            Operation::PersistedPage { name } => Ok(
                self.target_to_destination(self.resolve(&crate::identity::persisted_page(name)))
            ),
            Operation::PersistedJournal { name } => {
                Ok(self
                    .target_to_destination(self.resolve(&crate::identity::persisted_journal(name))))
            }
        }
    }

    /// Confirmed named deletion decision.
    pub fn deletion(&self, op: &Deletion<'_>) -> Result<Destination, Refusal> {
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
        validate_rewrite_claimants(&ids, existing_path)?;
        match ids.into_iter().next() {
            Some(id) if expected_path.is_none() => Err(Refusal::StaleExpectedPath {
                expected: None,
                actual: Some(id),
            }),
            Some(id) => Ok(Destination(Selection::Existing { id })),
            None => Ok(Destination(Selection::AbsentNoop)),
        }
    }

    fn single_owner_destination(&self, target: Target<'g>) -> Result<Destination, Refusal> {
        if target.is_existing() && !target.alternates().is_empty() {
            return Err(Refusal::AmbiguousClaimants(target.all_claimants()));
        }
        if target.is_alias() && target.alias_owners().len() > 1 {
            return Err(Refusal::AmbiguousAliases(target.alias_owners().to_vec()));
        }
        Ok(self.target_to_destination(target))
    }

    fn target_to_destination(&self, target: Target<'g>) -> Destination {
        match target.choice {
            Choice::Existing { id, entry, .. } => Destination(Selection::Existing {
                id: id
                    .or_else(|| entry.and_then(|e| e.rel_path.clone()))
                    .expect("existing id"),
            }),
            Choice::Alias { owners } => Destination(Selection::Alias { owners }),
            Choice::Absent { proposal } => Destination(Selection::Proposed(proposal)),
            Choice::Unavailable => Destination(Selection::AbsentNoop),
        }
    }
}

fn validate_rewrite_claimants(ids: &[PageId], expected_path: Option<&str>) -> Result<(), Refusal> {
    if ids.len() > 1 {
        return Err(Refusal::AmbiguousClaimants(ids.to_vec()));
    }
    if let (Some(expected), Some(actual)) = (expected_path, ids.first()) {
        if expected != actual.as_str() {
            return Err(Refusal::StaleExpectedPath {
                expected: Some(PageId::from(expected)),
                actual: Some(actual.clone()),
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
    asks_journal: bool,
    inconclusive: bool,
}

impl Provisional {
    /// Physical file discovered for the request, if any.
    pub fn file(&self) -> Option<&PageId> {
        self.file.as_ref()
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
        #[cfg(feature = "test-faults")]
        if matches!(request.0, Origin::Written(_)) {
            tine_base::cost_counters::written_name_request();
        }
        if let Origin::File(id) = request.0 {
            return Provisional {
                file: Some(id.clone()),
                asks_journal: false,
                inconclusive: false,
            };
        }
        let (lookup, asks_journal) = match request.0 {
            Origin::Day(day) => (day_lookup(self.format, Some(day.date())).unwrap(), true),
            _ => match named_lookup(self.format, request) {
                Some((lookup, _, asks_journal)) => (lookup, asks_journal),
                None => {
                    return Provisional {
                        file: None,
                        asks_journal: false,
                        inconclusive: true,
                    }
                }
            },
        };
        for _attempt in 0..2 {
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
            if before.journals_dir != after.journals_dir
                || before.journal_file_name_format != after.journal_file_name_format
                || before.journal_page_title_format != after.journal_page_title_format
            {
                continue;
            }
            let file = rank_owner(&after.journals_dir, &entries, &[]).cloned();
            return Provisional {
                file,
                asks_journal,
                inconclusive: false,
            };
        }
        Provisional {
            file: None,
            asks_journal,
            inconclusive: true,
        }
    }
}
