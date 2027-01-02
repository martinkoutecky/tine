//! The real system on Windows, as `machine` is on the others. An ordinary drive without `Rename::Swap`.
//!
//! A held folder is open without leave to move it, and Windows then moves none above it either: so its path stays its own,
//! and all goes by paths. No link is followed inside it, not even one that stays there: each counts as leading out (M2).

use crate::watch::Watch;
use calls::{Drive, Files, Kind, Listed, Make, Notice, Open, Rename, Stat};
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{Error, ErrorKind, Result};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::{FileExt, MetadataExt, OpenOptionsExt, symlink_dir, symlink_file};
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::path::{Component, Path, PathBuf};
use std::ptr::null_mut;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant, SystemTime};
use windows_sys::Win32::Foundation::{
    ERROR_DISK_FULL, ERROR_LOCK_VIOLATION, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem as win;
use windows_sys::Win32::System::IO::{OVERLAPPED, OVERLAPPED_0, OVERLAPPED_0_0};
use windows_sys::Win32::System::SystemServices::IO_REPARSE_TAG_AF_UNIX;
use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};

#[derive(Clone, Default)]
pub(crate) struct Machine {
    /// Paths are relative to this folder; without it they are the system's.
    base: Option<Arc<Base>>,
}

struct Base {
    /// As the system itself names it (`\\?\C:\…`): so it may be long, and no name in it means a device.
    place: PathBuf,
    _held: File,
}

fn done(result: windows_sys::core::BOOL) -> Result<()> {
    if result == 0 { Err(Error::last_os_error()) } else { Ok(()) }
}

/// A scanner or a sync service holds a file for a moment after each change. Who calls is not to hear of that. Longer than
/// this it is an answer, and pages are then tried again later (D10).
fn patiently<T>(mut call: impl FnMut() -> Result<T>) -> Result<T> {
    for wait in [5, 20, 75] {
        match call() {
            Err(e) if calls::is_busy(&e) || e.kind() == ErrorKind::PermissionDenied => {
                std::thread::sleep(Duration::from_millis(wait));
            }
            result => return result,
        }
    }
    call()
}

fn leads_out() -> Error {
    ErrorKind::CrossesDevices.into()
}

fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|of| of.file_type().is_symlink())
}

fn handle(file: &File) -> HANDLE {
    file.as_raw_handle()
}

/// To ask about it; nobody who has it open can refuse that.
fn open_to_ask(path: &Path) -> Result<File> {
    let flags = win::FILE_FLAG_BACKUP_SEMANTICS | win::FILE_FLAG_OPEN_REPARSE_POINT;
    OpenOptions::new().access_mode(win::FILE_READ_ATTRIBUTES).custom_flags(flags).open(path)
}

impl Machine {
    /// Where the path leads. Only with `may_be_link` its last part may be a link, and only outside is that one followed.
    fn way(&self, path: &Path, may_be_link: bool) -> Result<PathBuf> {
        let Some(base) = &self.base else { return Ok(path.into()) };
        let (mut way, mut depth) = (base.place.clone(), 0);
        for part in path.components() {
            match part {
                Component::CurDir => {}
                Component::ParentDir if depth > 0 => {
                    way.pop();
                    depth -= 1;
                }
                // what follows a colon would be a hidden stream of the file before it
                Component::Normal(name) if name.as_encoded_bytes().contains(&b':') => {
                    return Err(ErrorKind::InvalidFilename.into());
                }
                Component::Normal(name) => {
                    if depth > 0 && is_link(&way) {
                        return Err(leads_out());
                    }
                    way.push(name);
                    depth += 1;
                }
                Component::ParentDir | Component::RootDir | Component::Prefix(_) => return Err(leads_out()),
            }
        }
        if !may_be_link && depth > 0 && is_link(&way) { Err(leads_out()) } else { Ok(way) }
    }

    /// What lies in the user's own folder, Windows keeps from the other accounts.
    pub(crate) fn is_ours_alone(&self, path: &Path) -> Result<bool> {
        let home = std::env::home_dir().ok_or(ErrorKind::NotFound)?;
        Ok(fs::canonicalize(self.way(path, false)?)?.starts_with(fs::canonicalize(home)?))
    }
}

