//! What `doors` may do with files outside of any graph, so that it needs no way to the file system of its own.

pub use crate::Hindrance;
use crate::backup::{Shelf, shelf_of, shelves};
pub use crate::drawer::Own;
/// Beside Git's own folder; of the graph only what is asked for by its authority.
pub mod git_files {
    pub use crate::git_files::{
        Objects, Seen, copy, exchange, flush_what_git_writes, is_program, make, put, read, remove, seen,
    };
}
use crate::drawer::{self, Drawer};
pub use crate::guide::{newest_guide, ready_guide};
use crate::log::is_missing;
use crate::machine::Machine;
use crate::{Part, Shelved, Why};
use calls::{Clock, Files, Kind, Make, Open, Rename, System, read_all, write_all};
use std::io::{Error, ErrorKind, Result};
use std::path::{Path, PathBuf};

/// What the present or last holder of this graph's lock wrote with `Store::set_address` (N2). Changes nothing. `None` if
/// this graph was never opened here, or nobody has said where he is.
pub fn address(graph: &Path, drawers: &Path) -> Option<String> {
    Drawer::address_in(&Machine::default(), graph, drawers)
}

/// A graph that was opened here.
pub struct Place {
    /// The name of its drawer: by this it is known, wherever it lies.
    pub drawer: String,
    /// Where it lay then.
    pub folder: PathBuf,
    /// Whether it still does, or why nobody can tell.
    pub is_there: Result<bool>,
    /// What the present or last holder of its lock has said (`address`).
    pub address: Option<String>,
}

/// All of them. Changes nothing, and reads nothing in them but their ids.
pub fn graphs(drawers: &Path) -> Result<Vec<Place>> {
    let system = Machine::default();
    let place = |(drawer, folder, is_there): (String, PathBuf, Result<bool>)| {
        let address = Drawer::said_by(&system, &drawers.join(&drawer));
        Place { drawer, folder, is_there, address }
    };
    Ok(drawer::places(&system, drawers)?.into_iter().map(place).collect())
}

/// Whether somebody has the graph of this drawer open, also if he can't be spoken to. Only to be asked when it matters: for a moment
/// it takes the lock itself. `false` too where nothing can be locked.
pub fn is_held(drawers: &Path, drawer: &str) -> bool {
    drawer::while_closed(&Machine::default(), drawers, drawer, || Ok(())).is_err_and(|why| why.kind == Hindrance::Busy)
}

/// By what this graph is known here (`Place`), if it was ever opened.
pub fn drawer_of(graph: &Path, drawers: &Path) -> Option<String> {
    let folder = Drawer::folder_in(&Machine::default(), graph, drawers)?;
    folder.file_name().map(|name| name.to_string_lossy().into_owned())
}

/// The user says that the graph of this drawer lies here now. `false`: it can't be the one.
pub fn has_moved(drawers: &Path, drawer: &str, graph: &Path) -> Result<bool> {
    drawer::has_moved(&Machine::default(), drawers, drawer, graph)
}

/// What is in a new graph: names of files as those that Logseq makes today.
pub(crate) const CONFIG: &str = "{:file/name-format :triple-lowbar}\n";

const IN_A_GRAPH: [&str; 4] = ["logseq", "pages", "journals", "assets"];

/// Makes a graph with nothing in it. It gets its name when it is whole. `AlreadyExists` if there is something of that name.
pub fn new_graph(folder: &Path) -> Result<()> {
    let system = Machine::default();
    let above = folder.parent().ok_or(ErrorKind::InvalidInput)?;
    let part = above.join(format!(".{}.part", new_id()));
    system.make_folder(&part)?;
    let made = fill_new(&system, &part).and_then(|()| system.rename(&part, folder, Rename::IfFree));
    if made.is_err() {
        // what isn't there needs no taking away, and nothing else is in it
        let _ = system.remove(&part.join("logseq/config.edn"));
        IN_A_GRAPH.iter().for_each(|name| drop(system.remove_folder(&part.join(name))));
        let _ = system.remove_folder(&part);
    }
    made.and_then(|()| system.flush_folder(above))
}

