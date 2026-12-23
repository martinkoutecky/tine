//! The one stamp producer per platform and the racy-stamp rule (storage spec
//! §1 stamp, §5.4).
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use super::{FileRev, Stamp};

/// Storage spec §5.4: a stamp whose mtime lies within this window of the
/// moment it was observed is racy. A same-size write landing in the same
/// timestamp granule (or delivered by a sync client that preserves mtimes)
/// can leave the stamp unchanged, so the bytes are reread regardless.
pub(crate) const RACY_WINDOW: Duration = Duration::from_secs(2);

impl Stamp {
    /// A memory file's stamp (`FileSource::Memory`): its carried time, no
    /// length or identity (a document's bytes exist only while it is read).
    /// Only the watcher compares lengths, and nothing watches a memory graph.
    pub(crate) fn in_memory(modified: Option<SystemTime>) -> Stamp {
        Stamp {
            modified,
            len: 0,
            identity: 0,
            changed: 0,
            rev: None,
        }
    }

    /// The file's modification time as observed.
    pub(crate) fn modified(&self) -> Option<SystemTime> {
        self.modified
    }

    /// The file's length as observed.
    pub(crate) fn len(&self) -> u64 {
        self.len
    }

    /// This observation with the revision of the bytes read after it.
    pub fn with_rev(mut self, rev: Option<FileRev>) -> Self {
        self.rev = rev;
        self
    }

    /// Whether `other` observed the same metadata (time, size, identity and
    /// change time), whatever the revisions.
    pub fn same_metadata(&self, other: &Stamp) -> bool {
        self.modified == other.modified
            && self.len == other.len
            && self.identity == other.identity
            && self.changed == other.changed
    }

    /// How `actual` differs from this stamp, for diagnostics of a failed
    /// `same_metadata` publication check: deltas only, no values.
    pub fn change_to(&self, actual: &Stamp) -> crate::storage_diag::StampChange {
        let delta = |expected: i128, actual: i128| {
            i64::try_from(actual - expected).unwrap_or(if actual > expected {
                i64::MAX
            } else {
                i64::MIN + 1
            })
        };
        let nanos = |time: Option<SystemTime>| {
            time.map(|time| match time.duration_since(SystemTime::UNIX_EPOCH) {
                Ok(after) => after.as_nanos() as i128,
                Err(before) => -(before.duration().as_nanos() as i128),
            })
        };
        crate::storage_diag::StampChange {
            modified_ns: (self.modified != actual.modified).then(|| {
                match (nanos(self.modified), nanos(actual.modified)) {
                    (Some(expected), Some(actual)) => delta(expected, actual),
                    // One side has no time: a change with no measurable delta.
                    _ => 0,
                }
            }),
            size: (self.len != actual.len).then(|| delta(self.len.into(), actual.len.into())),
            identity_device: self.identity >> 64 != actual.identity >> 64,
            identity_file: self.identity as u64 != actual.identity as u64,
            change_time_ns: (self.changed != actual.changed)
                .then(|| delta(self.changed, actual.changed)),
        }
    }

    /// §5.4: racy when observed at `observed` (judged at observation time;
    /// a missing mtime is racy because nothing bounds it).
    pub(crate) fn racy_at(&self, observed: SystemTime) -> bool {
        match self.modified {
            None => true,
            Some(modified) => observed
                .duration_since(modified)
                .map_or(true, |age| age < RACY_WINDOW),
        }
    }

    /// Observe one file's metadata without following symlinks.
    pub fn of_path(path: &Path) -> Option<Stamp> {
        #[cfg(any(test, feature = "test-faults"))]
        STAMPS_BY_PATH.with(|count| count.set(count.get() + 1));
        #[cfg(feature = "test-faults")]
        if tine_names::file_kind::is_graph_text_path(path) {
            tine_base::cost_counters::stamp_by_path();
        } else {
            tine_base::cost_counters::asset_stamp_by_path();
        }
        Self::from_metadata(&fs::symlink_metadata(path).ok()?)
    }

    /// The one stamp producer per platform (delegates to `tine_files::stamp`).
    /// `metadata` must not follow symlinks: `fs::symlink_metadata(path)` and
    /// `DirEntry::metadata()` both qualify. On Windows the latter comes from the
    /// directory listing (FindNextFileW), so stamping a walk's entries opens no
    /// file (GH #623; spec §1 stamp, Q8).
    pub fn from_metadata(metadata: &fs::Metadata) -> Option<Stamp> {
        let (modified, len, identity, changed) =
            tine_files::stamp::from_metadata(metadata)?.parts();
        #[cfg(all(unix, any(test, feature = "test-faults")))]
        let (identity, changed) = windows_answer(metadata, identity).unwrap_or((identity, changed));
        Some(Stamp {
            modified,
            len,
            identity,
            changed,
            rev: None,
        })
    }

    /// The change time of a file whose folder gives no file id, which no stamp
    /// holds (`tine_files::stamp::change_time_without_file_id`).
    pub fn change_time_without_file_id(file: &fs::File) -> Option<i128> {
        #[cfg(all(unix, any(test, feature = "test-faults")))]
        if WINDOWS_STAMPS.with_borrow(|folder| matches!(folder, Some(WindowsFolder::Wsl(_)))) {
            let metadata = file.metadata().ok()?;
            return Some(tine_files::stamp::from_metadata(&metadata)?.parts().3);
        }
        tine_files::stamp::change_time_without_file_id(file)
    }
}

/// Which Windows folder this thread's stamps answer for (`WINDOWS_STAMPS`).
#[cfg(all(unix, any(test, feature = "test-faults")))]
pub(crate) enum WindowsFolder {
    /// NTFS: a steady creation time, and file ids.
    Local,
    /// A WSL folder as measured (GH #1033): no file ids. The first look at a
    /// file gives a creation time just before its modification time; every
    /// later one, by handle or by path, gives the modification time itself.
    /// Holds the files looked at so far (inode and creation time).
    Wsl(std::collections::HashSet<(u128, u128)>),
}

/// Under `WINDOWS_STAMPS`, the identity and change time Windows would answer
/// for a file: its creation time and a copy of its modification time.
#[cfg(all(unix, any(test, feature = "test-faults")))]
fn windows_answer(metadata: &fs::Metadata, file: u128) -> Option<(u128, i128)> {
    WINDOWS_STAMPS.with_borrow_mut(|folder| {
        let nanos = |time: std::io::Result<SystemTime>| {
            let time = time.expect("the test's file system keeps creation times");
            time.duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        };
        let (created, modified) = (nanos(metadata.created()), nanos(metadata.modified()));
        let identity = match folder.as_mut()? {
            WindowsFolder::Local => created,
            WindowsFolder::Wsl(looked) => modified - u128::from(looked.insert((file, created))),
        };
        Some((identity, modified as i128))
    })
}

#[cfg(any(test, feature = "test-faults"))]
thread_local! {
    /// Test-only: the Windows folder this thread's stamps answer for. None: off.
    #[cfg(unix)]
    pub(crate) static WINDOWS_STAMPS: std::cell::RefCell<Option<WindowsFolder>> =
        const { std::cell::RefCell::new(None) };
    /// Test-only: how many stamps this thread took by PATH (a per-file
    /// `symlink_metadata`, which on Windows opens the file). A full diff
    /// reads stamps from the directory listing instead (GH #623).
    pub(crate) static STAMPS_BY_PATH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
thread_local! {
    /// Test-only: how many whole-file hashes `stamp` took on this thread.
    pub(super) static STAMP_HASHES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
