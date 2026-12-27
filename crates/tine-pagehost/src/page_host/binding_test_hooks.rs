//! Test-only hooks on `PageHost` (`start_for_tests`, `respell_for_tests`,
//! `crash_driver_for_tests`, `pause_for_tests`).
use super::*;

impl PageHost {
    /// A host for tests outside this crate (host operations in
    /// tine-graph-features, the app's slot fixtures) under `app_data`, mail
    /// discarded.
    pub fn start_for_tests(store: &Arc<Store>, app_data: &Path) -> Result<Self, String> {
        Self::start(
            store,
            app_data,
            "test-graph",
            DraftOwnership::Owned,
            |_, _| {},
            |_| {},
        )
    }

    /// The files here count as written long ago, not a moment ago by another
    /// program that may write on: a save does not wait for them. For a test
    /// that writes a page and saves it at once, and is about neither.
    pub fn files_are_old_for_tests(&self) {
        let old = |state: &mut State<ProductionIo, SystemClock>| {
            state.progress.host.fs.old_files = true;
        };
        self.driver.shared.call(old).expect("live test host");
    }

    /// Fixture-only spelling setup after the test physically moved an entry.
    /// No rewrite, refusal policy or filesystem write is performed here.
    pub fn respell_for_tests(&self, key: &str, from: &PageId, to: &PageId) {
        let (key, from, to) = (key.to_owned(), from.clone(), to.clone());
        let store = self.store.clone();
        self.driver
            .shared
            .call_writer(&self.store, move |writing, state| {
                state.progress.host.fs.spell(&key, to.as_str());
                let lock = store.host_seam().page_lock(&to);
                state.progress.host.locks.insert(key.clone(), lock);
                tine_store::test_host_probes::respelled_under_writer(writing, &key, &from);
            })
            .expect("live test host");
    }

    /// A host bug: the driver panics in its next step, holding the host
    /// state, and ends. Returns once it has ended.
    pub fn crash_driver_for_tests(&self) {
        self.driver
            .shared
            .notify(|_| panic!("test fault: a host bug ends the page host driver"));
        let deadline = tine_base::clock::Instant::now() + std::time::Duration::from_secs(20);
        while !self.driver.shared.ended() {
            assert!(
                tine_base::clock::Instant::now() < deadline,
                "the driver never ended"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    /// Pause work on selected pages while still accepting requests.
    /// This test scheduler guard never grants permission to write pages.
    /// Dropping it resumes progress; retirement also waits for the guard.
    pub fn pause_for_tests(&self, pages: &[PageId]) -> impl Send {
        struct Pause {
            shared: std::sync::Weak<driver::Shared<ProductionIo, SystemClock>>,
            keys: BTreeSet<PageKey>,
        }
        impl Drop for Pause {
            fn drop(&mut self) {
                if let Some(shared) = self.shared.upgrade() {
                    let keys = std::mem::take(&mut self.keys);
                    shared.notify(move |state| {
                        for key in keys {
                            state.progress.host.paused_for_tests.remove(&key);
                        }
                    });
                }
            }
        }
        let keys: BTreeSet<_> = self
            .register_all(pages)
            .expect("live test host")
            .into_keys()
            .collect();
        let paused = keys.clone();
        let _ = self.driver.shared.call(move |state| {
            state.progress.host.paused_for_tests.extend(paused);
        });
        Pause {
            shared: Arc::downgrade(&self.driver.shared),
            keys,
        }
    }

    /// The host holds nothing and owes nothing: no page, job, draft worker,
    /// durable draft, queued request, owed observation or index ownership.
    #[cfg(feature = "test-faults")]
    pub fn quiescent_for_tests(&self) -> bool {
        let read = self.driver.shared.read(|state| {
            let host = &state.progress.host;
            host.pages.is_empty()
                && host.job.is_none()
                && host.worker.is_none()
                && host.drafts.is_empty()
                && host.queue.is_empty()
                && host.applying.is_none()
                && state.observe.is_empty()
                && state.book.owned().is_empty()
        });
        read.unwrap_or(false)
    }

    /// A cost test's measurement boundary: watcher drained and host quiescent.
    #[cfg(feature = "test-faults")]
    pub fn quiesce_for_tests(&self, timeout: std::time::Duration) -> bool {
        let deadline = tine_base::clock::Instant::now() + timeout;
        let left = || deadline.saturating_duration_since(tine_base::clock::Instant::now());
        let mut last = None;
        loop {
            if !self.store.watcher_drained_for_tests(left()) {
                return false;
            }
            while !self.quiescent_for_tests() {
                if left().is_zero() {
                    return false;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            let Ok(now) = self.driver.shared.read(|state| state.wake_seq()) else {
                return false;
            };
            if last == Some(now) {
                return true;
            }
            last = Some(now);
        }
    }
}
