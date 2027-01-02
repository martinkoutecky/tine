//! The real system, on Linux, Android and Apple's: each method is one call to it. Windows has a file of
//! its own (`machine_windows`); the simulated one is `sim-world`.
//!
//! Paths of a held folder are walked part by part from the open folder, so that no link can lead out of it (M2), also
//! not one that is put there in this very moment. All `unsafe` code of the store is here and in that other file.

use crate::watch::Watch;
use calls::{Drive, Files, Kind, Listed, Make, Notice, Open, Rename, Stat};
use std::ffi::{CStr, CString};
use std::fs::File;
use std::io::{Error, ErrorKind, Result};
use std::mem::MaybeUninit;
use std::os::fd::{AsRawFd, FromRawFd, IntoRawFd, RawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{FileExt, MetadataExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

/// How many links may be followed on one way; the system's own limit is alike.
const MOST_LINKS: usize = 40;

#[derive(Clone, Default)]
pub(crate) struct Machine {
    /// Paths are relative to this folder; without it they are the system's.
    base: Option<Arc<Base>>,
}

struct Base {
    folder: File,
    place: PathBuf,
}

/// A folder and a name in it: what the calls with `at` in their names take.
struct Spot {
    folder: Option<File>,
    name: CString,
}

impl Spot {
    fn fd(&self) -> RawFd {
        self.folder.as_ref().map_or(libc::AT_FDCWD, File::as_raw_fd)
    }
}

fn c_string(bytes: &[u8]) -> Result<CString> {
    CString::new(bytes).map_err(|_| ErrorKind::InvalidInput.into())
}

fn done(result: libc::c_int) -> Result<()> {
    if result == -1 { Err(Error::last_os_error()) } else { Ok(()) }
}

fn leads_out() -> Error {
    Error::from_raw_os_error(libc::EXDEV)
}

/// Calls again when a signal came between.
fn uninterrupted<T>(mut call: impl FnMut() -> Result<T>) -> Result<T> {
    loop {
        match call() {
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            result => return result,
        }
    }
}

fn open_at(folder: RawFd, name: &CStr, flags: libc::c_int, mode: libc::c_uint) -> Result<File> {
    uninterrupted(|| {
        // SAFETY: the name ends in 0, and the number that comes back is a new open file of ours alone.
        let fd = unsafe { libc::openat(folder, name.as_ptr(), flags | libc::O_CLOEXEC, mode) };
        done(fd)?;
        Ok(unsafe { File::from_raw_fd(fd) })
    })
}

fn open_folder(folder: RawFd, name: &CStr) -> Result<File> {
    open_at(folder, name, libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW, 0)
}

fn read_link(folder: RawFd, name: &CStr) -> Result<PathBuf> {
    let mut target = vec![0u8; libc::PATH_MAX as usize];
    // SAFETY: at most `target.len()` bytes are written.
    let len = unsafe { libc::readlinkat(folder, name.as_ptr(), target.as_mut_ptr().cast(), target.len()) };
    if len < 0 {
        return Err(Error::last_os_error());
    }
    target.truncate(len as usize);
    Ok(PathBuf::from(std::ffi::OsStr::from_bytes(&target)))
}

fn stat_at(folder: RawFd, name: &CStr) -> Result<libc::stat> {
    let mut stat = MaybeUninit::uninit();
    // SAFETY: it is filled when the call says so.
    done(unsafe { libc::fstatat(folder, name.as_ptr(), stat.as_mut_ptr(), libc::AT_SYMLINK_NOFOLLOW) })?;
    Ok(unsafe { stat.assume_init() })
}

impl Machine {
    /// Where the path leads: the folder it ends in, held open, and the last name. With `follow` a link there is followed.
    fn spot(&self, path: &Path, follow: bool) -> Result<Spot> {
        let Some(base) = &self.base else {
            return Ok(Spot { folder: None, name: c_string(path.as_os_str().as_bytes())? });
        };
        let mut folders = vec![base.folder.try_clone()?];
        let mut todo: Vec<PathBuf> = parts_backwards(path)?;
        let mut links = 0;
        while let Some(part) = todo.pop() {
            let here = folders.last().expect("the base is never left").as_raw_fd();
            if part.as_os_str() == ".." {
                folders.pop();
                if folders.is_empty() {
                    return Err(leads_out());
                }
                continue;
            }
            let name = c_string(part.as_os_str().as_bytes())?;
            let is_last = todo.is_empty();
            if is_last && !follow {
                return Ok(Spot { folder: folders.pop(), name });
            }
            if stat_at(here, &name).is_ok_and(|stat| stat.st_mode & libc::S_IFMT == libc::S_IFLNK) {
                links += 1;
                if links > MOST_LINKS {
                    return Err(Error::from_raw_os_error(libc::ELOOP));
                }
                todo.extend(parts_backwards(&read_link(here, &name)?)?);
            } else if is_last {
                return Ok(Spot { folder: folders.pop(), name });
            } else {
                folders.push(open_folder(here, &name)?);
            }
        }
        Ok(Spot { folder: folders.pop(), name: c".".into() })
    }

    pub(crate) fn is_ours_alone(&self, path: &Path) -> Result<bool> {
        let spot = self.spot(path, false)?;
        let stat = stat_at(spot.fd(), &spot.name)?;
        // SAFETY: it asks for nothing.
        Ok(stat.st_uid == unsafe { libc::geteuid() } && stat.st_mode & 0o077 == 0)
    }

    /// Only this account may read what is Tine's own; in a graph it is as the user has set it.
    fn mode(&self, in_graph: libc::c_uint) -> libc::c_uint {
        if self.base.is_some() { in_graph } else { in_graph & 0o700 }
    }
}

/// The last part first. A way that begins at the root leads out.
fn parts_backwards(path: &Path) -> Result<Vec<PathBuf>> {
    let mut parts = vec![];
    for part in path.components().rev() {
        match part {
            Component::Normal(name) => parts.push(name.into()),
            Component::ParentDir => parts.push("..".into()),
            Component::CurDir => {}
            Component::RootDir | Component::Prefix(_) => return Err(leads_out()),
        }
    }
    Ok(parts)
}

fn time(seconds: i64, nanos: i64) -> SystemTime {
    let nanos = Duration::from_nanos(nanos as u64);
    match u64::try_from(seconds) {
        Ok(seconds) => SystemTime::UNIX_EPOCH + Duration::from_secs(seconds) + nanos,
        Err(_) => SystemTime::UNIX_EPOCH - Duration::from_secs(seconds.unsigned_abs()) + nanos,
    }
}

fn kind_of(mode: libc::mode_t) -> Kind {
    match mode & libc::S_IFMT {
        libc::S_IFREG => Kind::File,
        libc::S_IFDIR => Kind::Folder,
        libc::S_IFLNK => Kind::Link,
        _ => Kind::Other,
    }
}

// The types of the fields differ between systems.
#[allow(clippy::unnecessary_cast)]
fn stat_of(stat: &libc::stat, writable: bool) -> Stat {
    Stat {
        kind: kind_of(stat.st_mode),
        len: stat.st_size as u64,
        modified: time(stat.st_mtime as i64, stat.st_mtime_nsec as i64),
        born: None,
        device: stat.st_dev as u64,
        number: stat.st_ino as u128,
        names: stat.st_nlink as u64,
        writable,
    }
}

fn may_write(folder: RawFd, name: &CStr) -> bool {
    // SAFETY: the name ends in 0.
    unsafe { libc::faccessat(folder, name.as_ptr(), libc::W_OK, 0) == 0 }
}

impl Files for Machine {
    type File = File;
    type Watch = Watch;

    fn inside(&self, folder: &Path) -> Result<Machine> {
        let spot = self.spot(folder, true)?;
        // The user may have chosen a link to the folder: that one is followed.
        let flags = libc::O_RDONLY | libc::O_DIRECTORY;
        let place = self.base.as_ref().map_or_else(|| folder.into(), |base| base.place.join(folder));
        let folder = open_at(spot.fd(), &spot.name, flags, 0)?;
        Ok(Machine { base: Some(Arc::new(Base { folder, place })) })
    }

    fn drive(&self, folder: &Path) -> Result<Drive> {
        let spot = self.spot(folder, true)?;
        drive_of(&open_at(spot.fd(), &spot.name, libc::O_RDONLY | libc::O_DIRECTORY, 0)?)
    }

    fn open(&self, path: &Path, how: Open) -> Result<File> {
        let spot = self.spot(path, how.follow)?;
        // Not blocking: else a pipe that lies in the graph would hold the lane for ever.
        let mut flags = libc::O_NONBLOCK | if how.write { libc::O_RDWR } else { libc::O_RDONLY };
        flags |= match how.make {
            Make::No => 0,
            Make::IfMissing => libc::O_CREAT,
            Make::New => libc::O_CREAT | libc::O_EXCL,
        };
        flags |= if how.empty { libc::O_TRUNC } else { 0 };
        flags |= if how.follow { 0 } else { libc::O_NOFOLLOW };
        open_at(spot.fd(), &spot.name, flags, self.mode(0o666))
    }

    fn read(&self, file: &File, at: u64, into: &mut [u8]) -> Result<usize> {
        uninterrupted(|| file.read_at(into, at))
    }
    fn write(&self, file: &File, at: u64, bytes: &[u8]) -> Result<usize> {
        uninterrupted(|| file.write_at(bytes, at))
    }
    fn truncate(&self, file: &File, len: u64) -> Result<()> {
        file.set_len(len)
    }
    fn flush(&self, file: &File) -> Result<()> {
        file.sync_all()
    }

    fn stat_file(&self, file: &File) -> Result<Stat> {
        let mut stat = MaybeUninit::uninit();
        // SAFETY: it is filled when the call says so.
        done(unsafe { libc::fstat(file.as_raw_fd(), stat.as_mut_ptr()) })?;
        let stat = unsafe { stat.assume_init() };
        // Whom the bits allow is asked by name (`stat`); here only whether anybody may.
        Ok(stat_of(&stat, stat.st_mode & 0o222 != 0))
    }

    fn set_modified(&self, file: &File, time: SystemTime) -> Result<()> {
        file.set_modified(time)
    }

    fn copy_permissions(&self, from: &File, to: &File) -> Result<()> {
        let (old, new) = (from.metadata()?, to.metadata()?);
        if (old.uid(), old.gid()) != (new.uid(), new.gid()) {
            // Only root may give a file away; a group one is in may be given to it. If not, it stays ours.
            // SAFETY: only numbers are handed over.
            let _ = unsafe { libc::fchown(to.as_raw_fd(), libc::uid_t::MAX, old.gid()) };
        }
        to.set_permissions(std::fs::Permissions::from_mode(old.mode() & 0o777))
    }

    fn flush_folder(&self, path: &Path) -> Result<()> {
        let spot = self.spot(path, true)?;
        open_at(spot.fd(), &spot.name, libc::O_RDONLY | libc::O_DIRECTORY, 0)?.sync_all()
    }

    fn rename(&self, from: &Path, to: &Path, how: Rename) -> Result<()> {
        let (from, to) = (self.spot(from, false)?, self.spot(to, false)?);
        rename_at(&from, &to, how)
    }

    fn link(&self, file: &Path, name: &Path) -> Result<()> {
        let (file, name) = (self.spot(file, false)?, self.spot(name, false)?);
        // SAFETY: both names end in 0.
        done(unsafe { libc::linkat(file.fd(), file.name.as_ptr(), name.fd(), name.name.as_ptr(), 0) })
    }

    fn remove(&self, path: &Path) -> Result<()> {
        let spot = self.spot(path, false)?;
        // SAFETY: the name ends in 0.
        done(unsafe { libc::unlinkat(spot.fd(), spot.name.as_ptr(), 0) })
    }

    fn make_folder(&self, path: &Path) -> Result<()> {
        let spot = self.spot(path, false)?;
        // SAFETY: the name ends in 0.
        done(unsafe { libc::mkdirat(spot.fd(), spot.name.as_ptr(), self.mode(0o777) as libc::mode_t) })
    }

    fn remove_folder(&self, path: &Path) -> Result<()> {
        let spot = self.spot(path, false)?;
        // SAFETY: the name ends in 0.
        done(unsafe { libc::unlinkat(spot.fd(), spot.name.as_ptr(), libc::AT_REMOVEDIR) })
    }

    fn list(&self, path: &Path) -> Result<Vec<Listed>> {
        let spot = self.spot(path, true)?;
        list(open_at(spot.fd(), &spot.name, libc::O_RDONLY | libc::O_DIRECTORY, 0)?)
    }

    fn stat(&self, path: &Path) -> Result<Stat> {
        let spot = self.spot(path, false)?;
        Ok(stat_of(&stat_at(spot.fd(), &spot.name)?, may_write(spot.fd(), &spot.name)))
    }

    fn lock(&self, file: &File, wait: bool) -> Result<()> {
        // Called directly: `File::try_lock` compiles to "unsupported" on Android (M3).
        let how = libc::LOCK_EX | if wait { 0 } else { libc::LOCK_NB };
        // SAFETY: only numbers are handed over.
        uninterrupted(|| done(unsafe { libc::flock(file.as_raw_fd(), how) }))
    }
    fn unlock(&self, file: &File) -> Result<()> {
        // SAFETY: only numbers are handed over.
        done(unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_UN) })
    }

    fn watch(&self, folder: &Path) -> Result<Watch> {
        let base = self.base.as_ref().map(|base| base.place.clone()).unwrap_or_default();
        // Notices name the real path, also if a link was watched.
        Watch::new(self, folder, std::fs::canonicalize(base.join(folder))?)
    }

    fn next_notice(&self, watch: &Watch, wait: Duration) -> Option<Notice> {
        watch.next(self, wait)
    }
    fn wake(&self, watch: &Watch) {
        watch.wake();
    }
}

