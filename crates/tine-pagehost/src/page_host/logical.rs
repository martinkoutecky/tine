//! A key's draft view: the per-page index over the durable draft census
//! (M4), split from `mod.rs` along that seam.
use super::*;

/// The vehicles holding each page's newest record, by one pass.
pub(super) fn newest_vehicles(scan: &drafts::Scan) -> BTreeMap<&str, Vec<&str>> {
    let mut vehicles: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (name, records) in &scan.files {
        for record in records {
            if scan.logical[&record.page].wseq == record.wseq {
                vehicles.entry(&record.page).or_default().push(name);
            }
        }
    }
    vehicles
}

/// RENAME-COST L1: whether a page held as `page` still owes the publication
/// of an operation record at `version`.
pub(super) fn owes(page: Option<&Page>, version: u64) -> bool {
    page.is_some_and(|p| p.risk && !p.conflict && p.version == version)
}

/// RENAME-COST L1: a durable operation vehicle retires whole once none of
/// its pages still owes the publication of its record.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct LiveOp {
    /// Each page the vehicle names, at its record's version.
    pub(super) versions: BTreeMap<PageKey, u64>,
    /// Pages held at risk, without a conflict, at their record's version:
    /// the operation's saves still to publish.
    pub(super) owed: BTreeSet<PageKey>,
    /// It removes a page beside a written one (a rename or a merge): its
    /// records leave together, never as separate copies.
    pub(super) moves: bool,
}

/// A host's test-only schedule knobs.
#[cfg(test)]
#[derive(Clone, Default)]
pub(super) struct TestKnobs {
    /// Q-P2b-4's deterministic schedules: no admitted request applies and the
    /// draft worker does not advance while set.
    pub(super) paused: bool,
    /// A window Submit keeps the edit debounce, as before PERF-FIXES D1, for
    /// a test whose scenario needs a submitted page to stay dirty (unsaved
    /// or closed before its save). Production submits save at once.
    pub(super) submits_wait: bool,
    /// `begin_draft`: the model's single-page `draftSync`, which never
    /// retires an operation vehicle whole.
    pub(super) single_page_drafts: bool,
    /// `delete_loaded`: the s2 model's `opDelete`, which refuses a page the
    /// host does not hold instead of loading it.
    pub(super) loaded_deletes: bool,
    /// `advance_save_at`: the path's external-write epoch the model's
    /// conformance promise reads from `Published` (a ghost; production has
    /// none).
    pub(super) epoch: u64,
}

impl<F: HostIo> Host<F> {
    /// A window Submit's page (PERF-FIXES D1): the window already waited for
    /// the end of the typing burst (400 ms, 1 s at most), so its save skips
    /// the host's edit debounce. One owner of "when to save" per edit kind.
    pub(super) fn set_submitted(&mut self, key: &str, page: Page) {
        self.set_page(key, Some(page));
        #[cfg(test)]
        if self.test.submits_wait {
            return;
        }
        self.changed.insert(key.into(), true);
    }

    /// RENAME-COST L1, at `stop`: no page is held, so none owes an
    /// operation's publication.
    pub(super) fn release_owed(&mut self) {
        for op in self.live_ops.values_mut() {
            op.owed.clear();
        }
    }

    /// Apply the adapter's durable census changes to the draft index.
    pub(super) fn sync_drafts(&mut self) {
        for (name, bytes) in self.fs.draft_changes() {
            let bytes = bytes.as_deref();
            if bytes.and_then(drafts::pairs_of).is_some() {
                self.moving.insert(name.clone());
            } else {
                self.moving.remove(&name);
            }
            let records = bytes.and_then(|bytes| drafts::vehicle(&name, bytes));
            self.index_vehicle(name, records);
        }
    }

    /// Install or remove vehicle `name` in `drafts`, keeping the per-page
    /// index exact: a removed winning record is recomputed from the page's
    /// remaining vehicles. Every page either version names is marked.
    pub(super) fn index_vehicle(&mut self, name: String, records: Option<Vec<Record>>) {
        let old = match records {
            Some(records) => self.drafts.insert(name.clone(), records),
            None => self.drafts.remove(&name),
        };
        let mut stale = BTreeSet::new();
        for record in old.iter().flatten() {
            work(Work::DraftRecords, 1);
            self.mark(&record.page);
            if let Some(names) = self.vehicles_of.get_mut(&record.page) {
                names.remove(&name);
                if names.is_empty() {
                    self.vehicles_of.remove(&record.page);
                }
            }
            if self
                .durable
                .get(&record.page)
                .is_some_and(|winner| winner.wseq == record.wseq)
            {
                stale.insert(record.page.clone());
            }
        }
        let new = self.drafts.get(&name).cloned().unwrap_or_default();
        for record in new {
            work(Work::DraftRecords, 1);
            self.mark(&record.page);
            let names = self.vehicles_of.entry(record.page.clone()).or_default();
            names.insert(name.clone());
            if !stale.contains(&record.page)
                && self
                    .durable
                    .get(&record.page)
                    .is_none_or(|winner| record.wseq > winner.wseq)
            {
                self.durable.insert(record.page.clone(), record);
            }
        }
        for page in stale {
            self.reindex(&page);
        }
        self.index_op(&name);
    }

