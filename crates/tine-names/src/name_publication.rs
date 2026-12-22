use crate::claims::{text_lookup, Claims, PhysicalClaims};
use crate::identity::{Day, FileId, PageEntry, PageId, PageKind};
use crate::name_claims::OrdinaryClaims;
use crate::target::Inventory;
use crate::AliasClaims;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tine_base::format::Format;
use tine_base::key_fold::page_key;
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
        let claims = self
            .physical
            .all_entries()
            .filter_map(ClaimWire::of)
            .collect();
        let ordinary = match &self.ordinary {
            OrdinaryClaims::Parsed(owners) => owners.ordinary_keys().cloned().collect(),
            OrdinaryClaims::Mask(mask) => mask.iter().map(|(k, ())| k.clone()).collect(),
        };
        let owners = self
            .aliases
            .owner_rows()
            .flat_map(|(k, o)| o.values().map(move |(p, c)| (k.clone(), p.clone(), *c)))
            .collect();
        let days = self
            .aliases
            .by_day
            .iter()
            .flat_map(|(d, ks)| ks.iter().map(move |(k, c)| (*d, k.clone(), *c)))
            .collect();
        let dates = self
            .aliases
            .dates
            .iter()
            .map(|(k, (d, c))| (k.clone(), *d, *c))
            .collect();
        NameSnapshot {
            binding,
            sequence,
            settings: Settings::of(&self.config),
            claims,
            ordinary,
            owners,
            days,
            dates,
            unreadable: self.unreadable.as_ref().clone(),
        }
    }

    /// Exact-path claimant presentation for an already resolved owner.
    pub fn resolve_wire(&self, name: &str, journal: bool) -> ResolvedWire {
        let lookup = text_lookup(self.format(), name, Some(PageKind::from_journal(journal)));
        Inventory::new(self)
            .resolve_lookup(&lookup, name, journal)
            .to_wire_in(self)
    }
}

impl NameSnapshot {
    fn into_claims(self) -> Option<Claims> {
        let config = self.settings.into_config();
        let format = Arc::new(config.journal_format());
        let mut physical = PhysicalClaims::default();
        for wire in self.claims {
            let entry = wire.into_entry();
            if entry.path.as_os_str().is_empty() || physical.contains_path(&entry.path) {
                return None;
            }
            physical.patch_buckets(&config.journals_dir, true, &entry);
        }
        let physical = Arc::new(physical);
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
        let was = before.physical.claimant_at(path).and_then(ClaimWire::of);
        let now = after.physical.claimant_at(path).and_then(ClaimWire::of);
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
        let count = |c: &Claims| {
            c.aliases
                .owners
                .get(&key)
                .and_then(|o| o.get(path))
                .map_or(0, |(_, n)| *n)
        };
        let now = count(after);
        if count(before) != now {
            self.owners.push((key, rel.to_owned(), now));
        }
    }

    pub fn alias_day(&mut self, before: &Claims, after: &Claims, day: i64, key: String) {
        let count = |c: &Claims| {
            c.aliases
                .by_day
                .get(&day)
                .and_then(|ks| ks.get(&key))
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
        if !self.remove.is_empty() || !self.set.is_empty() {
            let physical = Arc::make_mut(&mut claims.physical);
            let journals_dir = &claims.config.journals_dir;
            for id in self.remove {
                let path = PathBuf::from(id.as_str());
                if let Some(existing) = physical.claimant_at(&path).cloned() {
                    physical.patch_buckets(journals_dir, false, &existing);
                }
            }
            for claim in self.set {
                let entry = claim.into_entry();
                physical.patch_buckets(journals_dir, true, &entry);
            }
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
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct NameDestination {
    pub(crate) path: PageId,
    pub(crate) title: String,
    pub(crate) kind: PageKind,
    pub(crate) day: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub(crate) diagnostic: Option<String>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "NameAnswer"))]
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
    #[cfg(feature = "test-faults")]
    tine_base::cost_counters::written_name_request();
    let lookup = text_lookup(claims.format(), text, None);
    let target = Inventory::new(claims).resolve_lookup(&lookup, text, lookup.day.is_some());
    let opened = target.opened_entry(claims);
    let title = opened
        .map(|e| e.name.as_str())
        .or_else(|| target.proposal().map(|p| p.name()))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| crate::PageKey::trim(text))
        .to_owned();
    let kind = opened
        .map(|e| e.kind)
        .or_else(|| target.proposal().map(|p| p.kind()))
        .unwrap_or_else(|| PageKind::from_journal(target.day().is_some()));
    let day = if target.file().is_some() {
        opened.and_then(|e| e.date_key)
    } else {
        target
            .proposal()
            .and_then(|p| p.day())
            .or_else(|| target.day())
            .map(Day::ordinal)
    };
    let identity = day.map_or_else(
        || format!("page:{}", page_key(&title)),
        |d| format!("day:{d}"),
    );
    WrittenTarget {
        identity,
        existing: target.is_existing() || target.is_alias(),
        path: target
            .file_or_proposed_path()
            .cloned()
            .expect("written target always has a file or proposal"),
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
        self.sequence = snapshot.sequence;
        // The held copy goes first: a window holds one index, never two.
        self.claims = None;
        self.claims = snapshot.into_claims();
        match self.claims {
            Some(_) => Install::Applied,
            None => Install::SnapshotRequired,
        }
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
