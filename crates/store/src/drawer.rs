//! Tine's own folder on this device: which drawer belongs to which graph (18, N1), its lock (D1, M3), and the kept
//! texts in it (M7). All paths here are absolute; whatever is made so can be read by this account only.

use crate::backup::shelves;
use crate::desk::{Emptying, UpTo, Whose};
use crate::graph::{Graph, id_of, uuid};
use crate::log::is_missing;
use crate::{FilePath, Hindrance, Kept, KeptId, NotOpened, Number, Ticket, Unplaced, Why};
use calls::{Drive, Files, Make, Open, Rename, Stat, System, knows_no_locks, read_all, write_all};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{Error, ErrorKind, Result};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

const READ: Open = Open { write: false, make: Make::No, empty: false, follow: false };
const LOCK: Open = Open { write: true, make: Make::IfMissing, empty: false, follow: false };

/// By what a graph is known again (N1). One line of the table.
#[derive(Clone, Debug, PartialEq)]
struct Known {
    /// Of the drawer's folder, and the mark on Tine's files in the graph.
    drawer: String,
    mark: String,
    graph_id: Option<String>,
    drive: Option<String>,
    folder: Option<u128>,
    path: String,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Fit {
    Another,
    /// Only its path says that it is this one: neither drive nor folder have a number. Or all fits but the id: a folder
    /// deleted and made anew often gets the old number. Or the folder has moved on a drive that nobody can tell from another:
    /// a copy of the whole drive has the same numbers, too.
    Likely,
    Sure,
}

/// What stands where a graph lay when it was last opened.
#[derive(Clone, Copy, PartialEq, Eq)]
enum There {
    /// The very folder that is asked about: one way leads through a link.
    Same,
    /// The graph is still there, so the folder asked about is a copy.
    Still,
    /// It is there no more.
    No,
    /// The drive doesn't say.
    Unknown,
}

/// A graph's folder as it is now.
struct Now {
    known: Known,
    /// By this and no other are two ways to one folder known, as long as both can be gone.
    stat: Stat,
}

impl Known {
    /// `there`: what stands at the path of this line. Asked only where it decides, as that drive may be slow.
    fn fit(&self, now: &Known, there: impl FnOnce() -> There) -> Fit {
        let differ = |a: &Option<String>, b: &Option<String>| a.is_some() && b.is_some() && a != b;
        // The system does not always say the drive's number; that is not another drive.
        if differ(&self.drive, &now.drive) {
            return Fit::Another;
        }
        let (same_path, same_drive) = (self.path == now.path, self.drive.is_some() && now.drive.is_some());
        let other_id = differ(&self.graph_id, &now.graph_id);
        let Some((before, after)) = self.folder.zip(now.folder) else {
            return match () {
                () if other_id || !(same_path || there() == There::Same) => Fit::Another,
                () if same_drive => Fit::Sure,
                () => Fit::Likely,
            };
        };
        match () {
            () if before != after => Fit::Another,
            () if other_id => {
                if same_drive && same_path {
                    Fit::Likely
                } else {
                    Fit::Another
                }
            }
            () if same_drive || same_path => Fit::Sure,
            // The number of a folder says little if nobody knows of which drive.
            () => match there() {
                There::Same => Fit::Sure,
                There::No => Fit::Likely,
                There::Still | There::Unknown => Fit::Another,
            },
        }
    }

    fn there<S: Files>(&self, system: &S, now: &Now) -> There {
        match now_at(system, Path::new(&self.path)) {
            Err(e) if is_missing(&e) => There::No,
            Err(_) => There::Unknown,
            Ok(there) if is_same_folder(&there.stat, &now.stat) => There::Same,
            Ok(there) if self.folder.is_none() || there.known.folder.is_none() => There::Unknown,
            Ok(there) => {
                let is_other = there.known.graph_id.is_some() && there.known.graph_id != self.graph_id;
                if there.known.folder == self.folder && !is_other { There::Still } else { There::No }
            }
        }
    }

    fn to_line(&self) -> String {
        let folder = self.folder.map(|n| n.to_string());
        let parts =
            [Some(&self.drawer), Some(&self.mark), self.graph_id.as_ref(), self.drive.as_ref(), folder.as_ref()];
        let parts = parts.map(|part| escape(part.map_or("", String::as_str)));
        format!("{}\t{}\n", parts.join("\t"), escape(&self.path))
    }

