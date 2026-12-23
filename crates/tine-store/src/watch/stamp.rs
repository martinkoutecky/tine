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
    pub(crate) fn same_metadata(&self, other: &Stamp) -> bool {
        self.modified == other.modified
            && self.len == other.len
            && self.identity == other.identity
            && self.changed == other.changed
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
    pub(crate) fn of_path(path: &Path) -> Option<Stamp> {
        #[cfg(any(test, feature = "test-faults"))]
        STAMPS_BY_PATH.with(|count| count.set(count.get() + 1));
        #[cfg(feature = "test-faults")]
        tine_base::cost_counters::file_stamp(
            tine_names::file_kind::is_graph_text_path(path),
            false,
        );
        Self::from_metadata(&fs::symlink_metadata(path).ok()?)
    }

    /// The one stamp producer per platform (delegates to `tine_files::stamp`).
    /// `metadata` must not follow symlinks: `fs::symlink_metadata(path)` and
    /// `DirEntry::metadata()` both qualify. On Windows the latter comes from the
    /// directory listing (FindNextFileW), so stamping a walk's entries opens no
    /// file (GH #623; spec §1 stamp, Q8).
    pub fn from_metadata(metadata: &fs::Metadata) -> Option<Stamp> {
        let (modified, len, identity, changed) =
            tine_files::stamp::FileStamp::from_metadata(metadata)?.parts();
        Some(Stamp {
            modified,
            len,
            identity,
            changed,
            rev: None,
        })
    }
}

#[cfg(any(test, feature = "test-faults"))]
thread_local! {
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