fn list(folder: File) -> Result<Vec<Listed>> {
    // SAFETY: the open folder is handed over, and closed with the stream.
    let stream = unsafe { libc::fdopendir(folder.into_raw_fd()) };
    if stream.is_null() {
        return Err(Error::last_os_error());
    }
    let mut all = vec![];
    let result = loop {
        // SAFETY: `errno` is this thread's own; the entry is copied before the next call.
        unsafe { *errno() = 0 };
        let entry = unsafe { libc::readdir(stream) };
        if entry.is_null() {
            let error = Error::last_os_error();
            break if error.raw_os_error() == Some(0) { Ok(()) } else { Err(error) };
        }
        let (name, kind) = unsafe { (CStr::from_ptr((*entry).d_name.as_ptr()), (*entry).d_type) };
        if name == c"." || name == c".." {
            continue;
        }
        let kind = match kind {
            libc::DT_REG => Kind::File,
            libc::DT_DIR => Kind::Folder,
            libc::DT_LNK => Kind::Link,
            // Some drives don't say. SAFETY: the stream is open.
            libc::DT_UNKNOWN => match stat_at(unsafe { libc::dirfd(stream) }, name) {
                Ok(stat) => stat_of(&stat, false).kind,
                Err(_) => continue, // gone meanwhile
            },
            _ => Kind::Other,
        };
        // A name that is no text can't be linked to from any page, nor stand in a message.
        let kind = if name.to_str().is_ok() { kind } else { Kind::Other };
        all.push(Listed { name: name.to_string_lossy().into(), kind });
    };
    // SAFETY: it is not used afterwards.
    unsafe { libc::closedir(stream) };
    result.map(|()| all)
}