    fn from_line(line: &str) -> Option<Known> {
        let parts: Vec<String> = line.split('\t').map(unescape).collect();
        let [drawer, mark, graph_id, drive, folder, path] = <[String; 6]>::try_from(parts).ok()?;
        let some = |part: String| (!part.is_empty()).then_some(part);
        Some(Known { drawer, mark, graph_id: some(graph_id), drive: some(drive), folder: folder.parse().ok(), path })
    }
}

/// Of two that are there at this moment.
pub(crate) fn is_same_folder(a: &Stat, b: &Stat) -> bool {
    (a.device, a.number) == (b.device, b.number)
}

fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n")
}

fn unescape(text: &str) -> String {
    let mut plain = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        plain.push(match c {
            '\\' => match chars.next() {
                Some('t') => '\t',
                Some('n') => '\n',
                other => other.unwrap_or('\\'),
            },
            c => c,
        });
    }
    plain
}

/// The drawer of one graph, held by this process as long as this lives.
pub(crate) struct Drawer<S: System> {
    system: S,
    pub(crate) folder: PathBuf,
    pub(crate) mark: String,
    pub(crate) graph_id: Option<String>,
    /// The graph may be another one than that of this drawer (`Fit::Likely`).
    pub(crate) is_unsure: bool,
    pub(crate) without_lock: bool,
    /// Whoever begins the first log flushes these before anything in it counts: opening does not wait for the drive.
    /// Whether it has to succeed: something was made there. Else it is tried.
    pub(crate) to_be_flushed: BTreeMap<PathBuf, bool>,
    lock: S::File,
    own: Own,
    /// The kept texts as they were read last, by the names of their files.
    kept: BTreeMap<String, (Stat, Kept)>,
}

/// The drawer that was chosen when the graph was opened, for the little things that others keep there (`outside`). They never
/// look for it by the graph's path: another graph may lie there by now. After the lock is let go it takes and gives nothing.
#[derive(Clone, Default)]
pub struct Own {
    pub(crate) folder: PathBuf,
    is_held: Arc<Mutex<bool>>,
}

impl Own {
    /// `None`: it is not ours any more. The lock is not let go before this has come to its end.
    pub(crate) fn while_held<T>(&self, act: impl FnOnce(&Path) -> T) -> Option<T> {
        let is_held = self.is_held.lock().unwrap_or_else(PoisonError::into_inner);
        is_held.then(|| act(&self.folder))
    }
}

impl<S: System> Drop for Drawer<S> {
    fn drop(&mut self) {
        *self.own.is_held.lock().unwrap_or_else(PoisonError::into_inner) = false;
    }
}

impl<S: System> Drawer<S> {
    pub(crate) fn own(&self) -> Own {
        self.own.clone()
    }

