//! Real page-name claimants used by publication and reference queries.
use crate::{compare_page_claimants, page_key, PageEntry, PageKind};
use tine_base::persistent::Map;

/// Every physical claimant of each real page name, shared by snapshot
/// publication and the query fallback. Each normalized name owns a persistent
/// claimant tree keyed by path, so removing a claimant costs O(log D), where D
/// is its duplicates, without scanning unrelated pages (I-12/I-25). The tree
/// is persisted in the launch checkpoint; it does not decide which claimant
/// owns the name: [`RealPageOwners::get`] asks the claimant order.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct RealPageNames {
    claimants: Map<String, Map<std::path::PathBuf, PageEntry>>,
}

/// The real-name table with what ranks its twins: the owner of a normalized
/// name across kinds is the least claimant by
/// [`compare_page_claimants`], the same across-kind order that
/// `resolve` uses (R13 OWN2, I-12). Only this key's claimant bucket is visited;
/// the configured journals directory is the only setting that ranks (CM SPEC
/// §2.2), and filename-format ranks play no part.
#[derive(Clone)]
pub struct RealPageOwners {
    names: std::sync::Arc<RealPageNames>,
    journals_dir: std::sync::Arc<str>,
}
impl RealPageOwners {
    pub fn new(names: std::sync::Arc<RealPageNames>, journals_dir: &str) -> Self {
        Self {
            names,
            journals_dir: journals_dir.into(),
        }
    }
    /// No real pages (a scope that cannot change membership).
    pub fn empty() -> Self {
        Self::new(std::sync::Arc::new(RealPageNames::new()), "journals")
    }
    /// The owner of a normalized real page name, with its stored name.
    pub fn get(&self, key: &str) -> Option<(&std::path::PathBuf, &String)> {
        self.opening_entry(key)
            .map(|entry| (&entry.path, &entry.name))
    }
    pub fn opening_entry(&self, key: &str) -> Option<&PageEntry> {
        let bucket = self.names.claimants.get(key)?;
        self.opening_claimant(bucket.iter().map(|(_, entry)| entry))
    }
    pub fn is_ordinary(&self, key: &str) -> bool {
        self.opening_entry(key)
            .is_some_and(|entry| entry.kind == PageKind::Page)
    }
    pub(crate) fn ordinary_keys(&self) -> impl Iterator<Item = &String> {
        self.names.claimants.iter().filter_map(|(key, bucket)| {
            self.opening_claimant(bucket.values())
                .is_some_and(|entry| entry.kind == PageKind::Page)
                .then_some(key)
        })
    }
    fn opening_claimant<'a>(
        &self,
        entries: impl Iterator<Item = &'a PageEntry>,
    ) -> Option<&'a PageEntry> {
        entries.min_by(|a, b| compare_page_claimants(&self.journals_dir, a, b))
    }
    /// Active real-name owners under an identity prefix, in identity order.
    /// O(log P + C) for C matching physical claimants; no document reads.
    pub fn under<'a>(&'a self, prefix: &'a str) -> impl Iterator<Item = &'a PageEntry> + 'a {
        self.names
            .claimants
            .iter_from(prefix)
            .take_while(move |(key, _)| key.starts_with(prefix))
            .filter_map(|(_, bucket)| {
                self.opening_claimant(bucket.iter().map(|(_, entry)| {
                    #[cfg(feature = "test-faults")]
                    tine_base::cost_counters::namespace_name_visit();
                    entry
                }))
            })
    }
}
impl RealPageNames {
    pub fn new() -> Self {
        Self::default()
    }
    /// Every physical owner of this normalized name, including duplicates.
    /// Reuses the publication's claimant tree; no new query index is built.
    pub fn paths(&self, key: &str) -> impl Iterator<Item = &std::path::PathBuf> {
        self.claimants
            .get(key)
            .into_iter()
            .flat_map(|bucket| bucket.iter().map(|(path, _)| path))
    }
    /// Every physical owner of this normalized name with its effective name.
    pub fn owners(&self, key: &str) -> impl Iterator<Item = (&std::path::PathBuf, &String)> {
        self.claimants
            .get(key)
            .into_iter()
            .flat_map(|bucket| bucket.iter().map(|(path, entry)| (path, &entry.name)))
    }
    /// Every claim `(key, path, effective name)` whose key is at least
    /// `from`, in key order and path order within a key (`""` lists all).
    /// O(log K) to start, then O(1) amortized per claim.
    pub fn claims_from<'a>(
        &'a self,
        from: &str,
    ) -> impl Iterator<Item = (&'a String, &'a std::path::PathBuf, &'a String)> + 'a {
        self.claimants.iter_from(from).flat_map(|(key, bucket)| {
            bucket
                .iter()
                .map(move |(path, entry)| (key, path, &entry.name))
        })
    }
    pub fn update(&mut self, entry: &PageEntry, added: bool) {
        let key = page_key(&entry.name).into_string();
        let mut bucket = self.claimants.get(&key).cloned().unwrap_or_default();
        if added {
            bucket.insert(entry.path.clone(), entry.clone());
        } else {
            bucket.remove(&entry.path);
        }
        if !bucket.is_empty() {
            self.claimants.insert(key, bucket);
        } else {
            self.claimants.remove(&key);
        }
    }
}
