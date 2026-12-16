use crate::claims::{claim_lookup, ClaimLookup};
use crate::identity::{compare_page_claimants, Day, FileId, PageEntry, PageId, PageKind};
use crate::{AliasClaims, RealPageNames, RealPageOwners};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tine_base::key_fold::{page_key, PageKey};
use tine_base::persistent::Map;
use tine_config::date::{JournalDate, JournalFormat};
use tine_config::Config;

pub(crate) type ClaimantBuckets = Map<(bool, String), Vec<PageEntry>>;
pub(crate) type ClaimantByPath = Map<PathBuf, (PageKind, String)>;

/// Indexed physical winner per journal day, maintained in bulk and per changed
/// path under [`compare_page_claimants`].
#[derive(Clone, Default)]
pub struct DayIndex {
    days: Arc<Vec<(Day, PageEntry)>>,
    outside: Option<(String, HashSet<String>)>,
}

impl DayIndex {
    /// Build a day index from discovered or published entries.
    pub fn from_entries<'a>(
        journals_dir: &str,
        entries: impl IntoIterator<Item = &'a PageEntry>,
    ) -> Self {
        let mut items: Vec<(Day, PageEntry)> = Vec::new();
        for entry in entries {
            if entry.kind != PageKind::Journal || entry.rel_path.is_none() {
                continue;
            }
            let Some(day) = entry.date_key.and_then(|d| Day::from_ordinal(d).ok()) else {
                continue;
            };
            match items.binary_search_by_key(&day, |(d, _)| *d) {
                Ok(i) => {
                    if compare_page_claimants(journals_dir, entry, &items[i].1).is_lt() {
                        items[i].1 = entry.clone();
                    }
                }
                Err(i) => items.insert(i, (day, entry.clone())),
            }
        }
        Self {
            days: Arc::new(items),
            outside: None,
        }
    }

    /// Build a pre-Ready listing day index with its out-of-directory withdrawal set.
    pub fn from_listing(journals_dir: &str, entries: &[PageEntry]) -> Self {
        let mut index = Self::from_entries(journals_dir, entries.iter());
        let paths = index
            .days
            .iter()
            .filter_map(|(_, entry)| entry.rel_path.as_ref())
            .filter(|id| !tine_config::layout::contains(journals_dir, id.as_str()))
            .map(|id| id.as_str().to_owned())
            .collect();
        index.outside = Some((journals_dir.to_owned(), paths));
        index
    }

    /// Collapse duplicate-day journal entries to one winner per day, preserving
    /// non-journal entries and input order.
    pub fn dedup_entries(journals_dir: &str, entries: Vec<PageEntry>) -> Vec<PageEntry> {
        let mut idx_of: HashMap<i64, usize> = HashMap::new();
        let mut out: Vec<PageEntry> = Vec::new();
        for e in entries {
            match e.date_key {
                Some(k) if e.kind == PageKind::Journal => {
                    if let Some(&i) = idx_of.get(&k) {
                        if compare_page_claimants(journals_dir, &e, &out[i]).is_lt() {
                            out[i] = e;
                        }
                    } else {
                        idx_of.insert(k, out.len());
                        out.push(e);
                    }
                }
                _ => out.push(e),
            }
        }
        out
    }

    /// The physical winning file for `day`, O(log J) with no alternate allocation.
    pub fn winner(&self, day: Day) -> Option<&PageId> {
        self.winner_entry(day)?.rel_path.as_ref()
    }

    /// The winning physical entry for `day`.
    pub fn winner_entry(&self, day: Day) -> Option<&PageEntry> {
        let idx = self.days.binary_search_by_key(&day, |(d, _)| *d).ok()?;
        Some(&self.days[idx].1)
    }

    /// All indexed days in ascending order.
    pub fn days(&self) -> impl Iterator<Item = Day> + '_ {
        self.days.iter().map(|(day, _)| *day)
    }

    /// Number of indexed days.
    pub fn len(&self) -> usize {
        self.days.len()
    }

    /// Whether no days are indexed.
    pub fn is_empty(&self) -> bool {
        self.days.is_empty()
    }

    /// Whether `id` is currently a day winner in this index.
    /// Uses the O(1) out-of-directory set during pre-Ready listing when available.
    pub fn includes_path(&self, id: &FileId) -> bool {
        self.includes_path_counting(id, &mut || {})
    }

    /// Same as [`Self::includes_path`], invoking `on_probe` once per lookup or scan step.
    pub fn includes_path_counting(&self, id: &FileId, on_probe: &mut dyn FnMut()) -> bool {
        if let Some((dir, paths)) = &self.outside {
            if !tine_config::layout::contains(dir, id.as_str()) {
                on_probe();
                return paths.contains(id.as_str());
            }
        }
        self.days.iter().any(|(_, entry)| {
            on_probe();
            entry.rel_path_str() == id.as_str()
        })
    }

    /// Number of out-of-directory day winners tracked for pre-Ready withdrawal checks.
    pub fn outside_count(&self) -> Option<usize> {
        self.outside.as_ref().map(|(_, paths)| paths.len())
    }

    /// Patch the winning entry for one day. Clears pre-Ready out-of-directory memo.
    pub fn set_day(&mut self, day: Day, entry: Option<PageEntry>) {
        self.outside = None;
        let days = Arc::make_mut(&mut self.days);
        match (
            days.binary_search_by_key(&day, |(d, _)| *d),
            entry.filter(|e| e.rel_path.is_some()),
        ) {
            (Ok(i), Some(entry)) => days[i].1 = entry,
            (Err(i), Some(entry)) => days.insert(i, (day, entry)),
            (Ok(i), None) => {
                days.remove(i);
            }
            (Err(_), None) => {}
        }
    }

    /// Incrementally patch touched days from `old` and `current` claims for `paths`.
    pub fn patch_paths(&mut self, old: &Claims, current: &Claims, paths: &[PathBuf]) {
        if paths.is_empty() {
            return;
        }
        self.outside = None;
        for path in paths {
            let days = [current.claimant_at(path), old.claimant_at(path)]
                .into_iter()
                .flatten()
                .filter(|entry| entry.kind == PageKind::Journal)
                .filter_map(|entry| entry.date_key.and_then(|d| Day::from_ordinal(d).ok()));
            for day in days {
                self.set_day(day, current.day_index().winner_entry(day).cloned());
            }
        }
    }
}

