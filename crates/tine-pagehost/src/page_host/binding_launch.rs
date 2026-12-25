//! The page host's launch (§4, B-Q1): binding a host to a graph, its one
//! launch, which never fails on draft I/O, and crash-recovery status and
//! Retry (S3).
use super::*;
use crate::page_host::driver::{Deadline, State, Wait};
use crate::page_host::kept::{Kept, KeptEntry, KeptTexts};

/// Why no host could start: the defensive launch error.
const DOWN: &str = "the page host did not launch";

impl PageHost {
    /// Bind a page host to `store`'s graph: drafts under
    /// `app_data/drafts-v2/<graph_id>`, recovered draft keys registered
    /// before launch (§2), then the driver, which owns the index of every
    /// page it holds (§5). `mail` runs on the driver thread, and so does
    /// `kinds`, which takes each published page's edit kinds (OG-RULES
    /// Rule 8; the app logs them). Each launch
    /// draws a fresh session (E101). No draft lock exists: a graph opened
    /// again in this process routes to its existing binding, so production
    /// starts one host per graph (`src-tauri/src/graph.rs`
    /// `load_graph_for_label` → `route_bound_root`, step 3b P2b). Draft I/O
    /// failures leave the host up with draft I/O down; the error is only
    /// the defensive "did not launch", when the host is not alive after
    /// its launch. `drafts` is the caller's owner claim's answer to whether this host
    /// owns its draft namespace (`DraftOwnership`, call 21).
    pub fn start(
        store: &Arc<Store>,
        app_data: &Path,
        graph_id: &str,
        drafts: DraftOwnership,
        kinds: impl FnMut(&str, &[EditKind]) + Send + 'static,
        mail: impl FnMut(PageMail) + Send + 'static,
    ) -> Result<Self, String> {
        Self::launch(Launch {
            store: store.clone(),
            app_data: app_data.to_path_buf(),
            graph_id: graph_id.into(),
            drafts,
            mail: Arc::new(Mutex::new(Box::new(mail))),
            kinds: Arc::new(Mutex::new(Box::new(kinds))),
        })
    }

