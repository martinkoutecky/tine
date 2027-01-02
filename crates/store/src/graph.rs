//! The graph's folder on its drive: the names of Tine's own files in it, reading, and the one function that puts a file
//! in the place of another (14, M1, M2, M5, M6).

use crate::drawer::is_same_folder;
use crate::log::is_missing;
use crate::{FilePath, Held, Hindrance, Number, TEMPS, TRASH, Why};
use calls::{Files, Kind, Make, Open, Rename, Stat, System, read_all, write_all};
use std::collections::BTreeSet;
use std::io::{Error, ErrorKind, Result};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, SystemTime};

pub(crate) const READ: Open = Open { write: false, make: Make::No, empty: false, follow: false };
/// Where a graph says which one it is.
pub(crate) const GRAPH_ID: &str = "logseq/tine-graph-id";
/// A file changed so short a time ago may change again without its time showing it.
const TIME_IS_COARSE: Duration = Duration::from_secs(2);
/// After that a system has written out by itself what nobody has flushed. (Linux: after half a minute.)
const IS_WRITTEN_OUT: Duration = Duration::from_secs(120);

pub(crate) struct Graph<S> {
    /// Sees all from the folder that was opened, wherever that is moved.
    pub(crate) inside: S,
    pub(crate) outside: S,
    pub(crate) place: PathBuf,
    /// The drive gives folders lasting numbers.
    numbers_folders: bool,
    /// Begins the names of all of Tine's own files in the graph, so that another device's, which a sync service may
    /// bring here, are not taken for this one's.
    pub(crate) mark: String,
    /// The log this process began under: its half-written files are its own.
    session: u32,
    ways: OnceLock<Ways>,
    /// Folders whose names this process has flushed.
    lasting: Mutex<BTreeSet<PathBuf>>,
}

/// How a file came to hold what it holds, as far as the drive tells without reading it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Stamp {
    pub(crate) len: u64,
    pub(crate) modified: SystemTime,
    pub(crate) number: u64,
    /// The file may have changed since without another stamp.
    pub(crate) young: bool,
}

/// A file as it was at one moment.
pub(crate) struct Seen {
    pub(crate) holds: Held,
    pub(crate) stamp: Option<Stamp>,
    pub(crate) writable: bool,
    /// Written so short a time ago that it may not be on the medium, unless its writer has seen to that.
    pub(crate) is_fresh: bool,
}

impl Seen {
    pub(crate) fn nothing() -> Seen {
        Seen { holds: None, stamp: None, writable: true, is_fresh: false }
    }
}

/// What this drive can do; tried once, in Tine's own folder.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ways {
    pub(crate) swap: bool,
    pub(crate) if_free: bool,
}

/// The system or the drive knows no such call; that is not a failure.
pub(crate) fn is_unknown(e: &Error) -> bool {
    matches!(e.kind(), ErrorKind::Unsupported | ErrorKind::InvalidInput)
        || matches!(e.raw_os_error(), Some(libc::EINVAL | libc::ENOSYS | libc::EOPNOTSUPP))
}

/// By chance (version 4).
pub(crate) fn uuid(a: u64, b: u64) -> String {
    let (c, d) = (a >> 16 & 0xffff, b >> 48 & 0x3fff | 0x8000);
    format!("{:08x}-{c:04x}-4{:03x}-{d:04x}-{:012x}", a >> 32, a & 0xfff, b & 0xffff_ffff_ffff)
}

impl<S: System> Graph<S> {
    /// Its drawer is found by what is held here, and gives it its mark then.
    pub(crate) fn hold(outside: S, place: &Path) -> Result<Graph<S>> {
        let inside = outside.inside(place)?;
        let numbers_folders = inside.drive(Path::new(""))?.numbers_folders;
        let (mark, ways, lasting) = (String::new(), OnceLock::new(), Mutex::default());
        Ok(Graph { inside, outside, place: place.into(), numbers_folders, mark, session: 0, ways, lasting })
    }

