//! The copy of somebody's whole folder before Tine writes into it for the first time (M7): an ordinary folder that any program
//! opens, his way back without Tine. First what Tine writes into, and only then is anything written; the attachments follow.
//! How far it is says a note in the drawer, which stands there before the drawer is used and goes only by the user's word.
//! Here are the steps; `desk/copying.rs` decides which comes next.

use crate::backup::is_a_note;
use crate::drawer::{self, CopyNote, Stage};
use crate::graph::{GRAPH_ID, is_read_through_a_link};
use crate::machine::{FULL, Machine, finish_copy, make_link, room_at, shares};
use crate::outside::CONFIG;
use crate::{Hindrance, TEMPS, TRASH, Why};
use calls::{Files, Rename};
use std::fs;
use std::io::{self, Error, ErrorKind};
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

/// So much stays free beside it: a drive without room stops all that runs on the computer.
const STAYS_FREE: u64 = 200 << 20;
/// A file that is being written is copied again so often, after such a pause.
const TRIES: usize = 5;
const PAUSE: Duration = Duration::from_millis(200);
/// So many notes are copied at the same time: a drive takes their flushes together. 10,000 of them, flushed one after the other:
/// 5 to 25 s; so: 1 to 2 s. One flush of the whole drive would wait for what all other programs have written: 6 s for 8, once.
const AT_ONCE: usize = 32;

pub(crate) struct FirstCopy {
    graph: PathBuf,
    drawer: PathBuf,
    /// Where the backups of this graph lie, which Tine shows when it is asked.
    shelf: PathBuf,
    name: String,
    /// One file at a time, by whom it may be; and it gets its last name between two.
    hand: Mutex<()>,
    pub(crate) test: ForTests,
}

/// What the tests of the whole app want: so much room, and so long for each file.
#[derive(Clone, Copy, Default)]
pub(crate) struct ForTests {
    pub(crate) room: Option<u64>,
    pub(crate) takes: Duration,
}

/// Something in the graph, by its way from there.
enum Found {
    Folder(PathBuf),
    File(PathBuf),
    Link(PathBuf),
    /// A folder that would not be read, or not to its end.
    Closed(PathBuf),
}

/// Whether the next file may be copied.
type MayGoOn<'a> = &'a (dyn Fn() -> Result<(), Why> + Sync);

/// Everything that belongs to the folder, each folder before what is in it; links are named and not followed. All of it is listed
/// before anything is copied: Tine's own folder may lie in this one, and the copy would be copied without end.
fn walk(graph: &Path) -> io::Result<Vec<Found>> {
    let (mut found, mut folders) = (vec![], vec![PathBuf::new()]);
    while let Some(folder) = folders.pop() {
        let is_all = folder.as_os_str().is_empty();
        let listed = match fs::read_dir(graph.join(&folder)) {
            Err(e) if is_all => return Err(e),
            Err(_) => {
                found.push(Found::Closed(folder));
                continue;
            }
            Ok(listed) => listed,
        };
        found.push(Found::Folder(folder.clone()));
        for one in listed {
            match one.and_then(|one| Ok((folder.join(one.file_name()), one.file_type()?))) {
                Err(e) if is_all => return Err(e),
                Err(_) => {
                    found.push(Found::Closed(folder));
                    break;
                }
                Ok((way, _)) if stays_out(&way) => {}
                Ok((way, kind)) if kind.is_dir() => folders.push(way),
                Ok((way, kind)) if kind.is_file() => found.push(Found::File(way)),
                Ok((way, kind)) if kind.is_symlink() => found.push(Found::Link(way)),
                Ok(_) => {} // a pipe or the like holds nothing
            }
        }
    }
    Ok(found)
}

/// What others keep for themselves, and what was thrown away.
fn stays_out(way: &Path) -> bool {
    way.ends_with(".git") || ["logseq/bak", TRASH, TEMPS].iter().any(|out| way == Path::new(out))
}

/// All that Tine changes by itself: notes, settings, looks; what it adds lines to or exchanges when it is asked; and the graph's
/// id, as one that comes later is Tine's.
fn goes_first(way: &Path) -> bool {
    let is_asked_for = [".gitignore", GRAPH_ID].iter().any(|file| way == Path::new(file));
    is_a_note(&way.to_string_lossy()) || is_asked_for || way.starts_with("published-queries")
}