/// Persistent physical claim buckets, path index and day index owned by `tine-names`.
///
/// Fields stay private so callers cannot forge buckets or bypass claimant ranking.
#[derive(Clone, Default)]
pub struct PhysicalClaims {
    pub(crate) buckets: ClaimantBuckets,
    pub(crate) paths: ClaimantByPath,
    pub(crate) days: DayIndex,
}

impl PhysicalClaims {
    /// Empty physical claims.
    pub fn empty() -> Self {
        Self::default()
    }

    /// Build ordered physical claim buckets, path map and day index in one pass.
    pub fn build(journals_dir: &str, entries: &[PageEntry]) -> Self {
        let mut built = Self::build_buckets_only(journals_dir, entries, false)
            .expect("non-unique build always succeeds");
        built.days = DayIndex::from_entries(journals_dir, entries.iter());
        built
    }

    pub(crate) fn build_unique_buckets(journals_dir: &str, entries: &[PageEntry]) -> Option<Self> {
        Self::build_buckets_only(journals_dir, entries, true)
    }

    fn build_buckets_only(
        journals_dir: &str,
        entries: &[PageEntry],
        reject_dups: bool,
    ) -> Option<Self> {
        let mut built = Self::default();
        for entry in entries {
            if reject_dups
                && (entry.path.as_os_str().is_empty() || built.paths.get(&entry.path).is_some())
            {
                return None;
            }
            built.patch_buckets(journals_dir, true, entry);
        }
        Some(built)
    }

    /// Patch buckets and path map for `changes` without updating `days`.
    pub(crate) fn patch_buckets(&mut self, journals_dir: &str, present: bool, entry: &PageEntry) {
        let path = &entry.path;
        if let Some((old_kind, old_name)) = self.paths.get(path).cloned() {
            let old_key = (
                old_kind == PageKind::Journal,
                page_key(&old_name).into_string(),
            );
            if let Some(bucket) = self.buckets.get_mut(&old_key) {
                bucket.retain(|candidate| candidate.path != *path);
                if bucket.is_empty() {
                    self.buckets.remove(&old_key);
                }
            }
        }
        self.paths.remove(path);

        if present {
            self.paths
                .insert(path.clone(), (entry.kind, entry.name.clone()));
            let key = (
                entry.kind == PageKind::Journal,
                page_key(&entry.name).into_string(),
            );
            let mut bucket = self.buckets.get(&key).cloned().unwrap_or_default();
            let pos = bucket.partition_point(|other| {
                compare_page_claimants(journals_dir, other, entry).is_lt()
            });
            bucket.insert(pos, entry.clone());
            self.buckets.insert(key, bucket);
        }
    }

