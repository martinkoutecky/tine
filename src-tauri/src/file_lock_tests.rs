//! The file lock's tests that need this crate: the one-module guard over the
//! app's and the owner protocol's sources, and the two-process tests, whose
//! holder is this test binary (`tine_store::test_binary`).

use std::io::{BufRead, Write};
use std::path::Path;
use std::time::{Duration, Instant};

use tine_files::file_lock::{lock_exclusive_until, try_lock_exclusive};

fn scratch(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("tine-file-lock-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// AGENTS §2 sibling: every advisory file lock in the app and the owner
/// protocol goes through `tine_files::file_lock`. `flight_store` kept std's `File::try_lock`, which is
/// `Unsupported` on Android, so the diagnostics directory went unlocked
/// there (s3 FOLLOWUPS 2026-10-11). Std file-lock calls are named by what
/// a mutex lacks: `fs::TryLockError`, its `Error` arm, `unlock`, shared locks.
#[test]
fn every_file_lock_goes_through_this_module() {
    let mut files = Vec::new();
    let app = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    crate::host_slot_guard_tests::production_files(&app.join("src"), &mut files);
    let owner = app.join("../crates/tine-owner/src");
    crate::host_slot_guard_tests::production_files(&owner, &mut files);
    assert!(files
        .iter()
        .any(|(path, _)| path.ends_with("flight_store.rs")));
    assert!(files.iter().any(|(path, _)| path.ends_with("lock.rs")));
    let std_lock = [
        "fs::TryLockError",
        "TryLockError::Error",
        ".unlock()",
        "lock_shared(",
    ];
    let found: Vec<String> = (files.iter())
        .flat_map(|(path, source)| {
            (std_lock.iter())
                .filter(|call| source.contains(*call))
                .map(move |call| format!("{path}: {call}"))
        })
        .collect();
    assert!(
        found.is_empty(),
        "take file locks through tine_files::file_lock (std's is Unsupported on Android): {found:?}"
    );
}

/// Child mode for the two-process tests: hold the lock at
/// `TINE_FILE_LOCK_HOLD` until stdin closes or a line arrives.
#[test]
fn lock_holder_child() {
    let Ok(path) = std::env::var("TINE_FILE_LOCK_HOLD") else {
        return;
    };
    let guard = try_lock_exclusive(Path::new(&path))
        .unwrap()
        .expect("child locks first");
    println!("HOLDER:locked");
    std::io::stdout().flush().unwrap();
    let mut line = String::new();
    let _ = std::io::stdin().lock().read_line(&mut line);
    drop(guard);
}

/// The holder process, and its stdout kept open until it exits.
struct Holder(
    std::process::Child,
    std::io::BufReader<std::process::ChildStdout>,
);

impl Holder {
    fn spawn(path: &Path) -> Self {
        let mut child = std::process::Command::new(tine_store::test_binary::own_test_binary())
            .args([
                "file_lock_tests::lock_holder_child",
                "--exact",
                "--nocapture",
                "--test-threads=1",
            ])
            .env("TINE_FILE_LOCK_HOLD", path)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut out = std::io::BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        while !line.contains("HOLDER:locked") {
            line.clear();
            assert_ne!(out.read_line(&mut line).unwrap(), 0, "holder exited early");
        }
        Self(child, out)
    }
}

impl Drop for Holder {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Two processes with separate handles: contention, a bounded wait that
/// times out, and the lock passing on when its holder dies.
#[test]
fn another_processs_lock_contends_times_out_and_dies_with_it() {
    let dir = scratch("two-process");
    let path = dir.join("lock");
    let mut holder = Holder::spawn(&path);
    assert!(try_lock_exclusive(&path).unwrap().is_none(), "contention");
    let started = Instant::now();
    let waited = lock_exclusive_until(&path, started + Duration::from_millis(300)).unwrap();
    assert!(waited.is_none(), "times out while held");
    assert!(started.elapsed() >= Duration::from_millis(300));
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "bounded: {:?}",
        started.elapsed()
    );
    // The holder dies without unlocking; the OS releases its lock.
    holder.0.kill().unwrap();
    holder.0.wait().unwrap();
    let after_death = lock_exclusive_until(&path, Instant::now() + Duration::from_secs(5)).unwrap();
    assert!(after_death.is_some(), "a dead holder's lock passes on");
    let _ = std::fs::remove_dir_all(dir);
}

/// A waiter gets the lock when the other process releases it, before
/// its deadline, without a thread of its own.
#[test]
fn a_bounded_wait_gets_a_lock_released_before_its_deadline() {
    let dir = scratch("handoff");
    let path = dir.join("lock");
    let mut holder = Holder::spawn(&path);
    assert!(try_lock_exclusive(&path).unwrap().is_none(), "held first");
    let mut stdin = holder.0.stdin.take().unwrap();
    // The release races the wait below; either order must end locked.
    let releaser = std::thread::spawn(move || writeln!(stdin).unwrap());
    let started = Instant::now();
    let got = lock_exclusive_until(&path, started + Duration::from_secs(10)).unwrap();
    assert!(got.is_some());
    assert!(started.elapsed() < Duration::from_secs(5));
    releaser.join().unwrap();
    let mut rest = String::new();
    std::io::Read::read_to_string(&mut holder.1, &mut rest).unwrap();
    assert!(holder.0.wait().unwrap().success(), "{rest}");
    let _ = std::fs::remove_dir_all(dir);
}
