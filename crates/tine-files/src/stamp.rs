//! The one metadata-only file stamp producer per platform (storage spec §1).
//! Shared by `asset_watch` and `tine-store`'s graph watcher.

use std::fs;
use std::io;
use std::path::Path;
use std::time::SystemTime;

/// Opaque metadata snapshot of one regular file on disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileStamp {
    modified: Option<SystemTime>,
    len: u64,
    identity: u128,
    changed: i128,
}

impl FileStamp {
    /// Unpack `(modified, len, identity, changed)` for callers that persist
    /// flat fields (such as `tine-store`'s launch checkpoint).
    pub fn parts(&self) -> (Option<SystemTime>, u64, u128, i128) {
        (self.modified, self.len, self.identity, self.changed)
    }
}

/// Stamp a regular file from its no-follow [`fs::Metadata`].
pub fn from_metadata(metadata: &fs::Metadata) -> Option<FileStamp> {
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
    Some(FileStamp {
        modified: metadata.modified().ok(),
        len: metadata.len(),
        identity,
        changed,
    })
}

/// Open `path` to ask its handle for metadata only. On Windows this neither
/// needs read access nor keeps another program from the file.
pub fn open_attributes(path: &Path) -> io::Result<fs::File> {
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

/// The change time, in nanoseconds, of an open file on a Windows folder that
/// gives no file id: there the stamp's creation time can be a copy of its
/// modification time, which any program can set (a WSL folder, GH #1033).
/// `None` where file ids work (other programs move the change time there
/// without touching the text), where the folder reports no change time, and
/// off Windows, whose stamps already hold what the platform has.
#[cfg(windows)]
pub fn change_time_without_file_id(file: &fs::File) -> Option<i128> {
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
    answered.then(|| i128::from(basic.ChangeTime) * 100)
}

/// See the Windows version.
#[cfg(not(windows))]
pub fn change_time_without_file_id(_file: &fs::File) -> Option<i128> {
    None
}