    pub(in crate::page_host) fn launch(launch: Launch) -> Result<Self, String> {
        let Launch {
            store,
            app_data,
            graph_id,
            drafts,
            ..
        } = &launch;
        let (app_data, graph_id) = (app_data.as_path(), graph_id.as_str());
        let seam = store.host_seam();
        // A case move a stopped process left at its temporary entry (GS1)
        // finishes first, so a recovered draft resolves its page's spelling.
        {
            let writing = seam.writing(true);
            tine_engine::complete_case_moves(&writing);
        }
        let (bound, storage_diag) = seam.launch_parts();
        let owned = *drafts == DraftOwnership::Owned;
        let mut io = ProductionIo::attach_bound(bound, app_data, graph_id, owned);
        let spellings = io.spellings().clone();
        io.storage_diag = storage_diag.clone();
        io.store = Arc::downgrade(store);
        let mut host = Host::new(io, BTreeMap::new());
        host.storage_diag = storage_diag;
        host.stop();
        let mut recovered = Vec::new();
        let keys = host.recovered_keys();
        for key in keys.iter().cloned() {
            let id = PageId::from(super::super::production::key_base(&key));
            let bound = &host.fs.bound;
            let spelling = bound
                .root()
                .join(id.as_str())
                .parent()
                .filter(|parent| bound.check_path(parent).is_ok())
                .and_then(|_| seam.disk_spelling(&id))
                .filter(|s| bound.check_path(&bound.root().join(s.as_str())).is_ok())
                .unwrap_or(id);
            host.register(key.clone(), spelling.as_str(), seam.page_lock(&spelling));
            recovered.push((key, spelling));
        }
        #[cfg(test)]
        let index_faults = Arc::new(std::sync::atomic::AtomicU32::new(0));
        let bridge = Bridge {
            store: store.clone(),
            mail: launch.mail.clone(),
            kinds: launch.kinds.clone(),
            #[cfg(test)]
            index_faults: index_faults.clone(),
        };
        let driver = Driver::spawn(host, SystemClock::new(), bridge);
        let session = next_session();
        (driver
            .shared
            .call(move |state| state.book.session = session))
        .map_err(|_| DOWN)?;
        // A watcher read of a held page (§5): the driver owes the host an
        // observation of it, taken under its path lock once the page is idle.
        let shared = Arc::downgrade(&driver.shared);
        // A held page's read waits on `done` (A-H1): told after the
        // delivery of the step that observed the key. Its observation is
        // due now, past a failed one's backoff: the read waits for it.
        let forward = Box::new(
            move |keys: Vec<String>, done: Option<super::super::production::Observed>| {
                if let Some(shared) = shared.upgrade() {
                    // A notice: the watcher calls this holding the writer.
                    shared.notify(move |state| {
                        for key in keys {
                            let owed = state.observe.entry(key.clone()).or_default();
                            owed.forwarded = true;
                            if let Some(done) = &done {
                                owed.due = 0;
                                state.observed.entry(key).or_default().push(done.clone());
                            }
                        }
                    });
                }
            },
        );
        let mut this = Self {
            driver,
            store: store.clone(),
            launch: launch.clone(),
            recovered: BTreeMap::new(),
            #[cfg(test)]
            index_faults,
        };
        // Recovered pages are held before launch reads them (§5), by the
        // host's keys and spelling table (B1).
        let driver = &this.driver.shared;
        let held = driver.call_writer(&store, move |writing, state| {
            writing.attach_forward(forward, spellings);
            for (key, _) in &recovered {
                writing.hold_observed(key.clone(), None);
            }
            let keys = recovered.into_iter().map(|(k, _)| k);
            state.book.own(keys, &state.progress.host)
        });
        held.map_err(|_| DOWN)?;
        // Draft I/O failures never stop a launch (§4, B-Q1): they leave it
        // down, and `draft_status` says why. Then what each recovered page's
        // file holds now, before any save of it: the first status can tell a
        // page whose text is there already, or that changed since.
        let pages = keys.clone();
        this.locked(move |host| {
            host.launch();
            for key in &pages {
                if host.lock_request.is_some() {
                    return;
                }
                let _ = host.observe_read(key);
            }
        });
        let launched = this.driver.shared.read(move |state| {
            let host = &state.progress.host;
            let recovered = host
                .pages
                .iter()
                .filter(|(key, _)| keys.contains(*key))
                .map(|(key, page)| (key.clone(), page.version))
                .collect();
            (host.alive, recovered)
        });
        let (alive, recovered) = launched.map_err(|_| DOWN)?;
        this.recovered = recovered;
        if alive {
            let drafts = this.recovered.len();
            tine_base::bench_events::emit(|| tine_base::bench_events::Ev::LaunchRecovered {
                drafts,
            });
            return Ok(this);
        }
        drop(this);
        Err(DOWN.into())
    }

    /// Crash-recovery availability (§4, B-Q1), and the pages whose text is
    /// not on disk yet (SPEC-s2 §4.11, S9), for the `load_graph` reply: a
    /// launch names what it recovered, an adopted host (B-QA) what it still
    /// holds. Bounded by the held pages and admitted input; no I/O.
    pub fn draft_status(&self) -> DraftStatus {
        let recovered = self.recovered.clone();
        let status = self.driver.shared.read(move |state| {
            let mut status = state.progress.host.fs.draft_status();
            status.unsaved = reported_unsaved(state, &recovered);
            status
        });
        let mut status = status.expect("page host driver ended");
        let kept = self.kept_store().list();
        status.kept = kept.texts.into_iter().map(|kept| kept.page).collect();
        status.unreadable.extend(kept.unreadable);
        status
    }

    fn kept_store(&self) -> Kept {
        let Launch {
            app_data, graph_id, ..
        } = &self.launch;
        Kept::beside(&app_data.join("drafts-v2").join(graph_id))
    }

