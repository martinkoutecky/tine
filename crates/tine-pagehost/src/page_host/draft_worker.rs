//! The host's draft worker (STEP2 §4): the logical draft view, draft
//! installation and the worker's step and terminal handling.
use super::*;

impl DraftWorker {
    /// The outcome is certain, and only vehicles are left to remove or copy:
    /// nothing that follows reads or changes what the host holds for a page,
    /// however long the app's own disk takes. A save it does not wait for is
    /// dated after every record it leaves behind (`Host::records_of`).
    pub(super) fn tidies(&self) -> bool {
        self.given_up()
            || match &self.application {
                Some(Application::Refresh(_) | Application::Operation { .. }) => false,
                _ => true,
            }
    }

    fn given_up(&self) -> bool {
        matches!(self.task.stage, Stage::CleanupUnlink | Stage::CleanupSync)
    }

    /// A window's move whose record was given up, and the attempt cannot be
    /// cleared either: the window hears it now, since every later input
    /// waits for its answer.
    fn drops_move(&self) -> bool {
        self.given_up() && self.failures > 3 && self.answers_move()
    }

    /// The window's applying move is this worker's: it alone answers it.
    pub(super) fn answers_move(&self) -> bool {
        let window = |reply: &Reply| matches!(reply, Reply::Window(_));
        matches!(&self.application, Some(Application::Operation { reply, .. }) if window(reply))
    }
}

impl<F: HostIo> Host<F> {
    /// Logical entries are computed from durable files and the actual worker.
    /// Pending removal retains its previous entry; pending install is excluded.
    pub(super) fn logical_drafts(&self) -> BTreeMap<PageKey, Record> {
        let installing = self
            .worker
            .as_ref()
            .filter(|w| w.application.is_some() && w.task.bytes.is_some())
            .map(|w| w.task.name.as_str());
        let mut logical = if self.alive {
            let index = drafts::logical(
                self.drafts
                    .iter()
                    .filter(|(name, _)| Some(name.as_str()) != installing)
                    .map(|(_, records)| records),
            );
            // Conformance: the index equals the scan of the durable census.
            #[cfg(test)]
            {
                let mut files = self.fs.draft_files(true);
                files.retain(|(name, _)| Some(name.as_str()) != installing);
                assert_eq!(index, drafts::scan(files).logical, "draft index");
            }
            index
        } else {
            // While stopped, recovery's readable directory is the projection.
            // A process crash may retain a renamed vehicle without a sync
            // witness; launch makes those names durable before retirement.
            let mut files = self.fs.draft_files(false);
            files.retain(|(name, _)| Some(name.as_str()) != installing);
            drafts::scan(files).logical
        };
        if let Some(worker) = &self.worker {
            if worker.application.is_some() {
                for key in &worker.pages {
                    logical.remove(key);
                    if let Some(record) = worker.before.get(key) {
                        logical.insert(key.clone(), record.clone());
                    }
                }
            }
        }
        logical
    }

    /// Put `key`'s unsaved page at risk and begin its record now, before its
    /// own save (the model's `recordFirst`, then `draftSync`).
    pub(super) fn record_first(&mut self, key: &str) -> Disposition {
        let keys = BTreeSet::from([key.into()]);
        if !self.alive || self.worker.is_some() || self.lacks_locks(&keys) {
            return Disposition::Waiting;
        }
        self.with_locks(&keys, |host| {
            let mut page = host.pages[key].clone();
            page.hold();
            host.set_page(key, Some(page));
        });
        self.begin_draft_retiring(key)
    }

    /// One page's draft step, the model's single-page `draftSync`: never
    /// retires an operation vehicle whole.
    #[cfg(test)]
    pub(super) fn begin_draft(&mut self, key: &str) -> Disposition {
        self.test.single_page_drafts = true;
        let result = self.begin_draft_retiring(key);
        self.test.single_page_drafts = false;
        result
    }

