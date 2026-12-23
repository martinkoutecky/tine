//! The one file stamp producer per platform (storage spec §1).
//! Shared by `asset_watch`, `tine-store`'s graph watcher and the page host.

use std::fs;
use std::io::{self, Read};
use std::path::Path;
use std::time::SystemTime;

use tine_base::hash::fnv1a64;

use crate::storage_diag::{StampChange, UncertainProof};

/// Opaque metadata snapshot of one regular file on disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileStamp {
    modified: Option<SystemTime>,
    len: u64,
    identity: u128,
    changed: i128,
    /// The hash of the bytes read, only where the folder gives no file id
    /// (`FileStamp::of`): the other fields can't tell the file there from
    /// another of the same size and modification time (GH #1033). Boxed, as
    /// the asset watcher keeps a stamp per asset and never has it.
    read: Option<Box<u64>>,
}

impl FileStamp {
    /// Stamp a regular file from its no-follow [`fs::Metadata`].
    pub fn from_metadata(metadata: &fs::Metadata) -> Option<Self> {
        if !metadata.file_type().is_file() {
            return None;
        }
        #[cfg(unix)]
        let (identity, changed) = {
            use std::os::unix::fs::MetadataExt;
            (
                ((metadata.dev() as u128) << 64) | metadata.ino() as u128,
                metadata.ctime() as i128 * 1_000_000_000 + metadata.ctime_nsec() as i128,
            )
        };
        #[cfg(all(unix, feature = "test-faults"))]
        let (identity, changed) =
            windows_stamps::answer(metadata, identity).unwrap_or((identity, changed));
        #[cfg(windows)]
        let (identity, changed) = {
            use std::os::windows::fs::MetadataExt;
            (
                metadata.creation_time() as u128,
                metadata.last_write_time() as i128,
            )
        };
        #[cfg(not(any(unix, windows)))]
        let (identity, changed) = (
            metadata
                .created()
                .ok()
                .and_then(|time| time.duration_since(SystemTime::UNIX_EPOCH).ok())
                .map_or(0, |duration| duration.as_nanos()),
            0,
        );
        Some(Self {
            modified: metadata.modified().ok(),
            len: metadata.len(),
            identity,
            changed,
            read: None,
        })
    }

    /// An open file as it is now, for [`FileStamp::still_at`], and the
    /// `bytes` just read from it. Taken after the read, since reading can
    /// itself move a file's times.
    pub fn of(file: &fs::File, bytes: &[u8]) -> Option<Self> {
        Some(Self {
            read: lacks_file_id(file).then(|| Box::new(fnv1a64(bytes))),
            ..Self::from_metadata(&file.metadata().ok()?)?
        })
    }

    /// Whether `path` still holds this file, unchanged: one metadata call,
    /// and one read of the file where the folder gives no file id. There a
    /// failed read is a change too.
    pub fn still_at(&self, path: &Path) -> Result<(), UncertainProof> {
        #[cfg(feature = "test-faults")]
        {
            STILL_AT_CHECKS.with(|count| {
                let (checks, reads) = count.get();
                count.set((checks + 1, reads));
            });
            tine_base::cost_counters::file_stamp(true, false);
        }
        let mut change = fs::symlink_metadata(path)
            .ok()
            .and_then(|metadata| Self::from_metadata(&metadata))
            .map(|actual| self.change_to(&actual))
            .ok_or(UncertainProof::PublicationMissing)?;
        if let (true, Some(read)) = (change == StampChange::default(), &self.read) {
            change.identity_file = !hash_at(path, self.len).is_ok_and(|now| now == **read);
        }
        if change == StampChange::default() {
            return Ok(());
        }
        Err(UncertainProof::PublicationChanged(change))
    }

    /// Unpack `(modified, len, identity, changed)` for callers that persist
    /// flat fields (such as `tine-store`'s launch checkpoint) or compare two
    /// looks at one handle.
    pub fn parts(&self) -> (Option<SystemTime>, u64, u128, i128) {
        (self.modified, self.len, self.identity, self.changed)
    }