#[cfg(any(target_os = "linux", target_os = "emscripten"))]
unsafe fn errno() -> *mut libc::c_int {
    unsafe { libc::__errno_location() }
}
#[cfg(target_os = "android")]
unsafe fn errno() -> *mut libc::c_int {
    unsafe { libc::__errno() }
}
#[cfg(target_vendor = "apple")]
unsafe fn errno() -> *mut libc::c_int {
    unsafe { libc::__error() }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn rename_at(from: &Spot, to: &Spot, how: Rename) -> Result<()> {
    let flags = match how {
        Rename::Over => 0,
        Rename::IfFree => libc::RENAME_NOREPLACE,
        Rename::Swap => libc::RENAME_EXCHANGE,
    };
    if flags == 0 {
        // SAFETY: both names end in 0.
        return done(unsafe { libc::renameat(from.fd(), from.name.as_ptr(), to.fd(), to.name.as_ptr()) });
    }
    // By its number, as old Android has no function for it. SAFETY: both names end in 0.
    let result =
        unsafe { libc::syscall(libc::SYS_renameat2, from.fd(), from.name.as_ptr(), to.fd(), to.name.as_ptr(), flags) };
    done(result as libc::c_int)
}

#[cfg(target_vendor = "apple")]
fn rename_at(from: &Spot, to: &Spot, how: Rename) -> Result<()> {
    let flags = match how {
        Rename::Over => 0,
        Rename::IfFree => libc::RENAME_EXCL,
        Rename::Swap => libc::RENAME_SWAP,
    };
    // SAFETY: both names end in 0.
    done(unsafe { libc::renameatx_np(from.fd(), from.name.as_ptr(), to.fd(), to.name.as_ptr(), flags) })
}

/// N1. Drives whose folders are known to keep their numbers; of the others it is not believed.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn drive_of(folder: &File) -> Result<Drive> {
    const KEEP_NUMBERS: [i64; 9] = [
        0xEF53,      // ext2, ext3, ext4
        0x9123_683E, // btrfs
        0x5846_5342, // xfs
        0xF2F5_2010, // f2fs
        0x2FC1_2FC1, // zfs
        0xCA45_1A4E, // bcachefs
        0x7366_746E, // ntfs3
        0x6969,      // nfs
        0x0102_1994, // tmpfs
    ];
    let mut about = MaybeUninit::<libc::statfs>::uninit();
    // SAFETY: it is filled when the call says so.
    done(unsafe { libc::fstatfs(folder.as_raw_fd(), about.as_mut_ptr()) })?;
    #[allow(clippy::unnecessary_cast)] // its type differs between systems
    let sort = unsafe { about.assume_init() }.f_type as i64;
    let device = folder.metadata()?.dev();
    Ok(Drive { number: uuid_of(device), numbers_folders: KEEP_NUMBERS.contains(&sort) })
}

