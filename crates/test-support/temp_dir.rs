//! Folders for test fixtures.
//!
//! [`fresh_dir`] makes a folder and keeps ownership of it: it is removed when
//! the test process ends, after passing and failing tests alike. Under
//! `cargo test` that is after the last test of the binary, under nextest after
//! each test. Nothing is removed earlier, so tests, threads and child
//! processes may share a fixture. A child that makes its own folder loses it
//! when it exits, so a parent makes what it wants to read afterwards.
//!
//! A process that is killed or aborts leaves its folders behind. A folder that
//! cannot be removed stays, and no test fails for it.
//!
//! Allocation does no graph I/O and normally takes one mkdir; tempfile retries
//! atomically if a candidate already exists.

use std::path::PathBuf;
use std::sync::{Mutex, Once, PoisonError};

static MADE: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

extern "C" {
    fn atexit(callback: extern "C" fn()) -> std::ffi::c_int;
}

extern "C" fn remove_made() {
    let mut made = MADE.lock().unwrap_or_else(PoisonError::into_inner);
    for dir in made.drain(..) {
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// Create an empty, unique directory that lasts as long as this test process.
pub(crate) fn fresh_dir(prefix: &str) -> PathBuf {
    static REMOVE_AT_EXIT: Once = Once::new();
    REMOVE_AT_EXIT.call_once(|| {
        // SAFETY: C's `atexit`; the callback takes and returns nothing and
        // does not unwind.
        unsafe { atexit(remove_made) };
    });
    let dir = tempfile::Builder::new()
        .prefix(prefix)
        .tempdir()
        .expect("allocate unique test directory")
        .keep();
    MADE.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(dir.clone());
    dir
}