fn stat_of(file: &File, about: &Metadata) -> Result<Stat> {
    let mut by_handle = win::BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the file is open, and as many bytes may be written as there are; so below.
    done(unsafe { win::GetFileInformationByHandle(handle(file), &raw mut by_handle) })?;
    let mut id = win::FILE_ID_INFO::default();
    let (device, number) = match ask(file, win::FileIdInfo, &mut id) {
        Ok(()) => (id.VolumeSerialNumber, u128::from_le_bytes(id.FileId.Identifier)),
        // a drive whose numbers have 64 bits
        Err(_) => {
            let number = u128::from(by_handle.nFileIndexHigh) << 32 | u128::from(by_handle.nFileIndexLow);
            (by_handle.dwVolumeSerialNumber.into(), number)
        }
    };
    Ok(Stat {
        kind: kind_of(file, about),
        len: about.len(),
        modified: about.modified()?,
        born: None,
        device,
        number,
        names: by_handle.nNumberOfLinks.into(),
        writable: about.is_dir() || !about.permissions().readonly(),
    })
}

/// A note that lies in the cloud, or is packed by the system, is a file like any other.
fn kind_of(file: &File, about: &Metadata) -> Kind {
    let is_socket = || {
        let mut tag = win::FILE_ATTRIBUTE_TAG_INFO::default();
        ask(file, win::FileAttributeTagInfo, &mut tag).is_ok() && tag.ReparseTag == IO_REPARSE_TAG_AF_UNIX
    };
    match about.file_type() {
        sort if sort.is_symlink() => Kind::Link,
        sort if sort.is_dir() => Kind::Folder,
        _ if about.file_attributes() & win::FILE_ATTRIBUTE_REPARSE_POINT != 0 && is_socket() => Kind::Other,
        _ => Kind::File,
    }
}

fn ask<T>(file: &File, what: win::FILE_INFO_BY_HANDLE_CLASS, into: &mut T) -> Result<()> {
    // SAFETY: the caller names the kind that belongs to `T`, and no more than its size is written.
    done(unsafe {
        win::GetFileInformationByHandleEx(handle(file), what, (&raw mut *into).cast(), size_of::<T>() as u32)
    })
}

/// Windows locks bytes, and nobody else may then read them. What others are to read stands in the same file: so it is one
/// far behind any end.
fn far_behind() -> OVERLAPPED {
    let at = OVERLAPPED_0_0 { Offset: 0, OffsetHigh: 1 << 30 };
    OVERLAPPED { Anonymous: OVERLAPPED_0 { Anonymous: at }, ..OVERLAPPED::default() }
}

impl Files for Machine {
    type File = File;
    type Watch = Watch;

    fn inside(&self, folder: &Path) -> Result<Machine> {
        // The user may have chosen a link to the folder: that one is followed.
        let way = self.way(folder, false)?;
        // some drives that a program makes don't know their own name
        let place = fs::canonicalize(&way).or_else(|_| std::path::absolute(&way))?;
        let share = win::FILE_SHARE_READ | win::FILE_SHARE_WRITE;
        let mut how = OpenOptions::new();
        let held = how.read(true).share_mode(share).custom_flags(win::FILE_FLAG_BACKUP_SEMANTICS).open(&place)?;
        if !held.metadata()?.is_dir() {
            return Err(ErrorKind::NotADirectory.into());
        }
        Ok(Machine { base: Some(Arc::new(Base { place, _held: held })) })
    }

    fn drive(&self, folder: &Path) -> Result<Drive> {
        let mut how = OpenOptions::new();
        let folder = how.read(true).custom_flags(win::FILE_FLAG_BACKUP_SEMANTICS).open(self.way(folder, false)?)?;
        let (mut number, mut sort) = (0, [0u16; 32]);
        // SAFETY: what is null is not written, and of the name as much as there is room for.
        done(unsafe {
            let (none, room) = (null_mut(), sort.len() as u32);
            win::GetVolumeInformationByHandleW(
                handle(&folder),
                null_mut(),
                0,
                &raw mut number,
                none,
                none,
                sort.as_mut_ptr(),
                room,
            )
        })?;
        let sort = String::from_utf16_lossy(&sort);
        let numbers_folders = ["NTFS", "ReFS"].contains(&sort.trim_end_matches('\0'));
        Ok(Drive { number: Some(format!("{number:08X}")), numbers_folders })
    }