fn fill_new(system: &Machine, part: &Path) -> Result<()> {
    let inside = system.inside(part)?;
    for name in IN_A_GRAPH {
        inside.make_folder(Path::new(name))?;
    }
    exchange(&inside, Path::new("logseq/config.edn"), "part", CONFIG.as_bytes(), true)?;
    inside.flush_folder(Path::new("logseq"))?;
    inside.flush_folder(Path::new(""))
}

/// An id that no other block or graph has.
pub fn new_id() -> String {
    let system = Machine::default();
    crate::graph::uuid(system.random(), system.random())
}

impl Own {
    /// Something small of this device's in the drawer of the open graph: how its windows are arranged.
    /// The file is exchanged whole.
    pub fn remember(&self, name: &str, bytes: &[u8]) -> Result<()> {
        self.write(name, bytes, true)
    }

    /// A diagnostic sample may disappear on a power cut. No flush beside the graph's log.
    pub fn remember_sample(&self, name: &str, bytes: &[u8]) -> Result<()> {
        self.write(name, bytes, false)
    }

    fn write(&self, name: &str, bytes: &[u8], durable: bool) -> Result<()> {
        if name.is_empty() || Path::new(name).file_name() != Some(name.as_ref()) {
            return Err(ErrorKind::InvalidInput.into());
        }
        let file = format!("{name}.remembered");
        let write = |folder: &Path| exchange(&Machine::default(), &folder.join(file), "part", bytes, durable);
        self.while_held(write).unwrap_or(Err(ErrorKind::NotFound.into()))
    }

    /// What was last given to `remember` under this name.
    pub fn remembered(&self, name: &str) -> Option<Vec<u8>> {
        let (system, how) = (Machine::default(), Open { write: false, make: Make::No, empty: false, follow: false });
        let read = |folder: &Path| {
            let file = system.open(&folder.join(format!("{name}.remembered")), how).ok()?;
            read_all(&system, &file).ok()
        };
        self.while_held(read).flatten()
    }

    /// Where the backups of the graph lie, to show it to the user. The folder is made with the first one.
    pub fn backups(&self) -> PathBuf {
        Drawer::<Machine>::backups_of(&self.folder)
    }
}

#[cfg(unix)]
const HINDERING: [i32; 9] = {
    use libc::{EACCES, EAGAIN, EBUSY, EDQUOT, EFBIG, ENOSPC, EPERM, EROFS, ETXTBSY};
    [ENOSPC, EDQUOT, EFBIG, EACCES, EPERM, EROFS, EBUSY, ETXTBSY, EAGAIN]
};
#[cfg(windows)]
const HINDERING: [i32; 9] = {
    use windows_sys::Win32::Foundation::*;
    let full = (ERROR_DISK_FULL, ERROR_HANDLE_DISK_FULL, ERROR_DISK_QUOTA_EXCEEDED, ERROR_FILE_TOO_LARGE);
    let denied = (ERROR_ACCESS_DENIED, ERROR_WRITE_PROTECT);
    let busy = (ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION, ERROR_BUSY);
    let of_the_disk = [full.0 as i32, full.1 as i32, full.2 as i32, full.3 as i32];
    let [a, b, c, d] = of_the_disk;
    [a, b, c, d, denied.0 as i32, denied.1 as i32, busy.0 as i32, busy.1 as i32, busy.2 as i32]
};

/// Unsaved carries only Why::detail. Accept an exact system error, and let Why classify it as usual.
pub fn hindrance(detail: &str) -> Option<Hindrance> {
    if let Some(ours) =
        [Hindrance::FolderGone, Hindrance::NotCopied].into_iter().find(|k| Why::from(*k).detail == detail)
    {
        return Some(ours);
    }
    HINDERING
        .into_iter()
        .map(|code| Why::from(Error::from_raw_os_error(code)))
        .find(|why| why.detail == detail)
        .map(|why| why.kind)
}