    /// Before anything is written into the graph: Tine's own folder in it, the graph's id, and nobody's half files.
    /// Nothing of this has to work: a graph that can't be written to can still be read.
    pub(crate) fn settle(&mut self, session: u32, parts: &[PathBuf], known_id: Option<String>) {
        self.session = session;
        // Not flushed here: opening does not wait for the drive (`are_lasting`).
        for folder in [Path::new("logseq"), Path::new(TEMPS)] {
            drop(self.inside.make_folder(folder));
        }
        parts.iter().for_each(|part| drop(self.inside.remove(part)));
        drop(self.give_id(known_id));
    }

    /// The graph has no mark of its own (chapter 12) and is to get one. Not under Git, by which others' graphs would get it too.
    pub(crate) fn may_get_id(&self) -> Result<bool> {
        let is_free = self.kind(Path::new(".git"))?.is_none() && self.kind(Path::new(GRAPH_ID))?.is_none();
        Ok(is_free && !self.is_in_a_repository())
    }

    /// A folder above it is under Git. Where Git itself is told not to look (`GIT_CEILING_DIRECTORIES`), this doesn't either.
    fn is_in_a_repository(&self) -> bool {
        let ends = std::env::var_os("GIT_CEILING_DIRECTORIES").unwrap_or_default();
        let ends: Vec<_> = std::env::split_paths(&ends).filter(|end| end.is_absolute()).collect();
        let above = self.place.ancestors().skip(1).take_while(|above| !ends.iter().any(|end| end == above));
        above.into_iter().any(|above| self.outside.stat(&above.join(".git")).is_ok())
    }

    /// `known`: as its drawer knows it. With another it would be taken for another graph (18, N1).
    fn give_id(&self, known: Option<String>) -> Result<()> {
        let Some(id) = known.filter(|_| self.may_get_id().unwrap_or(false)) else { return Ok(()) };
        // Whole or not at all: half an id would make it another graph later.
        let part = Path::new(TEMPS).join(format!("{}-id.part", self.mark));
        let how = Open { write: true, make: Make::IfMissing, empty: true, follow: false };
        let file = self.inside.open(&part, how)?;
        write_all(&self.inside, &file, 0, format!("{id}\n").as_bytes())?;
        self.inside.flush(&file)?;
        match rename_if_free(&self.inside, &part, Path::new(GRAPH_ID)) {
            // Another program was faster, an older Tine perhaps: its id is the graph's.
            Err(e) if e.kind() == ErrorKind::AlreadyExists => self.inside.remove(&part),
            result => result, // its name is flushed with the folder
        }
    }

    /// Flushes the names of the folders that nearly every save needs, before the first one does: also the graph's id.
    /// What fails here is done again by the save.
    pub(crate) fn are_lasting(&self) {
        let listed = self.inside.list(Path::new("")).unwrap_or_default();
        let folders = listed.into_iter().filter(|l| l.kind == Kind::Folder).map(|l| PathBuf::from(l.name)).collect();
        for (above, folders) in [("", folders), ("logseq", vec![PathBuf::from(TEMPS)])] {
            let are_there = folders.iter().all(|folder| matches!(self.kind(folder), Ok(Some(Kind::Folder))));
            if are_there && self.flush_folder(Path::new(above)).is_ok() {
                self.lasting.lock().unwrap_or_else(PoisonError::into_inner).extend(folders);
            }
        }
    }

    /// M2: does the way to the graph still lead to the folder that is held? Asked before each change. An error of another kind
    /// than `FolderGone` says nothing about it.
    pub(crate) fn is_there(&self) -> std::result::Result<(), Why> {
        let here = Path::new("");
        // Through a link, as at opening.
        let at_the_place = self.outside.inside(&self.place).and_then(|there| Ok((there.stat(here)?, there)));
        let (stat, there) = match at_the_place {
            Err(e) if is_missing(&e) => return Err(Hindrance::FolderGone.into()),
            there => there?,
        };
        // If the place can be asked and what is held can't, the drive was taken out and is there again: only opening helps.
        let is_same = self.inside.stat(here).is_ok_and(|held| {
            // Some drives give a folder another number each time.
            is_same_folder(&stat, &held) || !self.numbers_folders && has_same_id(&there, &self.inside)
        });
        if is_same { Ok(()) } else { Err(Hindrance::FolderGone.into()) }
    }

    // ---- Names

    pub(crate) fn temp(&self, n: Number) -> PathBuf {
        Path::new(TEMPS).join(format!("{}-{n}", self.mark))
    }