    /// One page's draft step; a removal retires its page's operation vehicle
    /// whole when it can (RENAME-COST L1): each of its pages' removal steps
    /// at one terminal.
    pub(super) fn begin_draft_retiring(&mut self, key: &str) -> Disposition {
        if !self.alive || self.worker.is_some() {
            return Disposition::Waiting;
        }
        let keys = BTreeSet::from([key.into()]);
        if self.lacks_locks(&keys) {
            return Disposition::Waiting;
        }
        self.with_locks(&keys, |host| {
            // No worker runs, so the live logical draft is the durable one;
            // `before` keeps only this worker's page (M4).
            let durable: BTreeMap<_, _> = host
                .durable
                .get(key)
                .map(|record| (key.to_owned(), record.clone()))
                .into_iter()
                .collect();
            let previous = durable.get(key);
            let page = host.pages.get(key).cloned();
            let desired = page.as_ref().filter(|p| p.risk);
            if let Some(page) = desired {
                if previous.is_some_and(|r| r.holds(page)) {
                    return Disposition::Disabled;
                }
                let record = host.record(key, page);
                let task = Vehicle::write(drafts::page_name(key), std::slice::from_ref(&record));
                host.worker = Some(DraftWorker {
                    effect: task.name.clone(),
                    refresh: Some(key.into()),
                    pages: keys.clone(),
                    before: durable.clone(),
                    task,
                    application: Some(Application::Refresh(record.clone())),
                    remaining: VecDeque::new(),
                    allocator: false,
                    retry_copy: false,
                    records: vec![record],
                    tidied: false,
                    failures: 0,
                    recover_notice: true,
                    rename: false,
                });
            } else {
                if previous.is_none() {
                    return Disposition::Disabled;
                }
                // An operation's records leave together, once nothing is owed.
                if host.op_waits(key) {
                    return Disposition::Waiting;
                }
                let ops: BTreeSet<String> = (host.vehicles_of.get(key).into_iter().flatten())
                    .filter(|name| name.starts_with("op-"))
                    .cloned()
                    .collect();
                if host.retire_whole(&ops) {
                    return Disposition::Pending;
                }
                // L2 (RENAME-COST): this page's record leaves with its
                // operation vehicle, after the other pages' copies.
                let mut tasks = host.absorb(&ops);
                tasks.extend(
                    host.older_vehicles(key, None)
                        .into_iter()
                        .map(Vehicle::remove),
                );
                let Some(task) = tasks.pop_front() else {
                    return Disposition::Waiting;
                };
                // A first copy locks and retries like every later one.
                let records = vehicle_records(&task);
                host.worker = Some(DraftWorker {
                    effect: task.name.clone(),
                    refresh: None,
                    pages: keys.clone(),
                    before: durable.clone(),
                    retry_copy: task.bytes.is_some(),
                    task,
                    application: Some(Application::Removal),
                    remaining: tasks,
                    allocator: false,
                    records,
                    tidied: false,
                    failures: 0,
                    recover_notice: true,
                    rename: false,
                });
            }
            Disposition::Pending
        })
    }

    /// RENAME-COST L1: retire a page's operation vehicles `ops`, which owe
    /// nothing, whole when each of their pages wants its record gone (not at
    /// risk, the record its winner) or has a newer one. False, with nothing
    /// done, otherwise.
    fn retire_whole(&mut self, ops: &BTreeSet<String>) -> bool {
        #[cfg(test)]
        if self.test.single_page_drafts {
            return false;
        }
        let records = ops.iter().flat_map(|op| &self.drafts[op]);
        let mut records: Vec<_> = records.cloned().collect();
        records.sort_by_key(|r| r.wseq);
        let leaves = |r: &Record| {
            let newest = self.durable.get(&r.page).map_or(0, |w| w.wseq);
            newest > r.wseq || newest == r.wseq && !self.pages.get(&r.page).is_some_and(|p| p.risk)
        };
        if records.is_empty() || !records.iter().all(leaves) {
            return false;
        }
        let mut tasks: VecDeque<_> = records
            .iter()
            .flat_map(|r| self.older_vehicles(&r.page, Some(r.wseq)))
            .chain(ops.iter().cloned())
            .map(Vehicle::remove)
            .collect();
        let task = tasks.pop_front().unwrap();
        self.worker = Some(DraftWorker {
            effect: ops.first().unwrap().clone(),
            refresh: None,
            pages: records.iter().map(|r| r.page.clone()).collect(),
            before: (records.iter())
                .map(|r| (r.page.clone(), self.durable[&r.page].clone()))
                .collect(),
            task,
            application: Some(Application::Retire),
            remaining: tasks,
            allocator: false,
            retry_copy: false,
            records: vec![],
            tidied: false,
            failures: 0,
            recover_notice: true,
            rename: false,
        });
        true
    }