    /// RENAME-COST L1: recompute operation vehicle `name`'s entry in
    /// `live_ops` from `drafts` and `pages` (dropped once it is gone).
    pub(super) fn index_op(&mut self, name: &str) {
        let records = self.drafts.get(name).filter(|_| name.starts_with("op-"));
        let Some(records) = records else {
            self.live_ops.remove(name);
            return;
        };
        let versions: BTreeMap<PageKey, u64> = records
            .iter()
            .inspect(|_| work(Work::DraftRecords, 1))
            .map(|r| (r.page.clone(), r.version))
            .collect();
        let owed = versions
            .iter()
            .filter(|(key, version)| owes(self.pages.get(*key), **version))
            .map(|(key, _)| key.clone())
            .collect();
        let moves = self.moving.contains(name);
        self.live_ops.insert(
            name.into(),
            LiveOp {
                versions,
                owed,
                moves,
            },
        );
    }

    /// RENAME-COST L1: keep the owed sets of `key`'s operation vehicles in
    /// step with its page. A vehicle whose owed set empties or fills marks
    /// all its pages: their draft candidacy depends on it (`op_waits`).
    pub(super) fn reindex_owed(&mut self, key: &str) {
        let ops = self.vehicles_of.get(key).into_iter().flatten();
        let ops: Vec<String> = ops.filter(|n| n.starts_with("op-")).cloned().collect();
        for name in ops {
            let Some(op) = self.live_ops.get_mut(&name) else {
                continue;
            };
            let idle = op.owed.is_empty();
            if owes(self.pages.get(key), op.versions[key]) {
                op.owed.insert(key.into());
            } else {
                op.owed.remove(key);
            }
            if idle != op.owed.is_empty() {
                let pages: Vec<PageKey> = op.versions.keys().cloned().collect();
                for page in pages {
                    self.mark(&page);
                }
            }
        }
    }

    /// RENAME-COST L1: the operation vehicle holding a record of `key`.
    /// Outside a running worker there is at most one unpaired one: an
    /// operation install absorbs its pages' older unpaired vehicle before it
    /// finishes, and launch explodes every vehicle (pinned by
    /// `rename_cost_an_op_absorbing_an_older_op_keeps_published_bytes_at_every_cut`).
    /// A rename's vehicle may share a page with that one, which is preferred.
    pub(super) fn live_op(&self, key: &str) -> Option<String> {
        let names = self.vehicles_of.get(key).into_iter().flatten();
        let mut ops = names.filter(|n| n.starts_with("op-"));
        let ops: Vec<&String> = ops.by_ref().collect();
        (ops.iter().find(|n| !self.live_ops[**n].moves))
            .or(ops.first())
            .map(|n| (*n).clone())
    }

    /// RENAME-COST L1: a page whose desired draft is none keeps its record
    /// in its operation vehicle, rather than retiring it alone, while the
    /// vehicle still owes another page's publication.
    pub(super) fn op_waits(&self, key: &str) -> bool {
        let mut names = self.vehicles_of.get(key).into_iter().flatten();
        names.any(|n| (self.live_ops.get(n)).is_some_and(|op| !op.owed.is_empty()))
    }

    /// `key`'s records stay in the vehicle of a rename or merge that still
    /// owes a save: no stop or retirement removes them alone.
    pub(super) fn op_keeps(&self, key: &str) -> bool {
        let mut names = self.vehicles_of.get(key).into_iter().flatten();
        names.any(|n| (self.live_ops.get(n)).is_some_and(|op| op.moves && !op.owed.is_empty()))
    }

    /// Recompute `page`'s highest-sequence record from its vehicles.
    pub(super) fn reindex(&mut self, page: &str) {
        let mut best: Option<&Record> = None;
        for name in self.vehicles_of.get(page).into_iter().flatten() {
            for record in &self.drafts[name] {
                work(Work::DraftRecords, 1);
                if record.page == page && best.is_none_or(|b| record.wseq > b.wseq) {
                    best = Some(record);
                }
            }
        }
        match best.cloned() {
            Some(record) => self.durable.insert(page.into(), record),
            None => self.durable.remove(page),
        };
    }