pub(crate) fn exchange(system: &Machine, path: &Path, part: &str, bytes: &[u8], durable: bool) -> Result<()> {
    let part = path.with_added_extension(part);
    let file = system.open(&part, Open { write: true, make: Make::IfMissing, empty: true, follow: false })?;
    write_all(system, &file, 0, bytes)?;
    if durable {
        system.flush(&file)?;
    }
    system.rename(&part, path, Rename::Over)
}

const SETTINGS: &str = "settings.jsonl";

/// Where the settings of this device stand, which hold for all graphs.
pub fn device_settings_file(drawers: &Path) -> PathBuf {
    drawers.join(SETTINGS)
}

/// `None`: there is no such file, so nothing was ever set.
pub fn device_settings(drawers: &Path) -> Result<Option<Vec<u8>>> {
    device_file(drawers, SETTINGS)
}

/// As `set_device_file`.
pub fn set_device_settings(drawers: &Path, bytes: &[u8]) -> Result<()> {
    set_device_file(drawers, SETTINGS, bytes)
}

/// A file beside those settings, of this name; `None`: it isn't there.
pub fn device_file(drawers: &Path, name: &str) -> Result<Option<Vec<u8>>> {
    let system = Machine::default();
    let path = drawers.join(name);
    match system.open(&path, Open { write: false, make: Make::No, empty: false, follow: true }) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        file => read_all(&system, &file?).map(Some),
    }
}

/// The file is exchanged whole. Another Tine, on another graph, may do the same at this moment: each has a part of its own.
pub fn set_device_file(drawers: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    let system = Machine::default();
    crate::drawer::make_folder(&system, drawers)?;
    exchange(&system, &drawers.join(name), &format!("{}.part", std::process::id()), bytes, true)
}

/// The backups of all graphs, also of those that have moved or are gone (chapter 12). They are put back into the graph that is
/// open by `Store::read_backup`.
pub fn all_backups(drawers: &Path) -> Result<Vec<Shelved>> {
    shelved(&Machine::default(), drawers)
}

pub(crate) fn shelved<S: System>(system: &S, drawers: &Path) -> Result<Vec<Shelved>> {
    let shelves = shelves(drawers);
    let listed = match system.list(&shelves) {
        Err(e) if is_missing(&e) => return Ok(vec![]),
        listed => listed?,
    };
    let places = drawer::places(system, drawers)?;
    let mut all: Vec<Shelved> = vec![];
    for name in listed.into_iter().filter(|l| l.kind == Kind::Folder).map(|l| l.name) {
        let place = places.iter().find(|(drawer, ..)| *drawer == name);
        let backups = Shelf { system, folder: &shelves.join(&name), may_go_on: &|| Ok(()) }.list();
        let (graph, is_there) =
            place.map_or((None, false), |(_, graph, is_there)| (Some(graph.clone()), matches!(is_there, Ok(true))));
        all.push(Shelved { drawer: name, graph, is_there, backups });
    }
    all.retain(|one| one.backups.as_ref().map_or(true, |backups| !backups.is_empty()));
    all.sort_by(|a, b| (&a.graph, &a.drawer).cmp(&(&b.graph, &b.drawer)));
    Ok(all)
}

/// Only because the user said so, who has taken that graph off his list. `Busy` if it is open. `drawer`: as `all_backups` says.
pub fn remove_backups(drawers: &Path, drawer: &str) -> std::result::Result<(), Why> {
    clear_shelf(&Machine::default(), drawers, drawer)
}

pub(crate) fn clear_shelf<S: System>(system: &S, drawers: &Path, drawer: &str) -> std::result::Result<(), Why> {
    let folder = shelf_of(system, &shelves(drawers), drawer)?;
    let shelf = Shelf { system, folder: &folder, may_go_on: &|| Ok(()) };
    drawer::while_closed(system, drawers, drawer, || shelf.clear())
}

