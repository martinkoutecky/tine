use crate::claims::{claim_lookup, ClaimLookup};
use crate::identity::{compare_page_claimants, Day, FileId, PageEntry, PageId, PageKind};
use crate::{AliasClaims, RealPageOwners};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use tine_base::key_fold::{key_boundary, page_key, PageKey};
use tine_base::persistent::Map;
use tine_config::date::{JournalDate, JournalFormat};
use tine_config::Config;

pub(crate) type ClaimantBuckets = Map<(bool, String), Vec<PageEntry>>;
pub(crate) type ClaimantByPath = Map<PathBuf, (PageKind, String)>;

/// In-place O(N log N) introsort (median-of-3 quicksort with heapsort fallback)
/// keeping `wasm-core` within its byte ceiling without sacrificing sort speed.
fn introsort<T, F: Fn(&T, &T) -> std::cmp::Ordering>(a: &mut [T], cmp: &F) {
    fn sift<T, F: Fn(&T, &T) -> std::cmp::Ordering>(a: &mut [T], mut root: usize, cmp: &F) {
        while 2 * root + 1 < a.len() {
            let mut child = 2 * root + 1;
            if child + 1 < a.len() && cmp(&a[child], &a[child + 1]).is_lt() {
                child += 1;
            }
            if cmp(&a[root], &a[child]).is_lt() {
                a.swap(root, child);
                root = child;
            } else {
                break;
            }
        }
    }
    fn sort<T, F: Fn(&T, &T) -> std::cmp::Ordering>(mut a: &mut [T], mut depth: u32, cmp: &F) {
        while a.len() > 16 {
            if depth == 0 {
                for start in (0..a.len() / 2).rev() {
                    sift(a, start, cmp);
                }
                for end in (1..a.len()).rev() {
                    a.swap(0, end);
                    sift(&mut a[..end], 0, cmp);
                }
                return;
            }
            depth -= 1;
            let (mid, last) = (a.len() / 2, a.len() - 1);
            if cmp(&a[mid], &a[0]).is_lt() {
                a.swap(0, mid);
            }
            if cmp(&a[last], &a[0]).is_lt() {
                a.swap(0, last);
            }
            if cmp(&a[last], &a[mid]).is_lt() {
                a.swap(mid, last);
            }
            a.swap(mid, last);
            let mut store = 0;
            for i in 0..last {
                if cmp(&a[i], &a[last]).is_lt() {
                    a.swap(i, store);
                    store += 1;
                }
            }
            a.swap(store, last);
            let (left, right) = a.split_at_mut(store);
            let right = &mut right[1..];
            if left.len() < right.len() {
                sort(left, depth, cmp);
                a = right;
            } else {
                sort(right, depth, cmp);
                a = left;
            }
        }
        for i in 1..a.len() {
            let mut j = i;
            while j > 0 && cmp(&a[j], &a[j - 1]).is_lt() {
                a.swap(j, j - 1);
                j -= 1;
            }
        }
    }
    let depth = 2 * (usize::BITS - a.len().leading_zeros());
    sort(a, depth, cmp);
}

/// Folded page key without heap allocation for ASCII inputs up to 128 bytes.
pub(crate) enum FoldedKey {
    Inline([u8; 128], u8),
    Heap(PageKey),
}

impl FoldedKey {
    #[inline(never)]
    pub(crate) fn fold(name: &str) -> Self {
        let trimmed = key_boundary(name);
        if trimmed.is_ascii() && trimmed.len() <= 128 {
            let mut buf = [0u8; 128];
            for (dst, &src) in buf.iter_mut().zip(trimmed.as_bytes()) {
                *dst = src.to_ascii_lowercase();
            }
            Self::Inline(buf, trimmed.len() as u8)
        } else {
            Self::Heap(page_key(name))
        }
    }

