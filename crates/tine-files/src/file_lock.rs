//! Exclusive advisory locks on a lock file (ported from og-backup-cas D1):
//! the zip backup namespace lock (`backup.rs`, docs/storage-contract.md,
//! Graph backups).
//!
//! Every shipped target names its arm. Linux, Android, macOS and iOS share
//! `unix_flock` (`flock(2)`), so the code the Linux tests run is the code
//! Android and Apple run; Windows uses std's `LockFileEx`. Rust's std
//! `File::try_lock` answers `Unsupported` on Android, which silently turned
//! these locks off there; any other target is a compile error, never a
//! runtime fallback (AGENTS §2: a `cfg` list names every shipped target).
//!
//! A wait is a contention bound only: it polls with capped backoff on the
//! caller's own thread until its deadline and spawns nothing. It cannot
//! interrupt a lock syscall that hangs.

use std::fs::{File, OpenOptions};
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

#[cfg(not(any(
    target_os = "linux",
    target_os = "android",
    target_os = "macos",
    target_os = "ios",
    target_os = "windows"
)))]
compile_error!(
    "file_lock: name this target's lock arm (AGENTS §2: a cfg list names every shipped target)"
);

/// An exclusive lock, held until drop. It owns the opened lock file for the
/// whole operation; the file is never unlinked or replaced.
pub struct FileLock(File);

impl FileLock {
    /// Lock the opened `file` once, without waiting. `Ok(None)`: another
    /// handle holds it; any other error is returned, never read as success.
    pub fn try_hold(file: File) -> io::Result<Option<Self>> {
        Ok(try_lock_file(&file)?.then_some(Self(file)))
    }

    /// The locked file.
    pub fn file(&self) -> &File {
        &self.0
    }
}

/// Unlock explicitly: a descriptor a spawned child inherited mid-exec must
/// not keep the lock.
impl Drop for FileLock {
    fn drop(&mut self) {
        unlock_file(&self.0);
    }
}

/// Open (creating if absent) a lock file; Windows gets read/write access
/// with the default sharing.
fn open_lock_file(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
}

/// Lock once. `Ok(None)`: another handle holds it.
#[cfg(any(test, feature = "test-faults"))]
pub fn try_lock_exclusive(path: &Path) -> io::Result<Option<FileLock>> {
    FileLock::try_hold(open_lock_file(path)?)
}

/// Lock, retrying contention until `deadline` (10 ms backoff doubling to
/// 200 ms). `Ok(None)`: still held at the deadline. Any error other than
/// contention is returned at once.
pub fn lock_exclusive_until(path: &Path, deadline: Instant) -> io::Result<Option<FileLock>> {
    let file = open_lock_file(path)?;
    let mut pause = Duration::from_millis(10);
    loop {
        if try_lock_file(&file)? {
            return Ok(Some(FileLock(file)));
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Ok(None);
        }
        std::thread::sleep(pause.min(left));
        pause = (pause * 2).min(Duration::from_millis(200));
    }
}

/// Take `file`'s exclusive lock without waiting. `Ok(false)` is contention;
/// any other error is returned, never read as success.
#[cfg(any(
    target_os = "linux",
    target_os = "android",
    target_os = "macos",
    target_os = "ios"
))]
fn try_lock_file(file: &File) -> io::Result<bool> {
    use std::os::fd::AsRawFd;
    unix_flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB)
}

#[cfg(target_os = "windows")]
fn try_lock_file(file: &File) -> io::Result<bool> {
    // std maps ERROR_LOCK_VIOLATION to `WouldBlock`.
    match file.try_lock() {
        Ok(()) => Ok(true),
        Err(std::fs::TryLockError::WouldBlock) => Ok(false),
        Err(std::fs::TryLockError::Error(error)) => Err(error),
    }
}

#[cfg(any(
    target_os = "linux",
    target_os = "android",
    target_os = "macos",
    target_os = "ios"
))]
fn unlock_file(file: &File) {
    use std::os::fd::AsRawFd;
    let _ = unix_flock(file.as_raw_fd(), libc::LOCK_UN);
}

#[cfg(target_os = "windows")]
fn unlock_file(file: &File) {
    let _ = file.unlock();
}

