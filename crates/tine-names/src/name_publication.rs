use crate::name_claims::{ClaimantMap, OrdinaryClaims};
use crate::{
    compare_page_claimants, page_key, AliasClaims, FileId,
    Identity, Inventory, PageEntry, PageId, PageKind, Resolved,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tine_base::{format::Format, persistent::Map};
use tine_config::{Config, FileNameFormat};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
struct Claim(String, bool, Option<i64>, PageId);

impl Claim {
    fn of(entry: &PageEntry) -> Option<Self> {
        Some(Self(
            entry.name.clone(),
            entry.kind == PageKind::Journal,
            entry.date_key,
            entry.rel_path.clone()?,
        ))
    }

    fn into_entry(self) -> PageEntry {
        let Self(name, journal, date_key, id) = self;
        PageEntry {
            name,
            kind: if journal {
                PageKind::Journal
            } else {
                PageKind::Page
            },
            date_key,
            path: PathBuf::from(id.as_str()),
            rel_path: Some(id),
        }
    }
}

#[derive(Deserialize, Serialize)]
struct Settings {
    pages: String,
    journals: String,
    preferred: Format,
    triple_lowbar: bool,
    journal_file: Option<String>,
    journal_title: Option<String>,
}

impl Settings {
    fn of(config: &Config) -> Self {
        Self {
            pages: config.pages_dir.clone(),
            journals: config.journals_dir.clone(),
            preferred: config.preferred_format,
            triple_lowbar: config.file_name_format == FileNameFormat::TripleLowbar,
            journal_file: config.journal_file_name_format.clone(),
            journal_title: config.journal_page_title_format.clone(),
        }
    }

    fn into_config(self) -> Config {
        let mut config = Config::default();
        config.pages_dir = self.pages;
        config.journals_dir = self.journals;
        config.preferred_format = self.preferred;
        config.file_name_format = if self.triple_lowbar {
            FileNameFormat::TripleLowbar
        } else {
            FileNameFormat::Legacy
        };
        config.journal_file_name_format = self.journal_file;
        config.journal_page_title_format = self.journal_title;
        config
    }
}

type OwnerMembership = (String, String, u32);
type DayMembership = (i64, String, u32);
type DateState = (String, i64, u32);

/// One full captured answer, including the held edge state and ordinary mask.
#[derive(Deserialize, Serialize)]
pub struct NameSnapshot {
    binding: u64,
    sequence: u64,
    settings: Settings,
    claims: Vec<Claim>,
    ordinary: Vec<String>,
    owners: Vec<OwnerMembership>,
    days: Vec<DayMembership>,
    dates: Vec<DateState>,
    unreadable: Vec<(FileId, String)>,
}

impl Inventory {
    /// O(files + alias memberships + day edges), for bind and reset only.
    pub fn snapshot(&self, binding: u64, sequence: u64) -> NameSnapshot {
        NameSnapshot {
            binding,
            sequence,
            settings: Settings::of(&self.config),
            claims: self
                .claimants
                .values()
                .flatten()
                .filter_map(Claim::of)
                .collect(),
            ordinary: match &self.ordinary {
                OrdinaryClaims::Parsed(owners) => owners.ordinary_keys().cloned().collect(),
                OrdinaryClaims::Mask(mask) => mask.iter().map(|(key, ())| key.clone()).collect(),
            },
            owners: self
                .aliases
                .owner_rows()
                .flat_map(|(key, owners)| {
                    owners
                        .values()
                        .map(move |(path, count)| (key.clone(), path.clone(), *count))
                })
                .collect(),
            days: self
                .aliases
                .by_day
                .iter()
                .flat_map(|(day, keys)| {
                    keys.iter()
                        .map(move |(key, count)| (*day, key.clone(), *count))
                })
                .collect(),
            dates: self
                .aliases
                .dates
                .iter()
                .map(|(key, (day, count))| (key.clone(), *day, *count))
                .collect(),
            unreadable: self.unreadable.as_ref().clone(),
        }
    }

    /// Exact-path claimant presentation for an already resolved owner.
    pub fn resolve_wire(&self, name: &str) -> ResolvedWire {
        self.request_wire(crate::Request::Name(name))
    }

    fn request_wire(&self, request: crate::Request<'_>) -> ResolvedWire {
        let target = self.resolve(request).unwrap();
        let day = target.identity().day();
        let identity = target.identity().clone();
        let destination = |id: &PageId| {
            let entry = self.claimant_at(&self.root.join(id.as_str()))?;
            let diagnostic = self
                .unreadable
                .binary_search_by(|(file, _)| file.as_str().cmp(id.as_str()))
                .ok()
                .map(|i| self.unreadable[i].1.clone());
            Some(NameDestination {
                path: id.clone(),
                title: entry.name.clone(),
                kind: entry.kind,
                day: entry.date_key,
                diagnostic,
            })
        };
        match target.into_answer() {
            Resolved::Existing { id, others } => ResolvedWire::Existing {
                destination: destination(&id),
                id,
                others,
                day,
                identity,
            },
            Resolved::Alias { owners } => ResolvedWire::Alias {
                destination: owners.first().and_then(destination),
                owners,
                day,
                identity,
            },
            Resolved::Absent { id } => ResolvedWire::Absent { id, day, identity },
        }
    }
}

impl NameSnapshot {
    fn into_claims(self) -> Option<Inventory> {
        let config = self.settings.into_config();
        let format = Arc::new(config.journal_format());
        let mut by_bucket: BTreeMap<_, Vec<_>> = BTreeMap::new();
        let mut paths = BTreeMap::new();
        for claim in self.claims {
            let entry = claim.into_entry();
            if entry.path.as_os_str().is_empty()
                || paths
                    .insert(entry.path.clone(), (entry.kind, entry.name.clone()))
                    .is_some()
            {
                return None;
            }
            by_bucket
                .entry((entry.kind == PageKind::Journal, page_key(&entry.name)))
                .or_default()
                .push(entry);
        }
        let mut aliases = AliasClaims::default();
        for (key, path, count) in self.owners {
            aliases.set_owner(key, path, count);
        }
        for (day, key, count) in self.days {
            aliases.set_day(day, key, count);
        }
        aliases.dates = self
            .dates
            .into_iter()
            .map(|(key, day, count)| (key, (day, count)))
            .collect();
        Some(Inventory {
            root: PathBuf::new(),
            config: Arc::new(config),
            format,
            claimants: Arc::new(Map::from_sorted_unique(by_bucket.into_iter().collect())),
            paths: Arc::new(Map::from_sorted_unique(paths.into_iter().collect())),
            ordinary: OrdinaryClaims::Mask(
                self.ordinary.into_iter().map(|key| (key, ())).collect(),
            ),
            aliases,
            unreadable: Arc::new(self.unreadable),
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct NameEdits {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    remove: Vec<PageId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    set: Vec<Claim>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    ordinary: Vec<(String, bool)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    owners: Vec<OwnerMembership>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    days: Vec<DayMembership>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    dates: Vec<DateState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    unreadable: Option<Vec<(FileId, String)>>,
}

impl NameEdits {
    /// Compare only files whose discovery claim may have changed.
    pub fn physical(&mut self, before: &Inventory, after: &Inventory, path: &Path) {
        let was = before.claimant_at(path).and_then(Claim::of);
        let now = after.claimant_at(path).and_then(Claim::of);
        if was == now {
            return;
        }
        if let Some(claim) = now {
            self.set.push(claim);
        } else if let Some(Claim(_, _, _, id)) = was {
            self.remove.push(id);
        }
    }

    pub fn ordinary(&mut self, before: &Inventory, after: &Inventory, keys: BTreeSet<String>) {
        self.ordinary.extend(keys.into_iter().filter_map(|key| {
            let now = after.is_ordinary(&key);
            (before.is_ordinary(&key) != now).then_some((key, now))
        }));
    }

    /// One member in an alias bucket. A hot key never copies the rest of its owners.
    pub fn alias_owner(
        &mut self,
        before: &Inventory,
        after: &Inventory,
        key: String,
        path: &Path,
        rel: &str,
    ) {
        let count = |claims: &Inventory| {
            claims
                .aliases
                .owners
                .get(&key)
                .and_then(|owners| owners.get(path))
                .map_or(0, |(_, count)| *count)
        };
        let now = count(after);
        if count(before) != now {
            self.owners.push((key, rel.to_owned(), now));
        }
    }

    pub fn alias_day(&mut self, before: &Inventory, after: &Inventory, day: i64, key: String) {
        let count = |claims: &Inventory| {
            claims
                .aliases
                .by_day
                .get(&day)
                .and_then(|keys| keys.get(&key))
                .copied()
                .unwrap_or_default()
        };
        let now = count(after);
        if count(before) != now {
            self.days.push((day, key, now));
        }
    }

    pub fn alias_date(&mut self, before: &Inventory, after: &Inventory, key: String) {
        let was = before.aliases.dates.get(&key);
        let now = after.aliases.dates.get(&key);
        if was != now {
            let (day, count) = now.copied().unwrap_or_default();
            self.dates.push((key, day, count));
        }
    }

    pub fn diagnostics(&mut self, before: &Inventory, after: &Inventory) {
        if before.unreadable != after.unreadable {
            self.unreadable = Some(after.unreadable.as_ref().clone());
        }
    }

    pub fn is_empty(&self) -> bool {
        self.remove.is_empty()
            && self.set.is_empty()
            && self.ordinary.is_empty()
            && self.owners.is_empty()
            && self.days.is_empty()
            && self.dates.is_empty()
            && self.unreadable.is_none()
    }

    fn apply(self, claims: &mut Inventory) {
        let paths = Arc::make_mut(&mut claims.paths);
        let buckets = Arc::make_mut(&mut claims.claimants);
        for id in self.remove {
            remove_claim(buckets, paths, Path::new(id.as_str()));
        }
        for claim in self.set {
            let entry = claim.into_entry();
            remove_claim(buckets, paths, &entry.path);
            paths.insert(entry.path.clone(), (entry.kind, entry.name.clone()));
            let key = (entry.kind == PageKind::Journal, page_key(&entry.name));
            let mut bucket = buckets.get(&key).cloned().unwrap_or_default();
            let index = bucket.partition_point(|other| {
                compare_page_claimants(&claims.config.journals_dir, other, &entry).is_lt()
            });
            bucket.insert(index, entry);
            buckets.insert(key, bucket);
        }
        let OrdinaryClaims::Mask(mask) = &mut claims.ordinary else {
            unreachable!()
        };
        for (key, ordinary) in self.ordinary {
            if ordinary {
                mask.insert(key, ());
            } else {
                mask.remove(&key);
            }
        }
        for (key, path, count) in self.owners {
            claims.aliases.set_owner(key, path, count);
        }
        for (day, key, count) in self.days {
            claims.aliases.set_day(day, key, count);
        }
        for (key, day, count) in self.dates {
            if count == 0 {
                claims.aliases.dates.remove(&key);
            } else {
                claims.aliases.dates.insert(key, (day, count));
            }
        }
        if let Some(unreadable) = self.unreadable {
            claims.unreadable = Arc::new(unreadable);
        }
    }
}

fn remove_claim(buckets: &mut ClaimantMap, paths: &mut crate::ClaimantPaths, path: &Path) {
    let Some((kind, name)) = paths.get(path) else {
        return;
    };
    let key = (*kind == PageKind::Journal, page_key(name));
    paths.remove(path);
    if let Some(bucket) = buckets.get_mut(&key) {
        bucket.retain(|entry| entry.path != path);
        if bucket.is_empty() {
            buckets.remove(&key);
        }
    }
}

/// One ordered update or a request to replace the index from a fresh snapshot.
#[derive(Deserialize, Serialize)]
pub struct NameDelta {
    binding: u64,
    from: u64,
    to: u64,
    edits: Option<Arc<NameEdits>>,
}

impl NameDelta {
    pub fn new(binding: u64, from: u64, to: u64, edits: Option<Arc<NameEdits>>) -> Self {
        Self {
            binding,
            from,
            to,
            edits,
        }
    }
}

/// Exact-path presentation is independent of the written name's requested day.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct NameDestination {
    path: PageId,
    title: String,
    kind: PageKind,
    day: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    diagnostic: Option<String>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ResolvedWire {
    Existing {
        id: PageId,
        others: Vec<PageId>,
        destination: Option<NameDestination>,
        day: Option<i64>,
        identity: Identity,
    },
    Alias {
        owners: Vec<PageId>,
        destination: Option<NameDestination>,
        day: Option<i64>,
        identity: Identity,
    },
    Absent {
        id: PageId,
        day: Option<i64>,
        identity: Identity,
    },
    Unknown,
}

/// A window's copy of one binding, with a high-water mark for gap recovery.
pub struct NameIndex {
    binding: u64,
    sequence: u64,
    claims: Option<Inventory>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Install {
    Applied,
    Ignored,
    SnapshotRequired,
}

impl NameIndex {
    pub fn new(binding: u64) -> Self {
        Self {
            binding,
            sequence: 0,
            claims: None,
        }
    }

    pub fn load(&mut self, snapshot: NameSnapshot) -> Install {
        if snapshot.binding != self.binding
            || snapshot.sequence < self.sequence
            || (snapshot.sequence == self.sequence && self.claims.is_some())
        {
            return Install::Ignored;
        }
        let sequence = snapshot.sequence;
        let Some(claims) = snapshot.into_claims() else {
            return Install::SnapshotRequired;
        };
        self.sequence = sequence;
        self.claims = Some(claims);
        Install::Applied
    }

    pub fn apply(&mut self, delta: NameDelta) -> Install {
        if delta.binding != self.binding || delta.to <= self.sequence {
            return Install::Ignored;
        }
        let current = self.sequence;
        self.sequence = delta.to;
        if let (Some(claims), Some(edits)) = (&mut self.claims, delta.edits) {
            if delta.from == current {
                let edits = Arc::unwrap_or_clone(edits);
                edits.apply(claims);
                return Install::Applied;
            }
        }
        self.claims = None;
        Install::SnapshotRequired
    }

    pub fn resolve(&self, name: &str) -> ResolvedWire {
        self.resolve_request(crate::Request::Name(name))
    }

    pub fn resolve_legacy_journal(&self, name: &str) -> ResolvedWire {
        self.resolve_request(crate::Request::LegacyJournal(name))
    }

    fn resolve_request(&self, request: crate::Request<'_>) -> ResolvedWire {
        self.claims
            .as_ref()
            .map_or(ResolvedWire::Unknown, |claims| claims.request_wire(request))
    }
}