/// The system keeps a link to the device under each drive's own number.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn uuid_of(device: u64) -> Option<String> {
    let all = std::fs::read_dir("/dev/disk/by-uuid").ok()?;
    let mut ours = all.flatten().filter(|link| std::fs::metadata(link.path()).is_ok_and(|to| to.rdev() == device));
    ours.next()?.file_name().into_string().ok()
}

/// The volume's own number goes with it to another place. A drive of the net may have none.
#[cfg(target_vendor = "apple")]
fn drive_of(folder: &File) -> Result<Drive> {
    let mut about = MaybeUninit::<libc::statfs>::uninit();
    // SAFETY: it is filled when the call says so.
    done(unsafe { libc::fstatfs(folder.as_raw_fd(), about.as_mut_ptr()) })?;
    let sort = unsafe { about.assume_init() }.f_fstypename;
    let sort = sort.iter().take_while(|letter| **letter != 0).map(|letter| *letter as u8).collect::<Vec<_>>();
    Ok(Drive { number: uuid_of(folder), numbers_folders: matches!(&*sort, b"apfs" | b"hfs") })
}

#[cfg(target_vendor = "apple")]
fn uuid_of(folder: &File) -> Option<String> {
    /// What `getattrlist` (2) writes: how much there is, then what was asked for.
    #[repr(C, packed)]
    struct Answer {
        len: u32,
        uuid: [u8; 16],
    }
    // SAFETY: numbers alone, for which all zeros are right.
    let mut asked: libc::attrlist = unsafe { std::mem::zeroed() };
    asked.bitmapcount = libc::ATTR_BIT_MAP_COUNT;
    asked.volattr = libc::ATTR_VOL_INFO | libc::ATTR_VOL_UUID;
    let mut answer = Answer { len: 0, uuid: [0; 16] };
    let (what, into) = ((&raw mut asked).cast(), (&raw mut answer).cast());
    // SAFETY: both are ours, and it is told how long the second is.
    done(unsafe { libc::fgetattrlist(folder.as_raw_fd(), what, into, size_of::<Answer>(), 0) }).ok()?;
    let is_given = answer.len as usize == size_of::<Answer>() && answer.uuid != [0; 16];
    is_given.then(|| answer.uuid.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// This thread and those it starts wait behind the others for the processor. A wish: if it fails, all goes on as before.
#[cfg(any(target_os = "linux", target_os = "android"))]
pub(crate) fn step_back() {
    // SAFETY: only numbers go in. Process 0 is the calling thread alone here, but by the standard its whole process (see
    // `man 2 setpriority`), so other systems need another way.
    unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, 10) };
}
/// Not looked up yet.
#[cfg(target_vendor = "apple")]
pub(crate) fn step_back() {}