    /// How `actual`'s `parts` differ from this stamp's, for diagnostics too:
    /// deltas only, no values.
    fn change_to(&self, actual: &Self) -> StampChange {
        let nanos = |time: Option<SystemTime>| {
            time.map(|time| match time.duration_since(SystemTime::UNIX_EPOCH) {
                Ok(after) => after.as_nanos() as i128,
                Err(before) => -(before.duration().as_nanos() as i128),
            })
        };
        StampChange {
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
}

fn delta(expected: i128, actual: i128) -> i64 {
    i64::try_from(actual - expected).unwrap_or(if actual > expected {
        i64::MAX
    } else {
        i64::MIN + 1
    })
}

/// Hash the file at `path`, reading at most one byte more than `len`.
fn hash_at(path: &Path, len: u64) -> io::Result<u64> {
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(len + 1)
        .read_to_end(&mut bytes)?;
    #[cfg(feature = "test-faults")]
    STILL_AT_CHECKS.with(|count| {
        let (checks, reads) = count.get();
        count.set((checks, reads + 1));
    });
    Ok(fnv1a64(&bytes))
}

/// Whether Windows gives no file id for this open file, whatever the reason:
/// a WSL folder, FAT, some shares. Nothing else asked of the handle would do:
/// on a WSL folder it answers with the index and change time of a file renamed
/// over it, once anything on Windows opens the path (measured, GH #1033).
#[cfg(windows)]
fn lacks_file_id(file: &fs::File) -> bool {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        FileIdInfo, GetFileInformationByHandleEx, FILE_ID_INFO,
    };
    let mut id = FILE_ID_INFO::default();
    unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileIdInfo,
            (&mut id as *mut FILE_ID_INFO).cast(),
            std::mem::size_of::<FILE_ID_INFO>() as u32,
        ) == 0
    }
}

/// Elsewhere the stamp's identity is the file's own (device and inode).
#[cfg(not(windows))]
fn lacks_file_id(_file: &fs::File) -> bool {
    #[cfg(all(unix, feature = "test-faults"))]
    return windows_stamps::lacks_file_id();
    #[cfg(not(all(unix, feature = "test-faults")))]
    false
}

#[cfg(feature = "test-faults")]
thread_local! {
    /// Test-only: how many `FileStamp::still_at` this thread asked, and how
    /// many of them read the file.
    pub static STILL_AT_CHECKS: std::cell::Cell<(usize, usize)> =
        const { std::cell::Cell::new((0, 0)) };
}

/// Test-only: this thread's stamps answer as Windows does (GH #1033).
#[cfg(all(unix, feature = "test-faults"))]
pub mod windows_stamps {
    use super::{fs, SystemTime};
    use std::cell::RefCell;
    use std::collections::HashSet;

    enum Folder {
        /// NTFS: a steady creation time, and file ids.
        Local,
        /// A WSL folder as measured: no file ids. The first look at a file
        /// gives a creation time just before its modification time; every
        /// later one, by handle or by path, gives the modification time
        /// itself. Holds the files looked at so far (inode and creation time).
        Wsl(HashSet<(u128, u128)>),
    }

    thread_local! {
        static FOLDER: RefCell<Option<Folder>> = const { RefCell::new(None) };
    }

    /// Answer as on a WSL folder, or as on a local disk.
    pub fn enable(wsl: bool) {
        FOLDER.set(Some(if wsl {
            Folder::Wsl(HashSet::new())
        } else {
            Folder::Local
        }));
    }

    /// The identity and change time Windows would answer for a file: its
    /// creation time and a copy of its modification time.
    pub(super) fn answer(metadata: &fs::Metadata, file: u128) -> Option<(u128, i128)> {
        FOLDER.with_borrow_mut(|folder| {
            let nanos = |time: std::io::Result<SystemTime>| {
                let time = time.expect("the test's file system keeps creation times");
                time.duration_since(SystemTime::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            };
            let folder = folder.as_mut()?;
            let (created, modified) = (nanos(metadata.created()), nanos(metadata.modified()));
            let identity = match folder {
                Folder::Local => created,
                Folder::Wsl(looked) => modified - u128::from(looked.insert((file, created))),
            };
            Some((identity, modified as i128))
        })
    }

    pub(super) fn lacks_file_id() -> bool {
        FOLDER.with_borrow(|folder| matches!(folder, Some(Folder::Wsl(_))))
    }
}
