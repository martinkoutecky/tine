//! Retirement of a page host no window owns any more (plan v3 §3, REVIEW-3b
//! S2). A released binding whose host still runs leaves the registry and
//! enters this map in one registry-locked step, so no opener sees its root
//! unowned until the host has stopped and its Store has closed. A later open
//! of the same root adopts the host instead (`adopt`); otherwise the
//! retirement thread stops it with `PageHost::orphan_stop` (the model's
//! `windowCrash`, once per abandoned owner) and closes the Store. A host
//! whose driver ended (a host bug) is never adopted: its retirement is
//! terminal (`PageHost::stop_finish` on `Ended`), and the reopen gets a
//! fresh host.
//!
//! Lock order: registry, then this map; a slot's host lock, then this map.
//! The map is always taken last and held only briefly.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::state::{GraphSlot, PageHostSlot};
use tine_owner::lease::Lease;
use tine_owner::register::GraphKey;
use tine_pagehost::{PageHost, StopState};

#[derive(Clone, Default)]
pub(crate) struct HostRetirement(Arc<Inner>);

#[derive(Default)]
struct Inner {
    retiring: Mutex<HashMap<PathBuf, Arc<GraphSlot>>>,
    idle: Condvar,
}

/// One pass of stopping the host in `host` (the model's `windowCrash`, once
/// per abandoned owner): `None` once it stopped (or there was none), else the
/// pause before the next pass. A draft failure aborts the stop; the host
/// keeps its pages, stays alive, and the stop is retried with `backoff`.
/// A host whose driver ended (a host bug) stops here for good: its pages go
/// back to the watcher and its drafts stay for recovery (`stop_finish`).
/// Retirement and `tine serve` stop their hosts through this one step.
pub(crate) fn stop_pass(host: &mut PageHostSlot, backoff: &mut Duration) -> Option<Duration> {
    match &*host {
        PageHostSlot::Off | PageHostSlot::Revoked => None,
        PageHostSlot::Running(running) => match running.orphan_stop() {
            // Ended is final: the driver is gone, and `stop_finish` ends the
            // host for good.
            state @ (StopState::Ready | StopState::Ended) => {
                if state == StopState::Ended {
                    crate::debug::diag("page-host-retired-after-driver-ended");
                }
                let PageHostSlot::Running(running) = std::mem::take(host) else {
                    unreachable!()
                };
                match running.stop_finish() {
                    Ok(_stopped) => None,
                    Err(back) => {
                        *host = PageHostSlot::Running(back);
                        Some(Duration::from_millis(100))
                    }
                }
            }
            StopState::Waiting => Some(Duration::from_millis(100)),
            StopState::Aborted(_) => {
                // A draft failure (or a save failure in a restore the owner
                // began). The stuck-graph window is P2b (STEP3-DESIGN B-QA).
                running.stop_abort();
                crate::debug::diag("page-host-retirement-aborted");
                let pause = *backoff;
                *backoff = (*backoff * 2).min(Duration::from_secs(30));
                Some(pause)
            }
        },
    }
}

/// Have the host of `slot` save everything and take nothing more, within `bound`; `false`:
/// it still saves, or cannot. Its window opens a folder with the same page files or unsaved
/// texts, and two hosts never write those. The window keeps this graph until the new one is
/// bound, and then it is retired like any other. After an open that failed, the window binds
/// to this host again (`PageHost::window_reloaded`), which ends the stop begun here.
/// `waiting` runs once, when there is something to wait for.
pub(crate) fn hold(slot: &GraphSlot, bound: Duration, waiting: impl FnOnce(&Path)) -> bool {
    let deadline = Instant::now() + bound;
    let stop = || {
        let host = slot.host.read().unwrap_or_else(|e| e.into_inner());
        host.running()
            .map_or(StopState::Ended, PageHost::orphan_stop)
    };
    let mut state = stop();
    if state == StopState::Waiting {
        waiting(&slot.root_key);
    }
    while state == StopState::Waiting && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
        state = stop();
    }
    matches!(state, StopState::Ready | StopState::Ended)
}

