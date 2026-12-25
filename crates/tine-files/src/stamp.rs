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
    /// What tells the file read from another of the same size and times
    /// (`FileStamp::of`), only on Windows, where the other fields can't, or
    /// after `FileStamp::with_bytes`.
    /// Boxed, as the asset watcher keeps a stamp per asset and never has it.
    proof: Option<Box<Proof>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Proof {
    FileId(FileId),
    /// The hash of the bytes read, where the folder gives no file id
    /// (GH #1033) or the stamp may be of other bytes (`with_bytes`).
    Bytes(u64),
}

/// A volume and a file on it.
type FileId = (u64, u128);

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
            proof: None,
        })
    }

    /// An open file as it is now, for [`FileStamp::still_at`], and the
    /// `bytes` just read from it. Taken after the read, since reading can
    /// itself move a file's times. `None` too where the file is not as long as
    /// `bytes`: another program wrote around the read, and no stamp made with
    /// bytes is of a file of another length.
    pub fn of(file: &fs::File, bytes: &[u8]) -> Option<Self> {
        let proof = needs_proof().then(|| {
            Box::new(file_id(file).map_or_else(|| Proof::Bytes(fnv1a64(bytes)), Proof::FileId))
        });
        Self::from_metadata(&file.metadata().ok()?)?.made_with(bytes, proof)
    }

    /// This stamp, taken after `bytes` were read from a file that changed
    /// during that read: it may describe another program's text, so it holds
    /// only where the path has `bytes` too. `None` as for [`FileStamp::of`].
    pub fn with_bytes(self, bytes: &[u8]) -> Option<Self> {
        self.made_with(bytes, Some(Box::new(Proof::Bytes(fnv1a64(bytes)))))
    }

    /// The one place that joins a stamp to bytes.
    fn made_with(self, bytes: &[u8], proof: Option<Box<Proof>>) -> Option<Self> {
        (self.len == bytes.len() as u64).then_some(Self { proof, ..self })
    }

    /// Whether `path` still holds this file, unchanged: one metadata call, on
    /// Windows with one query of the file id on the same handle, or one read
    /// of the file where the folder gives no file id or the stamp is
    /// [`with_bytes`](Self::with_bytes). There a failed read is a change too.
    pub fn still_at(&self, path: &Path) -> Result<(), UncertainProof> {
        #[cfg(feature = "test-faults")]
        {
            STILL_AT_CHECKS.with(|count| {
                let (checks, reads) = count.get();
                count.set((checks + 1, reads));
            });
            tine_base::cost_counters::file_stamp(true, false);
        }
        let (metadata, id) = match self.proof.as_deref() {
            Some(Proof::FileId(_)) => metadata_and_id(path),
            _ => fs::symlink_metadata(path).map(|metadata| (metadata, None)),
        }
        .map_err(|_| UncertainProof::PublicationMissing)?;
        let actual = Self::from_metadata(&metadata).ok_or(UncertainProof::PublicationMissing)?;
        let mut change = self.change_to(&actual);
        if change == StampChange::default() {
            change.identity_file = match self.proof.as_deref() {
                None => false,
                Some(Proof::FileId(read)) => id != Some(*read),
                Some(Proof::Bytes(read)) => !hash_at(path, self.len).is_ok_and(|now| now == *read),
            };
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

/// The file at `path` and when it last changed or was put there: a rename over
/// the path and a restored modification time both move it. `None` where the
/// system keeps no such time, or on Windows gives no file id either: what such
/// a folder (WSL, FAT, some shares) answers was not shown to be that time. On
/// Unix it is one look at the path, without opening the file.
pub fn placed(path: &Path) -> io::Result<(fs::Metadata, Option<i128>)> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let metadata = fs::metadata(path)?;
        let changed = metadata.ctime() as i128 * 1_000_000_000 + metadata.ctime_nsec() as i128;
        Ok((metadata, Some(changed)))
    }
    #[cfg(windows)]
    {
        use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
        use windows_sys::Win32::Storage::FileSystem::{
            FileBasicInfo, GetFileInformationByHandleEx, FILE_BASIC_INFO,
        };
        let file = fs::OpenOptions::new().access_mode(0).open(path)?;
        let mut info = FILE_BASIC_INFO::default();
        let given = unsafe {
            GetFileInformationByHandleEx(
                file.as_raw_handle(),
                FileBasicInfo,
                (&mut info as *mut FILE_BASIC_INFO).cast(),
                std::mem::size_of::<FILE_BASIC_INFO>() as u32,
            ) != 0
        };
        // Zero is a folder that keeps no change time.
        let changed = (given && info.ChangeTime != 0 && file_id(&file).is_some())
            .then(|| i128::from(info.ChangeTime));
        Ok((file.metadata()?, changed))
    }
    #[cfg(not(any(unix, windows)))]
    fs::metadata(path).map(|metadata| (metadata, None))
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

/// Whether this platform's stamp can be the same for two files that stood at
/// one path. On a Windows disk a file can take the creation time of the one it
/// replaces (measured: `docs/storage-contract.md`). Elsewhere the stamp's
/// identity is the file's own (device and inode).
fn needs_proof() -> bool {
    #[cfg(all(unix, feature = "test-faults"))]
    return windows_stamps::enabled();
    #[cfg(not(all(unix, feature = "test-faults")))]
    cfg!(windows)
}

/// The id of this open file, or `None` where Windows gives none, whatever the
/// reason: a WSL folder, FAT, some shares. Nothing else asked of the handle
/// would do: on a WSL folder it answers with the index and change time of a
/// file renamed over it, once anything on Windows opens the path (measured,
/// GH #1033).
#[cfg(windows)]
fn file_id(file: &fs::File) -> Option<FileId> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        FileIdInfo, GetFileInformationByHandleEx, FILE_ID_INFO,
    };
    let mut id = FILE_ID_INFO::default();
    let given = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileIdInfo,
            (&mut id as *mut FILE_ID_INFO).cast(),
            std::mem::size_of::<FILE_ID_INFO>() as u32,
        ) != 0
    };
    given.then(|| {
        (
            id.VolumeSerialNumber,
            u128::from_le_bytes(id.FileId.Identifier),
        )
    })
}