/// `flock(2)`, retrying `EINTR`. `Ok(false)` only for `EWOULDBLOCK`.
#[cfg(any(
    target_os = "linux",
    target_os = "android",
    target_os = "macos",
    target_os = "ios"
))]
fn unix_flock(fd: std::os::fd::RawFd, operation: libc::c_int) -> io::Result<bool> {
    loop {
        // SAFETY: `flock` reads no memory; `fd` belongs to the caller's open `File`.
        if unsafe { libc::flock(fd, operation) } == 0 {
            return Ok(true);
        }
        let error = io::Error::last_os_error();
        match error.raw_os_error() {
            Some(libc::EINTR) => continue,
            Some(code) if code == libc::EWOULDBLOCK => return Ok(false),
            _ => return Err(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::os::fd::AsRawFd;

    /// AGENTS §2: a cfg list names every shipped target. Exemplar: std's
    /// `File::try_lock` is `Unsupported` on Android (Rust 1.96), which turned
    /// the backup lock off there while Linux tests passed.
    #[test]
    fn lock_arms_name_every_shipped_target() {
        let source = include_str!("file_lock.rs");
        let production = &source[..source.find("#[cfg(test)]\nmod tests").unwrap()];
        let cfg_before = |item: &str| -> Vec<String> {
            production
                .match_indices(item)
                .map(|(at, _)| {
                    let head = &production[..at];
                    let start = head.rfind("#[cfg(").expect("arm has a cfg");
                    head[start..].to_owned()
                })
                .collect()
        };
        let unix = ["linux", "android", "macos", "ios"];
        let guard = &production[production.find("#[cfg(not(any(").unwrap()..];
        let guard = &guard[..guard.find("compile_error!").unwrap()];
        for os in unix.iter().chain(&["windows"]) {
            assert!(
                guard.contains(&format!("target_os = \"{os}\"")),
                "AGENTS §2: the compile_error guard must name {os}"
            );
        }
        for item in ["fn try_lock_file", "fn unlock_file"] {
            let arms = cfg_before(item);
            assert_eq!(
                arms.len(),
                2,
                "{item}: one unix-family arm and one Windows arm"
            );
            assert!(
                unix.iter()
                    .all(|os| arms[0].contains(&format!("target_os = \"{os}\""))),
                "AGENTS §2 (Android std lock is Unsupported): {item}'s flock arm must name {unix:?}: {}",
                arms[0]
            );
            assert!(
                arms[1].contains("target_os = \"windows\""),
                "{item}: {}",
                arms[1]
            );
        }
        let unix_arm = &production[production.find("fn try_lock_file").unwrap()..];
        assert!(
            unix_arm[..unix_arm.find("\n}\n").unwrap()].contains("unix_flock("),
            "the Android/Apple arm is the shared unix_flock the Linux tests run"
        );
    }

    /// The Linux arm (the same code Android and Apple compile) takes a real
    /// `flock`: a direct `flock` on a separate open file contends with it,
    /// and dropping the guard releases it.
    #[cfg(unix)]
    #[test]
    fn the_unix_arm_takes_a_flock_and_drop_releases_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lock");
        let guard = try_lock_exclusive(&path).unwrap().expect("free lock");
        let other = File::open(&path).unwrap();
        // SAFETY: `other` is open for the duration of each call.
        let contended = unsafe { libc::flock(other.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
        assert_eq!(contended, -1);
        assert_eq!(
            io::Error::last_os_error().raw_os_error(),
            Some(libc::EWOULDBLOCK)
        );
        assert!(
            try_lock_exclusive(&path).unwrap().is_none(),
            "a second handle contends"
        );
        drop(guard);
        // SAFETY: as above.
        assert_eq!(
            unsafe { libc::flock(other.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) },
            0
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_lock_error_is_returned_not_read_as_success_or_contention() {
        let error = unix_flock(-1, libc::LOCK_EX | libc::LOCK_NB).unwrap_err();
        assert_eq!(error.raw_os_error(), Some(libc::EBADF));
        let dir = tempfile::tempdir().unwrap();
        assert!(try_lock_exclusive(&dir.path().join("missing").join("lock")).is_err());
    }
}