impl HostRetirement {
    /// Take a released slot. One with no host comes straight back, for the
    /// caller to drop outside the registry lock (its Store close takes
    /// ~200 ms); one whose host runs is kept until its host stops. Called
    /// under the registry write lock. A slot whose host lock is held (a
    /// restore in flight) is kept as well: the retirement thread waits for
    /// the restore's outcome.
    pub(crate) fn retire(&self, slot: Arc<GraphSlot>) -> Option<Arc<GraphSlot>> {
        if matches!(slot.host.try_read().as_deref(), Ok(PageHostSlot::Off)) {
            return Some(slot);
        }
        // The command line waits (`busy`) while the host stops; an
        // adoption admits it again (CLI PROTOCOL §3.1).
        if let Some(lease) = slot
            .owner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            lease.gate().pause();
        }
        let previous = self
            .0
            .retiring
            .lock()
            .unwrap()
            .insert(slot.root_key.clone(), slot.clone());
        debug_assert!(previous.is_none(), "a root is bound or retiring, not both");
        let this = self.clone();
        let spawned = std::thread::Builder::new()
            .name("tine-host-retirement".into())
            .spawn(move || this.stop_and_close(slot));
        if spawned.is_err() {
            crate::debug::diag("page-host-retirement-spawn-failed");
        }
        None
    }

    /// Stop `slot`'s host and close its Store, unless an open adopts it
    /// first. Each pass takes the host lock briefly, so an adoption or a
    /// restore can come in between passes.
    fn stop_and_close(&self, slot: Arc<GraphSlot>) {
        // The command line's admitted requests settle before the host stops
        // (CLI PROTOCOL §3.2); `retire` paused admission, an adoption resumes it.
        let gate = slot
            .owner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|lease| lease.gate().clone());
        if let Some(gate) = gate {
            gate.settle(0);
        }
        let mut backoff = Duration::from_secs(1);
        loop {
            let mut host = slot.host.write().unwrap_or_else(|e| e.into_inner());
            if !self.claims(&slot) {
                return;
            }
            let pause = match &*host {
                // Revoked only by an adoption, which `claims` saw.
                PageHostSlot::Revoked => return,
                // A pass that panics (a host bug) is retried like an aborted
                // one: a host it dropped is gone (the slot is Off), and one
                // whose driver ended stops for good next pass. The thread
                // never leaves the slot retiring behind it.
                _ => std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    stop_pass(&mut host, &mut backoff)
                }))
                .unwrap_or_else(|_| {
                    crate::debug::diag("page-host-retirement-pass-panicked");
                    let pause = backoff;
                    backoff = (backoff * 2).min(Duration::from_secs(30));
                    Some(pause)
                }),
            };
            let Some(pause) = pause else {
                // Still under the host lock: an adoption either took the
                // host before this pass or finds the slot gone.
                self.close_stopped(&slot, host);
                return;
            };
            drop(host);
            std::thread::sleep(pause);
        }
    }

    /// The end of `slot`'s retirement, once its host stopped (`host` is its
    /// held host lock): the Store closes, the slot leaves this map, and the
    /// owner lease goes. `Store::close` never panics (it takes over a lock a
    /// panicked writer poisoned), so every step runs, and app exit and a
    /// reopen never wait on this slot again
    /// (`a_retirement_after_a_writer_panicked_closes_and_releases_the_root`).
    fn close_stopped(
        &self,
        slot: &Arc<GraphSlot>,
        host: std::sync::RwLockWriteGuard<'_, PageHostSlot>,
    ) {
        let lease = slot.owner.lock().unwrap_or_else(|e| e.into_inner()).take();
        slot.store.close();
        {
            let mut retiring = self.0.retiring.lock().unwrap_or_else(|e| e.into_inner());
            if retiring
                .get(&slot.root_key)
                .is_some_and(|kept| Arc::ptr_eq(kept, slot))
            {
                retiring.remove(&slot.root_key);
            }
        }
        self.0.idle.notify_all();
        drop(host);
        // The host has stopped: release the owner lease (endpoint, then
        // lock; CLI PROTOCOL §3.2), outside the host lock so a request in
        // flight can finish.
        drop(lease);
    }

    fn claims(&self, slot: &Arc<GraphSlot>) -> bool {
        let retiring = self.0.retiring.lock().unwrap();
        retiring
            .get(&slot.root_key)
            .is_some_and(|kept| Arc::ptr_eq(kept, slot))
    }

    /// Take over the retiring binding of `root`, if any: its Store, its
    /// running host and its owner lease. A stop the retirement began ends when the adopting
    /// window reloads (`PageHost::window_reloaded`, the model's
    /// `windowCrash`), as every window's first command. The old slot is
    /// revoked and no longer closes the Store. Called outside the registry lock; the
    /// caller binds a fresh slot around them.
    pub(crate) fn adopt(
        &self,
        root: &std::path::Path,
    ) -> Option<(Arc<tine_store::Store>, PageHostSlot, Option<Lease>)> {
        let slot = self.0.retiring.lock().unwrap().get(root).cloned()?;
        // A pathname can name a different directory by the time it reopens.
        // Preserve this host in retirement until its drafts have custody;
        // the opener must then capture a fresh Store/root witness.
        if slot.store.check_graph_root().is_err() {
            return None;
        }
        let mut host = slot.host.write().unwrap_or_else(|e| e.into_inner());
        // A host whose driver ended (a host bug) answers nothing: the opener
        // ends its retirement here, as the retirement thread would, and
        // starts a fresh host on a fresh Store.
        if host.ended() {
            if !self.claims(&slot) {
                return None;
            }
            let mut backoff = Duration::from_secs(1);
            if stop_pass(&mut host, &mut backoff).is_none() {
                self.close_stopped(&slot, host);
            }
            return None;
        }
        {
            let mut retiring = self.0.retiring.lock().unwrap();
            if !retiring
                .get(root)
                .is_some_and(|kept| Arc::ptr_eq(kept, &slot))
            {
                return None;
            }
            retiring.remove(root);
        }
        self.0.idle.notify_all();
        // Revoked under the gate (REVIEW-3b-P1 B1): a writer, transaction or
        // restore that still holds the old slot gets the stale-binding
        // outcome; one already under the gate finished before this write.
        let taken = std::mem::replace(&mut *host, PageHostSlot::Revoked);
        // The owner lease moves with the host, never reacquired (CLI
        // PROTOCOL §3.2); the adopter routes it to its slot.
        let lease = slot.owner.lock().unwrap_or_else(|e| e.into_inner()).take();
        Some((slot.store.clone(), taken, lease))
    }

    /// A retiring root that overlaps `root` (one contains the other), or
    /// with `same` also `root` itself.
    pub(crate) fn overlapping(
        &self,
        root: &std::path::Path,
        key: &GraphKey,
        same: bool,
    ) -> Option<PathBuf> {
        overlap(&self.0.retiring.lock().unwrap(), root, key, same)
    }

    /// Wait up to `bound` until no other retiring root overlaps `root` or is the
    /// graph `key` (`root` itself is adopted only as that graph, while its
    /// binding is intact). `waiting` runs once,
    /// with the root still saving, when the wait has to begin. The root
    /// still retiring past the bound comes back.
    pub(crate) fn wait_overlapping(
        &self,
        root: &std::path::Path,
        key: &GraphKey,
        bound: Duration,
        waiting: impl FnOnce(&std::path::Path),
    ) -> Result<(), PathBuf> {
        let deadline = Instant::now() + bound;
        let exact = self.0.retiring.lock().unwrap().get(root).cloned();
        // Probe outside the retirement-map lock: a network volume's metadata
        // call must not hold up the other graphs' retirement bookkeeping.
        let wait_same =
            exact.is_some_and(|slot| slot.key != *key || slot.store.check_graph_root().is_err());
        let mut waiting = Some(waiting);
        let mut retiring = self.0.retiring.lock().unwrap();
        while let Some(saving) = overlap(&retiring, root, key, wait_same) {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(saving);
            }
            if let Some(waiting) = waiting.take() {
                drop(retiring);
                waiting(&saving);
                retiring = self.0.retiring.lock().unwrap();
            }
            retiring = self.0.idle.wait_timeout(retiring, left).unwrap().0;
        }
        Ok(())
    }

    /// Whether no host is retiring.
    pub(crate) fn is_idle(&self) -> bool {
        self.0.retiring.lock().unwrap().is_empty()
    }

    /// A retiring host retains its entire draft namespace, even while a
    /// failed draft delays its stop. Called under the registry lock.
    pub(crate) fn draft_namespace_held(&self, source: &str, target: &str) -> bool {
        self.0.retiring.lock().unwrap().values().any(|slot| {
            let id = slot.key.id();
            id == source || id == target
        })
    }

    /// Wait up to `bound` for every retiring host to stop; the roots still
    /// retiring otherwise.
    pub(crate) fn wait_idle(&self, bound: Duration) -> Result<(), Vec<PathBuf>> {
        let deadline = Instant::now() + bound;
        let mut retiring = self.0.retiring.lock().unwrap();
        loop {
            if retiring.is_empty() {
                return Ok(());
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(retiring.keys().cloned().collect());
            }
            retiring = self.0.idle.wait_timeout(retiring, left).unwrap().0;
        }
    }
}