/// Not of a graph that Tine has just made itself, or that is empty, nor of the Guide, which lies beside the drawers.
pub(crate) fn is_needed(graph: &Path, drawers: &Path) -> bool {
    let is_ours = |way: &Path| {
        way == Path::new("logseq/config.edn") && fs::read(graph.join(way)).is_ok_and(|text| text == CONFIG.as_bytes())
    };
    graph.parent() != Some(drawers)
        && walk(graph).map_or(true, |all| {
            all.iter().any(|found| match found {
                Found::Folder(_) => false,
                Found::File(way) => !is_ours(way),
                Found::Link(_) | Found::Closed(_) => true,
            })
        })
}

impl FirstCopy {
    pub(crate) fn new(graph: &Path, drawer: &Path, shelf: PathBuf, test: ForTests) -> FirstCopy {
        // as the drawer is called, without its mark: that stays when the graph is moved
        let name = drawer.file_name().unwrap_or_default().to_string_lossy();
        let name = format!("{}-first-copy", name.rsplit_once('-').map_or(&*name, |(name, _)| name));
        FirstCopy { graph: graph.into(), drawer: drawer.into(), shelf, name, hand: Mutex::default(), test }
    }

    pub(crate) fn folder(&self) -> PathBuf {
        self.shelf.join(&self.name)
    }

    /// So it is called until all is in it.
    pub(crate) fn unfinished(&self) -> PathBuf {
        self.shelf.join(format!("{}.unfinished", self.name))
    }

    /// An attachment so far, and the file with which room is tried.
    fn part(&self) -> PathBuf {
        self.shelf.join(format!("{}.next", self.name))
    }

    fn hand(&self) -> MutexGuard<'_, ()> {
        self.hand.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The next step, and what the note says after it. `may_go_on` is asked before each file, and before the note is written.
    pub(crate) fn goes_on(&self, may_go_on: MayGoOn) -> Result<CopyNote, Why> {
        let note = drawer::copy_noted(&Machine::default(), &self.drawer)?.ok_or(Error::from(ErrorKind::NotFound))?;
        let note = match note.stage {
            Stage::Notes => self.notes(may_go_on)?,
            Stage::Rest => self.rest(note, may_go_on)?,
            Stage::Whole => return Ok(note),
        };
        may_go_on()?;
        drawer::note_copy(&Machine::default(), &self.drawer, &note)?;
        Ok(note)
    }

    /// Nothing has been written into the graph yet, so what an earlier try has left is begun anew: meanwhile files may have
    /// gone or got other names.
    fn notes(&self, may_go_on: MayGoOn) -> Result<CopyNote, Why> {
        may_go_on()?;
        let to = self.unfinished();
        let listed = walk(&self.graph)?;
        match fs::remove_dir_all(&to) {
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(e.into()),
            _ => drawer::make_folder(&Machine::default(), &to)?,
        }
        let (mut files, mut folders, mut missing, mut links) = (vec![], vec![], vec![], vec![]);
        for found in listed {
            match found {
                Found::Folder(way) => {
                    fs::create_dir_all(to.join(&way))?;
                    folders.push(way);
                }
                Found::File(way) if goes_first(&way) => files.push(way),
                Found::File(_) => {}
                Found::Link(way) if is_read_through_a_link(&way) => files.push(way),
                Found::Link(way) => match self.link(&way, &to).map_err(Why::from) {
                    Ok(is_out) => links.extend(is_out.then(|| way.display().to_string())),
                    Err(why) if why.kind == Hindrance::Full => return Err(why),
                    Err(_) => missing.push(way.display().to_string()),
                },
                Found::Closed(way) => missing.push(way.display().to_string()),
            }
        }
        self.has_room(&files)?;
        let at_once = if self.test.takes.is_zero() { AT_ONCE } else { 1 };
        let copy_some = &|n: usize, some: &[PathBuf]| {
            let (part, mut missing) = (to.join(format!(".tine-next-{n}")), vec![]);
            for way in some {
                may_go_on()?;
                if !self.copy(way, &to, &part)? {
                    missing.push(way.display().to_string());
                }
            }
            Ok::<_, Why>(missing)
        };
        std::thread::scope(|scope| {
            let some = files.chunks(files.len().div_ceil(at_once).max(1)).enumerate();
            let threads: Vec<_> = some.map(|(n, some)| scope.spawn(move || copy_some(n, some))).collect();
            for thread in threads {
                missing.extend(thread.join().unwrap_or_else(|_| Err(Hindrance::Failed.into()))?);
            }
            Ok::<_, Why>(())
        })?;
        flush_folders(&to, &folders)?;
        Ok(CopyNote { stage: Stage::Rest, missing, links })
    }