    /// Incrementally patch changed paths `(present, entry)` while maintaining
    /// bucket order and the day index.
    pub fn patch(&self, journals_dir: &str, changes: &[(bool, PageEntry)]) -> Self {
        if changes.is_empty() {
            return self.clone();
        }
        let mut next = self.clone();
        for (present, entry) in changes {
            let path = &entry.path;
            let old_entry = next.claimant_at(path).cloned();
            let old_day = old_entry
                .as_ref()
                .filter(|old| old.kind == PageKind::Journal)
                .and_then(|old| old.date_key.and_then(|d| Day::from_ordinal(d).ok()))
                .filter(|&d| !*present || entry.date_key != Some(d.ordinal()))
                .map(|d| (d, old_entry.as_ref().unwrap().name.clone()));

            next.patch_buckets(journals_dir, *present, entry);

            if let Some((day, old_name)) = old_day {
                let winner = next.day_winner_in_bucket(&old_name, day).cloned();
                next.days.set_day(day, winner);
            }
            if entry.kind == PageKind::Journal {
                if let Some(day) = entry.date_key.and_then(|d| Day::from_ordinal(d).ok()) {
                    let winner = next.day_winner_in_bucket(&entry.name, day).cloned();
                    next.days.set_day(day, winner);
                }
            }
        }
        next
    }

    /// Replace discovered rows of one `kind` (keeping rows where `replace(row)` is false).
    /// Used by cold discovery caches before the first full publication.
    pub fn merge_kind(
        &self,
        journals_dir: &str,
        kind: PageKind,
        entries: &[PageEntry],
        replace: impl Fn(&PageEntry) -> bool,
    ) -> Self {
        let journal = kind == PageKind::Journal;
        let replace = &replace;
        let fresh_paths: HashSet<&Path> = entries.iter().map(|e| e.path.as_path()).collect();
        let mut kept: Vec<PageEntry> = self
            .buckets
            .iter()
            .flat_map(|((is_j, _), rows)| {
                let is_j = *is_j;
                let fresh = &fresh_paths;
                rows.iter()
                    .filter(move |row| {
                        !fresh.contains(row.path.as_path()) && (is_j != journal || !replace(row))
                    })
                    .cloned()
            })
            .collect();
        kept.extend(entries.iter().cloned());
        Self::build(journals_dir, &kept)
    }

    fn day_winner_in_bucket(&self, title: &str, day: Day) -> Option<&PageEntry> {
        self.buckets
            .get(&(true, page_key(title).into_string()))
            .and_then(|bucket| {
                bucket
                    .iter()
                    .find(|e| e.date_key == Some(day.ordinal()) && e.rel_path.is_some())
            })
    }

    /// Borrow the day index maintained alongside these physical claims.
    pub fn day_index(&self) -> &DayIndex {
        &self.days
    }

    /// Look up the physical entry indexed at filesystem `path`.
    pub fn claimant_at(&self, path: &Path) -> Option<&PageEntry> {
        let (kind, name) = self.paths.get(path)?;
        self.buckets
            .get(&(*kind == PageKind::Journal, page_key(name).into_string()))?
            .iter()
            .find(|entry| entry.path == path)
    }

    /// Whether `path` is present in the physical claim index.
    pub fn contains_path(&self, path: &Path) -> bool {
        self.paths.contains_key(path)
    }

    /// The recorded `(kind, effective_name)` for `path`, if present.
    pub fn name_of_path(&self, path: &Path) -> Option<(PageKind, &str)> {
        self.paths
            .get(path)
            .map(|(kind, name)| (*kind, name.as_str()))
    }

