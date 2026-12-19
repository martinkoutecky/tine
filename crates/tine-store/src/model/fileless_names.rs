//! Support for names with no file (reference-only pages and namespace parents).
//! Row resolution and opening redirects belong to `tine_names::Inventory`.
use super::{PageEntry, PageKind, ReadSnapshot};
use std::collections::{BTreeMap, BTreeSet};
use tine_base::persistent::Map as SharedMap;
use tine_config::date::{JournalDate, JournalFormat};

/// Transient support, never checkpointed. Both levels share unchanged tree
/// nodes across generations.
#[derive(Clone, Default)]
pub(super) struct DaySupport {
    days: SharedMap<JournalDate, SharedMap<(String, bool), String>>,
    parents: SharedMap<String, SharedMap<(String, Source), ()>>,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Source {
    Reference(String),
    File(std::path::PathBuf),
}

pub(crate) fn parse_fileless_day(format: &JournalFormat, name: &str) -> Option<JournalDate> {
    name.bytes()
        .any(|b| b.is_ascii_digit())
        .then(|| format.parse_stem(name))
        .flatten()
}

impl DaySupport {
    fn spelling(&mut self, format: &JournalFormat, key: &str, parent: bool, name: &str, add: bool) {
        let Some(day) = parse_fileless_day(format, name) else {
            return;
        };
        let mut bucket = self.days.get(&day).cloned().unwrap_or_default();
        let key = (key.to_owned(), parent);
        if add {
            bucket.insert(key, name.to_owned());
        } else {
            bucket.remove(&key);
        }
        if bucket.is_empty() {
            self.days.remove(&day);
        } else {
            self.days.insert(day, bucket);
        }
    }

    fn name(&mut self, format: &JournalFormat, source: Source, name: &str, add: bool) {
        if let Source::Reference(key) = &source {
            self.spelling(format, key, false, name, add);
        }
        if !name.contains('/') {
            return;
        }
        for (prefix, key) in super::namespace_parents::parent_prefixes(name) {
            let mut bucket = self.parents.get(&key).cloned().unwrap_or_default();
            let before = bucket.first().map(|((name, _), _)| name.clone());
            let contribution = (prefix.to_owned(), source.clone());
            if add {
                bucket.insert(contribution, ());
            } else {
                bucket.remove(&contribution);
            }
            let after = bucket.first().map(|((name, _), _)| name.clone());
            if before != after {
                if let Some(name) = before {
                    self.spelling(format, &key, true, &name, false);
                }
                if let Some(name) = after {
                    self.spelling(format, &key, true, &name, true);
                }
            }
            if bucket.is_empty() {
                self.parents.remove(&key);
            } else {
                self.parents.insert(key, bucket);
            }
        }
    }

    fn build(snapshot: &ReadSnapshot) -> Self {
        let mut support = Self::default();
        let format = snapshot.config().journal_format();
        for (key, refs) in snapshot.referenced_name_table().iter() {
            support.name(
                &format,
                Source::Reference(key.clone()),
                &refs.spelling,
                true,
            );
        }
        for (_, path, name) in snapshot.real_page_names.claims_from("") {
            if name.contains('/') && snapshot.file_supplies_parents(path) {
                support.name(&format, Source::File(path.clone()), name, true);
            }
        }
        support
    }