fn overlap(
    retiring: &HashMap<PathBuf, Arc<GraphSlot>>,
    root: &std::path::Path,
    key: &GraphKey,
    same: bool,
) -> Option<PathBuf> {
    let mut slots = retiring.values();
    let found = slots.find(|slot| (same || slot.root_key != root) && slot.shares(root, key));
    found.map(|slot| slot.root_key.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{
        exit_when_unowned, first_key, wait_for_retiring_overlaps, AppState, GraphRegistry,
        STALE_BINDING,
    };
    use std::sync::atomic::AtomicBool;
    use std::sync::{mpsc, Barrier, RwLock};
    use tine_names::PageId;
    use tine_pagehost::PageMail;
    use tine_store::{EditKind, Store};

    #[test]
    fn l9_retiring_source_refuses_draft_recovery() {
        let f = Fixture::new("draft-recovery-retiring");
        let current = Fixture::new("draft-recovery-target");
        let registry = GraphRegistry::default();
        let source = Arc::new(GraphSlot::new(f.store.clone(), f.root.clone()));
        let target = Arc::new(GraphSlot::new(current.store.clone(), current.root.clone()));
        registry
            .retirement
            .0
            .retiring
            .lock()
            .unwrap()
            .insert(f.root.clone(), source);
        let id = crate::state::first_key(&f.root).id();
        let drafts = current.app_data.join("drafts-v2").join(&id);
        std::fs::create_dir_all(&drafts).unwrap();
        std::fs::write(drafts.join("vehicle"), b"retained input").unwrap();
        assert_eq!(
            crate::root_identity::recover_namespace(&current.app_data, &id, &target, &registry),
            Err("draft-recovery-owner-held".into())
        );
        assert_eq!(
            std::fs::read(drafts.join("vehicle")).unwrap(),
            b"retained input"
        );
    }

    #[test]
    fn l9_recovery_and_relocation_exclude_both_bound_and_retiring_namespaces() {
        let source = Fixture::new("namespace-source");
        let current = Fixture::new("namespace-current");
        let source_id = crate::state::first_key(&source.root).id();
        let target_id = crate::state::first_key(&current.root).id();
        for retiring in [false, true] {
            for held_source in [false, true] {
                let mut registry = GraphRegistry::default();
                let f = if held_source { &source } else { &current };
                let held = Arc::new(GraphSlot::new(f.store.clone(), f.root.clone()));
                if retiring {
                    registry
                        .retirement
                        .0
                        .retiring
                        .lock()
                        .unwrap()
                        .insert(f.root.clone(), held.clone());
                } else {
                    registry.bind("held".into(), held.clone()).unwrap();
                }
                // Equal roots do not exempt another slot with a live host.
                let target = Arc::new(GraphSlot::new(current.store.clone(), current.root.clone()));
                assert!(registry.draft_namespace_held(&source_id, &target_id, Some(&target)));
                assert_eq!(
                    crate::root_identity::recover_namespace(
                        &current.app_data,
                        &source_id,
                        &target,
                        &registry
                    ),
                    Err("draft-recovery-owner-held".into())
                );
                if !retiring && !held_source {
                    assert!(
                        !registry.draft_namespace_held(&source_id, &target_id, Some(&held)),
                        "only the saved-stop target is exempt"
                    );
                }
            }
        }
    }

    #[test]
    fn l9_a_detached_retiring_host_is_waited_for_instead_of_adopted() {
        let f = Fixture::new("root-replaced");
        let retirement = HostRetirement::default();
        let slot = Arc::new(GraphSlot::new(f.store.clone(), f.root.clone()));
        retirement
            .0
            .retiring
            .lock()
            .unwrap()
            .insert(f.root.clone(), slot);
        std::fs::rename(&f.root, f.dir.join("moved")).unwrap();
        if !cfg!(target_os = "android") {
            std::fs::create_dir(&f.root).unwrap();
        }
        assert!(
            retirement.adopt(&f.root).is_none(),
            "a reopen needs a fresh root witness"
        );
        assert_eq!(
            retirement.wait_overlapping(
                &f.root,
                &first_key(&f.root),
                Duration::from_millis(10),
                |_| {}
            ),
            Err(f.root.clone())
        );
    }

    struct Fixture {
        dir: PathBuf,
        root: PathBuf,
        app_data: PathBuf,
        store: Arc<Store>,
    }

    impl Fixture {
        fn new(tag: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("tine-retire-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let graph = dir.join("graph");
            std::fs::create_dir_all(graph.join("pages")).unwrap();
            std::fs::write(graph.join("pages/a.md"), "- one\n").unwrap();
            let app_data = dir.join("app");
            std::fs::create_dir_all(&app_data).unwrap();
            let store = Arc::new(Store::open(&graph, Default::default()).unwrap().0);
            store.whole_graph().unwrap();
            let root = Store::canonical_root(&graph).unwrap();
            Self {
                dir,
                root,
                app_data,
                store,
            }
        }

        /// A slot bound to `window` in `registry`, running a host.
        fn bind(&self, registry: &mut GraphRegistry, window: &str) -> Arc<GraphSlot> {
            let mut slot = GraphSlot::new(self.store.clone(), self.root.clone());
            let host = PageHost::start_for_tests(&self.store, &self.app_data).unwrap();
            *slot.host.get_mut().unwrap() = PageHostSlot::Running(host);
            let slot = Arc::new(slot);
            assert!(registry
                .bind(window.into(), slot.clone())
                .unwrap()
                .is_none());
            slot
        }

        fn disk(&self) -> String {
            std::fs::read_to_string(self.root.join("pages/a.md")).unwrap()
        }

        fn closed(&self) -> bool {
            matches!(
                self.store.is_graph_ready(),
                Err(tine_store::LoadError::Closed)
            )
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    /// A window's view of `slot`'s host: its session, page a's key and
    /// version, and its next request id.
    struct Window {
        session: u64,
        key: String,
        version: u64,
        next: u64,
    }

    fn json<T: serde::Serialize>(value: T) -> serde_json::Value {
        serde_json::to_value(value).unwrap()
    }

    fn running<T>(slot: &GraphSlot, work: impl FnOnce(&PageHost) -> T) -> T {
        match &*slot.host.read().unwrap() {
            PageHostSlot::Running(host) => work(host),
            _ => panic!("no host"),
        }
    }

    /// A window (re)loads over `slot` and opens page a.
    fn window(slot: &GraphSlot) -> Window {
        let (sender, mail) = mpsc::channel::<PageMail>();
        running(slot, |host| {
            host.retarget(move |mail| {
                let _ = sender.send(mail);
            });
            let reloaded = json(host.window_reloaded());
            let session = reloaded["session"].as_u64().unwrap();
            let id = reloaded["nextId"].as_u64().unwrap();
            let opened = host.open(session, id, &PageId::from("pages/a.md"));
            let key = json(opened.unwrap())["key"].as_str().unwrap().to_owned();
            loop {
                let mail = json(mail.recv_timeout(Duration::from_secs(20)).unwrap());
                if mail["answer"]["id"].as_u64() == Some(id) {
                    let version = mail["page"]["version"].as_u64().unwrap();
                    return Window {
                        session,
                        key,
                        version,
                        next: id + 1,
                    };
                }
            }
        })
    }

    fn submit(
        slot: &GraphSlot,
        window: &Window,
        body: &str,
    ) -> Result<(), tine_store::PageRefusal> {
        running(slot, |host| {
            let dto = host_dto(slot, body);
            let kinds = [EditKind::SaveBlock];
            host.submit(
                window.session,
                window.next,
                &window.key,
                &dto,
                window.version,
                None,
                &kinds,
            )
        })
    }

    fn host_dto(slot: &GraphSlot, body: &str) -> tine_index::model::PageDto {
        let page = PageId::from("pages/a.md");
        slot.store.page_of(&page, body.as_bytes()).unwrap().doc
    }

    fn hold(slot: &GraphSlot) -> Box<dyn Send> {
        running(slot, |host| {
            Box::new(host.pause_for_tests(&[PageId::from("pages/a.md")]))
        })
    }

    /// Plan v3 §3 (B2), S2: a window destroyed while its host holds an
    /// admitted request hands the binding to its retirement, which keeps
    /// the root owned (Waiting past a bound), applies and saves the request,
    /// and only then closes the Store. A late user of the old Arc then
    /// finds no host and a closed Store (the existing closed-store error).
    #[test]
    fn a_released_host_saves_its_admitted_input_before_its_store_closes() {
        let f = Fixture::new("admitted");
        let mut registry = GraphRegistry::default();
        let slot = f.bind(&mut registry, "graph-1");
        let window = window(&slot);
        let reservation = hold(&slot);
        submit(&slot, &window, "- two\n").unwrap();
        assert!(
            registry.remove("graph-1").is_none(),
            "the retirement keeps a running host"
        );
        let retirement = registry.retirement.clone();
        assert!(!retirement.is_idle());
        assert_eq!(
            retirement.wait_idle(Duration::from_millis(300)),
            Err(vec![f.root.clone()]),
            "Waiting past the bound: the root stays retiring"
        );
        assert!(!f.closed());
        drop(reservation);
        assert_eq!(retirement.wait_idle(Duration::from_secs(20)), Ok(()));
        assert_eq!(f.disk(), "- two\n", "the admitted input is saved first");
        assert!(f.closed(), "then the Store closes");
        assert!(matches!(*slot.host_slot().unwrap(), PageHostSlot::Off));
    }

    /// Plan v3 §3 (B2): a stop that cannot keep custody (neither the save
    /// nor the draft can be written) is aborted, the host stays alive with
    /// the input, and the stop is retried until it completes.
    #[cfg(unix)]
    #[test]
    fn an_aborted_retirement_keeps_the_host_alive_and_retries() {
        use std::os::unix::fs::PermissionsExt;
        let f = Fixture::new("aborted");
        let mut registry = GraphRegistry::default();
        let slot = f.bind(&mut registry, "graph-1");
        let window = window(&slot);
        let drafts = f.app_data.join("drafts-v2/test-graph");
        let pages = f.root.join("pages");
        let mode = |dir: &std::path::Path, mode| {
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(mode)).unwrap()
        };
        mode(&pages, 0o555);
        mode(&drafts, 0o555);
        submit(&slot, &window, "- two\n").unwrap();
        assert!(registry.remove("graph-1").is_none());
        let retirement = registry.retirement.clone();
        assert!(retirement.wait_idle(Duration::from_millis(2500)).is_err());
        assert!(
            slot.host_slot().unwrap().running().is_ok(),
            "the host stays alive"
        );
        assert!(!f.closed());
        mode(&pages, 0o755);
        mode(&drafts, 0o755);
        assert_eq!(retirement.wait_idle(Duration::from_secs(30)), Ok(()));
        assert_eq!(f.disk(), "- two\n");
        assert!(f.closed());
    }

    /// Plan v3 §3, S2: reopening a retiring root adopts its Store and host
    /// (one driver) under a fresh binding; the old binding's late release
    /// and its last Arc touch neither, and the old session is not admitted.
    #[test]
    fn a_reopened_root_adopts_its_retiring_host_under_a_fresh_binding() {
        let f = Fixture::new("adopt");
        let mut registry = GraphRegistry::default();
        let old = f.bind(&mut registry, "graph-1");
        let stale = window(&old);
        let reservation = hold(&old);
        assert!(registry.remove("graph-1").is_none());
        let retirement = registry.retirement.clone();
        let (store, host, _) = retirement.adopt(&f.root).expect("the retiring host");
        assert!(Arc::ptr_eq(&store, &f.store), "one Store");
        assert!(
            matches!(host, PageHostSlot::Running(_)),
            "the same host: one driver"
        );
        assert!(retirement.is_idle());
        assert!(retirement.adopt(&f.root).is_none(), "adopted once");
        let mut fresh = GraphSlot::new(store, f.root.clone());
        *fresh.host.get_mut().unwrap() = host;
        let fresh = Arc::new(fresh);
        assert_ne!(fresh.binding_generation, old.binding_generation);
        assert!(registry
            .bind("graph-2".into(), fresh.clone())
            .unwrap()
            .is_none());
        assert!(registry
            .release_binding("graph-1", old.binding_generation)
            .is_none());
        assert!(registry
            .slot("graph-2")
            .is_some_and(|slot| Arc::ptr_eq(&slot, &fresh)));
        drop(old);
        std::thread::sleep(Duration::from_millis(400));
        assert!(
            !f.closed(),
            "neither the handed-over slot nor its retirement closes the Store"
        );
        drop(reservation);
        let window = window(&fresh);
        assert!(
            submit(&fresh, &stale, "- stale\n").is_err(),
            "S2: the old owner's session is not admitted"
        );
        submit(&fresh, &window, "- adopted\n").unwrap();
        assert!(registry.remove("graph-2").is_none());
        assert_eq!(retirement.wait_idle(Duration::from_secs(20)), Ok(()));
        assert_eq!(f.disk(), "- adopted\n");
        assert!(f.closed());
    }

    /// An adoption over a stop the retirement already began: the adopting
    /// window's reload (`window_crash`) aborts it, and its input is admitted.
    #[test]
    fn an_adopted_host_admits_again_after_a_begun_stop() {
        let f = Fixture::new("adopt-stop");
        let mut registry = GraphRegistry::default();
        let old = f.bind(&mut registry, "graph-1");
        assert_eq!(
            running(&old, PageHost::orphan_stop),
            tine_pagehost::StopState::Ready
        );
        // Retiring, as `retire` leaves it, with no thread to finish it.
        let retirement = registry.retirement.clone();
        retirement
            .0
            .retiring
            .lock()
            .unwrap()
            .insert(f.root.clone(), old.clone());
        let (store, host, _) = retirement.adopt(&f.root).unwrap();
        let mut fresh = GraphSlot::new(store, f.root.clone());
        *fresh.host.get_mut().unwrap() = host;
        let window = window(&fresh);
        assert_eq!(submit(&fresh, &window, "- adopted\n"), Ok(()));
        *fresh.host.write().unwrap() = PageHostSlot::Off;
    }

    /// The registry hands a host-less slot straight back, for the caller to
    /// drop outside the lock (today's path).
    #[test]
    fn a_slot_without_a_host_is_returned_for_the_caller_to_drop() {
        let f = Fixture::new("off");
        let mut registry = GraphRegistry::default();
        let slot = Arc::new(GraphSlot::new(f.store.clone(), f.root.clone()));
        registry.bind("graph-1".into(), slot.clone()).unwrap();
        let released = registry.remove("graph-1").expect("returned");
        assert!(Arc::ptr_eq(&released, &slot));
        assert!(registry.retirement.is_idle());
    }

    /// A retiring host whose page input is admitted but held: it cannot stop
    /// until `reservation` drops. Bound as `graph-1` in `graphs`, then
    /// released.
    fn retiring(f: &Fixture, graphs: &RwLock<GraphRegistry>) -> Box<dyn Send> {
        let slot = f.bind(&mut graphs.write().unwrap(), "graph-1");
        let window = window(&slot);
        let reservation = hold(&slot);
        submit(&slot, &window, "- two\n").unwrap();
        assert!(graphs.write().unwrap().remove("graph-1").is_none());
        reservation
    }

    /// Manager rule after P1: an open of a root overlapping a retiring
    /// graph waits for it to save and close, says so once, and holds no
    /// registry lock meanwhile (other windows' commands and closes go on).
    #[test]
    fn an_overlapping_open_waits_outside_the_registry_lock_until_the_retirement_ends() {
        let f = Fixture::new("overlap-wait");
        let graphs = RwLock::new(GraphRegistry::default());
        let reservation = retiring(&f, &graphs);
        let inner = f.root.join("pages");
        let (began, waiting) = mpsc::channel();
        std::thread::scope(|scope| {
            let open = scope.spawn(|| {
                wait_for_retiring_overlaps(
                    &graphs,
                    &inner,
                    &first_key(&inner),
                    Duration::from_secs(20),
                    |saving| began.send(saving.to_path_buf()).unwrap(),
                )
            });
            assert_eq!(
                waiting.recv_timeout(Duration::from_secs(20)).unwrap(),
                f.root
            );
            let deadline = Instant::now() + Duration::from_secs(5);
            while graphs.try_write().is_err() {
                assert!(
                    Instant::now() < deadline,
                    "the open waits holding the registry lock"
                );
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(!open.is_finished(), "the open waits for the retirement");
            drop(reservation);
            assert_eq!(open.join().unwrap(), Ok(()));
        });
        assert_eq!(f.disk(), "- two\n");
        assert!(f.closed(), "the open went on only once the Store closed");
    }

    fn saved(f: &Fixture, text: &str) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while f.disk() != text {
            assert!(Instant::now() < deadline, "typing is saved again");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// F6: a window switching to a root nested in its own graph's has that graph's host
    /// held first, with the admitted input saved and nothing more taken. It keeps the
    /// graph until the new one is bound: after an open that failed, typing is saved.
    #[test]
    fn f6_a_failed_switch_to_a_nested_root_leaves_the_window_its_graph_and_its_host() {
        let f = Fixture::new("f6-nested");
        let graphs = RwLock::new(GraphRegistry::default());
        let slot = f.bind(&mut graphs.write().unwrap(), "main");
        let before = window(&slot);
        let reservation = hold(&slot);
        submit(&slot, &before, "- two\n").unwrap();
        let told = AtomicBool::new(false);
        let held = std::thread::scope(|scope| {
            let stop = scope.spawn(|| {
                super::hold(&slot, Duration::from_secs(20), |saving| {
                    assert_eq!(saving, f.root);
                    told.store(true, std::sync::atomic::Ordering::Release);
                })
            });
            std::thread::sleep(Duration::from_millis(300));
            assert!(!stop.is_finished(), "the open waits for the input");
            drop(reservation);
            stop.join().unwrap()
        });
        assert!(told.into_inner(), "the window heard that it waits");
        assert_eq!(f.disk(), "- two\n", "the old graph saved first");
        assert!(submit(&slot, &before, "- late\n").is_err());
        // The open failed: the window binds to its graph again.
        assert!(held);
        let has = graphs.read().unwrap().slot("main").unwrap();
        assert!(Arc::ptr_eq(&has, &slot) && !f.closed());
        let cancelled = &slot.background_cancelled;
        assert!(!cancelled.load(std::sync::atomic::Ordering::Acquire));
        submit(&slot, &window(&slot), "- three\n").unwrap();
        saved(&f, "- three\n");
    }

    /// Opened, the new graph takes the window, and the old one closes.
    #[test]
    fn a_window_lets_go_of_its_graph_when_the_new_one_is_bound() {
        let (f, new) = (Fixture::new("held-old"), Fixture::new("held-new"));
        let graphs = RwLock::new(GraphRegistry::default());
        let slot = f.bind(&mut graphs.write().unwrap(), "main");
        assert!(super::hold(&slot, Duration::from_secs(20), |_| {}));
        let next = Arc::new(GraphSlot::new(new.store.clone(), new.root.clone()));
        let old = graphs.write().unwrap().bind("main".into(), next.clone());
        assert!(old.is_ok_and(|old| old.is_none()), "its host retires");
        let retirement = graphs.read().unwrap().retirement.clone();
        assert_eq!(retirement.wait_idle(Duration::from_secs(20)), Ok(()));
        assert!(f.closed(), "nothing holds the old graph");
        let has = graphs.read().unwrap().slot("main").unwrap();
        assert!(Arc::ptr_eq(&has, &next));
    }

    /// A graph that cannot be saved in time refuses the open and goes on.
    #[test]
    fn a_host_that_does_not_stop_in_time_goes_on_and_refuses_the_open() {
        let f = Fixture::new("held-stuck");
        let graphs = RwLock::new(GraphRegistry::default());
        let slot = f.bind(&mut graphs.write().unwrap(), "main");
        let before = window(&slot);
        let reservation = hold(&slot);
        submit(&slot, &before, "- two\n").unwrap();
        assert!(!super::hold(&slot, Duration::from_millis(300), |_| {}));
        drop(reservation);
        submit(&slot, &window(&slot), "- three\n").unwrap();
        saved(&f, "- three\n");
    }

    /// Past the bound the open is refused, naming the graph still saving;
    /// an open that raced past the wait is refused by `bind`, which counts
    /// a retiring root as owned. The same root is adopted, never waited for.
    #[test]
    fn a_stuck_retirement_refuses_an_overlapping_open_naming_the_saving_graph() {
        let f = Fixture::new("overlap-stuck");
        let late = Fixture::new("overlap-late");
        let graphs = RwLock::new(GraphRegistry::default());
        let reservation = retiring(&f, &graphs);
        let inner = f.root.join("pages");
        let saving = f.root.display().to_string();
        let mut told = None;
        let error = wait_for_retiring_overlaps(
            &graphs,
            &inner,
            &first_key(&inner),
            Duration::from_millis(300),
            |root| told = Some(root.to_path_buf()),
        )
        .unwrap_err();
        assert_eq!(told.as_deref(), Some(f.root.as_path()));
        assert!(
            error.contains(&saving) && error.contains("still saving"),
            "{error}"
        );
        let slot = Arc::new(GraphSlot::new(late.store.clone(), inner));
        let Err(error) = graphs.write().unwrap().bind("graph-2".into(), slot) else {
            panic!("a retiring root is owned");
        };
        assert!(
            error.contains(&saving) && error.contains("still saving"),
            "{error}"
        );
        assert_eq!(
            wait_for_retiring_overlaps(
                &graphs,
                &f.root,
                &first_key(&f.root),
                Duration::ZERO,
                |_| { panic!("the same root is adopted, not waited for") }
            ),
            Ok(())
        );
        assert!(!f.closed());
        drop(reservation);
        let retirement = graphs.read().unwrap().retirement.clone();
        retirement.wait_idle(Duration::from_secs(20)).unwrap();
        assert!(f.closed());
    }

    /// A page writer (STEP3 §7) as its command runs it
    /// (`commands.rs` `rename_page`): page a renamed to `to` through the host
    /// of `slot`, on `slot` as a worker that captured it finds it.
    fn late_writer(slot: &GraphSlot, to: &str) -> Result<(), String> {
        let gate = slot.host_slot()?;
        rename(&slot.store, gate.running()?, to)
    }

    fn rename(store: &Store, host: &PageHost, to: &str) -> Result<(), String> {
        tine_ops::pages::rename_page_expected(store, host, "a", to, None)
            .map_err(|error| error.to_string())
    }

    /// REVIEW-3b-P1 B1: a page writer that captured the old slot before
    /// its root was adopted gets the stale-binding outcome under the gate.
    /// It never writes past the adopted host's hold.
    #[test]
    fn review_p1_late_old_slot_writer_cannot_bypass_adopted_reservation() {
        let f = Fixture::new("late-writer");
        let mut registry = GraphRegistry::default();
        let old = f.bind(&mut registry, "graph-1");
        let reservation = hold(&old);
        assert!(registry.remove("graph-1").is_none());
        let retirement = registry.retirement.clone();
        let (store, host, _) = retirement.adopt(&f.root).unwrap();
        let mut fresh = GraphSlot::new(store, f.root.clone());
        *fresh.host.get_mut().unwrap() = host;
        let fresh = Arc::new(fresh);
        assert!(registry
            .bind("graph-2".into(), fresh.clone())
            .unwrap()
            .is_none());
        assert_eq!(late_writer(&old, "stale"), Err(STALE_BINDING.to_owned()));
        assert_eq!(f.disk(), "- one\n", "the adopted reservation holds");
        drop(reservation);
        assert_eq!(
            late_writer(&old, "stale"),
            Err(STALE_BINDING.to_owned()),
            "revoked for good, not only while the page is reserved"
        );
        assert!(fresh.host_slot().unwrap().running().is_ok());
        assert!(registry.remove("graph-2").is_none());
        assert_eq!(retirement.wait_idle(Duration::from_secs(20)), Ok(()));
        assert_eq!(f.disk(), "- one\n");
        assert!(f.closed());
    }

    /// B1: a writer already under the gate keeps custody. The adoption waits
    /// for it, and only then revokes the slot for writers still to come.
    #[test]
    fn a_writer_inside_the_gate_finishes_before_its_slot_is_adopted() {
        let f = Fixture::new("inside-gate");
        let mut old = GraphSlot::new(f.store.clone(), f.root.clone());
        let host = PageHost::start_for_tests(&f.store, &f.app_data).unwrap();
        *old.host.get_mut().unwrap() = PageHostSlot::Running(host);
        let old = Arc::new(old);
        // Retiring, as `retire` leaves it, with no thread to finish it.
        let retirement = HostRetirement::default();
        retirement
            .0
            .retiring
            .lock()
            .unwrap()
            .insert(f.root.clone(), old.clone());
        let (entered, release) = (Barrier::new(2), Barrier::new(2));
        let adopted = std::thread::scope(|scope| {
            let writer = scope.spawn(|| {
                let gate = old.host_slot().unwrap();
                entered.wait();
                release.wait();
                rename(&old.store, gate.running()?, "inside")
            });
            entered.wait();
            let adopt = scope.spawn(|| retirement.adopt(&f.root));
            std::thread::sleep(Duration::from_millis(200));
            assert!(!adopt.is_finished(), "the adoption waits for the writer");
            release.wait();
            assert_eq!(writer.join().unwrap(), Ok(()));
            adopt.join().unwrap()
        });
        assert!(
            !f.root.join("pages/a.md").exists() && f.root.join("pages/inside.md").exists(),
            "the writer under the gate finished"
        );
        let (_, host, _) = adopted.expect("then the adoption");
        assert!(matches!(host, PageHostSlot::Running(_)));
        assert_eq!(late_writer(&old, "late"), Err(STALE_BINDING.to_owned()));
        drop(host);
    }

    fn app_state() -> AppState {
        AppState {
            graphs: RwLock::new(GraphRegistry::default()),
            graph_load: Mutex::new(()),
            last_focused: Mutex::new(None),
            capture_graph: Mutex::new(Default::default()),
            #[cfg(desktop)]
            next_window: std::sync::atomic::AtomicU64::new(1),
        }
    }

    /// The exit left pending by the last window's close (as `lib.rs`'s
    /// `exit_after_retirement` leaves it), with no other window, run while
    /// `open` runs; whether it exited, and whether `exit` ran.
    fn pending_exit(state: &AppState, open: impl FnOnce()) -> (bool, bool) {
        pending_exit_with(state, &AtomicBool::new(false), open)
    }

    /// `pending_exit` while `window` says whether another graph window
    /// exists when the exit decides.
    fn pending_exit_with(
        state: &AppState,
        window: &AtomicBool,
        open: impl FnOnce(),
    ) -> (bool, bool) {
        let exited = AtomicBool::new(false);
        std::thread::scope(|scope| {
            let waiter = scope.spawn(|| {
                exit_when_unowned(
                    state,
                    Duration::from_secs(20),
                    || window.load(std::sync::atomic::Ordering::SeqCst),
                    || exited.store(true, std::sync::atomic::Ordering::SeqCst),
                )
            });
            open();
            (
                waiter.join().unwrap().expect("no host stays stuck"),
                exited.load(std::sync::atomic::Ordering::SeqCst),
            )
        })
    }

    /// Adopt `f`'s retiring root as an open does, and bind it to graph-2;
    /// `paused` runs between the adoption and the bind.
    fn reopen(f: &Fixture, state: &AppState, paused: impl FnOnce()) {
        let _load = state.graph_load.lock().unwrap();
        let retirement = state.graphs.read().unwrap().retirement.clone();
        let (store, host, _) = retirement.adopt(&f.root).unwrap();
        paused();
        let mut fresh = GraphSlot::new(store, f.root.clone());
        *fresh.host.get_mut().unwrap() = host;
        let mut graphs = state.graphs.write().unwrap();
        assert!(graphs
            .bind("graph-2".into(), Arc::new(fresh))
            .unwrap()
            .is_none());
    }

    /// Tear down a state whose graph-2 adopted `f`'s host.
    fn close_reopened(f: &Fixture, state: &AppState, reservation: Box<dyn Send>) {
        drop(reservation);
        assert!(state.graphs.write().unwrap().remove("graph-2").is_none());
        let retirement = state.graphs.read().unwrap().retirement.clone();
        assert_eq!(retirement.wait_idle(Duration::from_secs(20)), Ok(()));
        assert!(f.closed());
    }

    /// Positive control: with no open, the pending exit runs once the
    /// retirement ends.
    #[test]
    fn a_pending_exit_runs_once_the_last_retirement_ends() {
        let f = Fixture::new("exit-runs");
        let state = app_state();
        let reservation = retiring(&f, &state.graphs);
        assert_eq!(
            pending_exit(&state, || {
                std::thread::sleep(Duration::from_millis(200));
                drop(reservation);
            }),
            (true, true)
        );
        assert_eq!(f.disk(), "- two\n");
        assert!(f.closed());
    }

    /// REVIEW-3b-P1 B2: reopening the retiring root adopts it, which empties
    /// the retirement and wakes the pending exit; the bound graph cancels it.
    #[test]
    fn review_p1_b2_a_same_root_adoption_cancels_the_pending_exit() {
        let f = Fixture::new("exit-adopt");
        let state = app_state();
        let reservation = retiring(&f, &state.graphs);
        assert_eq!(
            pending_exit(&state, || reopen(&f, &state, || ())),
            (false, false)
        );
        close_reopened(&f, &state, reservation);
    }

    /// B2: an open paused between its adoption and its bind while the exit
    /// wakes. The exit waits for the open (`graph_load`), then cancels.
    #[test]
    fn review_p1_b2_an_open_paused_between_adopt_and_bind_cancels_the_pending_exit() {
        let f = Fixture::new("exit-paused");
        let state = app_state();
        let reservation = retiring(&f, &state.graphs);
        assert_eq!(
            pending_exit(&state, || reopen(&f, &state, || {
                assert!(state.graphs.read().unwrap().retirement.is_idle());
                std::thread::sleep(Duration::from_millis(300));
            })),
            (false, false)
        );
        close_reopened(&f, &state, reservation);
    }

    /// B2: another root bound while the last retirement runs; the retirement
    /// then ends normally, and the bound graph cancels the exit.
    #[test]
    fn review_p1_b2_an_other_root_bind_cancels_the_pending_exit() {
        let (f, other) = (Fixture::new("exit-a"), Fixture::new("exit-b"));
        let state = app_state();
        let reservation = retiring(&f, &state.graphs);
        let opened = pending_exit(&state, || {
            {
                let _load = state.graph_load.lock().unwrap();
                other.bind(&mut state.graphs.write().unwrap(), "graph-2");
            }
            drop(reservation);
        });
        assert_eq!(opened, (false, false));
        assert!(f.closed(), "the retirement ended");
        assert!(state.graphs.write().unwrap().remove("graph-2").is_none());
        let retirement = state.graphs.read().unwrap().retirement.clone();
        assert_eq!(retirement.wait_idle(Duration::from_secs(20)), Ok(()));
    }

    /// G6(a): a window created during the wait cancels the exit, whether or
    /// not it has sent its load (no graph is bound, none is retiring).
    #[test]
    fn g6_a_window_created_during_the_wait_cancels_the_pending_exit() {
        let f = Fixture::new("exit-window");
        let state = app_state();
        let reservation = retiring(&f, &state.graphs);
        let created = AtomicBool::new(false);
        let outcome = pending_exit_with(&state, &created, || {
            std::thread::sleep(Duration::from_millis(200));
            created.store(true, std::sync::atomic::Ordering::SeqCst);
            drop(reservation);
        });
        assert_eq!(outcome, (false, false));
        assert_eq!(f.disk(), "- two\n");
        assert!(f.closed(), "the retirement ended");
        assert_eq!(state.graphs.read().unwrap().len(), 0, "no graph was bound");
    }

    /// STEP3-DESIGN B-QA: a host still saving past the exit's bound keeps
    /// Tine running; the exit names its root (for the window that adopts it)
    /// and never exits over its input, which then saves.
    #[test]
    fn b_qa_a_host_still_saving_past_the_bound_names_its_root_and_never_exits() {
        let f = Fixture::new("exit-stuck");
        let state = app_state();
        let reservation = retiring(&f, &state.graphs);
        let exited = AtomicBool::new(false);
        let outcome = exit_when_unowned(
            &state,
            Duration::from_millis(200),
            || false,
            || exited.store(true, std::sync::atomic::Ordering::SeqCst),
        );
        assert_eq!(outcome, Err(vec![f.root.clone()]));
        assert!(!exited.load(std::sync::atomic::Ordering::SeqCst));
        assert_eq!(f.disk(), "- one\n", "the input is still held");
        drop(reservation);
        let retirement = state.graphs.read().unwrap().retirement.clone();
        assert_eq!(retirement.wait_idle(Duration::from_secs(20)), Ok(()));
        assert_eq!(f.disk(), "- two\n");
        assert!(f.closed());
    }

    /// G6(b), data safety: closing the last window (`close_graph_window`)
    /// over a hosted page with unsaved input unbinds and retires its graph
    /// first; the exit runs only once that input is on disk.
    #[test]
    fn g6_closing_the_last_window_saves_its_unsaved_input_before_the_exit() {
        let f = Fixture::new("exit-close");
        let state = app_state();
        let slot = f.bind(&mut state.graphs.write().unwrap(), "graph-1");
        let window = window(&slot);
        let reservation = hold(&slot);
        submit(&slot, &window, "- unsaved\n").unwrap();
        drop(slot);
        assert_eq!(f.disk(), "- one\n", "the input is not saved yet");
        assert!(crate::state::release_window_graph(&state.graphs, "graph-1"));
        let at_exit = Mutex::new(None);
        std::thread::scope(|scope| {
            let waiter = scope.spawn(|| {
                exit_when_unowned(
                    &state,
                    Duration::from_secs(20),
                    || false,
                    || {
                        *at_exit.lock().unwrap() = Some(f.disk());
                    },
                )
            });
            std::thread::sleep(Duration::from_millis(200));
            assert!(!waiter.is_finished(), "the exit waits for the retirement");
            drop(reservation);
            assert_eq!(waiter.join().unwrap(), Ok(true));
        });
        assert_eq!(*at_exit.lock().unwrap(), Some("- unsaved\n".to_owned()));
        assert!(f.closed());
    }

    /// `f`'s owner lease, held by `slot` as an app binding's is (CLI
    /// PROTOCOL §3.1); the lock path a later claim of the graph takes.
    #[cfg(desktop)]
    fn lease(f: &Fixture, slot: &Arc<GraphSlot>) -> PathBuf {
        use tine_owner::{lease::Claimed, lock::OwnerLock, namespace::Namespace};
        let owners = Namespace::at(f.dir.join("owners")).unwrap();
        let paths = owners.graph(&slot.root_key).unwrap();
        let lock = OwnerLock::try_take(&paths.lock, "app").unwrap().unwrap();
        let path = paths.lock.clone();
        *slot.owner.lock().unwrap() = Some(crate::owner::serve_app(
            Claimed::from_lock(lock, paths),
            slot,
        ));
        path
    }

    #[cfg(desktop)]
    fn lease_free(lock: &std::path::Path) -> bool {
        tine_owner::lock::OwnerLock::try_take(lock, "serve")
            .unwrap()
            .is_some()
    }

    fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !done() {
            assert!(Instant::now() < deadline, "{what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// R1 (s3b O6 neighbour): a window closed after its host's driver
    /// panicked (a host bug) retires that host for good, through the real
    /// retirement thread: the slot leaves the retirement, the Store closes,
    /// the owner lease is free and the pending app exit runs. The draft the
    /// host wrote before it died stays, and the reopen, which has nothing
    /// left to adopt, launches a fresh host that recovers and saves it and
    /// saves new input.
    #[cfg(all(unix, desktop))]
    #[test]
    fn r1_a_window_closed_after_a_driver_panic_retires_its_host_for_good() {
        use std::os::unix::fs::PermissionsExt;
        let f = Fixture::new("driver-ended");
        let state = app_state();
        let slot = f.bind(&mut state.graphs.write().unwrap(), "graph-1");
        let lock = lease(&f, &slot);
        let shown = window(&slot);
        // The save cannot be written, so the host drafts the input.
        let pages = f.root.join("pages");
        let mode =
            |mode| std::fs::set_permissions(&pages, std::fs::Permissions::from_mode(mode)).unwrap();
        mode(0o555);
        submit(&slot, &shown, "- two\n").unwrap();
        let drafts = f.app_data.join("drafts-v2/test-graph");
        let drafted = || {
            std::fs::read_dir(&drafts).is_ok_and(|entries| {
                entries.flatten().any(|entry| {
                    let path = entry.path();
                    path.extension().is_some_and(|ext| ext == "draft")
                        && std::fs::read(path).is_ok_and(|bytes| bytes.starts_with(b"TINEDRF2"))
                })
            })
        };
        // A temp already has the draft magic. Wait for the host's directory sync.
        wait_for("the unsaved input was never drafted", || {
            f.store.diagnostics()["storage"]["draftsWritten"]
                .as_u64()
                .is_some_and(|count| count > 0)
        });
        running(&slot, PageHost::crash_driver_for_tests);
        mode(0o755);
        drop(slot);
        assert!(crate::state::release_window_graph(&state.graphs, "graph-1"));
        let exited = AtomicBool::new(false);
        let exit = exit_when_unowned(
            &state,
            Duration::from_secs(10),
            || false,
            || exited.store(true, std::sync::atomic::Ordering::SeqCst),
        );
        assert_eq!(exit, Ok(true), "app exit is not blocked by the dead host");
        assert!(exited.load(std::sync::atomic::Ordering::SeqCst));
        let retirement = state.graphs.read().unwrap().retirement.clone();
        assert!(retirement.is_idle(), "the slot left the retirement");
        assert!(f.closed(), "the Store closed");
        // Released last, just after the slot leaves the map (`close_stopped`).
        wait_for("the owner lease was never released", || lease_free(&lock));
        assert_eq!(f.disk(), "- one\n");
        assert!(drafted(), "the draft stays for recovery");
        // The reopen: nothing to adopt, so a fresh Store and host.
        assert!(retirement.adopt(&f.root).is_none());
        let store = Arc::new(Store::open(&f.root, Default::default()).unwrap().0);
        store.whole_graph().unwrap();
        let mut fresh = GraphSlot::new(store, f.root.clone());
        let host = PageHost::start_for_tests(&fresh.store, &f.app_data).unwrap();
        *fresh.host.get_mut().unwrap() = PageHostSlot::Running(host);
        let fresh = Arc::new(fresh);
        assert!(state
            .graphs
            .write()
            .unwrap()
            .bind("graph-2".into(), fresh.clone())
            .unwrap()
            .is_none());
        let recovered = json(running(&fresh, PageHost::draft_status));
        wait_for(
            &format!("the recovered draft was never saved: {recovered}"),
            || f.disk() == "- two\n",
        );
        let window = window(&fresh);
        submit(&fresh, &window, "- three\n").unwrap();
        wait_for("the fresh host's write never landed", || {
            f.disk() == "- three\n"
        });
        drop(fresh);
        assert!(state.graphs.write().unwrap().remove("graph-2").is_none());
        assert_eq!(retirement.wait_idle(Duration::from_secs(20)), Ok(()));
    }

    /// R1: a reopen that finds the root still retiring with a dead host
    /// (before the retirement thread's next pass) never adopts it: it ends
    /// that retirement itself, so the open claims the lease and starts a
    /// fresh host instead.
    #[cfg(desktop)]
    #[test]
    fn r1_a_reopen_never_adopts_a_host_whose_driver_ended() {
        let f = Fixture::new("adopt-ended");
        let mut registry = GraphRegistry::default();
        let old = f.bind(&mut registry, "graph-1");
        let lock = lease(&f, &old);
        running(&old, PageHost::crash_driver_for_tests);
        // Retiring, as `retire` leaves it, with no thread to finish it.
        let retirement = registry.retirement.clone();
        retirement
            .0
            .retiring
            .lock()
            .unwrap()
            .insert(f.root.clone(), old.clone());
        assert!(retirement.adopt(&f.root).is_none(), "never adopted");
        assert!(retirement.is_idle());
        assert!(matches!(*old.host_slot().unwrap(), PageHostSlot::Off));
        assert!(f.closed());
        assert!(lease_free(&lock));
    }

    /// R1 siblings: a graph switch retires the displaced binding the same
    /// way, and `stop_pass` (retirement's pass and `tine serve`'s stop) ends
    /// a dead host instead of panicking.
    #[test]
    fn r1_a_graph_switch_after_a_driver_panic_retires_the_old_host_for_good() {
        let f = Fixture::new("switch-ended");
        let other = Fixture::new("switch-target");
        let mut registry = GraphRegistry::default();
        let old = f.bind(&mut registry, "graph-1");
        running(&old, PageHost::crash_driver_for_tests);
        let next = Arc::new(GraphSlot::new(other.store.clone(), other.root.clone()));
        assert!(
            registry.bind("graph-1".into(), next).unwrap().is_none(),
            "the displaced host retires"
        );
        assert_eq!(
            registry.retirement.wait_idle(Duration::from_secs(10)),
            Ok(())
        );
        assert!(f.closed());
        assert!(matches!(*old.host_slot().unwrap(), PageHostSlot::Off));

        let mut host = PageHostSlot::Running(
            PageHost::start_for_tests(&other.store, &other.app_data).unwrap(),
        );
        host.running().unwrap().crash_driver_for_tests();
        assert!(stop_pass(&mut host, &mut Duration::from_secs(1)).is_none());
        assert!(matches!(host, PageHostSlot::Off));
    }

    /// Review R1 of 6dce7d383: a writer that panicked leaves the Store's
    /// writer lock poisoned. Retiring the slot still closes the Store, takes
    /// the slot out of the retirement and releases the owner lease, and
    /// dropping the last slot and Store references (each closes again) does
    /// not panic or abort.
    #[test]
    fn a_retirement_after_a_writer_panicked_closes_and_releases_the_root() {
        let f = Fixture::new("writer-poisoned");
        let state = app_state();
        let slot = f.bind(&mut state.graphs.write().unwrap(), "graph-1");
        // The owner lease exists only on desktop; mobile keeps the close and retirement checks.
        #[cfg(desktop)]
        let lock = lease(&f, &slot);
        f.store.poison_writer_for_tests();
        drop(slot);
        assert!(crate::state::release_window_graph(&state.graphs, "graph-1"));
        let retirement = state.graphs.read().unwrap().retirement.clone();
        assert_eq!(retirement.wait_idle(Duration::from_secs(20)), Ok(()));
        assert!(f.closed(), "the Store closed");
        #[cfg(desktop)]
        wait_for("the owner lease was never released", || lease_free(&lock));
        drop(retirement);
        drop(state);
        f.store.close();
        assert!(f.closed());
    }
}
