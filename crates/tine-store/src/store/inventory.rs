//! Name inventory of a whole-graph view: file-claimed names, aliases and
//! reference-only names, the file-claimed subset a page rename needs, and the
//! members of one alias group. All row construction, link destinations, and
//! namespace tree parents come from `tine_names::Inventory`.
use super::*;
use tine_names::{Day, Subject};

/// Physical names, aliases, and names that occur only in references. Inventory
/// scopes order by page identity key, except descending journal-day windows.
pub type InventoryEntry = tine_names::Row;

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
                        .map(|entry| inv.row(Subject::Physical(entry)))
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
                    let entry = (resolved.claimant() == Some(id))
                        .then(|| inv.opened_entry(&resolved))
                        .flatten()?;
                    (entry.kind == PageKind::Journal)
                        .then(|| self.claimed_entries(entry, false))?
                        .into_iter()
                        .next()
                });
                Arc::new(Inventory(entry.into_iter().collect()))
            }
            InventoryScope::File(id) => Arc::new(Inventory(
                inv.opened_entry(&inv.resolve(&tine_names::file(id)))
                    .map(|entry| inv.row(Subject::FileEntry(entry)))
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
                    .map(|entry| inv.row(Subject::Physical(&entry)))
                    .collect(),
            )),
            InventoryScope::ReferencedJournals => {
                let mut entries: Vec<_> = self
                    .referenced_journal_days()
                    .into_iter()
                    .map(|day| inv.row(Subject::ReferencedDay(day)))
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
        let inv = self.names();
        let target = inv.resolve(&tine_names::day(day));
        inv.opened_entry(&target)?.rel_path.as_ref()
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
        let owners = self.graph.real_page_owners();
        let mut seen_aliases: HashSet<String> = HashSet::new();
        let mut alias_entries: BTreeMap<String, InventoryEntry> = BTreeMap::new();
        for (key, alias, _owner) in aliases {
            if page_claimed_names.contains(&key) || !seen_aliases.insert(key.clone()) {
                continue;
            }
            let spelling = references
                .get(&key)
                .map(|r| r.spelling.as_str())
                .unwrap_or(alias.as_str());
            let mut row = inv.full_row(Subject::DeclaredAlias {
                spelling,
                day: None,
            });
            if !row.target.is_alias() {
                continue;
            }
            let canonical_key = tine_names::page_key(&row.name).into_string();
            if row.day.is_some()
                && owners
                    .opening_entry(&canonical_key)
                    .is_some_and(|entry| entry.kind == PageKind::Journal)
            {
                continue;
            }
            // A date-shaped alias keeps its canonical day title rather than reference spelling.
            if row.day.is_some() && spelling != alias {
                row = inv.full_row(Subject::DeclaredAlias {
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
        for fileless in self.graph.reference_only_pages() {
            let spelling = fileless.spelling.as_deref().unwrap_or(&fileless.name);
            entries.push(inv.full_row(Subject::Fileless {
                spelling,
                namespace_parent: fileless.namespace_parent,
            }));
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
        self.names().row(Subject::Named(name))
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
                row.target.is_existing().then_some(row)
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
        let alias = inv.full_row(Subject::DeclaredAlias {
            spelling: spelling.unwrap_or(key),
            day: day.map(Day::from_date),
        });
        if alias.target.is_alias() {
            return (tine_names::page_key(&alias.name).as_str() == key).then_some(alias);
        }
        let fileless_day = |day: JournalDate| {
            let fileless = self.graph.fileless_page_for_day(day)?;
            let row = inv.full_row(Subject::Fileless {
                spelling: fileless.spelling.as_deref().unwrap_or(&fileless.name),
                namespace_parent: fileless.namespace_parent,
            });
            (tine_names::page_key(&row.name).as_str() == key).then_some(row)
        };
        if let Some(day) = day {
            return fileless_day(day);
        }
        let (seed, namespace_parent) = match spelling {
            Some(spelling) => (spelling, false),
            None => (
                self.graph
                    .resident_namespace_seed(key)
                    .unwrap_or_else(|| self.graph.namespace_seed(table, key))?,
                true,
            ),
        };
        let row = inv.full_row(Subject::Fileless {
            spelling: seed,
            namespace_parent,
        });
        match row.day {
            Some(d) if !namespace_parent => (tine_names::page_key(&row.name).as_str() == key)
                .then(|| fileless_day(d.date()))
                .flatten(),
            Some(_) => None,
            None => Some(row),
        }
    }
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

#[cfg(test)]
mod alias_inventory_tests {
    use super::*;
    use std::fs;

    #[test]
    fn full_inventory_deduplicates_aliases_and_preserves_ref_and_date_spellings() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("pages")).unwrap();
        fs::write(
            dir.path().join("pages/Alpha.md"),
            "alias:: Shared, 2026-11-09\n\n- alpha\n",
        )
        .unwrap();
        fs::write(
            dir.path().join("pages/Beta.md"),
            "alias:: shared\n\n- beta\n",
        )
        .unwrap();
        fs::write(
            dir.path().join("pages/0Refs.md"),
            "- see [[ShArEd]] and [[2026-11-09]]\n",
        )
        .unwrap();
        let store = Store::open(dir.path(), Default::default()).unwrap().0;
        let whole = store.whole_graph_reconciled().unwrap();
        let inv = whole.inventory(InventoryScope::All);
        let shared: Vec<_> = inv
            .0
            .iter()
            .filter(|e| tine_names::page_key(&e.name).as_str() == "shared")
            .collect();
        assert_eq!(shared.len(), 1, "case-variant alias must emit one row");
        // The reference spelling is the least referrer slot's, and slots follow
        // load order, so the expected spelling is the table's, not a literal.
        let table_spelling = whole
            .graph
            .referenced_name_table()
            .get("shared")
            .map(|r| r.spelling.clone())
            .expect("the alias is referenced");
        assert_eq!(
            shared[0].name, table_spelling,
            "non-date alias adopts reference spelling"
        );
        let dated: Vec<_> = inv
            .0
            .iter()
            .filter(|e| e.day == Some(Day::from_ordinal(20261109).unwrap()))
            .collect();
        assert_eq!(dated.len(), 1);
        assert_eq!(
            dated[0].name, "Nov 9th, 2026",
            "date-shaped alias keeps its canonical day title"
        );
        store.close();
    }
}
