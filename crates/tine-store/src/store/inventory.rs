//! Name inventory of a whole-graph view: file-claimed names, aliases and
//! reference-only names, the file-claimed subset a page rename needs, and the
//! members of one alias group. All row construction, link destinations, and
//! namespace tree parents come from `tine_names::Inventory`.
use super::*;
use tine_names::{Day, Subject};

/// Physical names, aliases, and names that occur only in references. Inventory
/// scopes order by page identity key, except descending journal-day windows.
pub type InventoryEntry = tine_names::Row<'static>;

/// Graph inventory entries in the requested scope's order: page keys, or
/// descending days for a bounded journal window.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Inventory(pub Vec<InventoryEntry>);

/// What one publication changed in the `All` inventory when no page file
/// claim changed: the alias and reference-only entries of some page keys.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct InventoryDelta {
    /// Page keys whose alias or reference-only entry changed, ascending.
    pub(crate) keys: Vec<String>,
    /// Their alias or reference-only entries now, in inventory order.
    pub(crate) entries: Inventory,
}

/// Which names a [`WholeGraph::inventory`] lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InventoryScope<'a> {
    /// Active parsed file owners whose identity starts with this prefix.
    ActiveFilesUnder(&'a str),
    /// The file-claimed name of this page in this view, if present.
    File(&'a PageId),
    /// This journal file's row in the view's day index.
    JournalFile(&'a PageId),
    /// Every name: file-claimed names, aliases and reference-only names.
    All,
    /// Physical files in conflicting claim buckets, opening file first.
    ConflictingFiles(Option<&'a [String]>),
    /// Referenced journal dates, including dates without a file, once per day.
    ReferencedJournals,
    /// Only the file-claimed names whose page key is this key, or lies under `key/`.
    FilesAtOrUnder(&'a str),
    /// The other typed members of this name's alias group.
    AliasGroup(&'a str),
    /// The names strictly under `key/` that no file claims.
    FilelessUnder(&'a str),
    /// The alias names this page file declares, as `All` lists each.
    AliasesOf(&'a PageId),
    /// Every journal day a file claims in this view, once per day.
    #[cfg(any(test, feature = "test-faults"))]
    JournalFiles,
    /// At most `limit` file-claimed days strictly before `before` (ordinal cursor), newest first.
    JournalFilesBefore {
        /// Exclusive upper ordinal day cursor (kept separate from validated [`Day`]).
        before: i64,
        /// Maximum returned file-claimed days.
        limit: usize,
    },
}

impl WholeGraph {
    /// Names and file claimants in this view.
    pub fn inventory(&self, scope: InventoryScope<'_>) -> Arc<Inventory> {
        let inv = self.names();
        match scope {
            InventoryScope::ActiveFilesUnder(prefix) => {
                let prefix = prefix.strip_suffix('/').map_or_else(
                    || tine_names::page_key(prefix).into_string(),
                    |parent| format!("{}/", tine_names::page_key(parent)),
                );
                let owners = self.graph.real_page_owners();
                Arc::new(Inventory(
                    owners
                        .under(&prefix)
                        .filter(|entry| entry.rel_path.is_some())
                        .map(|entry| inv.row(Subject::Physical(entry)).into_owned())
                        .collect(),
                ))
            }
            InventoryScope::JournalFilesBefore { before, limit } => Arc::new(Inventory(
                self.list
                    .journal_days_before(before)
                    .filter_map(|page| {
                        let day = page.date_key.and_then(|d| Day::from_ordinal(d).ok())?;
                        self._snapshot
                            .names
                            .journal_feed_active(day)
                            .then(|| self.claimed_entries(page, false).into_iter().next())
                            .flatten()
                            .filter(|entry| entry.is_journal && entry.day == Some(day))
                    })
                    .take(limit)
                    .collect(),
            )),
            InventoryScope::JournalFile(id) => {
                let stem = std::path::Path::new(id.as_str())
                    .file_stem()
                    .and_then(|stem| stem.to_str());
                let entry = stem.and_then(|stem| {
                    let (name, _) = crate::model::journal_stem_name(&self.journal_format, stem);
                    let resolved = inv.resolve(&tine_names::persisted_journal(&name));
                    let entry = resolved
                        .entry()
                        .or_else(|| self._snapshot.names.claimant_by_id(id))?;
                    (entry.kind == PageKind::Journal && resolved.claimant() == Some(id))
                        .then(|| self.claimed_entries(entry, false))?
                        .into_iter()
                        .next()
                });
                Arc::new(Inventory(entry.into_iter().collect()))
            }
            InventoryScope::File(id) => Arc::new(Inventory(
                inv.resolve(&tine_names::file(id))
                    .entry()
                    .map(|entry| inv.row(Subject::FileEntry(entry)).into_owned())
                    .into_iter()
                    .collect(),
            )),
            InventoryScope::All => self.full_inventory(),
            InventoryScope::ConflictingFiles(names) => Arc::new(Inventory(
                self._snapshot
                    .names
                    .conflict_groups(names)
                    .into_iter()
                    .flatten()
                    .filter(|entry| entry.rel_path.is_some())
                    .map(|entry| inv.row(Subject::Physical(&entry)).into_owned())
                    .collect(),
            )),
            InventoryScope::ReferencedJournals => {
                let mut entries: Vec<_> = self
                    .referenced_journal_days()
                    .into_iter()
                    .map(|day| inv.row(Subject::ReferencedDay(day)).into_owned())
                    .collect();
                sort_inventory(&mut entries);
                Arc::new(Inventory(entries))
            }
            InventoryScope::FilesAtOrUnder(key) => {
                Arc::new(Inventory(self.page_files_at_or_under(key)))
            }
            InventoryScope::AliasGroup(name) => Arc::new(Inventory(self.alias_group(name))),
            InventoryScope::FilelessUnder(key) => Arc::new(Inventory(self.fileless_under(key))),
            InventoryScope::AliasesOf(id) => Arc::new(Inventory(
                self.graph
                    .physical_pages
                    .positions
                    .get(id.as_str())
                    .and_then(|&slot| self.graph.physical_pages.get(slot))
                    .map(|(entry, _)| {
                        self.graph
                            .declared_alias_spellings(&entry.path)
                            .iter()
                            .map(|spelling| self.named_entry(spelling))
                            .collect()
                    })
                    .unwrap_or_default(),
            )),
            #[cfg(any(test, feature = "test-faults"))]
            InventoryScope::JournalFiles => {
                let mut entries: Vec<_> = self
                    .list
                    .journal_days()
                    .filter(|page| {
                        page.date_key
                            .and_then(|d| Day::from_ordinal(d).ok())
                            .is_some_and(|day| self._snapshot.names.journal_feed_active(day))
                    })
                    .filter_map(|page| self.claimed_entries(page, false).into_iter().next())
                    .collect();
                sort_inventory(&mut entries);
                Arc::new(Inventory(entries))
            }
        }
    }

    /// The indexed owner for one exact journal day. O(log J + log P), with
    /// no document or disk read.
    pub fn journal_file_id(&self, day: Day) -> Option<&PageId> {
        self.names()
            .resolve(&tine_names::day(day))
            .entry()?
            .rel_path
            .as_ref()
    }

    /// What a `[[name]]` link opens in this view (conformance oracle).
    #[cfg(any(test, feature = "test-faults"))]
    pub fn link_target(&self, name: &str) -> tine_names::LinkDestination {
        self.names().link_destination(name)
    }

    fn full_inventory(&self) -> Arc<Inventory> {
        let inv = self.names();
        let mut entries = Vec::new();
        let mut visited: HashSet<String> = HashSet::new();
        let mut page_claimed_names = HashSet::new();
        let aliases: Vec<_> = self
            .graph
            .page_aliases_with_owners()
            .into_iter()
            .map(|(alias, _, owner)| (tine_names::page_key(&alias).into_string(), alias, owner))
            .collect();
        for page in self.list.iter() {
            for entry in self.claimed_entries_if_new(&mut visited, page, true) {
                if !entry.is_journal {
                    page_claimed_names.insert(tine_names::page_key(&entry.name).into_string());
                }
                entries.push(entry);
            }
        }
        let references = self.graph.referenced_name_table();
        let mut alias_entries: BTreeMap<String, (String, Option<Day>)> = BTreeMap::new();
        for (key, alias, _owner) in aliases {
            if page_claimed_names.contains(&key) {
                continue;
            }
            let day = self
                .graph
                .alias_edges()
                .date(&key)
                .map(JournalDate::from_ordinal)
                .or_else(|| parse_day(&self.journal_format, &alias))
                .map(Day::from_date);
            let display = day.map_or(alias, |d| self.journal_format.title(d.date()));
            let canonical_key = tine_names::page_key(&display).into_string();
            if day.is_some()
                && self
                    .graph
                    .real_page_owners()
                    .opening_entry(&canonical_key)
                    .is_some_and(|entry| entry.kind == PageKind::Journal)
            {
                continue;
            }
            let spelling = if day.is_some() {
                display
            } else {
                references
                    .get(&canonical_key)
                    .map_or(display.as_str(), |r| r.spelling.as_str())
                    .to_owned()
            };
            alias_entries
                .entry(canonical_key)
                .or_insert((spelling, day));
        }
        for (spelling, day) in alias_entries.into_values() {
            let row = inv.full_row(Subject::DeclaredAlias {
                spelling: &spelling,
                day,
            });
            if row.target.is_alias() {
                entries.push(row.into_owned());
            }
        }
        for fileless in self.graph.reference_only_pages() {
            let spelling = fileless.spelling.as_deref().unwrap_or(&fileless.name);
            let row = inv.full_row(Subject::Fileless {
                spelling,
                namespace_parent: fileless.namespace_parent,
            });
            entries.push(row.into_owned());
        }
        sort_inventory(&mut entries);
        #[cfg(feature = "test-faults")]
        tine_base::cost_counters::name_inventory_entries(entries.len());
        Arc::new(Inventory(entries))
    }

    fn page_files_at_or_under(&self, key: &str) -> Vec<InventoryEntry> {
        let prefix = format!("{key}/");
        let mut entries = Vec::new();
        let mut visited: HashSet<String> = HashSet::new();
        for page in self.list.iter() {
            let page_key = tine_names::page_key(&page.name).into_string();
            if page_key == key
                || (page_key.starts_with(&prefix) && tine_names::is_namespace_name(&page.name))
            {
                entries.extend(self.claimed_entries_if_new(&mut visited, page, false));
            }
        }
        sort_inventory(&mut entries);
        entries
    }

    fn claimed_entries_if_new(
        &self,
        visited: &mut HashSet<String>,
        page: &PageEntry,
        full: bool,
    ) -> Vec<InventoryEntry> {
        match self.names().resolve(&tine_names::subject(page)).claimant() {
            Some(winner_id) if visited.insert(winner_id.as_str().to_owned()) => {
                self.claimed_entries(page, full)
            }
            _ => Vec::new(),
        }
    }

    fn alias_group(&self, name: &str) -> Vec<InventoryEntry> {
        let mut entries = Vec::new();
        let real = self.graph.real_page_owners();
        for ((journal, key), spelling) in crate::query::alias_group_members(&self.graph, name) {
            let claimant = real
                .opening_entry(&key)
                .filter(|page| (page.kind == PageKind::Journal) == journal);
            match claimant {
                Some(page) => entries.extend(self.claimed_entries(page, false)),
                None => entries.push(self.named_entry(&spelling)),
            }
        }
        sort_inventory(&mut entries);
        entries
    }

    fn named_entry(&self, name: &str) -> InventoryEntry {
        self.names().row(Subject::Named(name)).into_owned()
    }

    fn fileless_under(&self, key: &str) -> Vec<InventoryEntry> {
        let prefix = format!("{key}/");
        let mut names = std::collections::BTreeMap::new();
        for (name_key, referrers) in self.graph.referenced_name_table().iter_from(&prefix) {
            if !name_key.starts_with(&prefix) {
                break;
            }
            #[cfg(feature = "test-faults")]
            tine_base::cost_counters::namespace_name_visit();
            names.insert(name_key.clone(), referrers.spelling.clone());
        }
        for alias_key in self.graph.alias_relation().keys_from(&prefix) {
            if !alias_key.starts_with(&prefix) {
                break;
            }
            #[cfg(feature = "test-faults")]
            tine_base::cost_counters::namespace_name_visit();
            if !names.contains_key(alias_key) {
                if let Some(spelling) = self.graph.alias_spelling(alias_key) {
                    names.insert(alias_key.clone(), spelling);
                }
            }
        }
        names
            .into_values()
            .filter(|name| tine_names::is_namespace_name(name))
            .map(|name| self.named_entry(&name))
            .filter(|entry| !entry.target.is_existing())
            .collect()
    }

    /// One entry per distinct spelling of `page`'s claimant bucket.
    fn claimed_entries(&self, page: &PageEntry, full: bool) -> Vec<InventoryEntry> {
        let inv = self.names();
        let target = inv.resolve(&tine_names::subject(page));
        let Some(winner_id) = target.claimant() else {
            return Vec::new();
        };
        let mut names: Vec<String> = Vec::new();
        for id in std::iter::once(winner_id).chain(target.alternates().iter()) {
            if let Some(claimant) = self._snapshot.names.claimant_by_id(id) {
                if !names.contains(&claimant.name) {
                    names.push(claimant.name.clone());
                }
            }
        }
        if names.is_empty() {
            names.push(page.name.clone());
        }
        names
            .into_iter()
            .filter_map(|spelling| {
                let row = if full {
                    inv.full_row(Subject::ClaimedSpelling {
                        spelling: &spelling,
                        entry: page,
                    })
                } else {
                    inv.row(Subject::ClaimedSpelling {
                        spelling: &spelling,
                        entry: page,
                    })
                };
                row.target.is_existing().then(|| row.into_owned())
            })
            .collect()
    }
}

impl Snapshot {
    /// The alias, reference-only or namespace-parent `All` entry of page key
    /// `key` in this generation, built through `tine_names::Inventory`.
    pub(super) fn name_entry(
        &self,
        table: &crate::model::referenced_names::ReferencedNameTable,
        key: &str,
        day: Option<JournalDate>,
    ) -> Option<InventoryEntry> {
        let inv = tine_names::Inventory::with_indexed(&self.names, self);
        let active_journal = self
            .graph
            .real_page_owners()
            .opening_entry(key)
            .is_some_and(|entry| entry.kind == PageKind::Journal);
        let claimed = inv.resolve(&tine_names::persisted_page(key)).is_existing()
            || inv
                .resolve(&tine_names::persisted_journal(key))
                .is_existing();
        if day.is_none() && claimed || day.is_some() && active_journal {
            return None;
        }
        let spelling = table.get(key).map(|referrers| referrers.spelling.as_str());
        let parsed_day = day.or_else(|| parse_day(&self.journal_format, spelling.unwrap_or(key)));
        if self.graph.alias_owner_paths(key, day).is_some() {
            let resolved_day = day
                .or_else(|| {
                    self.graph
                        .alias_edges()
                        .date(key)
                        .map(JournalDate::from_ordinal)
                })
                .or(parsed_day)
                .map(Day::from_date);
            let display = resolved_day.map_or_else(
                || spelling.unwrap_or(key).to_owned(),
                |d| self.journal_format.title(d.date()),
            );
            if resolved_day.is_some() && tine_names::page_key(&display).as_str() != key {
                return None;
            }
            let row = inv.full_row(Subject::DeclaredAlias {
                spelling: &display,
                day: resolved_day,
            });
            return row.target.is_alias().then(|| row.into_owned());
        }
        let fileless = if let Some(day) = parsed_day {
            if tine_names::page_key(&self.journal_format.title(day)).as_str() != key {
                return None;
            }
            self.graph.fileless_page_for_day(day)?
        } else {
            let (name, namespace_parent) = match spelling {
                Some(spelling) => (spelling, false),
                None => (
                    self.graph
                        .resident_namespace_seed(key)
                        .unwrap_or_else(|| self.graph.namespace_seed(table, key))?,
                    true,
                ),
            };
            let mut answer = self.graph.fileless_name(&self.journal_format, name)?;
            if answer.day.is_some() {
                return None;
            }
            answer.namespace_parent = namespace_parent;
            answer
        };
        let src = fileless.spelling.as_deref().unwrap_or(&fileless.name);
        Some(
            inv.full_row(Subject::Fileless {
                spelling: src,
                namespace_parent: fileless.namespace_parent,
            })
            .into_owned(),
        )
    }
}

fn parse_day(format: &JournalFormat, s: &str) -> Option<JournalDate> {
    s.bytes()
        .any(|b| b.is_ascii_digit())
        .then(|| format.parse_stem(s))
        .flatten()
}

fn sort_inventory(entries: &mut [InventoryEntry]) {
    #[cfg(feature = "test-faults")]
    tine_base::cost_counters::inventory_sort();
    entries.sort_by_cached_key(|entry| {
        (
            tine_names::page_key(&entry.name).into_string(),
            entry.name.clone(),
        )
    });
}