    /// Finds the graph's drawer, or makes one, and locks it. `is_copied_first`: asked when a drawer is made.
    pub(crate) fn open(
        graph: &Graph<S>,
        drawers: &Path,
        may_lack_lock: bool,
        is_copied_first: &dyn Fn() -> bool,
    ) -> std::result::Result<Drawer<S>, NotOpened> {
        let system = graph.outside.clone();
        let ours = |e: Error| NotOpened::Drawer(e.into());
        let now = now_of(&graph.inside, &graph.place).map_err(|e| NotOpened::Graph(e.into()))?;
        let mut names = Names::default();
        names.make_folder(&system, drawers).map_err(ours)?;
        // The table has it before the graph does: a process that dies in between has known the graph by it all the same.
        let new_id = || uuid(system.random(), system.random());
        let new_id = graph.may_get_id().map_err(|e| NotOpened::Graph(e.into()))?.then(new_id);
        let (known, fit) = find(&system, drawers, now, new_id, may_lack_lock, is_copied_first)?;
        let folder = drawers.join(&known.drawer);
        for part in ["", "log", "kept"] {
            names.make_folder(&system, &folder.join(part)).map_err(ours)?;
        }
        names.0.insert(folder.join("log"), true); // the name of the new log
        let lock = system.open(&folder.join("lock"), LOCK).map_err(ours)?;
        let without_lock = match system.lock(&lock, false) {
            Ok(()) => false,
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                return Err(NotOpened::HeldBy(said_in(&system, &lock)));
            }
            Err(e) if knows_no_locks(&e) && may_lack_lock => true,
            Err(e) if knows_no_locks(&e) => return Err(NotOpened::NoLocks),
            Err(e) => return Err(ours(e)),
        };
        let Known { mark, graph_id, .. } = known;
        let (is_unsure, to_be_flushed) = (fit == Fit::Likely, names.0);
        let own = Own { folder: folder.clone(), is_held: Arc::new(Mutex::new(true)) };
        let kept = BTreeMap::new();
        let drawer = Drawer { system, folder, mark, graph_id, is_unsure, without_lock, to_be_flushed, lock, own, kept };
        drawer.system.truncate(&drawer.lock, 0).map_err(ours)?;
        Ok(drawer)
    }

    /// The address in the drawer of this graph, if it has one. Changes nothing.
    pub(crate) fn address_in(system: &S, graph: &Path, drawers: &Path) -> Option<String> {
        Self::said_by(system, &Self::folder_in(system, graph, drawers)?)
    }

    pub(crate) fn said_by(system: &S, drawer: &Path) -> Option<String> {
        said_in(system, &system.open(&drawer.join("lock"), READ).ok()?)
    }

    /// The drawer of a graph that is not open here, if it has one. Changes nothing.
    pub(crate) fn folder_in(system: &S, graph: &Path, drawers: &Path) -> Option<PathBuf> {
        let (_, lines) = read_table(system, drawers).ok()?;
        let (at, _) = best_of(system, &lines, &now_at(system, graph).ok()?)?;
        Some(drawers.join(&lines[at].drawer))
    }

    /// Beside the drawers, where chapter 12 says that they lie.
    pub(crate) fn backups(&self) -> PathBuf {
        Self::backups_of(&self.folder)
    }

    pub(crate) fn backups_of(drawer: &Path) -> PathBuf {
        let (drawers, name) = (drawer.parent(), drawer.file_name());
        shelves(drawers.unwrap_or(Path::new(""))).join(name.unwrap_or_default())
    }

    pub(crate) fn set_address(&self, address: &str) -> Result<()> {
        self.system.truncate(&self.lock, 0)?;
        write_all(&self.system, &self.lock, 0, format!("{address}\n").as_bytes())
    }

    // ---- Kept texts: ordinary files that anybody can read. The first line says where the text belongs; more lines may say
    // that it is the last cut, and how it is written.

    fn kept_folder(&self) -> PathBuf {
        self.folder.join("kept")
    }

    /// Once more under the same id is the same file: whoever tries again keeps nothing twice.
    pub(crate) fn keep(&self, what: &Unplaced, is_last_cut: bool) -> Result<()> {
        let written_as = if what.written_as.is_empty() { vec![] } else { vec![escape(&what.written_as)] };
        let cut = is_last_cut.then(|| LAST_CUT.to_owned());
        let head: Vec<String> = [escape(&what.belongs_to)].into_iter().chain(cut).chain(written_as).collect();
        let bytes = [head.join("\n").as_bytes(), b"\n\n", &what.text].concat();
        replace(&self.system, &self.kept_folder(), &format!("{}.txt", what.id.0), &bytes, None)
    }

    /// Reads only what it has not read before.
    pub(crate) fn kept(&mut self) -> Result<Vec<Kept>> {
        let mut before = std::mem::take(&mut self.kept);
        for listed in self.system.list(&self.kept_folder())? {
            if listed.name.ends_with(UNFINISHED) {
                self.system.remove(&self.kept_folder().join(&listed.name))?;
                continue;
            }
            let known = before.remove(&listed.name).filter(|(then, _)| {
                self.system.stat(&self.kept_folder().join(&listed.name)).is_ok_and(|now| now == *then)
            });
            // One that cannot be read hides no other.
            let kept = known.or_else(|| self.read_kept(&listed.name).ok().flatten());
            self.kept.extend(kept.map(|kept| (listed.name, kept)));
        }
        let now = self.system.now();
        let aged = |(stat, kept): &(Stat, Kept)| Kept {
            age: now.duration_since(stat.modified).unwrap_or_default(),
            ..kept.clone()
        };
        let mut all: Vec<Kept> = self.kept.values().map(aged).collect();
        all.sort_by_key(|kept| kept.what.id);
        Ok(all)
    }

    /// All, also those that can't be read.
    pub(crate) fn kept_ids(&self) -> Result<Vec<KeptId>> {
        let listed = self.system.list(&self.kept_folder())?;
        Ok(listed.iter().filter_map(|l| Number::from_name(l.name.strip_suffix(".txt")?)).map(KeptId).collect())
    }

    /// Why one from before this could not be read by `kept`; of the others that has said all.
    pub(crate) fn not_read(&self, before: KeptId) -> Result<Option<Why>> {
        let is_read = |id: &KeptId| self.kept.values().any(|(_, kept)| kept.what.id == *id);
        let Some(KeptId(number)) = self.kept_ids()?.into_iter().find(|id| *id < before && !is_read(id)) else {
            return Ok(None);
        };
        let name = format!("{number}.txt");
        let why = self.read_kept(&name).err().map_or("it doesn't say whose it is".into(), |e| e.to_string());
        Ok(Some(Why { kind: Hindrance::Failed, detail: format!("the unsaved text {name} can't be read: {why}") }))
    }

    /// The highest log number in the names of kept texts: none may be given twice.
    pub(crate) fn highest_kept(&self) -> Result<u32> {
        let listed = self.system.list(&self.kept_folder())?;
        Ok(listed
            .iter()
            .filter_map(|l| Number::from_name(l.name.strip_suffix(".txt")?))
            .map(|n| n.log)
            .max()
            .unwrap_or(0))
    }

    /// `age` is not known yet.
    fn read_kept(&self, name: &str) -> Result<Option<(Stat, Kept)>> {
        let number = name.strip_suffix(".txt").and_then(Number::from_name);
        let file = self.system.open(&self.kept_folder().join(name), READ)?;
        let stat = self.system.stat_file(&file)?;
        let bytes = read_all(&self.system, &file)?;
        let head = bytes.windows(2).position(|two| two == b"\n\n");
        Ok(number.zip(head).map(|(number, head)| {
            let said = String::from_utf8_lossy(&bytes[..head]);
            let mut lines = said.split('\n');
            let belongs_to = unescape(lines.next().unwrap_or_default());
            let (cut, more): (Vec<&str>, Vec<&str>) = lines.partition(|line| *line == LAST_CUT);
            let written_as = more.first().map(|line| unescape(line)).unwrap_or_default();
            let what = Unplaced { id: KeptId(number), belongs_to, written_as, text: bytes[head + 2..].into() };
            (stat, Kept { age: Duration::ZERO, what, is_last_cut: !cut.is_empty() })
        }))
    }

    /// Its page has another name now. Nothing else about it changes, also not how old it is.
    pub(crate) fn belongs_now_to(&self, KeptId(number): KeptId, page: &str) -> Result<()> {
        let (folder, name) = (self.kept_folder(), format!("{number}.txt"));
        let file = self.system.open(&folder.join(&name), READ)?;
        let (bytes, stat) = (read_all(&self.system, &file)?, self.system.stat_file(&file)?);
        let rest = bytes.iter().position(|byte| *byte == b'\n').map_or(&[][..], |end| &bytes[end..]);
        replace(&self.system, &folder, &name, &[escape(page).as_bytes(), rest].concat(), Some(stat.modified))
    }

    pub(crate) fn forget(&self, KeptId(number): KeptId) -> Result<()> {
        self.system.remove(&self.kept_folder().join(format!("{number}.txt")))?;
        self.system.flush_folder(&self.kept_folder())
    }
}