    #[inline]
    pub(crate) fn as_str(&self) -> &str {
        match self {
            Self::Inline(buf, len) => {
                std::str::from_utf8(&buf[..usize::from(*len)]).unwrap_or_default()
            }
            Self::Heap(key) => key.as_str(),
        }
    }
}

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
        let items: Vec<(Day, &'a PageEntry)> = entries
            .into_iter()
            .filter(|e| e.kind == PageKind::Journal && e.rel_path.is_some())
            .filter_map(|e| Some((Day::from_ordinal(e.date_key?).ok()?, e)))
            .collect();
        Self::finalize_days(journals_dir, items)
    }

    #[inline(never)]
    fn finalize_days(journals_dir: &str, mut items: Vec<(Day, &PageEntry)>) -> Self {
        introsort(&mut items, &|(da, a), (db, b)| {
            da.cmp(db)
                .then_with(|| compare_page_claimants(journals_dir, a, b))
        });
        let mut days: Vec<(Day, PageEntry)> = Vec::with_capacity(items.len());
        for (d, e) in items {
            if days.last().is_none_or(|(last, _)| *last != d) {
                days.push((d, e.clone()));
            }
        }
        Self {
            days: Arc::new(days),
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
            for entry in [
                current.physical.claimant_at(path),
                old.physical.claimant_at(path),
            ]
            .into_iter()
            .flatten()
            .filter(|e| e.kind == PageKind::Journal)
            {
                if let Some(day) = entry.date_key.and_then(|d| Day::from_ordinal(d).ok()) {
                    let winner = current
                        .physical
                        .day_winner_in_bucket(&current.format.title(day.date()), day)
                        .cloned();
                    self.set_day(day, winner);
                }
            }
        }
    }
}

/// Persistent physical claim buckets and lazy path index owned by `tine-names`.
///
/// Fields stay private so callers cannot forge buckets or bypass claimant ranking.
#[derive(Clone, Default)]
pub struct PhysicalClaims {
    pub(crate) buckets: ClaimantBuckets,
    pub(crate) paths: Arc<OnceLock<ClaimantByPath>>,
}

impl PhysicalClaims {
    /// Build ordered physical claim buckets in one pass; path index builds lazily on first path read.
    pub fn build(journals_dir: &str, entries: &[PageEntry]) -> Self {
        Self::build_from_iter(journals_dir, &mut entries.iter(), entries.len())
    }

    pub(crate) fn build_unique_buckets(journals_dir: &str, entries: &[PageEntry]) -> Option<Self> {
        let mut built = Self::default();
        for entry in entries {
            if entry.path.as_os_str().is_empty() || built.contains_path(&entry.path) {
                return None;
            }
            built.patch_buckets(journals_dir, true, entry);
        }
        Some(built)
    }