    /// Rebuild the per-page index from the whole of `drafts` (a host's
    /// construction, launch's census rebuild), marking every page it names
    /// before and after.
    pub(super) fn index_drafts(&mut self) {
        let before: Vec<_> = self.durable.keys().cloned().collect();
        for key in before {
            self.mark(&key);
        }
        self.vehicles_of.clear();
        for (name, records) in &self.drafts {
            for record in records {
                let names = self.vehicles_of.entry(record.page.clone()).or_default();
                names.insert(name.clone());
            }
        }
        self.durable = drafts::logical(self.drafts.values());
        self.live_ops.clear();
        let ops: Vec<String> = self
            .drafts
            .keys()
            .filter(|n| n.starts_with("op-"))
            .cloned()
            .collect();
        for name in ops {
            self.index_op(&name);
        }
        let after: Vec<_> = self.durable.keys().cloned().collect();
        for key in after {
            self.mark(&key);
        }
    }

    /// `page`'s page vehicles (`p-`), by the index: (write sequence, name).
    pub(super) fn page_vehicles(&self, page: &str) -> Vec<(u64, String)> {
        let names = self.vehicles_of.get(page).into_iter().flatten();
        let mut vehicles: Vec<_> = names
            .filter(|name| name.starts_with("p-"))
            .inspect(|_| work(Work::DraftRecords, 1))
            .map(|name| (self.drafts[name][0].wseq, name.clone()))
            .collect();
        vehicles.sort();
        vehicles
    }

    /// `page`'s page vehicles below write sequence `keep` (all with None),
    /// oldest first.
    pub(super) fn older_vehicles(&self, page: &str, keep: Option<u64>) -> Vec<String> {
        let vehicles = self.page_vehicles(page).into_iter();
        vehicles
            .filter(|(wseq, _)| keep.is_none_or(|keep| *wseq < keep))
            .map(|(_, name)| name)
            .collect()
    }

    /// `key`'s live logical draft (M4): what `logical_drafts` holds for it
    /// while the host runs, by lookup. A pending install exposes the worker's
    /// `before` for its pages; a stopped host has no live projection.
    pub(super) fn draft_of(&self, key: &str) -> Option<&Record> {
        debug_assert!(
            self.alive,
            "a stopped host's drafts are its readable directory"
        );
        let worker = self.worker.as_ref().filter(|w| w.application.is_some());
        match worker {
            Some(worker) if worker.pages.contains(key) => worker.before.get(key),
            _ => self.durable.get(key),
        }
    }

    /// Launch, right after its draft sync. A failed sync takes draft I/O
    /// down. Then each displaced
    /// file the open listing saw is taken by `HostIo::launch_displaced`: one
    /// holding a recovered record's base or bytes is the interrupted save's
    /// own, and only a record this launch recovers, once durable, vouches for
    /// that (else every one is kept as a copy).
    pub(super) fn after_draft_sync(&mut self, synced: bool, scan: &drafts::Scan) {
        if !synced {
            self.fs.drafts_unsynced();
        }
        let recovered: Vec<_> = (scan.logical.iter())
            .filter(|_| synced)
            .map(|(key, record)| (key.as_str(), record))
            .collect();
        self.fs.launch_displaced(&recovered);
    }

    /// The base launch recovers `key`'s `record` (held by `vehicles`) on. A
    /// page whose file holds the record's base may hold it because the
    /// record's text was never saved, which saves it now without a question,
    /// or because the base was saved again later: then it is unknown, so the
    /// record's text is offered as a conflict and never replaces the file by
    /// itself. The page's file is read only when it is the later one.
    pub(super) fn recovered_base(&mut self, key: &str, record: &Record, vehicles: &[&str]) -> Base {
        // Identical copies: the oldest tells when the record was made.
        if !(vehicles.iter()).any(|name| self.fs.saved_since(key, name)) {
            return record.base.clone();
        }
        match self.fs.read_page(key) {
            Ok(disk) if disk == record.bytes || record.base != Base::Known(disk.clone()) => {
                record.base.clone()
            }
            _ => Base::Unknown,
        }
    }

    /// Every vehicle that may still hold a record of `key` at the next start,
    /// also one whose write or census is not durable: a save of `key` is
    /// dated after them.
    pub(super) fn records_of(&self, key: &str) -> Vec<String> {
        let mut names: Vec<String> = (self.vehicles_of.get(key).into_iter().flatten())
            .cloned()
            .collect();
        let worker = self.worker.as_ref().filter(|w| w.pages.contains(key));
        names.extend(worker.map(|w| w.task.name.clone()));
        if self.vehicle_debt.contains(key) {
            // Draft I/O is down: no index of what launch read.
            names.extend(self.fs.draft_files(false).into_iter().map(|(name, _)| name));
        }
        names
    }
}