    /// Patch the same changed reference keys as ReferencedNameTable, and the
    /// changed files' namespace seeds. No per-day scan of the graph.
    pub(super) fn carry(old: &ReadSnapshot, next: &ReadSnapshot, paths: &[String]) -> Option<Self> {
        let mut support = old.day_support.get()?.clone();
        let before = old.referenced_name_table_built()?;
        let after = next.referenced_name_table_built()?;
        if old.config.journal_file_name_format != next.config.journal_file_name_format
            || old.config.journal_page_title_format != next.config.journal_page_title_format
            || (paths.is_empty() && !std::sync::Arc::ptr_eq(&old.pages, &next.pages))
        {
            return None;
        }
        let format = next.config().journal_format();
        let mut keys = BTreeSet::new();
        for path in paths {
            for (snapshot, add) in [(old, false), (next, true)] {
                let Some((entry, doc)) = super::snapshot_page_by_rel(&snapshot.pages, None, path)
                else {
                    continue;
                };
                for name in super::collect_document_referenced_names(doc, snapshot.config()) {
                    keys.insert(tine_names::page_key(&name).into_string());
                }
                if entry.name.contains('/') && snapshot.file_supplies_parents(&entry.path) {
                    support.name(&format, Source::File(entry.path.clone()), &entry.name, add);
                }
            }
        }
        for key in keys {
            let was = before.get(&key).map(|refs| refs.spelling.as_str());
            let now = after.get(&key).map(|refs| refs.spelling.as_str());
            if was == now {
                continue;
            }
            if let Some(name) = was {
                support.name(&format, Source::Reference(key.clone()), name, false);
            }
            if let Some(name) = now {
                support.name(&format, Source::Reference(key.clone()), name, true);
            }
        }
        Some(support)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FilelessPage {
    pub(crate) name: String,
    /// The raw source spelling that produced this fileless page (passed to
    /// `tine_names::Inventory::full_row` so the owner decides any redirect).
    pub(crate) spelling: Option<String>,
    pub(crate) day: Option<JournalDate>,
    pub(crate) namespace_parent: bool,
}

impl FilelessPage {
    fn from_spelling(format: &JournalFormat, raw: &str) -> Self {
        let day = parse_fileless_day(format, raw);
        let name = day.map_or_else(|| raw.to_owned(), |d| format.title(d));
        Self {
            name,
            spelling: Some(raw.to_owned()),
            day,
            namespace_parent: false,
        }
    }

    pub(crate) fn page_entry(&self) -> PageEntry {
        PageEntry {
            name: self.name.clone(),
            kind: PageKind::from_journal(self.day.is_some()),
            date_key: self.day.map(|day| day.ordinal_key()),
            rel_path: None,
            path: Default::default(),
        }
    }
}

impl ReadSnapshot {
    /// Check whether `name` is an unclaimed fileless page (neither claimed by a
    /// real file nor declared as an alias, nor already covered by an active journal).
    pub(crate) fn fileless_name(&self, format: &JournalFormat, name: &str) -> Option<FilelessPage> {
        let answer = FilelessPage::from_spelling(format, name);
        let key = tine_names::page_key(name);
        let unclaimed = self.real_page_names.owners(key.as_str()).next().is_none()
            && self
                .alias_owner_paths(key.as_str(), answer.day)
                .is_none_or(|owners| owners.is_empty());
        if !unclaimed {
            return None;
        }
        if answer.day.is_some()
            && self
                .real_page_owners()
                .opening_entry(tine_names::page_key(&answer.name).as_str())
                .is_some_and(|entry| entry.kind == PageKind::Journal)
        {
            return None;
        }
        Some(answer)
    }

    /// One row per fileless entity, in canonical key order.
    pub(crate) fn reference_only_pages(&self) -> Vec<FilelessPage> {
        let format = self.config().journal_format();
        let table = self.referenced_name_table();
        let support = self.day_support();
        let mut rows = BTreeMap::new();
        for name in table.iter().map(|(_, refs)| refs.spelling.as_str()).chain(
            support
                .parents
                .iter()
                .filter(|(key, _)| table.get(key).is_none())
                .filter_map(|(_, bucket)| bucket.first().map(|((name, _), _)| name.as_str())),
        ) {
            let Some(answer) = self.reference_only_row(&format, table, name) else {
                continue;
            };
            rows.insert(tine_names::page_key(&answer.name).into_string(), answer);
        }
        for (day, _) in support.days.iter() {
            if let Some(answer) = self.fileless_page_for_day(*day) {
                rows.insert(tine_names::page_key(&answer.name).into_string(), answer);
            }
        }
        rows.into_values().collect()
    }

    fn reference_only_row(
        &self,
        format: &JournalFormat,
        table: &super::referenced_names::ReferencedNameTable,
        name: &str,
    ) -> Option<FilelessPage> {
        let mut answer = self.fileless_name(format, name)?;
        if answer.day.is_some() {
            return None;
        }
        answer.namespace_parent = table.get(tine_names::page_key(name).as_str()).is_none();
        Some(answer)
    }

    pub(crate) fn resident_reference_only_page(&self, name: &str) -> Option<Option<FilelessPage>> {
        let table = self.referenced_name_table_built()?;
        let support = self.day_support.get()?;
        let format = self.config().journal_format();
        if let Some(day) = parse_fileless_day(&format, name) {
            return Some(self.fileless_page_for_day(day));
        }
        let key = tine_names::page_key(name);
        let spelling = match table.get(key.as_str()) {
            Some(refs) => Some(refs.spelling.clone()),
            None => support
                .parents
                .get(key.as_str())
                .and_then(|bucket| bucket.first().map(|((name, _), _)| name.clone())),
        };
        Some(
            spelling.and_then(|spelling| match parse_fileless_day(&format, &spelling) {
                Some(day) => self.fileless_page_for_day(day),
                None => self.reference_only_row(&format, table, &spelling),
            }),
        )
    }

    fn day_support(&self) -> &DaySupport {
        self.day_support.get_or_init(|| DaySupport::build(self))
    }

    pub(crate) fn day_support_built(&self) -> bool {
        self.day_support.get().is_some()
    }

    #[cfg(any(test, feature = "test-faults"))]
    pub(crate) fn referenced_name_index_built(&self) -> bool {
        self.referenced_name_index.get().is_some()
    }

    pub(crate) fn resident_namespace_seed(&self, key: &str) -> Option<Option<&str>> {
        let support = self.day_support.get()?;
        #[cfg(any(test, feature = "test-faults"))]
        super::namespace_parents::seed_visit(key);
        Some(
            support
                .parents
                .get(key)
                .and_then(|bucket| bucket.first())
                .map(|((spelling, _), _)| spelling.as_str()),
        )
    }

    #[cfg(any(test, feature = "test-faults"))]
    pub(crate) fn assert_day_support_fresh(&self) {
        let rows = |support: &DaySupport| {
            support
                .days
                .iter()
                .flat_map(|(day, bucket)| {
                    bucket
                        .iter()
                        .map(move |(key, name)| (*day, key.clone(), name.clone()))
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            rows(self.day_support.get().expect("support inherited")),
            rows(&DaySupport::build(self))
        );
        let parents: BTreeMap<_, _> = self
            .day_support()
            .parents
            .iter()
            .filter_map(|(key, bucket)| Some((key.clone(), bucket.first()?.0 .0.as_str())))
            .collect();
        assert_eq!(parents, self.namespace_seeds(self.referenced_name_table()));
    }

    pub(crate) fn fileless_page_for_day(&self, day: JournalDate) -> Option<FilelessPage> {
        let format = self.config().journal_format();
        let table = self.referenced_name_table();
        let mut result: Option<FilelessPage> = None;
        for ((key, parent), name) in self.day_support().days.get(&day)?.iter() {
            if *parent && table.get(key).is_some() {
                continue;
            }
            if let Some(mut answer) = self.fileless_name(&format, name) {
                answer.namespace_parent = *parent;
                if let Some(row) = &mut result {
                    row.namespace_parent &= parent;
                } else {
                    result = Some(answer);
                }
            }
        }
        result
    }
}
