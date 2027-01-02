//! The calls a program makes to the system, one method for one system call. This is the only place that
//! says what they are: the simulated world implements them (`sim-world`, `Env`), and so does the real system (`store`,
//! `machine`). No code here makes one.
//!
//! Errors are `std::io::Error` as the system gives them; a program decides by their kind, or asks `errors`. In the words of
//! Unix below: EINVAL for a refused flag, EEXIST for a name that is taken. A method never hides a second system call behind it that another
//! program could get in front of; what needs several calls is written with several.

mod errors;
pub use errors::*;

use std::io::{ErrorKind, Result};
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

pub trait Files {
    /// An open file. Dropping it closes it and gives up its lock.
    type File: Send;
    /// A watch on a folder and all below it. Dropping it ends it.
    type Watch: Send + Sync;

    /// The same files seen from this folder, which is held open: it stays the same folder when it is moved. Paths are
    /// relative to it then, and one that leads out of it, by a link or by `..`, gives EXDEV.
    fn inside(&self, folder: &Path) -> Result<Self>
    where
        Self: Sized;
    /// By what the drive under this folder is known for good.
    fn drive(&self, folder: &Path) -> Result<Drive>;

    fn open(&self, path: &Path, how: Open) -> Result<Self::File>;
    /// Reads at a place; may give less than asked for. 0 is the end.
    fn read(&self, file: &Self::File, at: u64, into: &mut [u8]) -> Result<usize>;
    /// Writes at a place; may take less than given.
    fn write(&self, file: &Self::File, at: u64, bytes: &[u8]) -> Result<usize>;
    fn truncate(&self, file: &Self::File, len: u64) -> Result<()>;
    /// The content is on the medium afterwards (fsync; F_FULLFSYNC on Apple's systems; FlushFileBuffers).
    fn flush(&self, file: &Self::File) -> Result<()>;
    fn stat_file(&self, file: &Self::File) -> Result<Stat>;
    fn set_modified(&self, file: &Self::File, time: SystemTime) -> Result<()>;
    /// `to` may be read and written by the same accounts as `from`.
    fn copy_permissions(&self, from: &Self::File, to: &Self::File) -> Result<()>;

    /// The names in the folder are on the medium afterwards.
    fn flush_folder(&self, path: &Path) -> Result<()>;
    /// On Windows with write-through.
    fn rename(&self, from: &Path, to: &Path, how: Rename) -> Result<()>;
    /// A second name for the same file (hard link). Fails if the name is taken.
    fn link(&self, file: &Path, name: &Path) -> Result<()>;
    /// Removes a name of a file, or a symbolic link itself.
    fn remove(&self, path: &Path) -> Result<()>;
    fn make_folder(&self, path: &Path) -> Result<()>;
    /// Only an empty one.
    fn remove_folder(&self, path: &Path) -> Result<()>;
    /// In no order. What changes meanwhile may be in it or not; a file renamed meanwhile may be missed.
    fn list(&self, path: &Path) -> Result<Vec<Listed>>;
    /// Does not follow a symbolic link in the last place.
    fn stat(&self, path: &Path) -> Result<Stat>;

    /// An exclusive lock on the open file, which binds only programs that ask for it. With `wait` it waits;
    /// else a lock that another holds gives `ErrorKind::WouldBlock`.
    fn lock(&self, file: &Self::File, wait: bool) -> Result<()>;
    fn unlock(&self, file: &Self::File) -> Result<()>;

    fn watch(&self, folder: &Path) -> Result<Self::Watch>;
    /// The next notice, waiting at most so long for it. The program's own changes are announced too.
    fn next_notice(&self, watch: &Self::Watch, wait: Duration) -> Option<Notice>;
    /// Whoever waits for the next notice waits no longer. Without it he ends when his wait is over.
    fn wake(&self, _: &Self::Watch) {}
}