    /// The texts no page holds. What waits for their folder is tried first:
    /// who asks may be about to leave this graph. No step of the host is
    /// waited for, so a stuck one does not hold this up.
    pub fn kept(&self) -> KeptTexts {
        let store = self.kept_store();
        store.write();
        let list = store.list();
        let texts = list.texts.into_iter().map(|kept| KeptEntry {
            id: kept.id,
            page: kept.page,
            text: String::from_utf8_lossy(&kept.text).into_owned(),
            memory: kept.memory,
        });
        KeptTexts {
            texts: texts.collect(),
            unreadable: list.unreadable,
        }
    }

    /// Throw the texts of `shown` away. False when one stays: it is another
    /// text by now, or a recovery record holds it still, and the next start
    /// would offer it again.
    pub fn throw_away(&self, shown: KeptTexts, bound: std::time::Duration) -> Result<bool, String> {
        let end = tine_base::clock::Instant::now() + bound;
        let mut all = true;
        for KeptEntry { id, page, text, .. } in shown.texts {
            let shown = text.clone();
            let recorded = (self.driver.shared)
                .read_by(Deadline::At(end), move |state| {
                    state.progress.host.recorded(&page, &text)
                })
                .map_err(|_| "the page host does not answer")?;
            let remove = || self.kept_store().remove(&id, &shown);
            all &= !recorded && remove().map_err(|error| error.to_string())?;
        }
        Ok(all)
    }

    /// Pages the host holds whose text is not on disk yet (`Holding::reported`),
    /// for window `session`, answered within `bound`. None when `session` is not
    /// current, the host stopped, or the driver could not answer in time.
    pub fn unsaved(
        &self,
        session: u64,
        bound: std::time::Duration,
    ) -> Option<Vec<io::UnsavedPage>> {
        let deadline = super::driver::Deadline::At(tine_base::clock::Instant::now() + bound);
        let recovered = self.recovered.clone();
        self.driver
            .shared
            .read_by(deadline, move |state| {
                (state.progress.host.alive && state.book.session == session)
                    .then(|| reported_unsaved(state, &recovered))
            })
            .ok()
            .flatten()
    }

    /// `page_drafts_retry` (S3): re-probe down draft I/O in the running
    /// host and finish the cleanup launch skipped. A draft effect in flight
    /// while I/O is down fails at once; this waits for it, 5 s at most. The
    /// error says why draft I/O is still down.
    pub fn drafts_retry(&self) -> Result<(), String> {
        let deadline = tine_base::clock::Instant::now() + std::time::Duration::from_secs(5);
        // Probes at most every 100 ms, as the caller's pause did.
        let mut next = tine_base::clock::Instant::now();
        let step = move |state: &mut State<ProductionIo, SystemClock>| {
            let now = tine_base::clock::Instant::now();
            if now < next {
                return Wait::Until(Some(next));
            }
            let retried = state.progress.with_host(|host| host.drafts_retry());
            if state.progress.host.lock_request.is_some() {
                // A plan: it runs again under its path locks.
                return Wait::Until(None);
            }
            match retried {
                Ok(Disposition::Waiting) if now < deadline => {
                    next = (now + std::time::Duration::from_millis(100)).min(deadline);
                    Wait::Until(Some(next))
                }
                Ok(Disposition::Waiting) => Wait::Ready(Err("draft work is still running".into())),
                result => Wait::Ready(result.map(drop)),
            }
        };
        match self.driver.shared.locked_wait(Deadline::Never, step) {
            Ok(result) => result,
            Err(_) => Err("the page host is stopping".into()),
        }
    }
}

fn reported_unsaved(
    state: &State<ProductionIo, SystemClock>,
    recovered: &BTreeMap<PageKey, u64>,
) -> Vec<io::UnsavedPage> {
    let host = &state.progress.host;
    host.logical_keys()
        .into_iter()
        .filter_map(|key| {
            let (version, conflict) = host.holding(&key).reported()?;
            let recovered = recovered.get(&key) == Some(&version);
            // Recovered, but the file has it already: nothing to tell.
            if recovered && host.holding(&key).on_disk() {
                return None;
            }
            Some(io::UnsavedPage {
                path: host.fs.spelling(&key),
                recovered,
                conflict,
                failing: state.progress.notice(&key).save_error,
                key,
            })
        })
        .collect()
}