    /// L2 (RENAME-COST): the vehicles that retire operation vehicles `ops`,
    /// which owe nothing or whose page another operation took: a durable copy
    /// of each record only they hold that its page still needs, then their
    /// unlinks. What is owed stays one operation's; any other text at risk
    /// is its page's own, and a removal needs none.
    pub(super) fn absorb(&self, ops: &BTreeSet<String>) -> VecDeque<Vehicle> {
        // A copy of it, or a newer operation's record of its page.
        let elsewhere = |r: &Record| {
            let names = self.vehicles_of.get(&r.page).into_iter().flatten();
            let mut others = names.filter(|name| !ops.contains(*name));
            others.any(|name| {
                let taken = |wseq| name.starts_with("op-") && wseq > r.wseq;
                let mut theirs = self.drafts[name].iter().filter(|o| o.page == r.page);
                theirs.any(|o| o.wseq == r.wseq || taken(o.wseq))
            })
        };
        let (mut owed, mut tasks) = (BTreeMap::<_, (_, Record)>::new(), VecDeque::new());
        for op in ops {
            for r in self.drafts.get(op).into_iter().flatten() {
                let Some(page) = self.pages.get(&r.page).filter(|p| p.risk) else {
                    continue;
                };
                let newest = self.durable.get(&r.page).is_some_and(|w| w.wseq == r.wseq);
                if !(newest || page.makes_page()) || elsewhere(r) {
                    continue;
                }
                if logical::owes(Some(page), r.version) {
                    let kept = owed.entry(&r.page).or_insert((op, r.clone()));
                    if r.wseq > kept.1.wseq {
                        *kept = (op, r.clone());
                    }
                } else if newest && r.bytes.is_some() {
                    let name = drafts::page_name(&r.page);
                    tasks.push_back(Vehicle::write(name, std::slice::from_ref(r)).copied(op));
                }
            }
        }
        let first = owed.values().next().map(|(op, _)| (*op).clone());
        if let Some(op) = first {
            let records: Vec<_> = owed.into_values().map(|(_, r)| r).collect();
            tasks.push_back(Vehicle::write(drafts::op_name(), &records).copied(&op));
        }
        tasks.extend(ops.iter().cloned().map(Vehicle::remove));
        tasks
    }

    pub(super) fn install_operation(
        &mut self,
        pages: BTreeMap<PageKey, Page>,
        records: Vec<Record>,
        reply: Reply,
        last_version: u64,
        gates: Option<Gates>,
    ) {
        let keys: BTreeSet<PageKey> = pages.keys().cloned().collect();
        // The model's ghost `opRead`: a caller's operation read each page's
        // base at capture; a window move reads none.
        #[cfg(test)]
        let reads = match reply {
            Reply::Caller(_) => (pages.iter())
                .map(|(key, page)| (key.clone(), page.base.clone()))
                .collect(),
            Reply::Window(_) => BTreeMap::new(),
        };
        // M4: the live logical drafts of this worker's pages only; a pending
        // install exposes nothing else (`logical_drafts`).
        let before = keys
            .iter()
            .filter_map(|key| Some((key.clone(), self.draft_of(key)?.clone())))
            .collect();
        let name = match reply {
            Reply::Window(_) => drafts::page_name(&records[0].page),
            Reply::Caller(_) => drafts::op_name(),
        };
        // Every rename writes a page, and so does an apply that is not only
        // deletions; a deletion's records have no bytes (M6 `renaming`).
        let rename = matches!(reply, Reply::Caller(_)) && records.iter().any(|r| r.bytes.is_some());
        // A caller's operation with moves writes the paired operation draft,
        // which a start settles whole; everything else the legacy body.
        let pairs = gates
            .as_ref()
            .filter(|_| matches!(reply, Reply::Caller(_)))
            .and_then(|gates| drafts::pairing(&records, gates.moves()));
        let task = match &pairs {
            Some(pairs) => Vehicle::write_operation(name.clone(), &records, pairs),
            None => Vehicle::write(name.clone(), &records),
        };
        self.worker = Some(DraftWorker {
            effect: name.clone(),
            refresh: None,
            pages: keys,
            before,
            task,
            remaining: VecDeque::new(),
            application: Some(Application::Operation {
                pages,
                records: records.clone(),
                reply,
                last_version,
                #[cfg(test)]
                reads,
                gates,
            }),
            allocator: true,
            retry_copy: false,
            records,
            tidied: false,
            failures: 0,
            recover_notice: true,
            rename,
        });
    }