const LAST_CUT: &str = "(the last cut)";
const UNFINISHED: &str = ".new";

/// The file of this name holds these bytes, or what it held before: at no moment a part of them.
fn replace<S: Files>(
    system: &S,
    folder: &Path,
    name: &str,
    bytes: &[u8],
    modified: Option<std::time::SystemTime>,
) -> Result<()> {
    let unfinished = folder.join(format!("{name}{UNFINISHED}"));
    let how = Open { write: true, make: Make::IfMissing, empty: true, follow: false };
    let file = system.open(&unfinished, how)?;
    write_all(system, &file, 0, bytes)?;
    modified.map_or(Ok(()), |at| system.set_modified(&file, at))?;
    system.flush(&file)?;
    system.rename(&unfinished, &folder.join(name), Rename::Over)?;
    system.flush_folder(folder)
}

// ---- What is to be emptied: a file for each wish until it is done

const TO_EMPTY: &str = "empty-";

pub(crate) fn note_emptying<S: Files>(system: &S, drawer: &Path, wish: &Emptying, up_to: UpTo) -> Result<()> {
    let page = wish.page.as_ref().map_or("", |whose| whose.page.as_str());
    let beside = wish.page.iter().flat_map(|whose| &whose.beside).map(|path| format!("{}\n", escape(path.as_str())));
    let beside: String = beside.collect();
    let how = Open { write: true, make: Make::IfMissing, empty: true, follow: false };
    let file = system.open(&drawer.join(format!("{TO_EMPTY}{}", up_to.number)), how)?;
    write_all(
        system,
        &file,
        0,
        format!("{}\n{}\n{}\n{beside}", escape(page), escape(&wish.belongs_to), up_to.log).as_bytes(),
    )?;
    system.flush(&file)?;
    system.flush_folder(drawer)
}

