//! Folders for test fixtures.
//!
//! [`fresh_dir`] makes a folder and keeps ownership of it: it is removed when
//! the test process ends, after passing and failing tests alike. Under
//! `cargo test` that is after the last test of the binary, under nextest after
//! each test. Nothing is removed earlier, so tests, threads and child
//! processes may share a fixture. A child that makes its own folder loses it
//! when it exits, so a parent makes what it wants to read afterwards.
//!
//! "Ends" means a return from `main` or `std::process::exit`, which is how a
//! failing test binary ends. A process that is killed or aborts leaves its
//! folders behind. A folder that cannot be removed stays, and no test fails for
//! it.
//!
//! Allocation does no graph I/O and normally takes one mkdir; tempfile retries
//! atomically if a candidate already exists.

use std::path::PathBuf;
use std::sync::{Mutex, Once, PoisonError};

static MADE: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn remove(made: &mut Vec<PathBuf>) {
    for dir in made.drain(..) {
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(not(windows))]
fn remove_at_exit() {
    extern "C" {
        fn atexit(callback: extern "C" fn()) -> std::ffi::c_int;
    }
    extern "C" fn at_exit() {
        remove(&mut MADE.lock().unwrap_or_else(PoisonError::into_inner));
    }
    // SAFETY: C's `atexit`; the callback does not unwind.
    unsafe { atexit(at_exit) };
}

/// Windows ends a `std::process::exit` without running C's `atexit` callbacks,
/// so the folders are removed by a TLS callback, which the loader calls on
/// every orderly end of the process.
#[cfg(windows)]
fn remove_at_exit() {
    type TlsCallback = unsafe extern "system" fn(*mut std::ffi::c_void, u32, *mut std::ffi::c_void);

    unsafe extern "system" fn on_detach(
        _module: *mut std::ffi::c_void,
        reason: u32,
        _reserved: *mut std::ffi::c_void,
    ) {
        const DLL_PROCESS_DETACH: u32 = 0;
        if reason == DLL_PROCESS_DETACH {
            // The other threads are gone by now: waiting for one that held
            // the lock would never end.
            if let Ok(mut made) = MADE.try_lock() {
                remove(&mut made);
            }
        }
    }

    #[link_section = ".CRT$XLB"]
    static CALLBACK: TlsCallback = on_detach;
    extern "C" {
        static _tls_used: u8;
    }
    // SAFETY: both reads are of initialized statics. They make the linker keep
    // the callback and the TLS directory that lists it.
    unsafe {
        std::ptr::read_volatile(&CALLBACK);
        std::ptr::read_volatile(&_tls_used);
    }
}

/// Create an empty, unique directory that lasts as long as this test process.
pub(crate) fn fresh_dir(prefix: &str) -> PathBuf {
    static REMOVE_AT_EXIT: Once = Once::new();
    REMOVE_AT_EXIT.call_once(remove_at_exit);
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
