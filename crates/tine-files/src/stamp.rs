//! The one metadata-only file stamp producer per platform (storage spec §1).
//! Shared by `asset_watch`, `tine-store`'s graph watcher and the page host.

use std::fs;
use std::io;
use std::num::NonZeroI64;
use std::path::Path;
use std::time::SystemTime;

use crate::storage_diag::{StampChange, UncertainProof};

/// Opaque metadata snapshot of one regular file on disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileStamp {
    modified: Option<SystemTime>,
    len: u64,
    identity: u128,
    changed: i128,
    /// `change_time_without_file_id`, asked only of an open file
    /// (`FileStamp::of`). On a WSL folder the other fields alone can't tell
    /// the file from another of the same size and modification time (GH #1033).
    change_time: Option<NonZeroI64>,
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
            change_time: None,
        })
    }

    /// An open file as it is now, for [`FileStamp::still_at`]. Taken after a
    /// read, since reading can itself move a file's times.
    pub fn of(file: &fs::File) -> Option<Self> {
        Some(Self {
            change_time: change_time_without_file_id(file),
            ..Self::from_metadata(&file.metadata().ok()?)?
        })
    }

    /// Whether `path` still holds this file, unchanged: one metadata call,
    /// and one open and query more where the file has a change time. A change
    /// time the path does not answer is no difference.
    pub fn still_at(&self, path: &Path) -> Result<(), UncertainProof> {
        #[cfg(feature = "test-faults")]
        {
            STILL_AT_CHECKS.with(|count| count.set(count.get() + 1));
            tine_base::cost_counters::stamp_by_path(true);
        }
        let mut change = fs::symlink_metadata(path)
            .ok()
            .and_then(|metadata| Self::from_metadata(&metadata))
            .map(|actual| self.change_to(&actual))
            .ok_or(UncertainProof::PublicationMissing)?;
        if let (true, Some(read)) = (change == StampChange::default(), self.change_time) {
            change.change_time_ns = open_attributes(path)
                .ok()
                .and_then(|file| change_time_without_file_id(&file))
                .filter(|now| *now != read)
                .map(|now| delta(i128::from(read.get()) * 100, i128::from(now.get()) * 100));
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

/// Open `path` to ask its handle for metadata only. On Windows this neither
/// needs read access nor keeps another program from the file.
pub(crate) fn open_attributes(path: &Path) -> io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_FLAG_BACKUP_SEMANTICS, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ,
            FILE_SHARE_WRITE,
        };
        options
            .access_mode(FILE_READ_ATTRIBUTES)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS);
    }
    #[cfg(not(windows))]
    options.read(true);
    options.open(path)
}

/// The change time, in Windows ticks of 100 ns, of an open file on a Windows folder that
/// gives no file id: there the stamp's creation time can be a copy of its
/// modification time, which any program can set (a WSL folder, GH #1033).
/// `None` where file ids work (other programs move the change time there
/// without touching the text), where the folder reports no change time, and
/// off Windows, whose stamps already hold what the platform has.
#[cfg(windows)]
fn change_time_without_file_id(file: &fs::File) -> Option<NonZeroI64> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        FileBasicInfo, FileIdInfo, GetFileInformationByHandleEx, FILE_BASIC_INFO, FILE_ID_INFO,
    };
    let mut id = FILE_ID_INFO::default();
    let has_id = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileIdInfo,
            (&mut id as *mut FILE_ID_INFO).cast(),
            std::mem::size_of::<FILE_ID_INFO>() as u32,
        )
    } != 0;
    if has_id || !crate::root_binding::unsupported(&io::Error::last_os_error()) {
        return None;
    }
    let mut basic = FILE_BASIC_INFO::default();
    let answered = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileBasicInfo,
            (&mut basic as *mut FILE_BASIC_INFO).cast(),
            std::mem::size_of::<FILE_BASIC_INFO>() as u32,
        )
    } != 0;
    NonZeroI64::new(basic.ChangeTime).filter(|_| answered)
}

/// See the Windows version.
#[cfg(not(windows))]
fn change_time_without_file_id(_file: &fs::File) -> Option<NonZeroI64> {
    #[cfg(all(unix, feature = "test-faults"))]
    return windows_stamps::change_time(_file);
    #[cfg(not(all(unix, feature = "test-faults")))]
    None
}

#[cfg(feature = "test-faults")]
thread_local! {
    /// Test-only: how many `FileStamp::still_at` this thread asked.
    pub static STILL_AT_CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Test-only: this thread's stamps answer as Windows does (GH #1033).
#[cfg(all(unix, feature = "test-faults"))]
pub mod windows_stamps {
    use super::{fs, NonZeroI64, SystemTime};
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

    pub(super) fn change_time(file: &fs::File) -> Option<NonZeroI64> {
        use std::os::unix::fs::MetadataExt;
        if !FOLDER.with_borrow(|folder| matches!(folder, Some(Folder::Wsl(_)))) {
            return None;
        }
        let metadata = file.metadata().ok()?;
        NonZeroI64::new(metadata.ctime() * 10_000_000 + metadata.ctime_nsec() / 100)
    }
}
