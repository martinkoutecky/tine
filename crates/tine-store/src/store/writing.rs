//! The four acquisition methods on [`Store`] hand out write sections.
//! A [`Writing`] holds the write lock, starts landings and orders the
//! transaction engine's page locks.
use super::*;
use std::marker::PhantomData;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::sync::{MutexGuard, TryLockError};

/// Proof that this thread holds the store's write lock, until dropped.
#[must_use]
pub struct Writing<'s> {
    pub(crate) store: &'s Store,
    _held: MutexGuard<'s, ()>,
}

/// A section ends by publishing what its ownership transitions settled
/// ([`Writing::publish_retired`]); not while unwinding, where a second panic
/// would abort.
impl Drop for Writing<'_> {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            self.publish_retired();
        }
    }
}

/// Why [`crate::host_seam::HostStore::try_writing`] gave no section.
pub struct NoSection<'s>(pub(crate) Option<MutexGuard<'s, ()>>);

impl NoSection<'_> {
    /// Panic while holding a poisoned guard so the lock stays poisoned.
    #[track_caller]
    pub fn panic_if_poisoned(self) {
        if let Some(_held) = self.0 {
            panic!("poisoned lock: another task failed inside");
        }
    }
}

/// Try `lock` every 10 ms until `deadline`. The attempt precedes the deadline
/// check, so a past deadline still takes a free lock. Returns `None` if the
/// lock is busy at the deadline. Panics on a poisoned lock.
#[track_caller]
fn lock_by(lock: &Mutex<()>, deadline: Instant) -> Option<MutexGuard<'_, ()>> {
    loop {
        match lock.try_lock() {
            Ok(guard) => return Some(guard),
            Err(TryLockError::Poisoned(_)) => panic!("poisoned planning lock"),
            Err(TryLockError::WouldBlock) => {}
        }
        if Instant::now() >= deadline {
            return None;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

impl Store {
    /// Wait for the write lock. Panics when a writer panicked holding it.
    #[track_caller]
    pub(crate) fn writing(&self) -> Writing<'_> {
        Writing {
            store: self,
            _held: self.writer.lock().unwrap(),
        }
    }

    /// Wait for the write lock until `deadline`, trying every 10 ms.
    /// Returns `None` if the lock is busy then. Panics on a poisoned lock.
    #[track_caller]
    pub(crate) fn writing_by(&self, deadline: Instant) -> Option<Writing<'_>> {
        lock_by(&self.writer, deadline).map(|_held| Writing { store: self, _held })
    }
}

impl<'a> crate::host_seam::HostStore<'a> {
    /// Acquire the store's write section. When `after_panic` is true, takes the
    /// lock over from a writer that panicked while leaving it poisoned for others.
    #[track_caller]
    pub fn writing(&self, after_panic: bool) -> Writing<'a> {
        let _held = match self.0.writer.lock() {
            Ok(held) => held,
            Err(poisoned) if after_panic => poisoned.into_inner(),
            Err(poisoned) => Err(poisoned).unwrap(),
        };
        Writing {
            store: self.0,
            _held,
        }
    }

    /// Take the write section only if it is free now; never waits.
    pub fn try_writing(&self) -> Result<Writing<'a>, NoSection<'a>> {
        match self.0.writer.try_lock() {
            Ok(_held) => Ok(Writing {
                store: self.0,
                _held,
            }),
            Err(TryLockError::WouldBlock) => Err(NoSection(None)),
            Err(TryLockError::Poisoned(held)) => Err(NoSection(Some(held.into_inner()))),
        }
    }
}

impl Writing<'_> {
    /// Sort `files` by their name bytes in O(n log n), then look up each
    /// path lock. The returned handles borrow this section.
    pub(crate) fn pages(&self, files: &[FileId]) -> PageLocks<'_> {
        let graph = &self.store.graph;
        let mut files: Vec<&FileId> = files.iter().collect();
        files.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        PageLocks {
            locks: files
                .into_iter()
                .map(|file| graph.page_lock(&graph.root.join(file.as_str())))
                .collect(),
            section: PhantomData,
        }
    }

    /// Start a landing: the model's position now decides later whether the
    /// publication still has to move the generation. O(1).
    pub(crate) fn landing(&self) -> Landing<'_> {
        Landing::start(self.store)
    }

    /// Publish what ownership transitions settled that no publication has
    /// captured yet, so no view taken after it shows a pre-transition row.
    pub fn publish_retired(&self) {
        let store = self.store;
        // After a failed load nothing publishes until a successful refresh;
        // that refresh's first view takes the rows.
        let failed = matches!(*store.load.status.lock().unwrap(), LoadStatus::Failed(_));
        if failed || !store.graph.has_retired() {
            return;
        }
        if store.defers_publication(false) {
            store.defer_retired();
        } else {
            #[cfg(any(test, feature = "test-faults"))]
            faults::retirement::hit(faults::retirement::BeforeDrain);
            store.changes.publish(Origin::External, Vec::new(), false);
            #[cfg(any(test, feature = "test-faults"))]
            faults::retirement::hit(faults::retirement::Installed);
        }
    }

    /// This section's own store's graph and watcher: what its ownership
    /// transitions move (watch.rs, model/derived_owners.rs).
    pub(crate) fn graph(&self) -> &crate::model::Graph {
        &self.store.graph
    }

    pub(crate) fn watch(&self) -> &crate::watch::WatchHandle {
        &self.store.watch
    }

    /// Whether this is a section of `store`. O(1).
    pub(crate) fn is_of(&self, store: &Store) -> bool {
        std::ptr::eq(self.store, store)
    }

    /// The graph revision naming everything this section did so far.
    pub fn rev(&self) -> GraphRev {
        self.publish_retired();
        self.store.changes.rev()
    }

    /// Catch a panic in `work`, then drop the section outside the catch
    /// before resuming it. A panic publishing at drop poisons the lock
    /// and replaces any panic from the work.
    pub fn contain<R>(self, work: impl FnOnce(&Self) -> R) -> R {
        let result = catch_unwind(AssertUnwindSafe(|| work(&self)));
        #[cfg(any(test, feature = "test-faults"))]
        faults::retirement::after_catch();
        drop(self);
        result.unwrap_or_else(|panic| resume_unwind(panic))
    }
}

/// Page locks named inside a write section, in the store's one order.
pub(crate) struct PageLocks<'w> {
    locks: Vec<Arc<Mutex<()>>>,
    section: PhantomData<&'w ()>,
}

impl PageLocks<'_> {
    /// Wait for every lock, in order. Panics on a poisoned lock.
    pub(crate) fn lock(&self) -> Vec<MutexGuard<'_, ()>> {
        self.locks.iter().map(|lock| lock.lock().unwrap()).collect()
    }

    /// Wait for every lock in order, trying every 10 ms until `deadline`.
    /// If a lock is busy at the deadline, release the acquired locks and
    /// return `None`.
    pub(crate) fn lock_by(&self, deadline: Instant) -> Option<Vec<MutexGuard<'_, ()>>> {
        self.locks
            .iter()
            .map(|lock| lock_by(lock, deadline))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lock_held_at_the_deadline_gives_no_guard_and_a_free_one_is_taken_past_it() {
        let lock = Mutex::new(());
        let held = lock.lock().unwrap();
        assert!(lock_by(&lock, Instant::now()).is_none());
        drop(held);
        assert!(lock_by(&lock, Instant::now()).is_some());
    }
}