pub(crate) fn emptied<S: Files>(system: &S, drawer: &Path, number: Number) -> Result<()> {
    system.remove(&drawer.join(format!("{TO_EMPTY}{number}")))?;
    system.flush_folder(drawer)
}

/// The wishes that no process has carried out. One that is not whole was never relied on.
pub(crate) fn to_empty<S: Files>(system: &S, drawer: &Path) -> Result<Vec<Emptying>> {
    let mut all = vec![];
    for name in system.list(drawer)?.into_iter().map(|l| l.name) {
        let Some(number) = name.strip_prefix(TO_EMPTY).and_then(Number::from_name) else { continue };
        let text = String::from_utf8(read_all(system, &system.open(&drawer.join(&name), READ)?)?).unwrap_or_default();
        let [page, belongs_to, log, ref beside @ .., ""] = text.split('\n').collect::<Vec<_>>()[..] else { continue };
        let Ok(log) = log.parse() else { continue };
        let beside = beside.iter().filter_map(|path| FilePath::new(&unescape(path))).collect();
        let page = FilePath::new(&unescape(page)).map(|page| Whose { page, beside });
        let belongs_to = unescape(belongs_to);
        all.push(Emptying { ticket: Ticket(0), page, belongs_to, up_to: Some(UpTo { log, number }), left: None });
    }
    Ok(all)
}

// ---- That files are being replaced: one note at most

const REPLACING: &str = "replacing";

pub(crate) fn note_replacing<S: Files>(system: &S, drawer: &Path, note: &[u8]) -> Result<()> {
    replace(system, drawer, REPLACING, note, None)
}

pub(crate) fn strike<S: Files>(system: &S, drawer: &Path) -> Result<()> {
    system.remove(&drawer.join(REPLACING))?;
    system.flush_folder(drawer)
}

pub(crate) fn noted<S: Files>(system: &S, drawer: &Path) -> Result<Option<Arc<[u8]>>> {
    if_there(system, &drawer.join(REPLACING))
}

/// `Entry::remembers`.
const REMEMBERS: &str = "remembers";

pub(crate) fn remember<S: Files>(system: &S, drawer: &Path, note: &[u8]) -> Result<()> {
    replace(system, drawer, REMEMBERS, note, None)
}

pub(crate) fn remembers<S: Files>(system: &S, drawer: &Path) -> Result<Option<Arc<[u8]>>> {
    if_there(system, &drawer.join(REMEMBERS))
}