/// The folder outside the graph to which its `assets` leads, if it is such a link. The user is asked about it once;
/// `Store::add` wants it back then.
pub fn attachments(graph: &Path) -> Result<Option<PathBuf>> {
    let folder = match std::fs::canonicalize(graph.join("assets")) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        folder => folder?,
    };
    Ok((!folder.starts_with(std::fs::canonicalize(graph)?)).then_some(folder))
}

/// Where a file of the graph lies, by its way from there; `None`: no such way is one of the graph's.
pub fn file_in(graph: &Path, file: &str) -> Option<PathBuf> {
    crate::FilePath::new(file).map(|file| graph.join(file.as_str()))
}

/// A file that the user has pasted or dropped, to be read for `Store::add`. It is only read.
pub fn file(path: &Path) -> Result<Box<dyn std::io::Read + Send>> {
    Ok(Box::new(std::fs::File::open(path)?))
}

/// A part of a file outside the graph, opened read-only and read directly from `from` (at most `len`, capped at 64 MB).
/// Follows links, refuses directories and non-regular files, and returns the file's size and modification time.
pub fn part(path: &Path, from: u64, len: u64) -> Result<Part> {
    part_in(&Machine::default(), path, from, len)
}

fn part_in<S: System>(system: &S, path: &Path, from: u64, len: u64) -> Result<Part> {
    const MOST: u64 = 64 << 20;
    let file = system.open(path, Open { write: false, make: Make::No, empty: false, follow: true })?;
    let stat = system.stat_file(&file)?;
    if stat.kind != Kind::File {
        return Err(ErrorKind::IsADirectory.into());
    }
    let mut bytes = vec![0; stat.len.saturating_sub(from).min(len).min(MOST) as usize];
    let mut there = 0;
    while there < bytes.len() {
        match system.read(&file, from + there as u64, &mut bytes[there..])? {
            0 => break,
            n => there += n,
        }
    }
    bytes.truncate(there);
    Ok(Part { bytes, size: stat.len, time: stat.modified })
}

/// A folder for sockets that only this account can enter, made if it is missing. The system allows a socket's path only
/// some hundred bytes: hence rather the short one it has made for such things. macOS has that too, but clears it of what nobody has
/// touched for days, while a window may stay open for weeks: so there only where the home's own way is too long.
/// `ours`: the program's own name for the system; other programs, an older Tine too, have theirs beside it.
pub fn socket_folder(ours: &str, drawers: &Path) -> Result<PathBuf> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").filter(|folder| !folder.is_empty());
    let mut folder = runtime.map_or_else(|| drawers.join("run"), |runtime| Path::new(&runtime).join(ours));
    /// Of the 103 bytes that macOS takes, without the longest of our names.
    const MOST: usize = 103 - "/ffffffff-ffffffffffffffff".len();
    if cfg!(target_os = "macos") && folder.as_os_str().len() > MOST {
        // not the program's bare name: by that the system itself makes a folder there, which others may read
        folder = std::env::temp_dir().join(format!("{ours}-run"));
    }
    private_folder(&Machine::default(), &folder)?;
    Ok(folder)
}

fn private_folder(system: &Machine, folder: &Path) -> Result<()> {
    // Not flushed: what is in it lives no longer than its process.
    crate::drawer::make_unflushed(system, folder)?;
    let stat = system.stat(folder)?;
    // Somebody else may have put something under this name.
    if stat.kind != Kind::Folder || !system.is_ours_alone(folder)? {
        return Err(Error::new(ErrorKind::PermissionDenied, format!("{} is open to others", folder.display())));
    }
    Ok(())
}

/// Of a process that ends, or was found dead. Refuses whatever is no socket.
pub fn remove_socket(socket: &Path) -> Result<()> {
    let system = Machine::default();
    if system.stat(socket)?.kind != Kind::Other {
        return Err(ErrorKind::InvalidInput.into());
    }
    system.remove(socket)
}