    pub(crate) fn part(&self, n: Number) -> PathBuf {
        Path::new(TEMPS).join(format!("{}-{n}.{}.part", self.mark, self.session))
    }

    /// The same in a folder on another drive, hidden there; without a number, how all of this device's begin.
    pub(crate) fn part_elsewhere(&self, n: Option<Number>) -> String {
        let end = n.map(|n| format!("{n}.{}.part", self.session));
        format!(".tine-next-{}-{}", self.mark, end.unwrap_or_default())
    }

    pub(crate) fn trash(&self, n: Number, path: &FilePath) -> PathBuf {
        Path::new(TRASH).join(crate::trash::name_for(&self.mark, n, path))
    }

    /// The highest log number in the names of this device's files in the trash. A trash closed to us tells none, and keeps
    /// nobody from his pages: the log and the drawer have their numbers too.
    pub(crate) fn highest_in_trash(&self) -> Result<u32> {
        let listed = match self.inside.list(Path::new(TRASH)) {
            Err(e) if is_missing(&e) || e.kind() == ErrorKind::PermissionDenied => vec![],
            listed => listed?,
        };
        let ours = listed.iter().filter(|l| l.name.starts_with(&format!("{}-", self.mark)));
        Ok(ours.filter_map(|l| crate::trash::number_of(&l.name)).map(|n| n.log).max().unwrap_or(0))
    }

    /// This device's files in the folder for temporary ones: those under a number, and what is only a part.
    pub(crate) fn temps(&self) -> Result<(Vec<Number>, Vec<PathBuf>)> {
        let (mut numbers, mut parts) = (vec![], vec![]);
        let listed = match self.inside.list(Path::new(TEMPS)) {
            Err(e) if is_missing(&e) => vec![],
            listed => listed?,
        };
        for listed in listed {
            let Some(rest) = listed.name.strip_prefix(&self.mark).and_then(|r| r.strip_prefix('-')) else { continue };
            match Number::from_name(rest) {
                Some(n) => numbers.push(n),
                None => parts.push(Path::new(TEMPS).join(&listed.name)),
            }
        }
        numbers.sort_unstable();
        Ok((numbers, parts))
    }

    // ---- Reading

    pub(crate) fn stamp(&self, stat: &Stat) -> Stamp {
        let young = self.is_younger(stat, TIME_IS_COARSE);
        Stamp { len: stat.len, modified: stat.modified, number: stat.number, young }
    }

    fn is_younger(&self, stat: &Stat, than: Duration) -> bool {
        self.inside.now().duration_since(stat.modified).map_or(true, |age| age < than)
    }

    /// Reads a file whole. `Ok(None)`: it changed while it was read, so what was read may never have stood there (D12).
    pub(crate) fn read(&self, path: &Path) -> Result<Option<Seen>> {
        let file = match self.inside.open(path, READ) {
            Err(e) if is_missing(&e) => {
                return Ok(Some(Seen::nothing()));
            }
            Err(e) if self.may_change(path).is_ok() => return Err(e),
            Err(_) => self.open_linked(path)?,
            Ok(file) => file,
        };
        let before = self.inside.stat_file(&file)?;
        if before.kind != Kind::File {
            return Err(ErrorKind::IsADirectory.into());
        }
        let bytes = read_all(&self.inside, &file)?;
        let after = self.inside.stat_file(&file)?;
        if (before.len, before.modified) != (after.len, after.modified) || bytes.len() as u64 != after.len {
            return Ok(None);
        }
        let (stamp, is_fresh) = (Some(self.stamp(&after)), self.is_younger(&after, IS_WRITTEN_OUT));
        Ok(Some(Seen { holds: Some(bytes.into()), stamp, writable: after.writable, is_fresh }))
    }

    /// The settings and the looks may be links (M2), also out of the graph, as people keep such files together elsewhere. They
    /// are read through it, and that is all.
    pub(crate) fn may_change(&self, path: &Path) -> Result<()> {
        let is_link = is_read_through_a_link(path) && self.kind(path)? == Some(Kind::Link);
        if is_link { Err(Error::from_raw_os_error(libc::ELOOP)) } else { Ok(()) }
    }

