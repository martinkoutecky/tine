use crate::claims::{Claims, DayIndex, PhysicalClaims};
use crate::identity::{
    compare_page_claimants, persisted_journal, persisted_page, written, Day, FileId, PageEntry,
    PageId, PageKind,
};
use crate::name_claims::OrdinaryClaims;
use crate::target::Inventory;
use crate::AliasClaims;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tine_base::format::Format;
use tine_base::key_fold::page_key;
use tine_base::persistent::Map;
use tine_config::{Config, FileNameFormat};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
struct ClaimWire(String, bool, Option<i64>, PageId);

impl ClaimWire {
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
            kind: PageKind::from_journal(journal),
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
    claims: Vec<ClaimWire>,
    ordinary: Vec<String>,
    owners: Vec<OwnerMembership>,
    days: Vec<DayMembership>,
    dates: Vec<DateState>,
    unreadable: Vec<(FileId, String)>,
}

impl Claims {
    /// O(files + alias memberships + day edges), for bind and reset only.
    pub fn snapshot(&self, binding: u64, sequence: u64) -> NameSnapshot {
        NameSnapshot {
            binding,
            sequence,
            settings: Settings::of(&self.config),
            claims: self
                .physical
                .all_entries()
                .filter_map(ClaimWire::of)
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
    pub fn resolve_wire(&self, name: &str, journal: bool) -> ResolvedWire {
        let addr = if journal {
            persisted_journal(name)
        } else {
            persisted_page(name)
        };
        Inventory::new(self).resolve(&addr).to_wire_in(self)
    }
}

impl NameSnapshot {
    fn into_claims(self) -> Option<Claims> {
        let config = self.settings.into_config();
        let format = Arc::new(config.journal_format());
        let mut by_bucket: BTreeMap<_, Vec<_>> = BTreeMap::new();
        let mut paths = BTreeMap::new();
        let mut all_entries = Vec::with_capacity(self.claims.len());
        for claim in self.claims {
            let entry = claim.into_entry();
            if entry.path.as_os_str().is_empty()
                || paths
                    .insert(entry.path.clone(), (entry.kind, entry.name.clone()))
                    .is_some()
            {
                return None;
            }
            all_entries.push(entry.clone());
            by_bucket
                .entry((
                    entry.kind == PageKind::Journal,
                    page_key(&entry.name).into_string(),
                ))
                .or_default()
                .push(entry);
        }
        for bucket in by_bucket.values_mut() {
            bucket.sort_by(|a, b| compare_page_claimants(&config.journals_dir, a, b));
        }
        let days = DayIndex::from_entries(&config.journals_dir, all_entries.iter());
        let physical = Arc::new(PhysicalClaims {
            buckets: Map::from_sorted_unique(by_bucket.into_iter().collect()),
            paths: Map::from_sorted_unique(paths.into_iter().collect()),
            days,
        });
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
        Some(Claims {
            root: PathBuf::new(),
            config: Arc::new(config),
            format,
            physical,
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
    set: Vec<ClaimWire>,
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
    pub fn physical(&mut self, before: &Claims, after: &Claims, path: &Path) {
        let was = before.claimant_at(path).and_then(ClaimWire::of);
        let now = after.claimant_at(path).and_then(ClaimWire::of);
        if was == now {
            return;
        }
        if let Some(claim) = now {
            self.set.push(claim);
        } else if let Some(ClaimWire(_, _, _, id)) = was {
            self.remove.push(id);
        }
    }

    pub fn ordinary(&mut self, before: &Claims, after: &Claims, keys: BTreeSet<String>) {
        self.ordinary.extend(keys.into_iter().filter_map(|key| {
            let now = after.is_ordinary(&key);
            (before.is_ordinary(&key) != now).then_some((key, now))
        }));
    }

    /// One member in an alias bucket. A hot key never copies the rest of its owners.
    pub fn alias_owner(
        &mut self,
        before: &Claims,
        after: &Claims,
        key: String,
        path: &Path,
        rel: &str,
    ) {
        let count = |claims: &Claims| {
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

    pub fn alias_day(&mut self, before: &Claims, after: &Claims, day: i64, key: String) {
        let count = |claims: &Claims| {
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

    pub fn alias_date(&mut self, before: &Claims, after: &Claims, key: String) {
        let was = before.aliases.dates.get(&key);
        let now = after.aliases.dates.get(&key);
        if was != now {
            let (day, count) = now.copied().unwrap_or_default();
            self.dates.push((key, day, count));
        }
    }

    pub fn diagnostics(&mut self, before: &Claims, after: &Claims) {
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

    fn apply(self, claims: &mut Claims) {
        let mut changes = Vec::with_capacity(self.remove.len() + self.set.len());
        for id in self.remove {
            let path = PathBuf::from(id.as_str());
            if let Some(existing) = claims.claimant_at(&path).cloned() {
                changes.push((false, existing));
            }
        }
        for claim in self.set {
            changes.push((true, claim.into_entry()));
        }
        if !changes.is_empty() {
            let next = claims.physical.patch(&claims.config.journals_dir, &changes);
            claims.physical = Arc::new(next);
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

impl NameDestination {
    pub(crate) fn new(
        path: PageId,
        title: String,
        kind: PageKind,
        day: Option<i64>,
        diagnostic: Option<String>,
    ) -> Self {
        Self {
            path,
            title,
            kind,
            day,
            diagnostic,
        }
    }
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ResolvedWire {
    Existing {
        id: PageId,
        others: Vec<PageId>,
        destination: Option<NameDestination>,
        day: Option<i64>,
    },
    Alias {
        owners: Vec<PageId>,
        destination: Option<NameDestination>,
        day: Option<i64>,
    },
    Absent {
        id: PageId,
        day: Option<i64>,
    },
    Unknown,
}

/// What written text opens: the identity (`day:<n>` or `page:<key>`), the
/// file or proposed path, the shown title, the kind and the day.
#[derive(Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct WrittenTarget {
    pub identity: String,
    pub existing: bool,
    pub path: PageId,
    pub title: String,
    pub kind: PageKind,
    pub day: Option<i64>,
}

fn resolve_written(claims: &Claims, text: &str) -> WrittenTarget {
    let target = Inventory::new(claims).resolve(&written(text));
    let pres = Inventory::new(claims).presentation(&target);
    let title = if pres.title().is_empty() {
        text.trim().to_owned()
    } else {
        pres.title().to_owned()
    };
    let day = pres.day().map(Day::ordinal);
    let kind = pres.kind();
    let identity = day.map_or_else(
        || format!("page:{}", page_key(&title)),
        |day| format!("day:{day}"),
    );
    let existing = pres.existing();
    let path = target
        .file_or_proposed_path()
        .cloned()
        .expect("written target always has a file or proposal");
    WrittenTarget {
        identity,
        existing,
        path,
        title,
        kind,
        day,
    }
}

/// A window's copy of one binding, with a high-water mark for gap recovery.
pub struct NameIndex {
    binding: u64,
    sequence: u64,
    claims: Option<Claims>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Install {
    Applied,
    Ignored,
    SnapshotRequired,
}

impl NameIndex {
    /// The held snapshot's answer to written text; `None` before a snapshot.
    pub fn resolve_written(&self, text: &str) -> Option<WrittenTarget> {
        Some(resolve_written(self.claims.as_ref()?, text))
    }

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

    pub fn resolve(&self, name: &str, journal: bool) -> ResolvedWire {
        self.claims
            .as_ref()
            .map_or(ResolvedWire::Unknown, |claims| {
                claims.resolve_wire(name, journal)
            })
    }
}