    /// What has its name in the copy is whole, so a try that was cut off goes on where it was. Cut off after the last step, it
    /// finds all under the last name; and if neither is there, somebody took the copy away, and nothing calls it whole.
    fn rest(&self, mut note: CopyNote, may_go_on: MayGoOn) -> Result<CopyNote, Why> {
        let to = self.unfinished();
        if to.is_dir() {
            let (mut files, mut folders) = (vec![], vec![]);
            for found in walk(&self.graph)? {
                match found {
                    Found::Folder(way) => {
                        fs::create_dir_all(to.join(&way))?;
                        folders.push(way);
                    }
                    Found::File(way) if !goes_first(&way) && !self.has_copied(&way, &to) => files.push(way),
                    Found::Closed(way) if !note.missing.contains(&way.display().to_string()) => {
                        note.missing.push(way.display().to_string());
                    }
                    _ => {}
                }
            }
            self.has_room(&files)?;
            for way in files {
                may_go_on()?;
                let _hand = self.hand();
                if !self.has_copied(&way, &to) && !self.copy(&way, &to, &self.part())? {
                    note.missing.push(way.display().to_string());
                }
            }
            may_go_on()?;
            let _hand = self.hand();
            flush_folders(&to, &folders)?;
            Machine::default().rename(&to, &self.folder(), Rename::IfFree)?;
        }
        fs::read_dir(self.folder())?;
        Machine::default().flush_folder(&self.shelf)?;
        Ok(CopyNote { stage: Stage::Whole, ..note })
    }

    /// He goes on without it, on a drive that may be full. `is_first`: nothing was written into the graph, so all of it goes that
    /// isn't whole. Else it has the notes as nobody has them any more, and they stay; only attachments go that stand in the graph
    /// as they were copied. What can't be taken away stays, too. One that is whole has the other name, and nothing of it goes.
    pub(crate) fn gives_room(&self, is_first: bool) {
        let _hand = self.hand();
        let to = self.unfinished();
        let _ = fs::remove_file(self.part());
        if is_first {
            let _ = fs::remove_dir_all(&to);
            return;
        }
        for found in walk(&to).unwrap_or_default() {
            if let Found::File(way) = found
                && !goes_first(&way)
                && about(&to, &way).ok() == about(&self.graph, &way).ok()
            {
                let _ = fs::remove_file(to.join(way));
            }
        }
    }

    /// It gets its name after its flush. One that bears the time of the old one and has another length all the same was lost by a
    /// drive that had called it written. With another time it is the one in the graph that is new, and the copy has the old one.
    fn has_copied(&self, way: &Path, to: &Path) -> bool {
        about(to, way).is_ok_and(|copy| !about(&self.graph, way).is_ok_and(|old| old.0 == copy.0 && old.1 != copy.1))
    }

    /// Before an act takes this attachment away. It does not wait for the others.
    pub(crate) fn has(&self, way: &Path) -> Result<(), Why> {
        let _hand = self.hand();
        let to = self.unfinished();
        if !to.is_dir() || self.has_copied(way, &to) {
            return Ok(());
        }
        if self.copy(way, &to, &self.part())? { Ok(()) } else { Err(Error::from(ErrorKind::PermissionDenied).into()) }
    }

    /// Written beside, with the time and the rights of the old one, then named. Where the drive can, `fs::copy` shares what is in
    /// it, which takes neither time nor room (read in its source: `copy_file_range`, `fclonefileat`). `false`:
    /// it can't be read. One that has gone since it was listed is none of ours.
    fn copy(&self, way: &Path, to: &Path, part: &Path) -> Result<bool, Why> {
        let (from, to) = (self.graph.join(way), to.join(way));
        let _ = fs::remove_file(part); // of a try that was cut off
        std::thread::sleep(self.test.takes);
        for _ in 0..TRIES {
            let before = match fs::metadata(&from) {
                Ok(before) => before,
                Err(e) if e.kind() == ErrorKind::NotFound && fs::symlink_metadata(&from).is_err() => {
                    return Ok(true);
                }
                Err(_) => return Ok(false),
            };
            if let Err(e) = fs::copy(&from, part) {
                let _ = fs::remove_file(part);
                match fs::File::open(&from).and_then(|mut file| io::copy(&mut file, &mut io::sink())) {
                    Ok(_) => return Err(e.into()),
                    Err(e) if !calls::is_busy(&e) => return Ok(false),
                    Err(_) => std::thread::sleep(PAUSE), // another program has it, and will let it go
                }
                continue;
            }
            let length = finish_copy(part, before.modified()?)?;
            let is_same =
                |now: fs::Metadata| (now.len(), now.modified().ok()) == (before.len(), before.modified().ok());
            if length != before.len() || !fs::metadata(&from).is_ok_and(is_same) {
                let _ = fs::remove_file(part);
                std::thread::sleep(PAUSE);
                continue;
            }
            to.parent().map_or(Ok(()), fs::create_dir_all)?;
            fs::rename(part, &to)?;
            return Ok(true);
        }
        Ok(false)
    }