/// `fs::symlink_metadata` with the file id, from one open: the same open that
/// it makes, which asks for no access and so works on a file another program
/// holds locked.
#[cfg(windows)]
fn metadata_and_id(path: &Path) -> io::Result<(fs::Metadata, Option<FileId>)> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    };
    let file = fs::OpenOptions::new()
        .access_mode(0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    Ok((file.metadata()?, file_id(&file)))
}

/// Asked only by tests that answer as Windows does (`needs_proof`).
#[cfg(not(windows))]
fn file_id(_file: &fs::File) -> Option<FileId> {
    #[cfg(all(unix, feature = "test-faults"))]
    return windows_stamps::file_id(&_file.metadata().ok()?);
    #[cfg(not(all(unix, feature = "test-faults")))]
    None
}

#[cfg(not(windows))]
fn metadata_and_id(path: &Path) -> io::Result<(fs::Metadata, Option<FileId>)> {
    let metadata = fs::symlink_metadata(path)?;
    #[cfg(all(unix, feature = "test-faults"))]
    let id = windows_stamps::file_id(&metadata);
    #[cfg(not(all(unix, feature = "test-faults")))]
    let id = None;
    Ok((metadata, id))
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
        /// A Windows disk at its worst, as measured on `C:` of a hosted
        /// runner: a file that takes another's place has that one's creation
        /// time, so here all files share one. File ids.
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
                Folder::Local => 0,
                Folder::Wsl(looked) => modified - u128::from(looked.insert((file, created))),
            };
            Some((identity, modified as i128))
        })
    }

    pub(super) fn enabled() -> bool {
        FOLDER.with_borrow(Option::is_some)
    }

    /// The id a local disk gives for a file.
    pub(super) fn file_id(metadata: &fs::Metadata) -> Option<super::FileId> {
        use std::os::unix::fs::MetadataExt;
        FOLDER.with_borrow(|folder| {
            matches!(folder, Some(Folder::Local)).then(|| (metadata.dev(), metadata.ino().into()))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file of the same length and modification time is told apart, whether
    /// it was renamed over the path or written in place.
    #[test]
    fn another_file_with_the_same_times_was_placed_later() {
        let dir = tempfile::tempdir().unwrap();
        let (page, other) = (dir.path().join("a.md"), dir.path().join("b.md"));
        let time = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000);
        let write = |path: &Path, text: &str| {
            fs::write(path, text).unwrap();
            let file = fs::OpenOptions::new().write(true).open(path).unwrap();
            file.set_modified(time).unwrap();
        };
        let look = || {
            // Longer than the system's clock for file times takes to move on.
            std::thread::sleep(std::time::Duration::from_millis(50));
            let (metadata, placed) = placed(&page).unwrap();
            assert_eq!((metadata.modified().unwrap(), metadata.len()), (time, 4));
            placed.expect("the test's file system keeps change times")
        };
        write(&page, "text");
        write(&other, "mine");
        let first = look();
        assert_eq!(look(), first, "an untouched file");
        fs::rename(&other, &page).unwrap();
        let renamed = look();
        assert!(renamed > first);
        write(&page, "next");
        assert!(look() > renamed);
    }

    /// A stamp made with bytes is of a file as long as they are, whatever kind
    /// of folder it is on.
    #[test]
    fn no_stamp_is_made_with_bytes_of_another_length() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.md");
        let checks = || {
            for (on_disk, same) in [
                ("", false),
                ("min", false),
                ("text", true),
                ("mine2", false),
            ] {
                fs::write(&path, on_disk).unwrap();
                let file = fs::File::open(&path).unwrap();
                assert_eq!(FileStamp::of(&file, b"mine").is_some(), same, "{on_disk}");
                let stamp = FileStamp::from_metadata(&file.metadata().unwrap()).unwrap();
                assert_eq!(stamp.with_bytes(b"mine").is_some(), same, "{on_disk}");
            }
        };
        checks();
        #[cfg(unix)]
        for wsl in [false, true] {
            windows_stamps::enable(wsl);
            checks();
        }
    }
}
