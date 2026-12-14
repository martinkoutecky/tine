//! The four acquisition methods on [`Store`] hand out write sections.
//! A [`Writing`] holds the write lock, starts landings and orders the
//! transaction engine's page locks.
use super::*;
use std::marker::PhantomData;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::sync::{MutexGuard, TryLockError};

/// Proof that this thread holds the store's write lock, until dropped.
#[must_use]
pub(crate) struct Writing<'s> {
    pub(super) store: &'s Store,
    _held: MutexGuard<'s, ()>,
}

/// Why [`Store::try_writing`] gave no section.
#[derive(Debug)]
pub(crate) enum NoSection<'s> {
    /// Another thread holds the lock.
    Busy,
    /// Carries the poisoned guard through the caller's panic.
    Poisoned { _held: MutexGuard<'s, ()> },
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
        self.section(self.writer.lock().unwrap())
    }

    /// Take the write lock only if it is free now; never waits.
    pub(crate) fn try_writing(&self) -> Result<Writing<'_>, NoSection<'_>> {
        match self.writer.try_lock() {
            Ok(held) => Ok(self.section(held)),
            Err(TryLockError::WouldBlock) => Err(NoSection::Busy),
            Err(TryLockError::Poisoned(held)) => Err(NoSection::Poisoned {
                _held: held.into_inner(),
            }),
        }
    }

    /// Wait for the write lock until `deadline`, trying every 10 ms.
    /// Returns `None` if the lock is busy then. Panics on a poisoned lock.
    #[track_caller]
    pub(crate) fn writing_by(&self, deadline: Instant) -> Option<Writing<'_>> {
        lock_by(&self.writer, deadline).map(|held| self.section(held))
    }

    /// Wait for the write lock and take it over from a writer that panicked.
    /// The lock stays poisoned for the other doors.
    pub(crate) fn writing_after_panic(&self) -> Writing<'_> {
        self.section(self.writer.lock().unwrap_or_else(|e| e.into_inner()))
    }

    fn section<'s>(&'s self, held: MutexGuard<'s, ()>) -> Writing<'s> {
        Writing {
            store: self,
            _held: held,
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

    /// Run `work` in this section and release the lock before resuming a
    /// panic. Other writers and `Store::close` can still acquire the lock.
    pub(crate) fn contain<R>(self, work: impl FnOnce(&Self) -> R) -> R {
        let result = catch_unwind(AssertUnwindSafe(|| work(&self)));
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