    fn open(&self, path: &Path, how: Open) -> Result<File> {
        let way = self.way(path, true)?;
        if is_link(&way) && (self.base.is_some() || !how.follow) {
            return Err(if how.follow { leads_out() } else { calls::link_in_the_way() });
        }
        if way.is_dir() {
            return Err(ErrorKind::IsADirectory.into());
        }
        let mut options = OpenOptions::new();
        options.read(true).write(how.write).truncate(how.empty);
        options.create(how.make == Make::IfMissing).create_new(how.make == Make::New);
        patiently(|| options.open(&way))
    }

    fn read(&self, file: &File, at: u64, into: &mut [u8]) -> Result<usize> {
        file.seek_read(into, at)
    }
    fn write(&self, file: &File, at: u64, bytes: &[u8]) -> Result<usize> {
        file.seek_write(bytes, at)
    }
    fn truncate(&self, file: &File, len: u64) -> Result<()> {
        file.set_len(len)
    }
    /// Only who may write a file may flush it here, and some are open just to be read.
    fn flush(&self, file: &File) -> Result<()> {
        match file.sync_all() {
            Err(e) if e.kind() == ErrorKind::PermissionDenied => {
                let share = win::FILE_SHARE_READ | win::FILE_SHARE_WRITE | win::FILE_SHARE_DELETE;
                // SAFETY: the file is open; what comes back is a new open file of ours alone, if it is one.
                let again = unsafe { win::ReOpenFile(handle(file), GENERIC_WRITE, share, 0) };
                if again == INVALID_HANDLE_VALUE {
                    return Err(Error::last_os_error());
                }
                unsafe { File::from_raw_handle(again) }.sync_all()
            }
            flushed => flushed,
        }
    }

    fn stat_file(&self, file: &File) -> Result<Stat> {
        stat_of(file, &file.metadata()?)
    }

    fn set_modified(&self, file: &File, time: SystemTime) -> Result<()> {
        file.set_modified(time)
    }

    /// Nothing to do: a file is open to whom its folder is, and both lie in the same graph.
    fn copy_permissions(&self, _: &File, _: &File) -> Result<()> {
        Ok(())
    }

    /// There is no such call for a folder, so nobody is told that it failed; renames are written through.
    fn flush_folder(&self, _: &Path) -> Result<()> {
        Ok(())
    }

    fn rename(&self, from: &Path, to: &Path, how: Rename) -> Result<()> {
        let (from, to) = (self.way(from, true)?, self.way(to, true)?);
        let flags = match how {
            Rename::Over => win::MOVEFILE_REPLACE_EXISTING,
            Rename::IfFree => 0,
            Rename::Swap => return Err(ErrorKind::Unsupported.into()),
        };
        let wide = |path: &Path| path.as_os_str().encode_wide().chain([0]).collect::<Vec<u16>>();
        let (old, new) = (wide(&from), wide(&to));
        patiently(|| {
            // SAFETY: both end in 0.
            let moved =
                done(unsafe { win::MoveFileExW(old.as_ptr(), new.as_ptr(), flags | win::MOVEFILE_WRITE_THROUGH) });
            match moved {
                // the library goes on from here over a file that somebody reads
                Err(e) if how == Rename::Over && e.kind() == ErrorKind::PermissionDenied => fs::rename(&from, &to),
                moved => moved,
            }
        })
    }

    fn link(&self, file: &Path, name: &Path) -> Result<()> {
        fs::hard_link(self.way(file, false)?, self.way(name, true)?)
    }

    fn remove(&self, path: &Path) -> Result<()> {
        let way = self.way(path, true)?;
        patiently(|| fs::remove_file(&way))
    }

    fn make_folder(&self, path: &Path) -> Result<()> {
        fs::create_dir(self.way(path, true)?)
    }

    fn remove_folder(&self, path: &Path) -> Result<()> {
        fs::remove_dir(self.way(path, false)?)
    }

