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

/// RENAME-COST L1: a durable operation vehicle retires whole once none of
/// its pages still owes the publication of its record.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct LiveOp {
    /// Each page the vehicle names: its record's version, and whether the
    /// operation removes it.
    pub(super) records: BTreeMap<PageKey, (u64, bool)>,
    /// The pages the operation still owes something ([`Host::owes`]).
    pub(super) owed: BTreeSet<PageKey>,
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
            let records = bytes
                .as_deref()
                .and_then(|bytes| drafts::vehicle(&name, bytes));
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
        let own = self.drafts.get(&name).cloned();
        for record in own.clone().into_iter().flatten() {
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
        // A page's own record tells whether an operation still owes it.
        for record in old.into_iter().chain(own).flatten() {
            self.reindex_owed(&record.page);
        }
    }

    /// RENAME-COST L1: whether `key` still owes an operation its record's
    /// `(version, removes)`: its save (of a page the operation makes until it
    /// has a file, whatever is typed on it), or, typed on where the operation
    /// removes, a look at the new page. A page waiting for the user owes none,
    /// once its own record says so. Whether a rename runs, its order says.
    pub(super) fn owes(&self, key: &str, (version, removes): (u64, bool)) -> bool {
        let Some(p) = self.pages.get(key).filter(|p| p.risk) else {
            return false;
        };
        let saves = !p.conflict && p.base != Base::Unknown;
        let ours = p.version == version || p.base.makes_page(&p.buf);
        saves && ours && self.order.runs(key, version)
            || removes
                && p.buf.is_some()
                && (saves && self.order.carrier(key).is_some() || p.base == Base::Unknown)
                && (self.durable.get(key)).is_none_or(|r| r.base != Base::Unknown)
    }

    /// RENAME-COST L1: recompute operation vehicle `name`'s entry in
    /// `live_ops` from `drafts` and `pages` (dropped once it is gone).
    pub(super) fn index_op(&mut self, name: &str) {
        let records = self.drafts.get(name).filter(|_| name.starts_with("op-"));
        let Some(records) = records else {
            if let Some(op) = self.live_ops.remove(name) {
                let gone = |v: &u64| op.records.values().any(|r| r.0 == *v);
                self.order.renames.retain(|v| !gone(v));
            }
            return;
        };
        let records: BTreeMap<PageKey, (u64, bool)> = records
            .iter()
            .inspect(|_| work(Work::DraftRecords, 1))
            .map(|r| (r.page.clone(), (r.version, r.bytes.is_none())))
            .collect();
        let owed = records
            .iter()
            .filter(|(key, record)| self.owes(key, **record))
            .map(|(key, _)| key.clone())
            .collect();
        self.live_ops.insert(name.into(), LiveOp { records, owed });
    }

    /// RENAME-COST L1: keep the owed sets of `key`'s operation vehicles in
    /// step with its page. A vehicle whose owed set empties or fills marks
    /// all its pages: their draft candidacy depends on it (`op_waits`).
    pub(super) fn reindex_owed(&mut self, key: &str) {
        let ops = self.vehicles_of.get(key).into_iter().flatten();
        let ops: Vec<String> = ops.filter(|n| n.starts_with("op-")).cloned().collect();
        for name in ops {
            let Some(op) = self.live_ops.get(&name) else {
                continue;
            };
            let owes = self.owes(key, op.records[key]);
            let op = self.live_ops.get_mut(&name).unwrap();
            let idle = op.owed.is_empty();
            if owes {
                op.owed.insert(key.into());
            } else {
                op.owed.remove(key);
            }
            if idle != op.owed.is_empty() {
                let pages: Vec<PageKey> = op.records.keys().cloned().collect();
                for page in pages {
                    self.mark(&page);
                }
            }
        }
    }

    /// RENAME-COST L1: `key`'s record stays in an operation's vehicle that
    /// still owes a save: no stop or retirement removes it alone, since the
    /// next start needs the whole record.
    pub(super) fn op_waits(&self, key: &str) -> bool {
        let mut names = self.vehicles_of.get(key).into_iter().flatten();
        names.any(|n| (self.live_ops.get(n)).is_some_and(|op| !op.owed.is_empty()))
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

    /// The base launch recovers `record`'s page on. A page whose file holds
    /// the record's base may hold it because the record's text was never
    /// saved, which saves it now without a question, or because the base was
    /// saved again later: then it is unknown, so the record's text is offered
    /// as a conflict and never replaces the file by itself. It is unknown too
    /// for the text of a save that was not confirmed: any other text in the
    /// file can be the one from before that save, back after a power cut. The
    /// page's file is read only for these two (`vehicles`: by page, which files
    /// may be earlier than it).
    pub(super) fn recovered_base(
        &mut self,
        record: &Record,
        vehicles: &BTreeMap<&str, Vec<&str>>,
    ) -> Base {
        let key = &record.page;
        if record.bytes.is_some() && record.base == Base::Known(record.bytes.clone()) {
            let there = self.fs.read_page(key).as_ref() == Ok(&record.bytes);
            return [Base::Unknown, record.base.clone()][there as usize].clone();
        }
        // Identical copies: the oldest tells when the record was made.
        if !(vehicles[key.as_str()].iter()).any(|name| self.fs.saved_since(key, name)) {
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