    #[inline(never)]
    fn build_from_iter<'a>(
        journals_dir: &str,
        entries: &mut dyn Iterator<Item = &'a PageEntry>,
        hint: usize,
    ) -> Self {
        let mut keyed: Vec<(bool, String, &'a PageEntry)> = Vec::with_capacity(hint);
        for entry in entries {
            keyed.push((
                entry.kind == PageKind::Journal,
                page_key(&entry.name).into_string(),
                entry,
            ));
        }
        introsort(&mut keyed, &|a, b| {
            (a.0, a.1.as_str())
                .cmp(&(b.0, b.1.as_str()))
                .then_with(|| compare_page_claimants(journals_dir, a.2, b.2))
        });
        let mut rows: Vec<((bool, String), Vec<PageEntry>)> = Vec::with_capacity(keyed.len());
        for (j, k, entry) in keyed {
            if let Some(last) = rows.last_mut().filter(|((lj, lk), _)| *lj == j && *lk == k) {
                last.1.push(entry.clone());
            } else {
                rows.push(((j, k), vec![entry.clone()]));
            }
        }
        Self {
            buckets: Map::from_sorted_unique(rows),
            paths: Arc::new(OnceLock::new()),
        }
    }

    #[inline(never)]
    fn paths_map(&self) -> &ClaimantByPath {
        self.paths.get_or_init(|| {
            let mut map = Map::new();
            for e in self.all_entries() {
                map.insert(e.path.clone(), (e.kind, e.name.clone()));
            }
            map
        })
    }

    #[inline(never)]
    fn paths_mut(&mut self) -> &mut ClaimantByPath {
        if Arc::get_mut(&mut self.paths)
            .and_then(OnceLock::get_mut)
            .is_none()
        {
            let map = self.paths_map().clone();
            self.paths = Arc::new(OnceLock::from(map));
        }
        Arc::get_mut(&mut self.paths)
            .and_then(OnceLock::get_mut)
            .unwrap()
    }

    pub(crate) fn patch_buckets(&mut self, journals_dir: &str, present: bool, entry: &PageEntry) {
        let path = &entry.path;
        let old = self.paths_mut().get(path).cloned();
        self.paths_mut().remove(path);
        if let Some((old_kind, old_name)) = old {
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
        if present {
            self.paths_mut()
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
    /// bucket order.
    pub fn patch(&self, journals_dir: &str, changes: &[(bool, PageEntry)]) -> Self {
        if changes.is_empty() {
            return self.clone();
        }
        let mut next = self.clone();
        for (present, entry) in changes {
            next.patch_buckets(journals_dir, *present, entry);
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
        let fresh: HashSet<&Path> = entries.iter().map(|e| e.path.as_path()).collect();
        let kept = self.buckets.values().flatten().filter(|row| {
            !fresh.contains(row.path.as_path()) && (row.kind != kind || !replace(row))
        });
        Self::build_from_iter(
            journals_dir,
            &mut kept.chain(entries),
            entries.len() + self.buckets.len(),
        )
    }

    /// The winning physical journal claimant for `day` inside `title`'s bucket.
    pub fn day_winner_in_bucket(&self, title: &str, day: Day) -> Option<&PageEntry> {
        self.bucket_raw(title, PageKind::Journal)
            .iter()
            .find(|e| e.date_key == Some(day.ordinal()) && e.rel_path.is_some())
    }

    /// Look up the physical entry indexed at filesystem `path`.
    pub fn claimant_at(&self, path: &Path) -> Option<&PageEntry> {
        let (kind, name) = self.paths_map().get(path)?;
        self.bucket_raw(name, *kind)
            .iter()
            .find(|entry| entry.path == path)
    }

    /// Whether `path` is present in the physical claim index.
    pub fn contains_path(&self, path: &Path) -> bool {
        self.paths_map().contains_key(path)
    }

    /// The recorded `(kind, effective_name)` for `path`, if present.
    pub fn name_of_path(&self, path: &Path) -> Option<(PageKind, &str)> {
        self.paths_map()
            .get(path)
            .map(|(kind, name)| (*kind, name.as_str()))
    }

    /// Iterate over all indexed physical page paths in this generation.
    pub fn all_paths(&self) -> impl Iterator<Item = &PathBuf> {
        self.paths_map().iter().map(|(path, _)| path)
    }

    /// Journal buckets with more than one claimant (for full snapshot reconciliation).
    pub fn contested_journal_buckets(&self) -> Vec<Vec<PageEntry>> {
        self.buckets
            .iter()
            .filter(|((is_journal, _), entries)| *is_journal && entries.len() > 1)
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
            let entries = [
                self.paths_map().get(path),
                old.and_then(|o| o.paths_map().get(path)),
            ];
            for (kind, name) in entries.into_iter().flatten() {
                if *kind == PageKind::Journal {
                    keys.insert((true, page_key(name).into_string()));
                }
            }
        }
        keys.into_iter()
            .filter_map(|k| self.buckets.get(&k).cloned())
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
        let key = FoldedKey::fold(name);
        self.get_bucket(key.as_str(), kind).is_some()
    }

    /// Persistent map clones for launch-checkpoint serialization (FORMAT 47).
    /// Carries no construction authority.
    pub fn checkpoint_maps(
        &self,
    ) -> (
        Map<(bool, String), Vec<PageEntry>>,
        Map<PathBuf, (PageKind, String)>,
    ) {
        (self.buckets.clone(), self.paths_map().clone())
    }

    /// Reconstruct physical claims from a verified launch checkpoint (FORMAT 47),
    /// restoring local paths under `root`.
    pub fn from_checkpoint_maps(
        root: &Path,
        buckets: &Map<(bool, String), Vec<PageEntry>>,
        paths: &Map<PathBuf, (PageKind, String)>,
    ) -> Self {
        let rows = buckets
            .iter()
            .map(|(k, entries)| {
                let restored = entries
                    .iter()
                    .cloned()
                    .map(|mut e| {
                        if e.rel_path.is_some() {
                            e.path = root.join(e.rel_path_str());
                        }
                        e
                    })
                    .collect();
                (k.clone(), restored)
            })
            .collect();
        Self {
            buckets: Map::from_sorted_unique(rows),
            paths: Arc::new(OnceLock::from(paths.clone())),
        }
    }

    fn get_bucket(&self, key: &str, kind: PageKind) -> Option<&[PageEntry]> {
        let j = kind == PageKind::Journal;
        self.buckets
            .get_by(|(bj, bk)| (j, key).cmp(&(*bj, bk.as_str())))
            .map(Vec::as_slice)
    }

    pub(crate) fn bucket_raw(&self, name: &str, kind: PageKind) -> &[PageEntry] {
        let key = FoldedKey::fold(name);
        self.bucket_by_key(key.as_str(), kind)
    }

    pub(crate) fn bucket_by_key(&self, key: &str, kind: PageKind) -> &[PageEntry] {
        #[cfg(feature = "test-faults")]
        tine_base::cost_counters::name_index_read();
        self.get_bucket(key, kind).unwrap_or_default()
    }

    pub(crate) fn both_buckets(&self, journals_dir: &str, name: &str) -> Vec<PageEntry> {
        let key = FoldedKey::fold(name);
        self.both_buckets_by_key(journals_dir, key.as_str())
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

    /// Borrow the underlying physical claim tables for snapshot adoption and diffing.
    pub fn physical(&self) -> &Arc<PhysicalClaims> {
        &self.physical
    }

    /// Borrow the captured graph configuration.
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Borrow the captured journal format.
    pub fn format(&self) -> &JournalFormat {
        &self.format
    }

    /// Look up the discovered physical entry for graph-relative `id`.
    pub fn claimant_by_id(&self, id: &PageId) -> Option<&PageEntry> {
        self.physical.claimant_at(&self.root.join(id.as_str()))
    }

    /// Winning physical claimant for a folded page key and kind.
    pub fn winner_by_key(&self, key: &str, kind: PageKind) -> Option<&PageEntry> {
        self.physical.bucket_by_key(key, kind).first()
    }

    /// All physical claimants (across both kinds) claiming `name`, in claimant order.
    pub fn claimants_named(&self, name: &str) -> Vec<PageEntry> {
        self.physical.both_buckets(&self.config.journals_dir, name)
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
    ) -> Option<&PageEntry> {
        let holds = |entry: &PageEntry| day.is_none_or(|d| entry.date_key == Some(d.ordinal()));
        self.physical
            .bucket_raw(name, kind)
            .iter()
            .find(|entry| holds(entry))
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

    /// Physical conflict buckets (more than one claimant across kinds).
    pub fn conflict_groups(&self, names: Option<&[String]>) -> Vec<Vec<PageEntry>> {
        self.physical
            .conflict_groups(&self.config.journals_dir, names)
    }

    /// Create an isolated simulated-owner overlay for rename/merge retarget analysis.
    /// Replaces public `NameOwners` literals.
    pub fn simulate_owners(&self, name: &str) -> ClaimsOverlay {
        let lookup = claim_lookup(&self.format, name, PageKind::Page);
        let day = lookup.day.map(JournalDate::from_ordinal);
        let spellings = match day {
            Some(day) => {
                let mut seen = HashSet::new();
                std::iter::once(lookup.name.as_ref().to_owned())
                    .chain(self.format.spellings(day))
                    .chain(std::iter::once(name.to_owned()))
                    .map(|s| page_key(&s).into_string())
                    .filter(|k| seen.insert(k.clone()))
                    .collect()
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
        let both = || {
            self.physical
                .both_buckets(&self.config.journals_dir, &lookup.name)
        };
        select_claimants_from(
            lookup,
            || match lookup.kind {
                Some(kind) => self.physical.bucket_raw(&lookup.name, kind).to_vec(),
                None => both(),
            },
            both,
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
            OrdinaryClaims::Mask(_) => [PageKind::Page, PageKind::Journal]
                .into_iter()
                .filter_map(|kind| self.physical.bucket_by_key(key, kind).first())
                .min_by(|a, b| compare_page_claimants(&self.config.journals_dir, a, b)),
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

    /// Inspect current simulated declarers (read-only).
    pub fn declarers(&self) -> &[PageId] {
        &self.declarers
    }
}