    /// Journal buckets with more than one claimant (for full snapshot reconciliation).
    pub fn contested_journal_buckets(&self) -> Vec<Vec<PageEntry>> {
        self.buckets
            .iter()
            .filter(|((journal, _), entries)| *journal && entries.len() > 1)
            .map(|(_, entries)| entries.clone())
            .collect()
    }

    /// Journal buckets touched by `paths` across `old` and `self`.
    pub fn touched_journal_buckets(
        &self,
        old: Option<&Self>,
        paths: &[PathBuf],
    ) -> Vec<Vec<PageEntry>> {
        let mut keys = HashSet::new();
        for path in paths {
            for found in [self.paths.get(path), old.and_then(|o| o.paths.get(path))]
                .into_iter()
                .flatten()
            {
                if found.0 == PageKind::Journal {
                    keys.insert((true, page_key(&found.1).into_string()));
                }
            }
        }
        keys.into_iter()
            .filter_map(|key| self.buckets.get(&key).cloned())
            .collect()
    }

    /// Physical conflict buckets (more than one claimant for the same key across kinds).
    pub fn conflict_groups(
        &self,
        journals_dir: &str,
        names: Option<&[String]>,
    ) -> Vec<Vec<PageEntry>> {
        let keys: std::collections::BTreeSet<String> = match names {
            Some(names) => names.iter().map(|n| page_key(n).into_string()).collect(),
            None => self.buckets.iter().map(|((_, k), _)| k.clone()).collect(),
        };
        keys.into_iter()
            .filter_map(|key| {
                let entries = self.both_buckets_by_key(journals_dir, &key);
                (entries.len() > 1).then_some(entries)
            })
            .collect()
    }

    /// Look up cold-discovery claimants for `(name, kind)`.
    pub fn discovered_claimants(&self, name: &str, kind: PageKind) -> Vec<PageEntry> {
        self.bucket_raw(name, kind).to_vec()
    }

    /// Whether a cold-discovery cache already holds a bucket for `(name, kind)`.
    pub fn has_discovered_bucket(&self, name: &str, kind: PageKind) -> bool {
        self.buckets
            .contains_key(&(kind == PageKind::Journal, page_key(name).into_string()))
    }

    /// Persistent map clones for launch-checkpoint serialization (FORMAT 47).
    /// O(1) structural clone; carries no construction authority.
    pub fn checkpoint_maps(
        &self,
    ) -> (
        Map<(bool, String), Vec<PageEntry>>,
        Map<PathBuf, (PageKind, String)>,
    ) {
        (self.buckets.clone(), self.paths.clone())
    }

    /// Reconstruct physical claims from a verified launch checkpoint (FORMAT 47),
    /// restoring local paths under `root` and rebuilding the day index.
    pub fn from_checkpoint_maps(
        journals_dir: &str,
        root: &Path,
        buckets: &Map<(bool, String), Vec<PageEntry>>,
        paths: &Map<PathBuf, (PageKind, String)>,
    ) -> Self {
        let mut restored_entries = Vec::new();
        let restored_buckets: Map<(bool, String), Vec<PageEntry>> = buckets
            .iter()
            .map(|(key, entries)| {
                let entries: Vec<PageEntry> = entries
                    .iter()
                    .cloned()
                    .map(|mut entry| {
                        if entry.rel_path.is_some() {
                            entry.path = root.join(entry.rel_path_str());
                        }
                        restored_entries.push(entry.clone());
                        entry
                    })
                    .collect();
                (key.clone(), entries)
            })
            .collect();
        let days = DayIndex::from_entries(journals_dir, restored_entries.iter());
        Self {
            buckets: restored_buckets,
            paths: paths.clone(),
            days,
        }
    }

