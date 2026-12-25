//! Faults, crashes and observations for the pull's tests.

use super::*;

type HostHook = Box<dyn FnMut(&HostOp) -> Option<(bool, Result<(), ApplyRefusal>)>>;
thread_local! {
    static HOST: std::cell::RefCell<Option<HostHook>> = const { std::cell::RefCell::new(None) };
    static CRASH: std::cell::RefCell<Option<Step>> = const { std::cell::RefCell::new(None) };
    static BEFORE_LOCK: std::cell::RefCell<Option<Box<dyn FnOnce()>>> = const { std::cell::RefCell::new(None) };
    static AFTER_HOST: std::cell::RefCell<Option<Box<dyn FnOnce()>>> = const { std::cell::RefCell::new(None) };
    static FOLDING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static STATUS_FAILS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static HASH_FAILS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static RESUME_NOTES: std::cell::RefCell<Option<Vec<String>>> = const { std::cell::RefCell::new(None) };
}

/// Capture the actual P3 decisions without an extra status scan racing
/// host recovery before the cycle under investigation.
pub fn record_resume() {
    RESUME_NOTES.with(|notes| *notes.borrow_mut() = Some(Vec::new()));
}

pub fn take_resume_notes() -> Vec<String> {
    RESUME_NOTES.with(|notes| notes.borrow_mut().take().unwrap_or_default())
}

pub(super) fn resume_note(message: std::fmt::Arguments<'_>) {
    RESUME_NOTES.with(|notes| {
        if let Some(notes) = notes.borrow_mut().as_mut() {
            notes.push(message.to_string());
        }
    });
}

/// Answer the next host operations: `Some((apply_first, result))`
/// reports `result`, after really applying when `apply_first`.
pub fn on_host(hook: impl FnMut(&HostOp) -> Option<(bool, Result<(), ApplyRefusal>)> + 'static) {
    HOST.with(|h| *h.borrow_mut() = Some(Box::new(hook)));
}

/// Stop the next pull at `step` as a crash would (one shot).
pub fn crash_at(step: Step) {
    CRASH.with(|c| *c.borrow_mut() = Some(step));
}

pub fn clear() {
    HOST.with(|h| *h.borrow_mut() = None);
    CRASH.with(|c| *c.borrow_mut() = None);
    BEFORE_LOCK.with(|h| *h.borrow_mut() = None);
    AFTER_HOST.with(|h| *h.borrow_mut() = None);
    FOLDING.with(|f| f.set(false));
    STATUS_FAILS.with(|f| f.set(false));
    HASH_FAILS.with(|f| f.set(false));
    RESUME_NOTES.with(|notes| *notes.borrow_mut() = None);
}

/// Fail the next resume test's status scan, as a page save replacing a
/// file under libgit2's hashing does (one shot).
pub fn fail_status() {
    STATUS_FAILS.with(|f| f.set(true));
}

pub(super) fn status_fails() -> bool {
    STATUS_FAILS.with(|f| f.replace(false))
}

/// Fail the next on-disk hash, as a read racing a save's replace can
/// (one shot).
pub fn fail_hash() {
    HASH_FAILS.with(|f| f.set(true));
}

pub(super) fn hash_fails() -> bool {
    HASH_FAILS.with(|f| f.replace(false))
}

pub(super) fn host(op: &HostOp) -> Option<(bool, Result<(), ApplyRefusal>)> {
    HOST.with(|h| h.borrow_mut().as_mut().and_then(|hook| hook(op)))
}

pub(super) fn crash(step: Step) -> bool {
    CRASH.with(|c| {
        let hit = *c.borrow() == Some(step);
        if hit {
            *c.borrow_mut() = None;
        }
        hit
    })
}

/// What this process's P4 set holds for the graph at `root`.
pub fn applied(root: &Path) -> Vec<String> {
    let key = std::fs::canonicalize(root).unwrap();
    let map = APPLIED.lock().unwrap();
    let mut paths: Vec<String> = map
        .as_ref()
        .and_then(|m| m.get(&key))
        .map(|a| {
            a.paths
                .lock()
                .unwrap()
                .iter()
                .map(|p| p.as_str().to_string())
                .collect()
        })
        .unwrap_or_default();
    paths.sort();
    paths
}

/// A process restart: the P4 set is gone.
pub fn restart(root: &Path) {
    forget_applied(&std::fs::canonicalize(root).unwrap());
}

pub fn on_before_lock(hook: impl FnOnce() + 'static) {
    BEFORE_LOCK.with(|h| *h.borrow_mut() = Some(Box::new(hook)));
}

pub(super) fn before_lock() {
    BEFORE_LOCK.with(|h| {
        if let Some(hook) = h.borrow_mut().take() {
            hook();
        }
    });
}

pub fn on_after_host(hook: impl FnOnce() + 'static) {
    AFTER_HOST.with(|h| *h.borrow_mut() = Some(Box::new(hook)));
}

pub(super) fn after_host() {
    AFTER_HOST.with(|h| {
        if let Some(hook) = h.borrow_mut().take() {
            hook();
        }
    });
}

pub fn simulate_folding() {
    FOLDING.with(|f| f.set(true));
}
pub(super) fn folding() -> bool {
    FOLDING.with(|f| f.get())
}