/// The clocks, and chance: what else a program must not ask the system for behind the simulator's back.
pub trait Clock {
    /// The time of day. It may jump, also back.
    fn now(&self) -> SystemTime;
    /// Time since some moment; never goes back.
    fn elapsed(&self) -> Duration;
    fn sleep(&self, time: Duration);
    fn random(&self) -> u64;
}

/// Several things at the same time, in one process.
pub trait Threads {
    fn spawn(&self, name: &str, thread: impl FnOnce(&Self) + Send + 'static);
    /// Until the bell has rung since `heard` was asked, or for so long.
    fn wait(&self, bell: &Arc<Bell>, heard: u64, at_most: Duration);
}

/// All that a program needs of the system.
pub trait System: Files + Clock + Threads + Clone + Send + Sync + 'static {}
impl<S: Files + Clock + Threads + Clone + Send + Sync + 'static> System for S {}

/// Tells the threads of a process that something they may wait for has changed. What it is, they look for themselves.
#[derive(Default)]
pub struct Bell {
    rung: Mutex<u64>,
    sound: Condvar,
}

impl Bell {
    fn count(&self) -> MutexGuard<'_, u64> {
        self.rung.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn ring(&self) {
        *self.count() += 1;
        self.sound.notify_all();
    }

    /// Ask this before looking whether there is something to do, and give it to `Threads::wait`.
    pub fn heard(&self) -> u64 {
        *self.count()
    }

    /// For real threads; the simulated ones wait in their own way.
    pub fn wait(&self, heard: u64, at_most: Duration) {
        drop(self.sound.wait_timeout_while(self.count(), at_most, |rung| *rung == heard));
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Drive {
    /// Its own number, if it has one that stays when it is taken out and put back.
    pub number: Option<String>,
    /// A folder on it keeps its number (`Stat::number`) for good.
    pub numbers_folders: bool,
}

/// A file is always opened for reading, and also for writing if `write` is set.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Open {
    pub write: bool,
    pub make: Make,
    /// Cut to nothing on opening. Only with `write`.
    pub empty: bool,
    /// Go through a symbolic link in the last place; without it such a link gives ELOOP. Links on the way are followed.
    pub follow: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Make {
    #[default]
    No,
    IfMissing,
    /// Fails with EEXIST if the name is taken.
    New,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rename {
    /// What stood under the new name loses it.
    Over,
    /// Fails with EEXIST if the new name is taken; EINVAL where the system cannot do it.
    IfFree,
    /// Both exist and change names; EINVAL where the system cannot do it.
    Swap,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    File,
    Folder,
    Link,
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Listed {
    pub name: String,
    pub kind: Kind,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stat {
    pub kind: Kind,
    pub len: u64,
    pub modified: SystemTime,
    /// The time the file was made, where the system knows it.
    pub born: Option<SystemTime>,
    pub device: u64,
    /// The number of the file on its device (inode; Windows' file id, which has 128 bits).
    pub number: u128,
    /// How many names the file has.
    pub names: u64,
    pub writable: bool,
}

/// It says where to look, never what happened: no system can be trusted with more.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Notice {
    /// Something about this path, or directly in it if it is a folder.
    At(std::path::PathBuf),
    /// Notices were lost: look at everything.
    Everywhere,
    /// From now on some changes will not be told, as the system refuses to watch more.
    NotAll,
}

/// Reads an open file to its end.
pub fn read_all<F: Files>(files: &F, file: &F::File) -> Result<Vec<u8>> {
    let mut all = Vec::new();
    let mut piece = [0; 16 * 1024];
    loop {
        match files.read(file, all.len() as u64, &mut piece)? {
            0 => return Ok(all),
            n => all.extend_from_slice(&piece[..n]),
        }
    }
}

/// Writes all the bytes at a place.
pub fn write_all<F: Files>(files: &F, file: &F::File, mut at: u64, mut bytes: &[u8]) -> Result<()> {
    while !bytes.is_empty() {
        match files.write(file, at, bytes)? {
            0 => return Err(ErrorKind::WriteZero.into()),
            n => {
                at += n as u64;
                bytes = &bytes[n..];
            }
        }
    }
    Ok(())
}