    pub(crate) fn bucket_raw(&self, name: &str, kind: PageKind) -> &[PageEntry] {
        #[cfg(feature = "test-faults")]
        tine_base::cost_counters::name_index_read();
        self.buckets
            .get(&(kind == PageKind::Journal, page_key(name).into_string()))
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    pub(crate) fn bucket_by_key(&self, key: &str, kind: PageKind) -> &[PageEntry] {
        #[cfg(feature = "test-faults")]
        tine_base::cost_counters::name_index_read();
        self.buckets
            .get(&(kind == PageKind::Journal, key.to_owned()))
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    pub(crate) fn both_buckets(&self, journals_dir: &str, name: &str) -> Vec<PageEntry> {
        self.both_buckets_by_key(journals_dir, page_key(name).as_str())
    }

    pub(crate) fn both_buckets_by_key(&self, journals_dir: &str, key: &str) -> Vec<PageEntry> {
        let mut entries: Vec<_> = [PageKind::Page, PageKind::Journal]
            .into_iter()
            .flat_map(|kind| self.bucket_by_key(key, kind).iter().cloned())
            .collect();
        entries.sort_by(|a, b| compare_page_claimants(journals_dir, a, b));
        entries
    }

    pub(crate) fn all_entries(&self) -> impl Iterator<Item = &PageEntry> {
        self.buckets.values().flatten()
    }
}

/// An opaque winning physical claim returned by [`Claims::winner`].
#[derive(Clone, Copy, Debug)]
pub struct Claim<'g>(&'g PageEntry);

impl<'g> Claim<'g> {
    pub(crate) fn new(entry: &'g PageEntry) -> Self {
        Self(entry)
    }

    /// Borrow the underlying discovered entry.
    pub fn entry(&self) -> &'g PageEntry {
        self.0
    }

    /// Graph-relative page id of this physical claim.
    pub fn id(&self) -> Option<&'g PageId> {
        self.0.rel_path.as_ref()
    }

    /// Effective display name of this claimant.
    pub fn name(&self) -> &'g str {
        &self.0.name
    }

    /// Whether this claimant is a journal or ordinary page.
    pub fn kind(&self) -> PageKind {
        self.0.kind
    }

    /// Validated calendar day if this claimant is a dated journal.
    pub fn day(&self) -> Option<Day> {
        self.0.date_key.and_then(|d| Day::from_ordinal(d).ok())
    }

    /// Local filesystem path recorded at discovery.
    pub fn path(&self) -> &'g Path {
        &self.0.path
    }
}

/// The complete immutable claim facts for one captured graph generation.
#[derive(Clone)]
pub struct Claims {
    pub(crate) root: PathBuf,
    pub(crate) config: Arc<Config>,
    pub(crate) format: Arc<JournalFormat>,
    pub(crate) physical: Arc<PhysicalClaims>,
    pub(crate) ordinary: OrdinaryClaims,
    pub(crate) aliases: AliasClaims,
    pub(crate) unreadable: Arc<Vec<(FileId, String)>>,
}

#[derive(Clone)]
pub(crate) enum OrdinaryClaims {
    Parsed(RealPageOwners),
    Mask(Map<String, ()>),
}

impl Claims {
    /// Construct immutable claim facts for one captured generation.
    pub fn new(
        root: PathBuf,
        config: Arc<Config>,
        format: Arc<JournalFormat>,
        physical: Arc<PhysicalClaims>,
        real_names: RealPageOwners,
        aliases: AliasClaims,
        unreadable: Arc<Vec<(FileId, String)>>,
    ) -> Self {
        Self {
            root,
            config,
            format,
            physical,
            ordinary: OrdinaryClaims::Parsed(real_names),
            aliases,
            unreadable,
        }
    }

    /// Empty claims under `config` (useful for tests and cold views).
    pub fn empty(config: Config) -> Self {
        let format = Arc::new(config.journal_format());
        let real_names = RealPageOwners::new(Arc::new(RealPageNames::new()), &config.journals_dir);
        Self::new(
            PathBuf::new(),
            Arc::new(config),
            format,
            Arc::new(PhysicalClaims::empty()),
            real_names,
            AliasClaims::default(),
            Arc::default(),
        )
    }

    /// Borrow the underlying physical claim tables for snapshot adoption and diffing.
    pub fn physical(&self) -> &Arc<PhysicalClaims> {
        &self.physical
    }

    /// Borrow the day index maintained for this generation.
    pub fn day_index(&self) -> &DayIndex {
        self.physical.day_index()
    }

    /// Borrow the captured graph configuration.
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Borrow the captured journal format.
    pub fn format(&self) -> &JournalFormat {
        &self.format
    }

    /// Look up the discovered physical entry at absolute filesystem `path`.
    pub fn claimant_at(&self, path: &Path) -> Option<&PageEntry> {
        self.physical.claimant_at(path)
    }