    /// Advance exactly one draft I/O phase, or its terminal application.
    pub(super) fn advance_draft(&mut self) -> Disposition {
        let Some(worker) = &self.worker else {
            return Disposition::Disabled;
        };
        #[cfg(any(test, feature = "test-faults"))]
        if !self.paused_for_tests.is_disjoint(&worker.pages) {
            return Disposition::Waiting;
        }
        #[cfg(test)]
        if self.test.paused {
            return Disposition::Waiting;
        }
        // M4 (REVIEW-progress-plan B3): a physical phase locks only the pages
        // its vehicle names (an operation's write: all of them; a copy: its
        // page; an unlink: none), and the terminal application locks the
        // whole set it applies at once. The worker's custody of its other
        // pages stays logical (`busy`), so no phase copies or relocks the
        // whole operation.
        let terminal = matches!(worker.task.stage, Stage::Present | Stage::Absent);
        let dropped = worker.drops_move();
        let keys: BTreeSet<PageKey> = match (terminal || dropped, &worker.application) {
            (true, Some(_)) => worker.pages.clone(),
            (true, None) => BTreeSet::new(),
            (false, _) => worker.records.iter().map(|r| r.page.clone()).collect(),
        };
        work(Work::WorkerKeys, keys.len());
        if self.lacks_locks(&keys) {
            return Disposition::Waiting;
        }
        let mut worker = self.worker.take().unwrap();
        if dropped {
            let application = worker.application.take().unwrap();
            self.with_locks(&keys, |host| {
                host.apply_draft_terminal(&mut worker, application, false);
            });
            for key in &worker.pages {
                self.mark(key);
            }
            self.worker = Some(worker);
            return Disposition::Pending;
        }
        if !terminal {
            let failures = worker.task.failures;
            self.with_locks(&keys, |host| {
                worker.task.advance(&mut host.fs);
                // Count a durable vehicle write once, on transition to Present.
                // Cleanup/removal and unsuccessful writes never count.
                if worker.task.stage == Stage::Present {
                    host.storage_diag
                        .drafts_written
                        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
                host.sync_drafts();
            });
            worker.failures = worker
                .failures
                .checked_add(worker.task.failures - failures)
                .expect("draft failure count exhausted");
            // A failed fresh refresh that is already durably absent can be
            // reported immediately. Retryable sync failures stay silent until
            // the third failure; their physical obligation is still pending.
            if worker.task.failures != failures
                && (worker.failures >= 3
                    || (worker.task.stage == Stage::Absent
                        && worker.refresh.is_some()
                        && worker.application.is_some()))
            {
                self.events.push(Event::DraftError {
                    effect: worker.effect.clone(),
                    pages: worker.pages.clone(),
                    refresh: worker.refresh.clone(),
                    failures: worker.failures,
                });
            }
            self.worker = Some(worker);
            return Disposition::Pending;
        }
        if worker.retry_copy && worker.task.stage == Stage::Absent && worker.task.bytes.is_some() {
            let name = drafts::page_name(&worker.records[0].page);
            let mut copy = Vehicle::write(name, &worker.records);
            copy.dated = worker.task.dated;
            worker.task = copy;
            self.worker = Some(worker);
            return Disposition::Pending;
        }
        // Removal becomes abstractly effective only after its last vehicle
        // step: its unlinks, and the copies an operation vehicle it retires
        // owes its other pages (RENAME-COST L2).
        let removal = matches!(
            worker.application,
            Some(Application::Removal | Application::Retire)
        );
        if (removal || worker.task.bytes.is_none()) && !worker.remaining.is_empty() {
            let task = worker.remaining.pop_front().unwrap();
            worker.records = vehicle_records(&task);
            worker.retry_copy = task.bytes.is_some();
            worker.task = task;
            self.worker = Some(worker);
            return Disposition::Pending;
        }
        if let Some(application) = worker.application.take() {
            let present = worker.task.stage == Stage::Present;
            self.with_locks(&keys, |host| {
                host.apply_draft_terminal(&mut worker, application, present);
            });
            // The pending install's overlay ends: its pages' live logical
            // drafts are the durable ones from here on (M4).
            for key in &worker.pages {
                self.mark(key);
            }
        }
        if worker.remaining.is_empty() && !worker.tidied {
            worker.tidied = true;
            // Launch may find identical highest-sequence copies left by a
            // crash while they were copied. Retain one, so repeated crashes cannot
            // accumulate recovery vehicles without bound.
            for key in &worker.pages {
                let mut vehicles = self.page_vehicles(key);
                vehicles.pop();
                worker
                    .remaining
                    .extend(vehicles.into_iter().map(|(_, name)| Vehicle::remove(name)));
            }
        }
        if let Some(task) = worker.remaining.pop_front() {
            worker.records = task
                .bytes
                .as_ref()
                .and_then(|b| drafts::decode(b).ok())
                .unwrap_or_default();
            worker.retry_copy = task.bytes.is_some();
            worker.task = task;
            self.worker = Some(worker);
            Disposition::Pending
        } else {
            self.events.push(Event::DraftFinished {
                effect: worker.effect,
                pages: worker.pages,
                refresh: worker.refresh,
                recovered: worker.recover_notice,
            });
            Disposition::Applied
        }
    }

    pub(super) fn apply_draft_terminal(
        &mut self,
        worker: &mut DraftWorker,
        application: Application,
        present: bool,
    ) {
        match application {
            Application::Refresh(record) if present => {
                self.bench_draft_durable(&record);
                #[cfg(test)]
                self.events.push(Event::Draft(record.clone()));
                worker.remaining.extend(
                    self.older_vehicles(&record.page, Some(record.wseq))
                        .into_iter()
                        .map(Vehicle::remove),
                );
            }
            #[cfg(test)]
            Application::Removal | Application::Retire => {
                for key in &worker.pages {
                    self.events.push(Event::DraftRemoved(key.clone()));
                }
            }
            #[cfg(not(test))]
            Application::Removal | Application::Retire => {}
            Application::Operation {
                pages,
                records,
                reply,
                last_version,
                #[cfg(test)]
                reads,
                gates,
            } => {
                let versions: BTreeMap<PageKey, u64> =
                    pages.iter().map(|(k, p)| (k.clone(), p.version)).collect();
                if present {
                    self.order.install(gates);
                    self.version = last_version;
                    for (key, page) in pages {
                        self.set_page(&key, Some(page));
                    }
                    #[cfg(test)]
                    for (key, base) in reads {
                        self.events.push(Event::OperationRead { page: key, base });
                    }
                    for record in &records {
                        self.bench_draft_durable(record);
                    }
                    #[cfg(test)]
                    self.events
                        .extend(records.iter().cloned().map(Event::Draft));
                    // One record per page: an older operation gives up the
                    // pages this one took, before its own record can go.
                    if worker.task.name.starts_with("op-") {
                        let of = |r: &Record| self.vehicles_of.get(&r.page).into_iter().flatten();
                        let older = records.iter().flat_map(of);
                        let older =
                            older.filter(|n| n.starts_with("op-") && **n != worker.task.name);
                        let older = older.cloned().collect();
                        worker.remaining.extend(self.absorb(&older));
                    }
                    for record in &records {
                        worker.remaining.extend(
                            self.older_vehicles(&record.page, Some(record.wseq))
                                .into_iter()
                                .map(Vehicle::remove),
                        );
                    }
                }
                if let Reply::Caller(id) = reply {
                    let pages: BTreeSet<_> = versions.keys().cloned().collect();
                    // Its caller waits for these pages to publish: their
                    // saves skip the edit debounce (`Progress::reconcile`).
                    // A window Move is an ordinary edit and keeps it.
                    for key in pages.iter().filter(|_| present) {
                        self.changed.insert(key.clone(), true);
                    }
                    let reply = if present {
                        OperationReply::Applied(versions)
                    } else {
                        OperationReply::DraftFailed
                    };
                    // Q2: a caller already told Uncertain learns the outcome
                    // from its pages' notice.
                    if !self.order.answer(id, reply) && !present {
                        self.events.push(Event::OperationDropped(pages));
                    }
                } else if let Reply::Window(request) = reply {
                    let mut pages = vec![request.page.clone()];
                    if let RequestKind::Move { receiver, .. } = &request.kind {
                        pages.insert(0, receiver.clone());
                    }
                    for page in pages {
                        if present {
                            self.answer(&request, &page, true);
                        } else {
                            self.refused(&request, &page, Refusal::DraftFailed);
                        }
                    }
                    self.finish_request(&request);
                }
                // Keep the allocator until the worker ends; never acquire
                // another page or wait for a version allocator while holding it.
            }
            Application::Refresh(_) => {
                worker.recover_notice = false;
            }
            Application::Representation => {}
        }
    }

    /// Bench events: `record`'s vehicle is durable (renamed and its
    /// directory synced) and the host installs it.
    fn bench_draft_durable(&self, record: &Record) {
        tine_base::bench_events::emit(|| tine_base::bench_events::Ev::DraftDurable {
            path: self.fs.spelling(&record.page),
            text: record.bytes.clone(),
        });
    }
}

/// The records a queued vehicle writes (none for an unlink): a copy's phases
/// lock their pages and a failed copy is rewritten from them.
pub(super) fn vehicle_records(task: &Vehicle) -> Vec<Record> {
    task.bytes
        .as_ref()
        .and_then(|b| drafts::decode(b).ok())
        .unwrap_or_default()
}
