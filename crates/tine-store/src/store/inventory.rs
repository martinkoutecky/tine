//! Name inventory of a whole-graph view: file-claimed names, aliases and
//! reference-only names, the file-claimed subset a page rename needs, and the
//! members of one alias group. All row construction, link destinations, and
//! namespace tree parents come from `tine_names::Inventory`.
use super::*;
use tine_names::{Day, Subject};

/// Graph inventory entries in the requested scope's order: page keys, or
/// descending days for a bounded journal window.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Inventory(pub Vec<tine_names::Row>);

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
        let entries = match scope {
            InventoryScope::ActiveFilesUnder(prefix) => {
                let prefix = prefix.strip_suffix('/').map_or_else(
                    || tine_names::page_key(prefix).into_string(),
                    |parent| format!("{}/", tine_names::page_key(parent)),
                );
                self.graph
                    .real_page_owners()
                    .under(&prefix)
                    .filter(|entry| entry.rel_path.is_some())
                    .map(|entry| inv.row(Subject::Physical(entry)))
                    .collect()
            }
            InventoryScope::JournalFilesBefore { before, limit } => self
                .list
                .journal_days_before(before)
                .filter_map(|page| {
                    let day = page.date_key.and_then(|d| Day::from_ordinal(d).ok())?;
                    self._snapshot
                        .names
                        .journal_feed_active(day)
                        .then(|| inv.claimed_rows(page, false).into_iter().next())
                        .flatten()
                        .filter(|entry| entry.is_journal && entry.day == Some(day))
                })
                .take(limit)
                .collect(),
            InventoryScope::JournalFile(id) => std::path::Path::new(id.as_str())
                .file_stem()
                .and_then(|stem| stem.to_str())
                .and_then(|stem| {
                    let (name, _) = crate::model::journal_stem_name(&self.journal_format, stem);
                    let resolved = inv.resolve(&tine_names::persisted_journal(&name));
                    let entry = (resolved.claimant() == Some(id))
                        .then(|| inv.opened_entry(&resolved))
                        .flatten()?;
                    (entry.kind == PageKind::Journal)
                        .then(|| inv.claimed_rows(entry, false))?
                        .into_iter()
                        .next()
                })
                .into_iter()
                .collect(),
            InventoryScope::File(id) => inv
                .opened_entry(&inv.resolve(&tine_names::file(id)))
                .map(|entry| inv.row(Subject::FileEntry(entry)))
                .into_iter()
                .collect(),
            InventoryScope::All => {
                let refs = self.graph.referenced_name_table();
                inv.all_rows(
                    self.list.iter(),
                    self.graph
                        .page_aliases_with_owners()
                        .into_iter()
                        .map(|(alias, _, _)| alias),
                    |k| refs.get(k).map(|r| r.spelling.as_str()),
                    self.graph
                        .reference_only_pages()
                        .into_iter()
                        .map(|f| (f.spelling.unwrap_or(f.name), f.namespace_parent)),
                )
            }
            InventoryScope::ConflictingFiles(names) => self
                ._snapshot
                .names
                .conflict_groups(names)
                .into_iter()
                .flatten()
                .filter(|entry| entry.rel_path.is_some())
                .map(|entry| inv.row(Subject::Physical(&entry)))
                .collect(),
            InventoryScope::ReferencedJournals => {
                let mut entries: Vec<_> = self
                    .referenced_journal_days()
                    .into_iter()
                    .map(|day| inv.row(Subject::ReferencedDay(day)))
                    .collect();
                tine_names::Inventory::sort_rows(&mut entries);
                entries
            }
            InventoryScope::FilesAtOrUnder(key) => inv.files_at_or_under(self.list.iter(), key),
            InventoryScope::AliasGroup(name) => self.alias_group(name),
            InventoryScope::FilelessUnder(key) => self.fileless_under(key),
            InventoryScope::AliasesOf(id) => self
                .graph
                .physical_pages
                .positions
                .get(id.as_str())
                .and_then(|&slot| self.graph.physical_pages.get(slot))
                .map(|(entry, _)| {
                    self.graph
                        .declared_alias_spellings(&entry.path)
                        .iter()
                        .map(|spelling| inv.row(Subject::Named(spelling)))
                        .collect()
                })
                .unwrap_or_default(),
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
                    .filter_map(|page| inv.claimed_rows(page, false).into_iter().next())
                    .collect();
                tine_names::Inventory::sort_rows(&mut entries);
                entries
            }
        };
        Arc::new(Inventory(entries))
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

    fn alias_group(&self, name: &str) -> Vec<tine_names::Row> {
        let inv = self.names();
        let mut entries = Vec::new();
        let real = self.graph.real_page_owners();
        for ((journal, key), spelling) in crate::query::alias_group_members(&self.graph, name) {
            let claimant = real
                .opening_entry(&key)
                .filter(|page| (page.kind == PageKind::Journal) == journal);
            match claimant {
                Some(page) => entries.extend(inv.claimed_rows(page, false)),
                None => entries.push(inv.row(Subject::Named(&spelling))),
            }
        }
        tine_names::Inventory::sort_rows(&mut entries);
        entries
    }

    fn fileless_under(&self, key: &str) -> Vec<tine_names::Row> {
        let inv = self.names();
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
            .map(|name| inv.row(Subject::Named(&name)))
            .filter(|entry| !entry.target.is_existing())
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
    ) -> Option<tine_names::Row> {
        let spelling = table.get(key).map(|referrers| referrers.spelling.as_str());
        tine_names::Inventory::with_indexed(&self.names, self).all_row_for_key(
            key,
            day.map(Day::from_date),
            spelling,
            || {
                self.graph
                    .resident_namespace_seed(key)
                    .unwrap_or_else(|| self.graph.namespace_seed(table, key))
            },
            |d| {
                self.graph
                    .fileless_page_for_day(d.date())
                    .map(|f| (f.spelling.unwrap_or(f.name), f.namespace_parent))
            },
        )
    }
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
        let whole = store.view(crate::Purpose::Lookup).unwrap();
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