    /// Look up the discovered physical entry for graph-relative `id`.
    pub fn claimant_by_id(&self, id: &PageId) -> Option<&PageEntry> {
        self.physical.claimant_at(&self.root.join(id.as_str()))
    }

    /// Whether `path` is known in the physical claim index.
    pub fn contains_path(&self, path: &Path) -> bool {
        self.physical.contains_path(path)
    }

    /// The `(kind, effective_name)` indexed at `path`.
    pub fn name_of_path(&self, path: &Path) -> Option<(PageKind, &str)> {
        self.physical.name_of_path(path)
    }

    /// Iterate over all indexed physical page paths in this generation.
    pub fn all_paths(&self) -> impl Iterator<Item = &PathBuf> {
        self.physical.paths.iter().map(|(path, _)| path)
    }

    /// Winning physical claimant for a folded page key and kind.
    pub fn winner_by_key(&self, key: &str, kind: PageKind) -> Option<Claim<'_>> {
        self.physical
            .bucket_by_key(key, kind)
            .first()
            .map(Claim::new)
    }

    /// All physical claimants (across both kinds) claiming `name`, in claimant order.
    pub fn claimants_named(&self, name: &str) -> Vec<PageEntry> {
        self.physical.both_buckets(&self.config.journals_dir, name)
    }

    /// Whether any physical file claims `(name, kind)`.
    pub fn has_physical_claim(&self, name: &str, kind: PageKind) -> bool {
        !self.physical.bucket_raw(name, kind).is_empty()
    }

    /// Captured unreadable diagnostic for graph-relative `path` in O(log U).
    pub fn unreadable_reason(&self, path: &str) -> Option<&str> {
        let index = self
            .unreadable
            .binary_search_by(|(file, _)| {
                #[cfg(feature = "test-faults")]
                tine_base::cost_counters::unreadable_path_probe();
                file.as_str().cmp(path)
            })
            .ok()?;
        Some(&self.unreadable[index].1)
    }

    /// All unreadable page diagnostics recorded for this generation.
    pub fn unreadable(&self) -> &Arc<Vec<(FileId, String)>> {
        &self.unreadable
    }

    /// Whether `entry`, read by path, is the winning physical claimant of its
    /// `(name, kind)` bucket. Replaces `Store::canonical_claim`.
    pub fn is_canonical(&self, entry: &PageEntry) -> bool {
        let listed = self.physical.bucket_raw(&entry.name, entry.kind);
        if listed.iter().any(|claimant| claimant.path == entry.path) {
            return listed[0].path == entry.path;
        }
        let journals_dir = &self.config.journals_dir;
        listed
            .iter()
            .all(|claimant| compare_page_claimants(journals_dir, entry, claimant).is_lt())
    }

    /// Winning physical claimant for a named `(name, kind, optional day)` query,
    /// without allocating alternates.
    pub fn winner_in_bucket(
        &self,
        name: &str,
        kind: PageKind,
        day: Option<Day>,
    ) -> Option<Claim<'_>> {
        let holds = |entry: &PageEntry| day.is_none_or(|d| entry.date_key == Some(d.ordinal()));
        self.physical
            .bucket_raw(name, kind)
            .iter()
            .find(|entry| holds(entry))
            .map(Claim::new)
    }

    /// Winning physical claimant for `day` if its formatted title's across-kind
    /// winner holds `day` (for the journals feed).
    pub fn journal_feed_active(&self, day: Day) -> bool {
        let title = self.format.title(day.date());
        let holds_day = |winner: &PageEntry| {
            winner.kind == PageKind::Journal && winner.date_key == Some(day.ordinal())
        };
        self.physical
            .bucket_raw(&title, PageKind::Page)
            .first()
            .into_iter()
            .chain(self.physical.bucket_raw(&title, PageKind::Journal).first())
            .min_by(|a, b| compare_page_claimants(&self.config.journals_dir, a, b))
            .is_none_or(holds_day)
    }

    /// Winning physical claimant of a written/typed/day/file [`Address`].
    pub fn winner(&self, address: &crate::identity::Address<'_>) -> Option<Claim<'_>> {
        match address.0 {
            crate::identity::Origin::Day(d) => self.day_index().winner_entry(d).map(Claim::new),
            crate::identity::Origin::File(id) => self.claimant_by_id(id).map(Claim::new),
            _ => {
                let lookup = crate::claims::lookup_for_address(&self.format, address)?;
                let mut entries = self.select_physical(&lookup);
                entries.retain(|e| e.rel_path.is_some());
                let min_idx = entries
                    .iter()
                    .enumerate()
                    .min_by(|(_, a), (_, b)| {
                        compare_page_claimants(&self.config.journals_dir, a, b)
                    })?
                    .0;
                let path = &entries[min_idx].path;
                self.claimant_at(path).map(Claim::new)
            }
        }
    }

    /// First direct alias declarer for `key` (and optional `day`), respecting
    /// ordinary page masking. Replaces `ALIAS-PATH`.
    pub fn declarer(&self, key: &PageKey, day: Option<Day>) -> Option<PageId> {
        self.declarers(key, day).into_iter().next()
    }

    /// All direct alias declarers for `key` (and optional `day`), in path order.
    pub fn declarers(&self, key: &PageKey, day: Option<Day>) -> Vec<PageId> {
        self.alias_declarers_raw(key.as_str(), day.map(Day::date))
    }

    /// Physical conflict buckets (more than one claimant across kinds).
    pub fn conflict_groups(&self, names: Option<&[String]>) -> Vec<Vec<PageEntry>> {
        self.physical
            .conflict_groups(&self.config.journals_dir, names)
    }

    /// Create an isolated simulated-owner overlay for rename/merge retarget analysis.
    /// Replaces public `NameOwners` literals.
    pub fn simulate_owners(
        &self,
        name: &str,
        day_spellings: impl FnOnce(JournalDate, &str) -> Vec<String>,
    ) -> ClaimsOverlay {
        let lookup = claim_lookup(&self.format, name, PageKind::Page);
        let day = lookup.day.map(JournalDate::from_ordinal);
        let spellings = match day {
            Some(day) => {
                let mut keys = day_spellings(day, &lookup.name);
                keys.push(page_key(name).into_string());
                let mut seen = HashSet::new();
                keys.retain(|key| seen.insert(key.clone()));
                keys
            }
            None => vec![page_key(name).into_string()],
        };
        ClaimsOverlay {
            claimants: self.select_physical(&lookup),
            declarers: self.alias_declarers_raw(page_key(name).as_str(), day),
            spellings,
            journals_dir: self.config.journals_dir.clone(),
        }
    }

    pub(crate) fn select_physical(&self, lookup: &ClaimLookup<'_>) -> Vec<PageEntry> {
        select_claimants_from(
            lookup,
            || match lookup.kind {
                Some(kind) => self.physical.bucket_raw(&lookup.name, kind).to_vec(),
                None => self
                    .physical
                    .both_buckets(&self.config.journals_dir, &lookup.name),
            },
            || {
                self.physical
                    .both_buckets(&self.config.journals_dir, &lookup.name)
            },
        )
    }

    pub(crate) fn alias_declarers_raw(&self, key: &str, day: Option<JournalDate>) -> Vec<PageId> {
        #[cfg(feature = "test-faults")]
        tine_base::cost_counters::name_index_read();
        self.aliases.alias_declarers(
            key,
            day,
            |k| self.format.parse_stem(k),
            |k| self.is_ordinary(k),
        )
    }

    pub(crate) fn is_ordinary(&self, key: &str) -> bool {
        match &self.ordinary {
            OrdinaryClaims::Parsed(owners) => owners.is_ordinary(key),
            OrdinaryClaims::Mask(mask) => mask.contains_key(key),
        }
    }

    pub(crate) fn opening_real_entry(&self, key: &str) -> Option<&PageEntry> {
        match &self.ordinary {
            OrdinaryClaims::Parsed(owners) => owners.opening_entry(key),
            OrdinaryClaims::Mask(_) => {
                let both = self
                    .physical
                    .both_buckets_by_key(&self.config.journals_dir, key);
                let first = both.first()?;
                self.claimant_at(&first.path)
            }
        }
    }

    pub(crate) fn exact_unique_physical_title(&self, title: &str) -> Option<&PageId> {
        let mut exact = [PageKind::Page, PageKind::Journal]
            .into_iter()
            .flat_map(|kind| self.physical.bucket_raw(title, kind))
            .filter(|entry| entry.name == title)
            .filter_map(|entry| entry.rel_path.as_ref());
        match (exact.next(), exact.next()) {
            (Some(id), None) => Some(id),
            _ => None,
        }
    }
}

