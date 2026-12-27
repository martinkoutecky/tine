//! The test host: a page save as production runs it. It plans with the existing
//! `PagePlan` and hands the operation to a real page host, the only page
//! writer; it writes nothing itself. One crate, so every test target links the
//! same host over the library builds of the store and the page host; a unit
//! test of either crate cannot name it over its own `cfg(test)` build.
#![cfg(feature = "host")]

#[path = "../../test-support/temp_dir.rs"]
mod test_support;

use std::sync::Arc;
use tine_engine::WriteEngine;
use tine_index::model::PageDto;
use tine_names::PageId;
use tine_pagehost::{ApplyRefusal, PageHost};
use tine_store::{EditKind, FileRev, SaveBase, Store, Why};

/// Which owner refused the save. Nothing reached disk.
#[derive(Debug)]
pub enum SaveRefused {
    Planned(Why),
    Host(ApplyRefusal),
}

/// One operation's own changes as one value: the host publishes page by page
/// where a single transaction once published all at once. Lists and flags
/// accumulate; a later publication's scalars (revision, counts) win.
pub fn merged_changes(changes: impl IntoIterator<Item = serde_json::Value>) -> serde_json::Value {
    use serde_json::Value;
    fn merge(into: &mut Value, from: Value) {
        match (into, from) {
            (Value::Object(into), Value::Object(from)) => {
                for (key, value) in from {
                    match into.get_mut(&key) {
                        Some(slot) => merge(slot, value),
                        None => {
                            into.insert(key, value);
                        }
                    }
                }
            }
            (Value::Array(into), Value::Array(from)) => {
                for value in from {
                    if !into.contains(&value) {
                        into.push(value);
                    }
                }
            }
            (Value::Bool(into), Value::Bool(from)) => *into |= from,
            (into, from) => *into = from,
        }
    }
    let mut merged = Value::Object(Default::default());
    for change in changes {
        merge(&mut merged, change);
    }
    merged
}

/// Plan one page save and run it on `host`. Returns the revision of the bytes
/// now on disk, read back rather than assumed.
pub fn save_on(
    host: &PageHost,
    store: &Store,
    kind: EditKind,
    id: &PageId,
    base: SaveBase,
    doc: &PageDto,
) -> Result<FileRev, SaveRefused> {
    let mut plan = store.page_plan(Some(kind));
    plan.save_page(&[kind], id, base, doc);
    let op = plan.plan().map_err(SaveRefused::Planned)?;
    host.apply(op).map_err(SaveRefused::Host)?;
    Ok(store.read(&id.file(), None).unwrap().1)
}

struct Running {
    store: Arc<Store>,
    host: PageHost,
}

/// A thread-local slot that holds a test host. Windows runs thread-local
/// destructors under the loader lock, and dropping a host joins its thread,
/// whose own exit needs that lock: the test thread then never ends, and every
/// other test stalls at its next thread start or exit. The slot drops what it
/// holds on a fresh thread instead.
pub struct ThreadSlot<T: Send + 'static>(pub Option<T>);

impl<T: Send + 'static> Drop for ThreadSlot<T> {
    fn drop(&mut self) {
        if let Some(held) = self.0.take() {
            let _ = std::thread::Builder::new()
                .name("test-host-drop".into())
                .spawn(move || drop(held));
        }
    }
}

/// A running host for one test, under disposable app data. Clones share it, so
/// a test's writer thread uses the same host. Drop it before removing the graph.
#[derive(Clone)]
pub struct HostWriter(Arc<Running>);

impl std::ops::Deref for HostWriter {
    type Target = PageHost;
    fn deref(&self) -> &PageHost {
        &self.0.host
    }
}

impl HostWriter {
    pub fn start(store: &Arc<Store>) -> Self {
        let app_data = test_support::fresh_dir("tine-test-host-");
        let host = PageHost::start_for_tests(store, &app_data).unwrap();
        host.files_are_old_for_tests();
        Self(Arc::new(Running {
            store: store.clone(),
            host,
        }))
    }

    /// This thread's host for `store`, kept across calls as a session keeps its
    /// one host: a helper that has no writer to hand takes it from here.
    pub fn for_store(store: &Arc<Store>) -> Self {
        thread_local! {
            static CURRENT: std::cell::RefCell<ThreadSlot<HostWriter>> = const { std::cell::RefCell::new(ThreadSlot(None)) };
        }
        CURRENT.with(|current| {
            let current = &mut current.borrow_mut().0;
            match current.as_ref() {
                Some(writer) if Arc::ptr_eq(&writer.0.store, store) => writer.clone(),
                _ => current.insert(Self::start(store)).clone(),
            }
        })
    }

    /// The host has nothing held or pending, for a test whose watcher cannot
    /// drain (the load is paused, or the test stopped it).
    pub fn settle(&self) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !self.quiescent_for_tests() {
            assert!(std::time::Instant::now() < deadline, "host did not settle");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    /// Save one page and wait for its publication.
    pub fn save(
        &self,
        kind: EditKind,
        id: &PageId,
        base: SaveBase,
        doc: &PageDto,
    ) -> Result<FileRev, SaveRefused> {
        save_on(&self.0.host, &self.0.store, kind, id, base, doc)
    }
}