/// A page that the web view has written, on its way out of `socket_folder`. Refuses whatever has another name.
pub fn remove_printed(file: &Path) -> Result<()> {
    let name = file.file_name().and_then(|name| name.to_str()).unwrap_or_default();
    if !name.starts_with("print-") || !name.ends_with(".pdf") {
        return Err(ErrorKind::InvalidInput.into());
    }
    Machine::default().remove(file)
}

/// This thread and those it starts wait behind the others for the processor: for long work that nobody's keys may feel.
pub fn steps_back() {
    crate::machine::step_back();
}

/// Is `here`, which was opened as `parent`, that folder still, and in no known graph, its attachments or Tine's own drawers?
fn is_outside(system: &Machine, here: &Machine, parent: &Path, drawers: &Path) -> Result<()> {
    let refused = || Err(ErrorKind::PermissionDenied.into());
    let (held, now) = (here.stat(Path::new(""))?, system.stat(parent)?);
    if !drawer::is_same_folder(&held, &now) || std::fs::canonicalize(parent)? != parent {
        return refused();
    }
    match std::fs::canonicalize(drawers) {
        Ok(drawers) if parent.starts_with(&drawers) => return refused(),
        Err(e) if !is_missing(&e) => return Err(e),
        _ => {}
    }
    // An open graph may have moved since its last entry in the table.
    for ancestor in parent.ancestors() {
        if ancestor.join(crate::graph::GRAPH_ID).try_exists()? {
            return refused();
        }
    }
    for (_, graph, _) in drawer::places(system, drawers)? {
        for root in [&graph, &graph.join("assets")] {
            match std::fs::canonicalize(root) {
                Ok(root) if parent.starts_with(&root) => return refused(),
                Err(e) if !is_missing(&e) => return Err(e),
                _ => {}
            }
        }
    }
    Ok(())
}

pub use crate::site::NoSite;
/// One that is being written. Dropped before `finish`, it leaves nothing.
pub struct Site(crate::site::Site<Machine>);

impl Site {
    /// `way`: from the top of the site, with slashes; each once.
    pub fn put(&mut self, way: &str, from: &mut dyn std::io::Read) -> Result<()> {
        self.0.put(way, from)
    }

    /// What takes the longest of `finish`, so that whoever has to look at something last does it between the two.
    pub fn flush(&self) -> Result<()> {
        self.0.flush()
    }

    /// It takes the place of the old one, whole.
    pub fn finish(self) -> std::result::Result<(), NoSite> {
        self.0.finish()
    }
}

/// A website in the folder `name` of `parent`, which the user has chosen; not in `graph`, whether it was opened here or not.
pub fn site(drawers: &Path, graph: &Path, parent: &Path, name: &str) -> std::result::Result<Site, NoSite> {
    if !parent.is_absolute() {
        return Err(std::io::Error::from(ErrorKind::NotFound).into()); // what it is seen from, nobody has said
    }
    let system = Machine::default();
    let parent = std::fs::canonicalize(parent)?;
    let here = system.inside(&parent)?;
    let graph = std::fs::canonicalize(graph)?;
    if parent.starts_with(&graph) || graph.starts_with(parent.join(name)) {
        return Err(NoSite::InAGraph);
    }
    match is_outside(&system, &here, &parent, drawers) {
        Err(e) if e.kind() == ErrorKind::PermissionDenied && e.raw_os_error().is_none() => Err(NoSite::InAGraph),
        outside => outside.map_err(NoSite::from).and_then(|()| crate::site::Site::begin(here, name)).map(Site),
    }
}

/// What stands in the site of this folder by now, one way for each file; nothing if there is none.
pub fn ways_of_site(folder: &Path) -> std::collections::BTreeSet<String> {
    crate::site::listed(&Machine::default(), folder).ok().flatten().unwrap_or_default()
}