    fn list(&self, path: &Path) -> Result<Vec<Listed>> {
        let mut all = vec![];
        for one in fs::read_dir(self.way(path, false)?)? {
            let one = one?;
            let (name, sort) = (one.file_name(), one.file_type()?);
            let kind = match name.to_str() {
                None => Kind::Other, // a name that is no text can't stand in a message
                Some(_) if sort.is_symlink() => Kind::Link,
                Some(_) if sort.is_dir() => Kind::Folder,
                Some(_) => Kind::File,
            };
            all.push(Listed { name: name.to_string_lossy().into(), kind });
        }
        Ok(all)
    }

    fn stat(&self, path: &Path) -> Result<Stat> {
        self.stat_file(&open_to_ask(&self.way(path, true)?)?)
    }

    fn lock(&self, file: &File, wait: bool) -> Result<()> {
        let how = win::LOCKFILE_EXCLUSIVE_LOCK | if wait { 0 } else { win::LOCKFILE_FAIL_IMMEDIATELY };
        let mut place = far_behind();
        // SAFETY: the file is open, and the call ends before `place` does, as it was not opened to overlap.
        done(unsafe { win::LockFileEx(handle(file), how, 0, 1, 0, &raw mut place) }).map_err(|e| {
            let is_held = e.raw_os_error() == Some(ERROR_LOCK_VIOLATION as i32);
            if is_held { ErrorKind::WouldBlock.into() } else { e }
        })
    }
    fn unlock(&self, file: &File) -> Result<()> {
        let mut place = far_behind();
        // SAFETY: as above.
        done(unsafe { win::UnlockFileEx(handle(file), 0, 1, 0, &raw mut place) })
    }

    fn watch(&self, folder: &Path) -> Result<Watch> {
        Watch::new(self, folder, fs::canonicalize(self.way(folder, false)?)?)
    }
    fn next_notice(&self, watch: &Watch, wait: Duration) -> Option<Notice> {
        watch.next(self, wait)
    }
    fn wake(&self, watch: &Watch) {
        watch.wake();
    }
}

/// This thread waits behind the others for the processor. A wish: if it fails, all goes on as before.
pub(crate) fn step_back() {
    // SAFETY: it names this thread and a number.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
}

// ---- For the copy before the first write (`first_copy`), which works with the system's own paths

pub(crate) const FULL: i32 = ERROR_DISK_FULL as i32;

/// A file that was just copied, with the time of the old one. Nobody may flush a file that is only to be read: so the copy of
/// such a one can be written.
pub(crate) fn finish_copy(file: &Path, modified: SystemTime) -> Result<File> {
    let mut rights = fs::metadata(file)?.permissions();
    if rights.readonly() {
        #[allow(clippy::permissions_set_readonly_false)] // here that gives nobody else more than the folder does
        rights.set_readonly(false);
        fs::set_permissions(file, rights)?;
    }
    let file = patiently(|| OpenOptions::new().write(true).open(file))?;
    file.set_modified(modified)?;
    Ok(file)
}

/// Most accounts may not make one.
pub(crate) fn make_link(to: &Path, name: &Path, is_folder: bool) -> Result<()> {
    if is_folder { symlink_dir(to, name) } else { symlink_file(to, name) }
}

/// So many bytes this account may still write there.
pub(crate) fn room_at(folder: &Path) -> Result<u64> {
    let name = folder.as_os_str().encode_wide().chain([0]).collect::<Vec<u16>>();
    let mut room = 0;
    // SAFETY: the name ends in 0, and what is null is not written.
    done(unsafe { win::GetDiskFreeSpaceExW(name.as_ptr(), &raw mut room, null_mut(), null_mut()) })?;
    Ok(room)
}

/// Where the system shares what is in a copy (ReFS), it does so by itself, and says it nowhere: so there has to be room.
pub(crate) fn shares(_: &Path, _: &Path) -> bool {
    false
}

/// One of many that were just written is on the medium afterwards.
pub(crate) fn flush_copied(file: &Path) -> Result<()> {
    patiently(|| OpenOptions::new().write(true).open(file))?.sync_all()
}

/// Goes on while the device sleeps (D11): on Windows `Instant` does.
pub(crate) fn elapsed() -> Duration {
    static BEGUN: OnceLock<Instant> = OnceLock::new();
    BEGUN.get_or_init(Instant::now).elapsed()
}