pub(crate) fn select_claimants_from(
    lookup: &ClaimLookup<'_>,
    typed: impl FnOnce() -> Vec<PageEntry>,
    both: impl FnOnce() -> Vec<PageEntry>,
) -> Vec<PageEntry> {
    let mut entries = typed();
    entries.retain(|entry| lookup.holds(entry));
    if !entries.is_empty() && lookup.day.is_none() && lookup.kind.is_some() {
        // A name that is no day is one identity across both kinds.
        entries = both();
        entries.retain(|entry| lookup.holds(entry));
    }
    entries
}

pub(crate) fn rank_owner<'a>(
    dir: &str,
    claimants: &'a [PageEntry],
    declarers: &'a [PageId],
) -> Option<&'a PageId> {
    match claimants
        .iter()
        .min_by(|a, b| compare_page_claimants(dir, a, b))
    {
        Some(entry) => entry.rel_path.as_ref(),
        None => declarers.iter().min_by(|a, b| a.as_str().cmp(b.as_str())),
    }
}

/// Private-field post-rename owner simulation, constructed only by
/// [`Claims::simulate_owners`]. Replaces the public `NameOwners` struct literal.
#[derive(Clone, Debug)]
pub struct ClaimsOverlay {
    claimants: Vec<PageEntry>,
    declarers: Vec<PageId>,
    spellings: Vec<String>,
    journals_dir: String,
}