/// What a query has found, as a website in the graph's folder for those.
pub fn site_of_query(graph: &Path, name: &str) -> std::result::Result<Site, NoSite> {
    crate::site::in_graph(&Machine::default(), graph, name).map(Site)
}

/// Save a stream at the place chosen by the user. Nothing is written through a link or
/// into a known graph, its external attachments or Tine's own drawers. Hold the parent
/// open throughout, so changing a link on the way cannot redirect a write.
pub fn save_as(drawers: &Path, path: &Path, mut from: impl std::io::Read) -> Result<()> {
    let name = Path::new(path.file_name().ok_or(ErrorKind::InvalidInput)?);
    let system = Machine::default();
    let parent = std::fs::canonicalize(path.parent().ok_or(ErrorKind::InvalidInput)?)?;
    let here = system.inside(&parent)?;
    let check = || is_outside(&system, &here, &parent, drawers);
    check()?;
    let how = match here.stat(name) {
        Ok(stat) if stat.kind == Kind::File && stat.names == 1 => Rename::Over,
        Ok(_) => return Err(ErrorKind::PermissionDenied.into()),
        Err(e) if is_missing(&e) => Rename::IfFree,
        Err(e) => return Err(e),
    };
    let part = PathBuf::from(format!(".{}.part", new_id()));
    let mut file = here.open(&part, Open { write: true, make: Make::New, empty: false, follow: false })?;
    let result = std::io::copy(&mut from, &mut file).and_then(|_| {
        check()?;
        here.rename(&part, name, how)
    });
    if result.is_err() {
        let _ = here.remove(&part);
    }
    result
}

/// The processes that this one has started and that still live: the web views' own among them.
#[cfg(target_os = "linux")]
#[must_use]
pub fn children() -> Vec<u32> {
    let Ok(threads) = std::fs::read_dir("/proc/self/task") else { return vec![] };
    let of = |thread: std::fs::DirEntry| std::fs::read_to_string(thread.path().join("children")).unwrap_or_default();
    let all: Vec<String> = threads.flatten().map(of).collect();
    all.iter().flat_map(|some| some.split_whitespace()).filter_map(|number| number.parse().ok()).collect()
}

/// How many bytes a process holds for itself alone. `None`: it has gone.
#[cfg(target_os = "linux")]
#[must_use]
pub fn own_memory(process: u32) -> Option<u64> {
    let counted = std::fs::read_to_string(format!("/proc/{process}/statm")).ok()?;
    let mut pages = counted.split_whitespace().skip(1).map(|n| n.parse::<u64>().ok());
    let (held, shared) = (pages.next()??, pages.next()??);
    (held > 0).then(|| held.saturating_sub(shared) * PAGE)
}

/// What `statm` counts in. All computers on which WebKitGTK runs for us have it so.
#[cfg(target_os = "linux")]
const PAGE: u64 = 4096;

#[cfg(test)]
mod tests {
    use super::*;
    use conformance::system::symlink;
    use std::fs;
    use std::io::{Seek, SeekFrom, Write};