// ---- For the copy before the first write (`first_copy`), which works with the system's own paths

pub(crate) const FULL: i32 = libc::ENOSPC;

/// A file that was just copied, with the time of the old one.
pub(crate) fn finish_copy(file: &Path, modified: SystemTime) -> Result<File> {
    let file = File::open(file)?;
    file.set_modified(modified)?;
    Ok(file)
}

pub(crate) fn make_link(to: &Path, name: &Path, _is_folder: bool) -> Result<()> {
    std::os::unix::fs::symlink(to, name)
}

/// So many bytes this account may still write there.
#[allow(clippy::unnecessary_cast)] // the types differ between systems
pub(crate) fn room_at(folder: &Path) -> Result<u64> {
    let name = c_string(folder.as_os_str().as_bytes())?;
    let mut about = MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: it is filled when the call says so.
    done(unsafe { libc::statvfs(name.as_ptr(), about.as_mut_ptr()) })?;
    let about = unsafe { about.assume_init() };
    Ok(about.f_bavail as u64 * about.f_frsize as u64)
}

/// Whether a copy of this file takes no room, as both share what is in them. `to`: a free name, where it is tried.
#[cfg(any(target_os = "linux", target_os = "android"))]
pub(crate) fn shares(from: &Path, to: &Path) -> bool {
    const FICLONE: u32 = 0x4004_9409;
    let (Ok(from), Ok(to)) = (File::open(from), File::create_new(to)) else { return false };
    // SAFETY: only numbers are handed over.
    unsafe { libc::ioctl(to.as_raw_fd(), FICLONE as _, from.as_raw_fd()) == 0 }
}
#[cfg(target_vendor = "apple")]
pub(crate) fn shares(from: &Path, to: &Path) -> bool {
    let names = (c_string(from.as_os_str().as_bytes()), c_string(to.as_os_str().as_bytes()));
    // SAFETY: both names end in 0.
    matches!(names, (Ok(from), Ok(to)) if unsafe { libc::clonefile(from.as_ptr(), to.as_ptr(), 0) } == 0)
}