    /// One that leads out of the folder leads to the same place from the copy. One that stays within does so there too, and
    /// never into the graph, where things change. Answers whether it leads out.
    fn link(&self, way: &Path, to: &Path) -> io::Result<bool> {
        let from = self.graph.join(way);
        let mut is_out = false;
        let leads = match (fs::canonicalize(&from), fs::canonicalize(&self.graph)) {
            (Ok(there), Ok(graph)) => match there.strip_prefix(&graph) {
                Ok(within) => way.components().skip(1).map(|_| Component::ParentDir).collect::<PathBuf>().join(within),
                Err(_) => {
                    is_out = true;
                    there
                }
            },
            _ => fs::read_link(&from)?, // it leads nowhere, and may do so there
        };
        let leads = if leads.as_os_str().is_empty() { Path::new(".") } else { &leads };
        make_link(leads, &to.join(way), from.is_dir())?;
        Ok(is_out)
    }

    fn has_room(&self, files: &[PathBuf]) -> Result<(), Why> {
        let size = |way: &PathBuf| fs::metadata(self.graph.join(way)).map_or(0, |file| file.len());
        let needs: u64 = files.iter().map(size).sum();
        let room = self.test.room.map_or_else(|| room_at(&self.shelf), Ok)?;
        let probe = self.part();
        let largest = || files.iter().max_by_key(|way| size(way)).map(|way| self.graph.join(way));
        if needs == 0 || room >= needs.saturating_add(STAYS_FREE) {
            return Ok(());
        }
        let _hand = self.hand();
        let _ = fs::remove_file(&probe);
        let takes_none = self.test.room.is_none() && largest().is_some_and(|file| shares(&file, &probe));
        let _ = fs::remove_file(&probe);
        if takes_none { Ok(()) } else { Err(Error::from_raw_os_error(FULL).into()) }
    }
}

fn about(folder: &Path, way: &Path) -> io::Result<(SystemTime, u64)> {
    let file = fs::metadata(folder.join(way))?;
    Ok((file.modified()?, file.len()))
}