    fn test_dir(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-outside-part")
            .join(format!("{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn part_seeks_forward_backward_zero_len_and_past_eof() {
        let dir = test_dir("seek");
        let file = dir.join("doc.pdf");
        std::fs::write(&file, b"0123456789abcdef").unwrap();

        let mid = part(&file, 9, 6).unwrap();
        assert_eq!(mid.bytes, b"9abcde");
        assert_eq!(mid.size, 16);

        let head = part(&file, 0, 5).unwrap();
        assert_eq!(head.bytes, b"01234");
        assert_eq!(head.time, mid.time);

        let stat_only = part(&file, 0, 0).unwrap();
        assert!(stat_only.bytes.is_empty());
        assert_eq!(stat_only.size, 16);
        assert_eq!(stat_only.time, mid.time);

        let tail = part(&file, 12, 100).unwrap();
        assert_eq!(tail.bytes, b"cdef");
        assert_eq!(tail.size, 16);

        let past = part(&file, 100, 10).unwrap();
        assert!(past.bytes.is_empty());
        assert_eq!(past.size, 16);

        std::fs::write(&file, b"0123456789abcdef-longer").unwrap();
        let after = part(&file, 16, 7).unwrap();
        assert_eq!(after.bytes, b"-longer");
        assert_eq!(after.size, 23);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn part_seeks_directly_into_large_sparse_file() {
        let dir = test_dir("sparse");
        let file = dir.join("big.pdf");
        let size: u64 = 128 << 20;
        let offset: u64 = 100 << 20;
        let mut f = std::fs::File::create(&file).unwrap();
        f.set_len(size).unwrap();
        f.seek(SeekFrom::Start(offset)).unwrap();
        f.write_all(b"FAR-MARKER").unwrap();
        drop(f);

        let far = part(&file, offset, 10).unwrap();
        assert_eq!(far.bytes, b"FAR-MARKER");
        assert_eq!(far.size, size);

        let back = part(&file, 0, 4).unwrap();
        assert_eq!(back.bytes, [0, 0, 0, 0]);
        assert_eq!(back.size, size);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn part_follows_symlink_and_refuses_directory_or_missing() {
        let dir = test_dir("kinds");
        #[cfg(unix)]
        {
            let target = dir.join("real.pdf");
            let link = dir.join("link.pdf");
            std::fs::write(&target, b"%PDF-1.4").unwrap();
            conformance::system::symlink(&target, &link).unwrap();

            let via_link = part(&link, 1, 3).unwrap();
            assert_eq!(via_link.bytes, b"PDF");
            assert_eq!(via_link.size, 8);
        }

        assert_eq!(part(&dir, 0, 8).unwrap_err().kind(), ErrorKind::IsADirectory);
        assert_eq!(part(&dir.join("missing.pdf"), 0, 8).unwrap_err().kind(), ErrorKind::NotFound);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn saves_outside_both_graphs_even_when_a_link_leads_there() {
        let root = std::env::current_dir().unwrap().join("scratch").join(new_id());
        let drawers = root.join("drawers");
        let assets = root.join("pictures");
        fs::create_dir_all(&assets).unwrap();
        let graphs = [root.join("one"), root.join("two")];
        let _held = graphs.each_ref().map(|graph| {
            fs::create_dir_all(graph.join("pages")).unwrap();
            Drawer::open(&crate::graph::Graph::hold(Machine::default(), graph).unwrap(), &drawers, false, &|| false)
                .unwrap()
        });
        symlink(&assets, graphs[0].join("assets")).unwrap();
        symlink(graphs[1].join("pages"), root.join("alias")).unwrap();
        let target = graphs[0].join("pages/note.md");
        fs::write(&target, b"mine").unwrap();
        symlink(&target, root.join("link")).unwrap();
        let save = |path: &Path| save_as(&drawers, path, &b"safe"[..]);
        for path in [
            &target,
            &graphs[1].join("new"),
            &root.join("alias/new"),
            &assets.join("new"),
            &root.join("link"),
            &drawers.join("table"),
        ] {
            assert!(save(path).is_err(), "{path:?}");
        }
        assert_eq!(fs::read(&target).unwrap(), b"mine");
        let out = root.join("report.txt");
        save(&out).unwrap();
        assert_eq!(fs::read(&out).unwrap(), b"safe");
        save_as(&drawers, &out, &b""[..]).unwrap();
        assert!(fs::read(&out).unwrap().is_empty());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn system_errors_only() {
        for (code, kind) in [(HINDERING[0], Hindrance::Full), (HINDERING[4], Hindrance::NotAllowed)] {
            let why = Why::from(Error::from_raw_os_error(code));
            assert_eq!(hindrance(&why.detail), Some(kind));
            assert_eq!(hindrance(&format!("page {}", why.detail)), None);
        }
        assert_eq!(hindrance(""), None);
    }
}