/// One of many that were just written is on the medium afterwards.
#[cfg(any(target_os = "linux", target_os = "android"))]
pub(crate) fn flush_copied(file: &Path) -> Result<()> {
    File::open(file)?.sync_all()
}
/// Apple's drives write out all they have taken at the full flush of a folder, which comes after the files.
#[cfg(target_vendor = "apple")]
pub(crate) fn flush_copied(file: &Path) -> Result<()> {
    // SAFETY: only a number is handed over.
    done(unsafe { libc::fsync(File::open(file)?.as_raw_fd()) })
}

/// Goes on while the device sleeps (D11), unlike `Instant`.
pub(crate) fn elapsed() -> Duration {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    const CLOCK: libc::clockid_t = libc::CLOCK_BOOTTIME;
    #[cfg(target_vendor = "apple")]
    const CLOCK: libc::clockid_t = libc::CLOCK_MONOTONIC;
    let mut now = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: `now` is ours. The clock exists wherever this compiles.
    unsafe { libc::clock_gettime(CLOCK, &raw mut now) };
    Duration::new(now.tv_sec as u64, now.tv_nsec as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use calls::{Clock, read_all, write_all};

    const NEW: Open = Open { write: true, make: Make::New, empty: false, follow: false };

    /// A new folder beside the test program; it stays until somebody clears the builds.
    fn new_folder() -> PathBuf {
        let program = std::env::current_exe().unwrap();
        let folder =
            program.with_file_name(format!("machine-{}-{:x}", std::process::id(), Machine::default().random()));
        std::fs::create_dir(&folder).unwrap();
        folder
    }

    fn p(path: &str) -> &Path {
        Path::new(path)
    }

    fn put(system: &Machine, path: &str, text: &str) {
        write_all(system, &system.open(p(path), NEW).unwrap(), 0, text.as_bytes()).unwrap();
    }

    fn text(system: &Machine, path: &str) -> String {
        String::from_utf8(read_all(system, &system.open(p(path), Open::default()).unwrap()).unwrap()).unwrap()
    }

    fn error<T>(result: Result<T>) -> Option<i32> {
        result.err().and_then(|e| e.raw_os_error())
    }

    #[test]
    fn no_way_leads_out_of_a_held_folder() {
        let folder = new_folder();
        std::fs::create_dir_all(folder.join("graph/pages/deep")).unwrap();
        std::fs::write(folder.join("secret"), "secret").unwrap();
        let link =
            |target: &str, name: &str| std::os::unix::fs::symlink(target, folder.join("graph").join(name)).unwrap();
        link("..", "up");
        link("/etc", "etc");
        link("pages/deep", "in");
        link("../secret", "file");
        link("round", "round");
        let graph = Machine::default().inside(&folder.join("graph")).unwrap();
        put(&graph, "pages/a.md", "a");
        for path in ["../secret", "up/secret", "etc/passwd", "pages/../../secret", "/etc/passwd"] {
            assert_eq!(error(graph.open(p(path), Open::default())), Some(libc::EXDEV), "{path}");
            assert_eq!(error(graph.stat(p(path))), Some(libc::EXDEV), "{path}");
            assert_eq!(error(graph.rename(p("pages/a.md"), p(path), Rename::Over)), Some(libc::EXDEV), "{path}");
        }
        assert_eq!(error(graph.open(p("file"), Open::default())), Some(libc::ELOOP));
        assert_eq!(error(graph.open(p("file"), Open { follow: true, ..Open::default() })), Some(libc::EXDEV));
        assert_eq!(error(graph.open(p("round/a"), Open::default())), Some(libc::ELOOP));
        // Links that stay inside are followed on the way.
        put(&graph, "in/b.md", "b");
        assert_eq!(text(&graph, "pages/deep/../deep/b.md"), "b");
        // It is the folder that is held, not its name.
        std::fs::rename(folder.join("graph"), folder.join("moved")).unwrap();
        std::fs::create_dir(folder.join("graph")).unwrap();
        assert_eq!(text(&graph, "pages/a.md"), "a");
    }

    #[test]
    fn renames_do_what_they_say() {
        let system = Machine::default().inside(&new_folder()).unwrap();
        put(&system, "a", "a");
        put(&system, "b", "b");
        assert_eq!(error(system.rename(p("a"), p("b"), Rename::IfFree)), Some(libc::EEXIST));
        system.rename(p("a"), p("b"), Rename::Swap).unwrap();
        assert_eq!((text(&system, "a"), text(&system, "b")), ("b".into(), "a".into()));
        system.rename(p("a"), p("b"), Rename::Over).unwrap();
        system.rename(p("b"), p("c"), Rename::IfFree).unwrap();
        let names: Vec<String> = system.list(p("")).unwrap().into_iter().map(|l| l.name).collect();
        assert_eq!((names, text(&system, "c")), (vec!["c".to_string()], "b".into()));
    }

    #[test]
    fn what_is_tines_own_is_private_and_a_page_keeps_its_permissions() {
        let folder = new_folder();
        let outside = Machine::default();
        outside.make_folder(&folder.join("own")).unwrap();
        outside.open(&folder.join("own/file"), NEW).unwrap();
        let mode = |path: &str| std::fs::metadata(folder.join(path)).unwrap().mode() & 0o777;
        assert_eq!((mode("own"), mode("own/file")), (0o700, 0o600));
        let graph = outside.inside(&folder).unwrap();
        put(&graph, "old", "");
        std::fs::set_permissions(folder.join("old"), std::fs::Permissions::from_mode(0o640)).unwrap();
        let new = graph.open(p("new"), NEW).unwrap();
        graph.copy_permissions(&graph.open(p("old"), Open::default()).unwrap(), &new).unwrap();
        assert_eq!(mode("new"), 0o640);
    }

    #[test]
    fn a_lock_holds_until_the_file_is_closed() {
        let system = Machine::default().inside(&new_folder()).unwrap();
        put(&system, "lock", "");
        let open = || system.open(p("lock"), Open::default()).unwrap();
        let first = open();
        system.lock(&first, false).unwrap();
        assert_eq!(system.lock(&open(), false).unwrap_err().kind(), ErrorKind::WouldBlock);
        drop(first);
        system.lock(&open(), false).unwrap();
    }
}
