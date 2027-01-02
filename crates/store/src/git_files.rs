//! What the Git library (N10) leaves to its caller: reading and exchanging Git's list of files, its locks, and its store of
//! objects; and the few lines for `.gitignore`. In the graph itself nothing else is written here.
use crate::graph::READ;
use crate::machine::Machine;
use crate::outside::new_id;
use calls::Files;
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{Error, ErrorKind, Read, Result, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// What the system says of a file. Two that are equal: nobody has written it in between.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    pub len: u64,
    pub modified: SystemTime,
    pub is_folder: bool,
    number: u64,
}

fn there<T>(found: Result<T>) -> Result<Option<T>> {
    match found {
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => Ok(None),
        found => found.map(Some),
    }
}

fn number(_of: &Metadata) -> u64 {
    #[cfg(unix)]
    return std::os::unix::fs::MetadataExt::ino(_of);
    #[cfg(not(unix))]
    0
}

/// Of a link: itself, as long as what it leads to is named; Windows says 0. `None`: there is nothing.
pub fn seen(path: &Path) -> Result<Option<Seen>> {
    let Some(of) = there(path.symlink_metadata())? else { return Ok(None) };
    let len = if of.is_symlink() { path.read_link()?.as_os_str().len() as u64 } else { of.len() };
    Ok(Some(Seen { len, modified: of.modified()?, is_folder: of.is_dir(), number: number(&of) }))
}

pub fn read(path: &Path) -> Result<Option<Vec<u8>>> {
    there(fs::read(path))
}

/// Would Git run it?
pub fn is_program(path: &Path) -> Result<bool> {
    let Some(_of) = there(path.metadata())? else { return Ok(false) };
    #[cfg(unix)]
    return Ok(_of.is_file() && std::os::unix::fs::PermissionsExt::mode(&_of.permissions()) & 0o111 != 0);
    #[cfg(not(unix))]
    Ok(_of.is_file())
}

/// From now on all that Git's library writes for this process is on the medium before anything leads to it: else a power cut
/// leaves a branch whose last commit is an empty file, and no Git goes on from there.
pub fn flush_what_git_writes() {
    // SAFETY: it sets one flag of the library, which nobody reads before the first repository is opened.
    unsafe {
        libgit2_sys::init();
        libgit2_sys::git_libgit2_opts(
            libgit2_sys::GIT_OPT_ENABLE_FSYNC_GITDIR as std::ffi::c_int,
            1 as std::ffi::c_int,
        );
    }
}

/// Of Git's list, to work on. It keeps its time: by that the library knows which files may have changed in the same moment.
pub fn copy(from: &Path, to: &Path) -> Result<Option<Vec<u8>>> {
    let Some(at) = seen(from)? else {
        remove(to)?; // of an earlier try
        return Ok(None);
    };
    let bytes = fs::read(from)?;
    let mut file = File::create(to)?;
    file.write_all(&bytes)?;
    file.set_modified(at.modified)?;
    Ok(Some(bytes))
}

pub fn put(path: &Path, bytes: &[u8]) -> Result<()> {
    fs::write(path, bytes)
}

/// What is there is not touched. Of another's lock this says `AlreadyExists`.
pub fn make(path: &Path, text: &str) -> Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()
}

/// Whole or not at all, and lasting.
pub fn exchange(from: &Path, to: &Path) -> Result<()> {
    let system = Machine::default();
    match system.flush(&system.open(from, READ)?) {
        // Windows flushes none that is read-only, as Git's packs are; those its library has flushed (`flush_what_git_writes`)
        Err(e) if e.kind() == ErrorKind::PermissionDenied => {}
        flushed => flushed?,
    }
    fs::rename(from, to)?;
    flush_folder(to.parent().unwrap_or(to))
}

fn flush_folder(folder: &Path) -> Result<()> {
    crate::graph::flush_folder(&Machine::default(), folder)
}

pub fn remove(path: &Path) -> Result<()> {
    there(fs::remove_file(path)).map(drop)
}

/// In one write at the end, so what somebody else adds at the same moment stays too.
pub(crate) fn ignores(graph: &Path, rules: &[&str]) -> Result<()> {
    let path = graph.join(".gitignore");
    if there(path.symlink_metadata())?.is_some_and(|of| !of.is_file()) {
        return Err(Error::new(ErrorKind::InvalidInput, "it is no plain file"));
    }
    let mut file = OpenOptions::new().read(true).append(true).create(true).open(path)?;
    let mut old = vec![];
    file.read_to_end(&mut old)?;
    let end = if old.windows(2).any(|two| two == b"\r\n") { "\r\n" } else { "\n" };
    let mut more = if old.is_empty() || old.ends_with(b"\n") { String::new() } else { end.to_owned() };
    rules.iter().for_each(|rule| more.extend([rule, end]));
    file.write_all(more.as_bytes())?;
    file.sync_all()
}

/// The objects of a repository that stand in a file each, and how much all of them take.
pub struct Objects {
    folder: PathBuf,
    /// By their ids.
    pub loose: Vec<String>,
    pub bytes: u64,
}

impl Objects {
    /// `repository`: where its objects lie, also those of a second work tree.
    pub fn of(repository: &Path) -> Result<Objects> {
        let mut all = Objects { folder: repository.join("objects"), loose: vec![], bytes: 0 };
        for folder in fs::read_dir(&all.folder)? {
            let folder = folder?.path();
            let name = folder.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let is_loose = name.len() == 2 && name.bytes().all(|c| c.is_ascii_hexdigit());
            if !is_loose && name != "pack" {
                continue;
            }
            for file in fs::read_dir(&folder)? {
                let file = file?;
                let Some(of) = there(file.metadata())? else { continue };
                all.bytes += of.len();
                let rest = file.file_name().to_string_lossy().into_owned();
                if is_loose && matches!(rest.len(), 38 | 62) && rest.bytes().all(|c| c.is_ascii_hexdigit()) {
                    all.loose.push(name.clone() + &rest);
                }
            }
        }
        Ok(all)
    }

    /// A folder like that of the objects, with nothing in it: a pack that is made there can be read by itself.
    /// What one that was cut off has left goes first.
    pub fn beside(&self) -> Result<PathBuf> {
        for folder in fs::read_dir(&self.folder)? {
            let folder = folder?;
            if folder.file_name().to_string_lossy().starts_with("tine-") {
                Self::leave(&folder.path());
            }
        }
        let beside = self.folder.join(format!("tine-{}", new_id()));
        fs::create_dir(&beside)?;
        fs::create_dir(beside.join("pack"))?;
        Ok(beside)
    }

    /// The pack in that folder has been read back and holds them all: it takes the place of the single files.
    pub fn are_packed(&self, beside: &Path) -> Result<()> {
        let (from, to) = (beside.join("pack"), self.folder.join("pack"));
        let mut names = fs::read_dir(&from)?.map(|f| f.map(|f| f.file_name())).collect::<Result<Vec<_>>>()?;
        names.sort_by_key(|name| Path::new(name).extension().is_some_and(|e| e == "idx")); // by this Git finds the pack
        fs::create_dir_all(&to)?;
        names.iter().try_for_each(|name| exchange(&from.join(name), &to.join(name)))?;
        for id in &self.loose {
            remove(&self.folder.join(&id[..2]).join(&id[2..]))?;
        }
        Ok(())
    }

    pub fn leave(beside: &Path) {
        let _ = fs::remove_dir_all(beside); // what stays of it, no Git looks at
    }
}