fn flush_folders(to: &Path, folders: &[PathBuf]) -> io::Result<()> {
    folders.iter().try_for_each(|folder| Machine::default().flush_folder(&to.join(folder)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A graph with a picture, and its copy, for which nothing is done yet.
    fn begun(name: &str) -> (PathBuf, FirstCopy) {
        let root = std::env::temp_dir().join(format!("tine-first-copy-{name}-{}", std::process::id()));
        let (graph, drawer) = (root.join("graph"), root.join("drawers/graph-1a2b"));
        for (file, text) in [("pages/a.md", "- a\n"), ("assets/a.png", "a"), ("assets/b.png", "b"), (".git/HEAD", "x")]
        {
            fs::create_dir_all(graph.join(file).parent().unwrap()).unwrap();
            fs::write(graph.join(file), text).unwrap();
        }
        fs::create_dir_all(&drawer).unwrap();
        let note = CopyNote { stage: Stage::Notes, missing: vec![], links: vec![] };
        drawer::note_copy(&Machine::default(), &drawer, &note).unwrap();
        let copy = FirstCopy::new(&graph, &drawer, root.join("drawers/backups/graph-1a2b"), ForTests::default());
        (graph, copy)
    }

    #[test]
    fn what_an_act_takes_away_is_copied_before_it() {
        let (graph, copy) = begun("has");
        assert_eq!(copy.goes_on(&|| Ok(())).unwrap().stage, Stage::Rest);
        let to = copy.unfinished();
        assert!(to.join("pages/a.md").is_file() && !to.join("assets/a.png").exists() && !to.join(".git").exists());
        copy.has(Path::new("assets/a.png")).unwrap();
        fs::remove_file(graph.join("assets/a.png")).unwrap();
        assert_eq!(copy.goes_on(&|| Ok(())).unwrap().stage, Stage::Whole);
        let all = ["assets/a.png", "assets/b.png"].map(|file| fs::read_to_string(copy.folder().join(file)).unwrap());
        assert_eq!((all, to.exists()), (["a".to_owned(), "b".to_owned()], false));
        copy.has(Path::new("assets/b.png")).unwrap();
    }

    #[test]
    fn one_that_is_called_off_is_not_whole() {
        let (_, copy) = begun("off");
        let asked = std::sync::atomic::AtomicUsize::new(0);
        let twice = || {
            if asked.fetch_add(1, std::sync::atomic::Ordering::Relaxed) > 1 {
                Err(Hindrance::NotCopied.into())
            } else {
                Ok(())
            }
        };
        assert!(copy.goes_on(&twice).is_err());
        let noted = drawer::copy_noted(&Machine::default(), &copy.drawer).unwrap().unwrap();
        assert_eq!((noted.stage, copy.folder().exists()), (Stage::Notes, false));
    }

    #[test]
    fn an_attachment_that_the_drive_has_lost_is_copied_again_and_an_exchanged_one_is_not() {
        let (graph, copy) = begun("lost");
        copy.goes_on(&|| Ok(())).unwrap();
        for file in ["assets/a.png", "assets/b.png"] {
            copy.has(Path::new(file)).unwrap();
        }
        let lost = fs::File::options().write(true).open(copy.unfinished().join("assets/a.png")).unwrap();
        let time = lost.metadata().unwrap().modified().unwrap();
        lost.set_len(0).unwrap();
        lost.set_modified(time).unwrap();
        fs::write(graph.join("assets/b.png"), "another").unwrap();
        fs::File::options().write(true).open(graph.join("assets/b.png")).unwrap().set_modified(time + PAUSE).unwrap();
        assert_eq!(copy.goes_on(&|| Ok(())).unwrap().stage, Stage::Whole);
        let all = ["assets/a.png", "assets/b.png"].map(|file| fs::read_to_string(copy.folder().join(file)).unwrap());
        assert_eq!(all, ["a", "b"]);
    }

    #[test]
    fn who_goes_on_without_it_gets_his_room_back_and_loses_nothing() {
        let (_, copy) = begun("room");
        fs::create_dir_all(copy.unfinished().join("pages")).unwrap();
        copy.gives_room(true);
        assert!(!copy.unfinished().exists(), "nothing was written into the graph");

        let (graph, copy) = begun("rest");
        copy.goes_on(&|| Ok(())).unwrap();
        for file in ["assets/a.png", "assets/b.png"] {
            copy.has(Path::new(file)).unwrap();
        }
        fs::write(graph.join("pages/a.md"), "- a, and what Tine wrote\n").unwrap();
        fs::remove_file(graph.join("assets/b.png")).unwrap();
        copy.gives_room(false);
        let left = |file: &str| fs::read_to_string(copy.unfinished().join(file)).ok();
        assert_eq!(left("pages/a.md").as_deref(), Some("- a\n"), "nobody else has it any more");
        assert_eq!((left("assets/a.png"), left("assets/b.png").as_deref()), (None, Some("b")));
    }

    #[test]
    fn one_that_was_taken_away_is_not_whole() {
        let (graph, copy) = begun("taken");
        copy.goes_on(&|| Ok(())).unwrap();
        fs::rename(copy.unfinished(), graph.with_extension("elsewhere")).unwrap();
        assert!(copy.goes_on(&|| Ok(())).is_err());
        assert!(!copy.folder().exists());
    }

    #[test]
    fn a_folder_with_tines_own_in_it_is_not_copied_without_end() {
        let (graph, _) = begun("around");
        let (root, drawer) = (graph.parent().unwrap(), graph.parent().unwrap().join("drawers/graph-1a2b"));
        let copy = FirstCopy::new(root, &drawer, root.join("drawers/backups/root-1a2b"), ForTests::default());
        assert_eq!(copy.goes_on(&|| Ok(())).unwrap().stage, Stage::Rest);
        assert_eq!(copy.goes_on(&|| Ok(())).unwrap().stage, Stage::Whole);
        assert_eq!(fs::read_to_string(copy.folder().join("graph/assets/a.png")).unwrap(), "a");
    }

    #[test]
    fn whose_folder_it_is() {
        let (graph, copy) = begun("whose");
        let drawers = copy.drawer.parent().unwrap();
        assert!(is_needed(&graph, drawers));
        assert!(!is_needed(&graph, graph.parent().unwrap()), "the Guide lies beside the drawers");
        let own = graph.parent().unwrap().join("own");
        fs::create_dir_all(own.join("logseq")).unwrap();
        fs::create_dir_all(own.join("pages")).unwrap();
        fs::write(own.join("logseq/config.edn"), CONFIG).unwrap();
        assert!(!is_needed(&own, drawers), "as Tine has made it");
        fs::write(own.join("logseq/config.edn"), "{}").unwrap();
        assert!(is_needed(&own, drawers));
    }
}