    /// One that leads nowhere is not as if there were no file: nobody knows what the settings say.
    fn open_linked(&self, path: &Path) -> Result<S::File> {
        let how = Open { follow: true, ..READ };
        let file = self.inside.open(path, how).or_else(|_| self.outside.open(&self.place.join(path), how));
        file.map_err(|e| if is_missing(&e) { Error::other(format!("a link that leads nowhere: {e}")) } else { e })
    }

    /// Whether two paths that are spelled nearly alike lead to one file; and then, which of them the folder lists. Asked
    /// this way, as the numbers of files are not lasting on every drive.
    pub(crate) fn one_file(&self, a: &str, b: &str) -> Result<Option<[bool; 2]>> {
        let stat = |path: &str| match self.inside.stat(Path::new(path)) {
            Ok(stat) => Ok(Some((stat.kind, stat.len, stat.modified))),
            Err(e) if is_missing(&e) => Ok(None),
            Err(e) => Err(e),
        };
        let stats = (stat(a)?, stat(b)?);
        if stats.0.is_none() || stats.0 != stats.1 {
            return Ok(None);
        }
        // The first name in which they differ decides.
        let mut folder = PathBuf::new();
        for names in a.split('/').zip(b.split('/')) {
            if names.0 != names.1 {
                let listed = self.inside.list(&folder)?;
                let is_listed = [names.0, names.1].map(|name| listed.iter().any(|one| one.name == name));
                return Ok(Some(is_listed).filter(|both| *both != [true, true]));
            }
            folder.push(names.0);
        }
        Ok(None)
    }