fn if_there<S: Files>(system: &S, path: &Path) -> Result<Option<Arc<[u8]>>> {
    match system.open(path, READ) {
        Ok(file) => Ok(Some(read_all(system, &file)?.into())),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

// ---- The copy before the first write (`first_copy`)

const FIRST_COPY: &str = "first-copy";

/// What stands on the medium. Without a note there is nothing to copy any more, or never was.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct CopyNote {
    pub(crate) stage: Stage,
    /// What could not be copied: nobody may read it, or this system makes no links.
    pub(crate) missing: Vec<String>,
    /// Links that lead out of the folder: what lies there is not copied.
    pub(crate) links: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Stage {
    /// Nothing: first come the notes, and until then nothing is written into the graph.
    Notes,
    /// The notes: the attachments follow.
    Rest,
    /// All of it, and the user has not said yet that he has read where.
    Whole,
}

pub(crate) fn note_copy<S: Files>(system: &S, drawer: &Path, note: &CopyNote) -> Result<()> {
    replace(system, drawer, FIRST_COPY, &serde_json::to_vec(note)?, None)
}

pub(crate) fn copy_noted<S: Files>(system: &S, drawer: &Path) -> Result<Option<CopyNote>> {
    let noted = if_there(system, &drawer.join(FIRST_COPY))?;
    Ok(noted.and_then(|noted| serde_json::from_slice(&noted).ok())) // one that the drive has spoiled keeps nobody from his notes
}

/// Needs no room, so that he can go on without a copy on a full drive.
pub(crate) fn strike_copy<S: Files>(system: &S, drawer: &Path) -> Result<()> {
    match system.remove(&drawer.join(FIRST_COPY)) {
        Err(e) if !is_missing(&e) => Err(e),
        _ => system.flush_folder(drawer),
    }
}

/// Which graph each drawer belongs to, and whether that lies where it lay when it was last opened; or why nobody can tell.
pub(crate) fn places<S: Files>(system: &S, drawers: &Path) -> Result<Vec<(String, PathBuf, Result<bool>)>> {
    let (_, lines) = read_table(system, drawers)?;
    let is_there = |at: usize| {
        let now = now_at(system, Path::new(&lines[at].path))?;
        Ok(best_of(system, &lines, &now).is_some_and(|(best, _)| best == at))
    };
    Ok((0..lines.len()).map(|at| (lines[at].drawer.clone(), PathBuf::from(&lines[at].path), is_there(at))).collect())
}

/// The user says that the graph of this drawer lies here now: so its log, its kept texts and all else in the drawer go with
/// it. `false`: that can't be, as the folder here has not the id of that graph, or a drawer of its own, or the one of the drawer is open.
pub(crate) fn has_moved<S: System>(system: &S, drawers: &Path, drawer: &str, graph: &Path) -> Result<bool> {
    let now = now_at(system, graph)?;
    let _table = lock_table(system, drawers, true)?;
    let (_, mut lines) = read_table(system, drawers)?;
    match best_of(system, &lines, &now) {
        Some((at, _)) if lines[at].drawer != drawer => return Ok(false),
        Some((_, Fit::Sure)) => return Ok(true), // it is found without his word, too
        _ => {}
    }
    let now = now.known;
    let Some(line) = lines.iter_mut().find(|line| line.drawer == drawer) else { return Ok(false) };
    if line.graph_id.is_some() && line.graph_id != now.graph_id {
        return Ok(false);
    }
    *line = Known { drawer: line.drawer.clone(), mark: line.mark.clone(), ..now };
    let table: String = lines.iter().map(Known::to_line).collect();
    match while_closed(system, drawers, drawer, || Ok(write_table(system, drawers, &table)?)) {
        Err(why) if why.kind == Hindrance::Busy => Ok(false),
        written => written.map(|()| true).map_err(|why| Error::other(why.detail)),
    }
}

/// Does this while nobody has the graph of the drawer open.
pub(crate) fn while_closed<S: Files>(
    system: &S,
    drawers: &Path,
    drawer: &str,
    act: impl FnOnce() -> std::result::Result<(), Why>,
) -> std::result::Result<(), Why> {
    let lock = match system.open(&drawers.join(drawer).join("lock"), READ) {
        Err(e) if is_missing(&e) => return act(), // the backups have outlived their drawer
        lock => lock?,
    };
    match system.lock(&lock, false) {
        Err(e) if !knows_no_locks(&e) => return Err(e.into()),
        _ => {}
    }
    act()
}

/// The address in a lock's file.
fn said_in<S: Files>(system: &S, lock: &S::File) -> Option<String> {
    let said = String::from_utf8(read_all(system, lock).ok()?).ok()?;
    said.strip_suffix('\n').map(String::from) // half an address does not end the line
}

fn read_table<S: Files>(system: &S, drawers: &Path) -> Result<(String, Vec<Known>)> {
    let table = match system.open(&drawers.join("table"), READ) {
        Ok(file) => String::from_utf8_lossy(&read_all(system, &file)?).into_owned(),
        Err(e) if is_missing(&e) => String::new(),
        Err(e) => return Err(e),
    };
    let lines = table.lines().filter_map(Known::from_line).collect();
    Ok((table, lines))
}

fn best_of<S: Files>(system: &S, lines: &[Known], now: &Now) -> Option<(usize, Fit)> {
    let fits = lines.iter().map(|line| line.fit(&now.known, || line.there(system, now))).enumerate();
    let best = fits.max_by_key(|(at, fit)| (*fit, lines[*at].path == now.known.path));
    best.filter(|(_, fit)| *fit > Fit::Another)
}

/// Folders in which something was made (`true`), or may have been by one who died before the flush. Those above come first.
#[derive(Default)]
struct Names(BTreeMap<PathBuf, bool>);

impl Names {
    fn make_folder<S: Files>(&mut self, system: &S, folder: &Path) -> Result<()> {
        let is_new = match system.make_folder(folder) {
            Err(e) if e.kind() == ErrorKind::AlreadyExists => false,
            Err(e) if is_missing(&e) => {
                self.make_folder(system, folder.parent().ok_or(e)?)?;
                match system.make_folder(folder) {
                    Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(e), // else another process was faster
                    _ => true,
                }
            }
            made => made.map(|()| true)?,
        };
        for (n, above) in folder.ancestors().skip(1).enumerate() {
            *self.0.entry(above.to_path_buf()).or_default() |= is_new && n == 0;
        }
        Ok(())
    }
}

/// With those above it, and nothing is flushed.
pub(crate) fn make_unflushed<S: Files>(system: &S, folder: &Path) -> Result<()> {
    Names::default().make_folder(system, folder)
}

pub(crate) fn make_folder<S: Files>(system: &S, folder: &Path) -> Result<()> {
    match system.make_folder(folder) {
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {
            // Whoever made it may have died before the flush. In a folder of others it can't be made sure.
            let _ = folder.parent().map(|above| system.flush_folder(above));
            Ok(())
        }
        Err(e) if is_missing(&e) => {
            let above = folder.parent().ok_or(e)?;
            make_folder(system, above)?;
            match system.make_folder(folder) {
                Err(e) if e.kind() != ErrorKind::AlreadyExists => Err(e), // else another process was faster
                _ => system.flush_folder(above),
            }
        }
        Err(e) => Err(e),
        Ok(()) => {
            // Those above may have been made by one that failed before their flush, too.
            folder.ancestors().skip(2).for_each(|above| drop(system.flush_folder(above)));
            folder.parent().map_or(Ok(()), |above| system.flush_folder(above))
        }
    }
}

fn now_at<S: Files>(system: &S, graph: &Path) -> Result<Now> {
    now_of(&system.inside(graph)?, graph)
}

/// `inside`: the folder held open, to which `graph` led.
fn now_of<S: Files>(inside: &S, graph: &Path) -> Result<Now> {
    let here = Path::new("");
    let stat = inside.stat(here)?;
    let Drive { number, numbers_folders } = inside.drive(here)?;
    let graph_id = id_of(inside, here).ok().flatten().and_then(|id| String::from_utf8(id).ok());
    let known = Known {
        drawer: String::new(),
        mark: String::new(),
        graph_id: graph_id.map(|id| id.trim().to_string()).filter(|id| !id.is_empty()),
        drive: number,
        folder: numbers_folders.then_some(stat.number),
        path: graph.to_string_lossy().into_owned(),
    };
    Ok(Now { known, stat })
}

/// Held as long as the answer lives.
fn lock_table<S: System>(system: &S, drawers: &Path, may_lack_lock: bool) -> Result<S::File> {
    let lock = system.open(&drawers.join("table.lock"), LOCK)?;
    match system.lock(&lock, true) {
        Err(e) if !(may_lack_lock && knows_no_locks(&e)) => Err(e),
        _ => Ok(lock),
    }
}

/// The line of this graph in the table, brought up to date; a new one if there is none. Under the table's own lock.
fn find<S: System>(
    system: &S,
    drawers: &Path,
    now: Now,
    new_id: Option<String>,
    may_lack_lock: bool,
    is_copied_first: &dyn Fn() -> bool,
) -> std::result::Result<(Known, Fit), NotOpened> {
    let ours = |e: Error| NotOpened::Drawer(e.into());
    let _table = match lock_table(system, drawers, may_lack_lock) {
        Err(e) if knows_no_locks(&e) => return Err(NotOpened::NoLocks),
        lock => lock.map_err(ours)?,
    };
    let (table, mut lines) = read_table(system, drawers).map_err(ours)?;
    let best = best_of(system, &lines, &now);
    let Now { known: now, .. } = now;
    let (at, fit, is_new) = match best {
        Some((at, fit)) => (at, fit, false),
        None => {
            let mark = new_mark(system);
            let name: String =
                Path::new(&now.path).file_name().unwrap_or_default().to_string_lossy().chars().take(40).collect();
            let drawer = format!("{}-{mark}", name.replace(|c: char| !c.is_alphanumeric(), "_"));
            lines.push(Known { drawer, mark, ..now.clone() });
            (lines.len() - 1, Fit::Sure, true)
        }
    };
    let (drawer, mark) = (lines[at].drawer.clone(), lines[at].mark.clone());
    let graph_id = now.graph_id.clone().or_else(|| lines[at].graph_id.clone()).or(new_id);
    let drive = now.drive.clone().or_else(|| lines[at].drive.clone());
    lines[at] = Known { drawer, mark, graph_id, drive, ..now };
    let new: String = lines.iter().map(Known::to_line).collect();
    // Before the table has it: whoever dies in between has not opened this graph yet.
    if is_new && is_copied_first() {
        let folder = drawers.join(&lines[at].drawer);
        make_folder(system, &folder).map_err(ours)?;
        note_copy(system, &folder, &CopyNote { stage: Stage::Notes, missing: vec![], links: vec![] }).map_err(ours)?;
    }
    if new != table {
        let written = write_table(system, drawers, &new).map_err(ours);
        // What is known of an old one better now can wait: with a full disk too, its graph has to open.
        if is_new {
            written?;
        }
    }
    Ok((lines.swap_remove(at), fit))
}

/// That it stands there is flushed with the folders, before the first log counts.
fn write_table<S: System>(system: &S, drawers: &Path, table: &str) -> Result<()> {
    let part = drawers.join("table.part");
    let file = system.open(&part, Open { write: true, make: Make::IfMissing, empty: true, follow: false })?;
    write_all(system, &file, 0, table.as_bytes())?;
    system.flush(&file)?;
    system.rename(&part, &drawers.join("table"), Rename::Over)
}

const SIGNS: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";

/// Whether `new_mark` may have made it, on this device or another.
pub(crate) fn is_mark(mark: &str) -> bool {
    mark.len() == 6 && mark.bytes().all(|b| SIGNS.contains(&b))
}

/// Six letters and digits that no other drawer has, on whatever device.
fn new_mark<S: System>(system: &S) -> String {
    let random = system.random();
    (0..6).map(|i| char::from(SIGNS[(random >> (5 * i)) as usize % 32])).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(drive: Option<&str>, folder: Option<u128>, path: &str) -> Known {
        let (drawer, mark, graph_id) = ("home-abc".into(), "abc".into(), Some("one".into()));
        Known { drawer, mark, graph_id, drive: drive.map(String::from), folder, path: path.into() }
    }

    #[test]
    fn a_graph_is_known_again_by_what_lasts() {
        let with = |a: &Known, b: &Known, there| match a.fit(b, || there) {
            Fit::Sure => "sure",
            Fit::Likely => "likely",
            Fit::Another => "another",
        };
        let fit = |a: &Known, b: &Known| with(a, b, There::Unknown);
        let disk = known(Some("d"), Some(7), "/a");
        assert_eq!(fit(&disk, &known(Some("d"), Some(7), "/moved")), "sure");
        assert_eq!(fit(&disk, &known(Some("d"), Some(8), "/a")), "another", "a copy put in its place");
        let other_id = |known: &Known| Known { graph_id: Some("two".into()), ..known.clone() };
        assert_eq!(fit(&disk, &other_id(&disk)), "likely", "a sync service has brought another device's id");
        assert_eq!(fit(&disk, &other_id(&known(Some("d"), Some(7), "/moved"))), "another");
        assert_eq!(fit(&disk, &Known { graph_id: None, ..disk.clone() }), "sure");
        assert_eq!(fit(&disk, &known(None, Some(7), "/a")), "sure", "the system does not say the drive's number today");
        let stick = known(Some("d"), None, "/a");
        assert_eq!(fit(&stick, &stick), "sure");
        assert_eq!(fit(&stick, &other_id(&stick)), "another");
        assert_eq!(fit(&stick, &known(Some("e"), None, "/a")), "another", "another stick at the same path");
        assert_eq!(fit(&stick, &known(Some("d"), None, "/b")), "another");
        assert_eq!(with(&stick, &known(Some("d"), None, "/link"), There::Same), "sure");
        let mount = known(None, None, "/a");
        assert_eq!(fit(&mount, &mount), "likely");
        let home = known(None, Some(7), "/a");
        assert_eq!(fit(&home, &home), "sure");
        let elsewhere = known(None, Some(7), "/b");
        for (there, wanted) in [
            (There::Same, "sure"),
            (There::No, "likely"),
            (There::Still, "another"), // a copy of the whole drive
            (There::Unknown, "another"),
        ] {
            assert_eq!(with(&home, &elsewhere, there), wanted);
        }
        assert_eq!(with(&home, &other_id(&elsewhere), There::No), "another");
    }

    #[test]
    fn a_line_of_the_table_is_read_as_it_was_written() {
        for known in [known(None, None, "/with\ttab\nand \\n"), known(Some("d"), Some(7), "/a")] {
            assert_eq!(Known::from_line(known.to_line().strip_suffix('\n').unwrap()), Some(known));
        }
    }
}