impl ClaimsOverlay {
    /// The opening page under this simulated claim set.
    pub fn opens(&self) -> Option<&PageId> {
        rank_owner(&self.journals_dir, &self.claimants, &self.declarers)
    }

    /// Reference spellings for this simulated name (including day spellings).
    pub fn spellings(&self) -> &[String] {
        &self.spellings
    }

    /// Remove claimants whose relative path satisfies `predicate`.
    pub fn retain_claimants(&mut self, mut predicate: impl FnMut(&PageEntry) -> bool) {
        self.claimants.retain(|entry| predicate(entry));
    }

    /// Apply a path relocation to matching claimants in the simulation.
    pub fn remap_claimant_paths(&mut self, mut remap: impl FnMut(&PageId) -> Option<PageId>) {
        for entry in &mut self.claimants {
            if let Some(id) = entry.rel_path.as_ref().and_then(&mut remap) {
                entry.rel_path = Some(id);
            }
        }
    }

    /// Merge claimants from another simulated overlay (e.g. a renamed source
    /// acquiring the destination name).
    pub fn extend_claimants_from(&mut self, other: &Self) {
        self.claimants.extend(other.claimants.iter().cloned());
    }

    /// Remove alias declarers where `predicate` is false.
    pub fn retain_declarers(&mut self, mut predicate: impl FnMut(&PageId) -> bool) {
        self.declarers.retain(|id| predicate(id));
    }

    /// Relocate alias declarers in place and normalize order/uniqueness.
    pub fn remap_declarers(&mut self, mut remap: impl FnMut(&PageId) -> PageId) {
        for id in &mut self.declarers {
            *id = remap(id);
        }
        self.declarers.sort_unstable();
        self.declarers.dedup();
    }

    /// Add a simulated ordinary-page claim relocated to `id` under `name`.
    pub fn add_moved_page_claim(&mut self, name: String, id: PageId) {
        self.claimants.push(PageEntry {
            name,
            kind: PageKind::Page,
            date_key: None,
            rel_path: Some(id),
            path: Default::default(),
        });
    }

    /// Add an alias declarer if not already present.
    pub fn add_declarer(&mut self, id: PageId) {
        if !self.declarers.contains(&id) {
            self.declarers.push(id);
        }
    }

    /// Merge alias declarers from another simulated overlay.
    pub fn extend_declarers_from(&mut self, other: &Self) {
        for id in &other.declarers {
            self.add_declarer(id.clone());
        }
    }

    /// Inspect current simulated declarers (read-only).
    pub fn declarers(&self) -> &[PageId] {
        &self.declarers
    }

    /// Inspect current simulated claimants (read-only).
    pub fn claimants(&self) -> &[PageEntry] {
        &self.claimants
    }
}