    /// `None`: there is nothing.
    pub(crate) fn kind(&self, path: &Path) -> Result<Option<Kind>> {
        match self.inside.stat(path) {
            Ok(stat) => Ok(Some(stat.kind)),
            Err(e) if is_missing(&e) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Reads a file whole, now. For files another program may still write into, the next look is what counts.
    pub(crate) fn read_now(&self, path: &Path) -> Result<Held> {
        match self.inside.open(path, READ) {
            Ok(file) => Ok(Some(read_all(&self.inside, &file)?.into())),
            Err(e) if is_missing(&e) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Nothing about the file says that it changed since it had this stamp. `Err`: it can't be asked.
    pub(crate) fn is_unchanged(&self, path: &Path, stamp: &Option<Stamp>) -> Result<Option<bool>> {
        match (self.inside.stat(path), stamp) {
            (Err(e), None) if is_missing(&e) => Ok(Some(true)),
            (Err(e), Some(_)) if is_missing(&e) => Ok(None),
            (Err(e), _) => Err(e),
            (Ok(stat), Some(old)) if !old.young && self.stamp(&stat) == *old => Ok(Some(stat.writable)),
            (Ok(_), _) => Ok(None),
        }
    }

    // ---- Changing

    pub(crate) fn flush_folder(&self, folder: &Path) -> Result<()> {
        flush_folder(&self.inside, folder)
    }

    /// What another program has written is on the medium too.
    pub(crate) fn flush_file(&self, path: &Path) -> Result<()> {
        match self.inside.open(path, READ).and_then(|file| self.inside.flush(&file)) {
            Err(e) if is_missing(&e) || is_unknown(&e) => Ok(()),
            result => result,
        }
    }

    /// The folder in which the file lies, made if it is missing, with those above it. That one is there does not say that
    /// it is on the medium: whoever made it may have died before the flush, or was told that it failed.
    pub(crate) fn make_folder_of(&self, path: &Path) -> Result<()> {
        let mut to_do = vec![];
        for folder in path.ancestors().skip(1).filter(|f| !f.as_os_str().is_empty()) {
            let is_there = self.kind(folder)?.is_some();
            if is_there && self.lasting.lock().unwrap_or_else(PoisonError::into_inner).contains(folder) {
                break;
            }
            to_do.push((folder, is_there));
        }
        for (folder, is_there) in to_do.into_iter().rev() {
            match if is_there { Ok(()) } else { self.inside.make_folder(folder) } {
                Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(e),
                _ => self.flush_folder(folder.parent().unwrap_or(Path::new("")))?,
            }
            self.lasting.lock().unwrap_or_else(PoisonError::into_inner).insert(folder.into());
        }
        Ok(())
    }

    /// D3: the text under its number, whole and flushed, with the permissions of the file it is to replace. Its name is
    /// on the medium once the folder is flushed.
    pub(crate) fn prepare(&self, n: Number, text: &[u8], like: &Path) -> Result<()> {
        let part = self.part(n);
        // A flush that failed is never repeated on the same file (M5): each try makes a new one.
        match self.inside.remove(&part) {
            Err(e) if !is_missing(&e) => return Err(e),
            _ => {}
        }
        let file = self.inside.open(&part, Open { write: true, make: Make::New, empty: false, follow: false })?;
        write_all(&self.inside, &file, 0, text)?;
        match self.inside.open(like, READ) {
            Ok(old) => self.inside.copy_permissions(&old, &file)?,
            Err(e) if is_missing(&e) => {}
            Err(e) => return Err(e),
        }
        self.inside.flush(&file)?;
        drop(file);
        self.inside.rename(&part, &self.temp(n), Rename::Over)
    }

    /// Tries both renames, before the first file is saved. If that fails for any other reason than that the drive does not
    /// know them, saving would have failed too; it is tried again with the next file.
    pub(crate) fn ways(&self) -> Result<Ways> {
        if let Some(ways) = self.ways.get() {
            return Ok(*ways);
        }
        let [a, b] = ["a", "b"].map(|x| Path::new(TEMPS).join(format!("{}-try-{x}.part", self.mark)));
        self.make_folder_of(&a)?;
        for path in [&a, &b] {
            let how = Open { write: true, make: Make::IfMissing, empty: true, follow: false };
            write_all(&self.inside, &self.inside.open(path, how)?, 0, path.as_os_str().as_encoded_bytes())?;
        }
        let swap = is_known(self.inside.rename(&a, &b, Rename::Swap))?
            && self.read_now(&a)?.as_deref() == Some(b.as_os_str().as_encoded_bytes());
        self.inside.remove(&b)?;
        let if_free = is_known(self.inside.rename(&a, &b, Rename::IfFree))?;
        self.inside.remove(if if_free { &b } else { &a })?;
        Ok(*self.ways.get_or_init(|| Ways { swap, if_free }))
    }
}

/// M5: names in a folder reach the medium. Some systems have no such thing and say so in many ways.
pub(crate) fn flush_folder(files: &impl Files, folder: &Path) -> Result<()> {
    match files.flush_folder(folder) {
        Err(e) if is_unknown(&e) || matches!(e.raw_os_error(), Some(libc::EACCES | libc::EBADF | libc::EISDIR)) => {
            Ok(())
        }
        result => result,
    }
}

pub(crate) fn rename_if_free(files: &impl Files, from: &Path, to: &Path) -> Result<()> {
    match files.rename(from, to, Rename::IfFree) {
        // This drive knows no such rename: a gap remains between a look and the other one (M1).
        Err(e) if is_unknown(&e) => match files.stat(to) {
            Err(e) if is_missing(&e) => files.rename(from, to, Rename::Over),
            there => Err(there.map_or_else(|e| e, |_| ErrorKind::AlreadyExists.into())),
        },
        result => result,
    }
}

pub(crate) fn is_read_through_a_link(path: &Path) -> bool {
    ["logseq/config.edn", "logseq/custom.css"].iter().any(|file| path == Path::new(file))
}

fn is_known(result: Result<()>) -> Result<bool> {
    match result {
        Ok(()) => Ok(true),
        Err(e) if is_unknown(&e) => Ok(false),
        Err(e) => Err(e),
    }
}

/// Also if neither has one.
fn has_same_id<S: Files>(a: &S, b: &S) -> bool {
    let id = |files| id_of(files, Path::new("")).ok();
    id(a).is_some_and(|of_a| id(b) == Some(of_a))
}

pub(crate) fn id_of<S: Files>(files: &S, graph: &Path) -> Result<Option<Vec<u8>>> {
    match files.open(&graph.join(GRAPH_ID), READ) {
        Ok(file) => read_all(files, &file).map(Some),
        Err(e) if is_missing(&e) => Ok(None),
        Err(e) => Err(e),
    }
}
