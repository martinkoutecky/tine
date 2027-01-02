//! Programs, whose turn it is, and what may befall them. A program is an ordinary function that makes ordinary blocking
//! calls on its `Env`. Before each call it stops, and the choices say who goes on: it, another, or a disaster.

use crate::calls::*;
use crate::choices::{Choices, Sort, next};
use crate::disk::{Disk, Node, Placeholder, ROOT, fail};
use crate::errno::*;
use crate::events::{Event, Happened};
use crate::settings::*;
use crate::texts::{Look, Text};
use corosensei::stack::DefaultStack;
use corosensei::{Coroutine, CoroutineResult, Yielder};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::io::{Error, Result};
use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

/// How long one call takes.
const CALL: Duration = Duration::from_micros(50);
/// 2 March 2026, 9:00.
const START: Duration = Duration::from_secs(1_772_442_000);
const STACK: usize = 1 << 20;

/// What may befall the programs in one run, and how often.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Deaths of a program under test by itself. It starts again a second later or, if others run, an hour later: they
    /// may change the files while it is off.
    pub kills: usize,
    /// All programs die, what was not flushed may be gone, and a minute later the programs under test start again.
    pub power_losses: usize,
    /// Calls of programs under test that fail, out of what their drive's `Settings::faults` names.
    pub faults: usize,
    /// The time of day is set an hour back, or a day ahead.
    pub clock_jumps: usize,
    /// A sleeper may wake while others that could run stand still: any program may be slow at any moment, for any time.
    /// Without it time only passes when all sleep or wait.
    pub laggards: bool,
    /// Whoever can go on does so in a fixed order. So few runs are left that `every` gets through all disasters.
    pub in_turn: bool,
    /// More steps than this is a failure: something goes on for ever.
    pub steps: usize,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits { kills: 0, power_losses: 0, faults: 0, clock_jumps: 0, laggards: false, in_turn: false, steps: 10_000 }
    }
}

pub(crate) struct Program {
    pub name: String,
    /// Under test; else one of the others.
    pub tested: bool,
    /// On another machine: its changes are not announced here, and it does not feel our loss of power.
    afar: bool,
    /// How often it was started again.
    life: u32,
    pub deaths: Vec<Duration>,
}

pub(crate) struct World {
    pub disk: Disk,
    pub programs: Vec<Program>,
    pub texts: Vec<Text>,
    /// Whoever writes one of these again writes only what was: `removed_for_good`.
    pub gone: Vec<String>,
    /// What each task found at a path when it last looked there, until it calls for anything but to read.
    pub looks: HashMap<usize, Look>,
    /// Something happened after which a loss of power may have other results than before.
    pub news: bool,
    pub elapsed: Duration,
    choices: Choices,
    /// Difference of the time of day from the elapsed time, in seconds.
    ahead: i64,
    running: bool,
    limits: Limits,
    steps: usize,
    handles: Vec<Option<Handle>>,
    watches: Vec<Option<Watching>>,
    notices_missed: bool,
    started: Vec<(usize, Start)>,
    random: u64,
    story: Option<Vec<String>>,
    pub events: Option<Vec<Event>>,
    /// The last call did what it was to do, whatever it answered.
    pub last_done: bool,
    /// Calls on these paths don't return before this time.
    hangs: Vec<(String, Duration)>,
    /// What the present call has to say for the story.
    detail: String,
}

type Start = Box<dyn FnOnce(&Env) + Send>;

struct Handle {
    program: usize,
    node: Node,
    write: bool,
    written: bool,
    locks: bool,
    holds: bool,
}

struct Watching {
    program: usize,
    folder: Node,
    /// Folders below it that it does not reach.
    unwatched: Vec<Node>,
    path: String,
    /// To the folder the program sees all from (`Files::inside`).
    relative: bool,
    waiting: VecDeque<(Duration, Notice)>,
}

/// The kinds of calls, as far as they fail in different ways.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Call {
    Open,
    Read,
    Write,
    Flush,
    Rename,
    Name,
    List,
    Other,
}

enum At<'a> {
    Path(&'a Path),
    Paths(&'a Path, &'a Path),
    File(usize),
}

// ---- What a program sees

/// The system as one program sees it. The methods here are for the simulation; the calls are in `Files` and `Clock`.
/// Outside of a run (`Sim::env`) it works too, at once and without oddities: to prepare a world and to look at it.
#[derive(Clone)]
pub struct Env {
    world: Arc<Mutex<World>>,
    pub(crate) program: usize,
    life: u32,
    /// Paths are relative to this folder (`Files::inside`).
    inside: Option<Node>,
}

pub struct File {
    env: Env,
    id: usize,
}

pub struct Watch {
    env: Env,
    id: usize,
}

/// Why a task stands still.
enum Wait {
    No,
    Until(Duration),
    For(Box<dyn Fn(&World) -> bool>, Option<Duration>),
    /// The same, but when it is so, this task goes before all others, and nobody chooses.
    AtOnce(Box<dyn Fn(&World) -> bool>, Option<Duration>),
}

thread_local! {
    /// The way back to the scheduler from the task that runs now; null outside.
    static CURRENT: Cell<*const Yielder<(), Wait>> = const { Cell::new(std::ptr::null()) };
    static STACKS: RefCell<Vec<DefaultStack>> = const { RefCell::new(Vec::new()) };
}

fn stand_still(wait: Wait) {
    let back = CURRENT.get();
    if !back.is_null() {
        // SAFETY: it is not null only while the coroutine it belongs to runs, and it lives as long as that.
        unsafe { (*back).suspend(wait) };
        CURRENT.set(back);
    }
}

/// Which thread of a program is running.
fn task() -> usize {
    CURRENT.get() as usize
}

/// Here `/` parts folders on every system; on Windows a path that the program has put together has `\` too.
fn slashed(path: &str) -> String {
    if cfg!(windows) { path.replace('\\', "/") } else { path.into() }
}

impl Env {
    fn lock(&self) -> MutexGuard<'_, World> {
        self.world.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn with<T>(&self, act: impl FnOnce(&mut World) -> T) -> T {
        act(&mut self.lock())
    }

    /// A killed program is being taken apart: its destructors may run, but reach nothing any more.
    fn dead(&self) -> bool {
        let w = self.lock();
        w.programs[self.program].life != self.life
    }

    /// 0 when the program runs for the first time, one more after each death: is there something to recover?
    pub fn life(&self) -> u32 {
        self.life
    }

    /// Others may go on here, as before each call. For steps of a program that are not calls to the system.
    pub fn pause(&self) {
        if !self.dead() {
            stand_still(Wait::No);
        }
    }

    /// Waits until something in the program's own memory has happened. The condition may not make calls.
    pub fn wait_for(&self, condition: impl Fn() -> bool + 'static) {
        if !self.dead() && !condition() {
            assert!(!CURRENT.get().is_null(), "nobody else can make it true");
            stand_still(Wait::For(Box::new(move |_| condition()), None));
        }
    }

    /// Waits until some file holds this, at most so long; says whether it does. The next call after the one that has
    /// brought it about is this program's, so whoever did it may be in the midst of its work.
    pub fn wait_for_text(&self, path: &str, text: &str, at_most: Duration) -> bool {
        let text = text.to_string();
        self.wait_for_file(path, move |held| held.is_some_and(|held| held.contains(&text)), at_most)
    }

    /// The same, until this is so of the file. `None`: there is none.
    pub fn wait_for_file(&self, path: &str, is_so: impl Fn(Option<&str>) -> bool + 'static, at_most: Duration) -> bool {
        let path = path.to_string();
        let is_so = move |w: &World| {
            let content = w.disk.node_at(&path, true).ok().and_then(|node| w.disk.content(node));
            is_so(content.map(String::from_utf8_lossy).as_deref())
        };
        let until = self.elapsed() + at_most;
        if !self.dead() && !self.with(|w| is_so(w)) {
            stand_still(Wait::AtOnce(Box::new(is_so), Some(until)));
        }
        self.elapsed() < until
    }

    /// Another thread of the same program, which dies with it.
    pub fn spawn(&self, thread: impl FnOnce(&Env) + Send + 'static) {
        self.with(|w| w.started.push((self.program, Box::new(thread))));
    }

    /// From now on whoever can go on does so before any time passes (`Limits::laggards`).
    pub fn nobody_lags(&self) {
        self.with(|w| w.limits.laggards = false);
    }

    /// The system has kept a change from a watch and not said so: then only who looks by himself can know (D12).
    pub fn has_missed_notices(&self) -> bool {
        self.with(|w| w.notices_missed)
    }

    /// A choice of the program or situation itself: 0 is the ordinary one.
    pub fn choose(&self, of: usize) -> usize {
        self.with(|w| w.choices.choose(Sort::Even, of))
    }

    /// A line for the story.
    pub fn say(&self, line: &str) {
        self.with(|w| w.tell(self.program, || line.to_string()));
    }

    /// The path from `/`.
    pub(crate) fn place(&self, w: &World, path: &Path, follow: bool) -> Result<String> {
        let path = &slashed(path.to_str().map_or(fail(EILSEQ), Ok)?);
        let Some(top) = self.inside else {
            return Ok(path.into());
        };
        assert!(!path.starts_with('/'), "{path} is not relative to the folder");
        let Some(above) = w.disk.path_below(ROOT, top) else {
            return fail(ENOENT);
        };
        let place = format!("{above}/{path}");
        if w.disk.leads_out(top, &place, follow) { fail(EXDEV) } else { Ok(place) }
    }

    /// The one way to the drives.
    fn call<T>(&self, call: Call, what: &str, at: At, act: impl FnOnce(&mut World) -> Result<T>) -> Result<T> {
        if self.dead() {
            return fail(EIO);
        }
        let until = self.with(|w| {
            let hangs = w.hangs_until(|w, path| self.place(w, path, false), &at);
            hangs.max((call == Call::Flush).then(|| w.flushed_at(self, &at)).flatten())
        });
        stand_still(until.map_or(Wait::No, Wait::Until));
        let mut w = self.lock();
        let w = &mut *w;
        w.elapsed += CALL;
        w.disk.now = w.time_of_day();
        w.disk.from_afar = w.programs[self.program].afar;
        let (volume, on) = match at {
            At::Path(p) | At::Paths(p, _) => (w.disk.volume_at(&self.place(w, p, false).unwrap_or_default()), None),
            At::File(id) => {
                let node = w.handle(id).node;
                (w.disk.volume_of(node), Some(node))
            }
        };
        w.last_done = false;
        let result = if on.is_some_and(|n| w.disk.is_gone(n)) {
            fail(EIO)
        } else {
            match w.fault(self.program, volume, call) {
                Some(Fault::NoSpace) => fail(ENOSPC),
                Some(Fault::Denied) => fail(EACCES),
                Some(Fault::Busy) => fail(EBUSY),
                Some(Fault::Io) => {
                    if let (Call::Flush, Some(node)) = (call, on) {
                        w.disk.flush_failed(node);
                    }
                    fail(EIO)
                }
                Some(Fault::LostAnswer) => act(w).and_then(|_| {
                    w.last_done = true;
                    fail(EIO)
                }),
                None => act(w),
            }
        };
        w.last_done |= result.is_ok();
        w.note_changes(self.program);
        w.note_destroyed(self.program);
        if matches!(call, Call::Write | Call::Flush | Call::Rename | Call::Name) {
            w.looks.remove(&task());
        }
        if w.story.is_some() {
            let on = match at {
                At::Path(p) => slashed(&p.display().to_string()),
                At::Paths(p, q) => slashed(&format!("{} -> {}", p.display(), q.display())),
                At::File(_) => {
                    let node = on.unwrap_or(ROOT);
                    w.disk.path_below(ROOT, node).unwrap_or_else(|| "a file without a name".into())
                }
            };
            let detail = std::mem::take(&mut w.detail);
            let end = result.as_ref().err().map_or(String::new(), |e| format!(": {}", error_name(e)));
            w.tell(self.program, || format!("{what} {on}{detail}{end}"));
        }
        result
    }

    // For setting up, and for what no program does by a system call

    /// Writes a whole file in one step, with the folders on the way.
    pub fn put(&self, path: &str, text: &str) {
        self.edit(path, |_| text.to_string());
    }

    /// Reads a file and writes it in one step: the kindest other program there could be. A program that loses a
    /// text to this one has only itself to blame.
    pub fn edit(&self, path: &str, edit: impl FnOnce(&str) -> String) {
        self.edit_in_one_step(path, edit, false);
    }

    /// The same, and it flushes the file and its folder in that step too: also a loss of power takes nothing of it.
    pub fn edit_for_good(&self, path: &str, edit: impl FnOnce(&str) -> String) {
        self.edit_in_one_step(path, edit, true);
    }

    fn edit_in_one_step(&self, path: &str, edit: impl FnOnce(&str) -> String, is_flushed: bool) {
        self.call(Call::Other, "edit in one step", At::Path(Path::new(path)), |w| {
            for (i, _) in path.match_indices('/').skip(1) {
                let _ = w.disk.make_folder(&path[..i]);
            }
            let old = w.disk.node_at(path, true).ok().and_then(|n| w.disk.content(n));
            let old = String::from_utf8_lossy(old.unwrap_or_default()).into_owned();
            let node = w.disk.open(path, Open { write: true, make: Make::IfMissing, empty: true, follow: true })?;
            let new = edit(&old);
            let space = w.disk.settings_mut(w.disk.volume_of(node)).space.take();
            w.disk.write(node, 0, new.as_bytes())?;
            w.meant(self.program, &old, &new);
            w.disk.settings_mut(w.disk.volume_of(node)).space = space;
            if is_flushed {
                w.disk.flush(node);
                let _ = w.disk.flush_folder(path.rsplit_once('/').map_or("/", |(folder, _)| folder)); // not every drive can
            }
            w.disk.close(node, true);
            Ok(())
        })
        .unwrap_or_else(|e| panic!("edit {path}: {e}"));
    }

    pub fn make_link(&self, path: &str, target: &str) -> Result<()> {
        self.call(Call::Other, "make link", At::Path(Path::new(path)), |w| w.disk.make_link(path, target))
    }

    /// A drive of its own at this path (whose folder must exist), or new settings for `/`.
    pub fn mount(&self, path: &str, settings: Settings) -> Result<()> {
        self.call(Call::Other, "mount", At::Path(Path::new(path)), |w| w.disk.mount(path, settings))
    }

    /// Pulls a drive out; `mount_again` takes the number.
    pub fn unmount(&self, path: &str) -> Result<usize> {
        self.call(Call::Other, "unmount", At::Path(Path::new(path)), |w| {
            let World { disk, choices, .. } = w;
            disk.unmount(path, &mut |of| choices.choose(Sort::Oddity, of))
        })
    }

    pub fn mount_again(&self, path: &str, volume: usize) -> Result<()> {
        self.call(Call::Other, "mount again", At::Path(Path::new(path)), |w| w.disk.mount_again(path, volume))
    }

    /// Changes the settings of the drive on which the path lies, for instance `space`.
    pub fn set(&self, path: &str, change: impl FnOnce(&mut Settings)) {
        self.with(|w| change(w.disk.settings_mut(w.disk.volume_at(path))));
    }

    pub fn set_allowed(&self, path: &str, read: bool, write: bool) -> Result<()> {
        self.call(Call::Other, "set permissions of", At::Path(Path::new(path)), |w| {
            let node = w.disk.node_at(path, true)?;
            w.disk.set_allowed(node, read, write);
            Ok(())
        })
    }

    /// Somebody sets the clock, by so many seconds.
    pub fn set_clock(&self, by: i64) {
        self.with(|w| w.ahead += by);
    }

    /// The drive does not answer: a call by the path of this file, by whomever, returns only after so long.
    pub fn hangs(&self, path: &str, time: Duration) {
        self.with(|w| w.hangs.push((path.into(), w.elapsed + time)));
    }

    /// The content is not here, or (with `None`) it has been fetched.
    pub fn set_placeholder(&self, path: &str, placeholder: Option<Placeholder>) -> Result<()> {
        self.call(Call::Other, "set placeholder", At::Path(Path::new(path)), |w| {
            let node = w.disk.node_at(path, true)?;
            w.disk.set_placeholder(node, placeholder);
            Ok(())
        })
    }

    /// Writes at the end of the file, wherever that is now (O_APPEND).
    pub fn append(&self, file: &File, bytes: &[u8]) -> Result<usize> {
        self.call(Call::Write, "append to", At::File(file.id), |w| {
            let node = w.handle(file.id).node;
            let at = w.disk.len(node);
            w.write(file.id, at, bytes)
        })
    }

    /// Opens a file as a scanner does on Windows: until it is closed, nobody else can open, move or remove it, if
    /// the drive's settings say so.
    pub fn hold(&self, path: &Path) -> Result<File> {
        let file = self.open(path, Open::default())?;
        self.with(|w| w.handle(file.id).holds = true);
        Ok(file)
    }

    pub fn text(&self, path: &str) -> Option<String> {
        self.bytes(path).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
    }

    pub fn bytes(&self, path: &str) -> Option<Vec<u8>> {
        let w = self.lock();
        let node = w.disk.node_at(path, true).ok()?;
        w.disk.content(node).map(<[u8]>::to_vec)
    }

    /// The paths of all files below a folder.
    pub fn files(&self, below: &str) -> Vec<String> {
        self.lock().disk.files_below(below, false).into_iter().map(|(path, _)| path).collect()
    }
}

impl Files for Env {
    type File = File;
    type Watch = Watch;

    fn inside(&self, folder: &Path) -> Result<Env> {
        let node = self.call(Call::Open, "hold open", At::Path(folder), |w| {
            let node = w.disk.node_at(&self.place(w, folder, true)?, true)?;
            if w.disk.stat(node).kind == Kind::Folder { Ok(node) } else { fail(ENOTDIR) }
        })?;
        Ok(Env { inside: Some(node), ..self.clone() })
    }

    fn drive(&self, folder: &Path) -> Result<Drive> {
        self.call(Call::Other, "ask for the drive of", At::Path(folder), |w| {
            let volume = w.disk.volume_of(w.disk.node_at(&self.place(w, folder, true)?, true)?);
            let lasting = w.disk.settings(volume).numbers != Numbers::Changing;
            Ok(Drive { number: lasting.then(|| format!("volume {volume}")), numbers_folders: lasting })
        })
    }

    fn open(&self, path: &Path, how: Open) -> Result<File> {
        let what = match how {
            Open { make: Make::New, .. } => "make",
            Open { empty: true, .. } => "open and empty",
            Open { write: true, .. } => "open to write",
            _ => "open",
        };
        let result = self.call(Call::Open, what, At::Path(path), |w| {
            let path = self.place(w, path, how.follow)?;
            w.refuse_held(self.program, &path)?;
            if !how.write {
                w.looks_at(task(), &path);
            }
            let node = w.disk.open(&path, how)?;
            let handle =
                Handle { program: self.program, node, write: how.write, written: false, locks: false, holds: false };
            w.handles.push(Some(handle));
            Ok(w.handles.len() - 1)
        });
        if how.make != Make::No || how.empty {
            self.event(&result, |w| {
                let path = self.full(w, path)?;
                let holds = w.disk.content(w.disk.node_at(&path, true).ok()?)?.to_vec();
                Some(Happened::Wrote { path, holds })
            });
        }
        Ok(File { env: self.clone(), id: result? })
    }

    fn read(&self, file: &File, at: u64, into: &mut [u8]) -> Result<usize> {
        self.call(Call::Read, "read", At::File(file.id), |w| {
            let node = w.handle(file.id).node;
            let mut n = w.disk.read(node, at, into)?;
            if n > 1 && w.disk.settings(w.disk.volume_of(node)).short_io && w.odd() {
                n /= 2;
            }
            w.detail(|| format!(" {:?}", String::from_utf8_lossy(&into[..n])));
            if n > 0 {
                w.reads_on(task(), node);
            }
            Ok(n)
        })
    }

    fn write(&self, file: &File, at: u64, bytes: &[u8]) -> Result<usize> {
        let result = self.call(Call::Write, "write", At::File(file.id), |w| w.write(file.id, at as usize, bytes));
        self.event(&result, |w| w.wrote_file(file.id));
        result
    }

    fn truncate(&self, file: &File, len: u64) -> Result<()> {
        let result = self.call(Call::Write, "truncate", At::File(file.id), |w| {
            if !w.handle(file.id).write {
                return fail(EINVAL);
            }
            w.handle(file.id).written = true;
            let node = w.handle(file.id).node;
            w.disk.truncate(node, len as usize);
            w.detail(|| format!(" to {len}"));
            Ok(())
        });
        self.event(&result, |w| w.wrote_file(file.id));
        result
    }

    fn flush(&self, file: &File) -> Result<()> {
        let result = self.call(Call::Flush, "flush", At::File(file.id), |w| {
            let node = w.handle(file.id).node;
            w.disk.flush(node);
            Ok(())
        });
        self.event(&result, |w| w.path_of(file.id).map(Happened::Flushed));
        result
    }

    fn stat_file(&self, file: &File) -> Result<Stat> {
        self.call(
            Call::Other,
            "stat open",
            At::File(file.id),
            |w| Ok(w.stat(w.handles[file.id].as_ref().unwrap().node)),
        )
    }

    fn set_modified(&self, file: &File, time: SystemTime) -> Result<()> {
        self.call(Call::Other, "set time of", At::File(file.id), |w| {
            let node = w.handle(file.id).node;
            w.disk.set_modified(node, time);
            Ok(())
        })
    }

    fn copy_permissions(&self, from: &File, to: &File) -> Result<()> {
        self.call(Call::Other, "copy permissions to", At::File(to.id), |w| {
            let (from, to) = (w.handle(from.id).node, w.handle(to.id).node);
            w.disk.copy_allowed(from, to);
            Ok(())
        })
    }

    fn flush_folder(&self, path: &Path) -> Result<()> {
        let result = self.call(Call::Flush, "flush folder", At::Path(path), |w| {
            w.news = true; // half of a rename between two folders may be kept from now on
            w.disk.flush_folder(&self.place(w, path, true)?)
        });
        self.event(&result, |w| self.full(w, path).map(Happened::Flushed));
        result
    }

    fn rename(&self, from: &Path, to: &Path, how: Rename) -> Result<()> {
        let what = match how {
            Rename::Over => "rename",
            Rename::IfFree => "rename if free",
            Rename::Swap => "swap",
        };
        let result = self.call(Call::Rename, what, At::Paths(from, to), |w| {
            let (from, to) = (self.place(w, from, false)?, self.place(w, to, false)?);
            w.refuse_held(self.program, &from)?;
            w.refuse_held(self.program, &to)?;
            if how == Rename::Over {
                w.excuse_what_came_late(self.program, task(), &to);
            }
            w.disk.rename(&from, &to, how)
        });
        self.event(&result, |w| Some(Happened::Renamed(self.full(w, from)?, self.full(w, to)?, how)));
        result
    }

    fn link(&self, file: &Path, name: &Path) -> Result<()> {
        self.call(Call::Name, "link", At::Paths(file, name), |w| {
            w.disk.link(&self.place(w, file, false)?, &self.place(w, name, false)?)
        })
    }

    fn remove(&self, path: &Path) -> Result<()> {
        let result = self.call(Call::Rename, "remove", At::Path(path), |w| {
            let path = self.place(w, path, false)?;
            w.refuse_held(self.program, &path)?;
            w.disk.remove(&path, false)
        });
        self.event(&result, |w| self.full(w, path).map(Happened::Removed));
        result
    }

    fn make_folder(&self, path: &Path) -> Result<()> {
        self.call(Call::Name, "make folder", At::Path(path), |w| w.disk.make_folder(&self.place(w, path, false)?))
    }

    fn remove_folder(&self, path: &Path) -> Result<()> {
        self.call(Call::Rename, "remove folder", At::Path(path), |w| w.disk.remove(&self.place(w, path, false)?, true))
    }

    fn list(&self, path: &Path) -> Result<Vec<Listed>> {
        let mut half = false;
        let mut found = self.call(Call::List, "list", At::Path(path), |w| {
            let path = self.place(w, path, true)?;
            let mut found = w.disk.list(&path, None)?;
            half = found.len() > 1 && w.disk.settings(w.disk.volume_at(&path)).list_in_halves;
            if half {
                found.truncate(found.len() / 2);
            }
            Ok(found)
        })?;
        if half {
            let last = found.last().map(|l| l.name.clone());
            let rest = |w: &mut World| w.disk.list(&self.place(w, path, true)?, last.as_deref());
            found.extend(self.call(Call::List, "list the rest of", At::Path(path), rest)?);
        }
        Ok(found)
    }

    fn stat(&self, path: &Path) -> Result<Stat> {
        self.call(Call::Other, "stat", At::Path(path), |w| {
            let node = w.disk.node_at(&self.place(w, path, false)?, false)?;
            Ok(w.stat(node))
        })
    }

    fn lock(&self, file: &File, wait: bool) -> Result<()> {
        loop {
            let id = file.id;
            let result = self.call(Call::Other, "lock", At::File(id), |w| {
                match w.disk.settings(w.disk.volume_of(w.handles[id].as_ref().unwrap().node)).locks {
                    Locks::Unsupported => return fail(EOPNOTSUPP),
                    Locks::Work if !w.can_lock(id) => return fail(EWOULDBLOCK),
                    _ => {}
                }
                w.handle(id).locks = true;
                Ok(())
            });
            match result {
                Err(e) if wait && e.raw_os_error() == Some(EWOULDBLOCK) && !CURRENT.get().is_null() => {
                    stand_still(Wait::For(Box::new(move |w| w.can_lock(id)), None))
                }
                result => return result,
            }
        }
    }

    fn unlock(&self, file: &File) -> Result<()> {
        self.call(Call::Other, "unlock", At::File(file.id), |w| {
            w.handle(file.id).locks = false;
            Ok(())
        })
    }

    fn watch(&self, folder: &Path) -> Result<Watch> {
        let id = self.call(Call::Other, "watch", At::Path(folder), |w| {
            let node = w.disk.node_at(&self.place(w, folder, true)?, true)?;
            if w.disk.settings(w.disk.volume_of(node)).notices.used_up {
                return fail(EMFILE);
            }
            let path = slashed(&folder.to_string_lossy()).trim_end_matches('/').to_string();
            let relative = self.inside.is_some();
            w.watches.push(Some(Watching {
                program: self.program,
                folder: node,
                unwatched: vec![],
                path,
                relative,
                waiting: VecDeque::new(),
            }));
            Ok(w.watches.len() - 1)
        })?;
        Ok(Watch { env: self.clone(), id })
    }

    fn next_notice(&self, watch: &Watch, wait: Duration) -> Option<Notice> {
        if self.dead() {
            return None;
        }
        let id = watch.id;
        let until = self.elapsed() + wait;
        stand_still(Wait::For(Box::new(move |w| w.notice_due(id).is_some_and(|due| due <= w.elapsed)), Some(until)));
        let mut w = self.lock();
        let due = w.notice_due(id).is_some_and(|due| due <= w.elapsed);
        let notice = if due { w.watches[id].as_mut()?.waiting.pop_front().map(|n| n.1) } else { None };
        w.tell(self.program, || format!("notice: {notice:?}"));
        notice
    }
}

impl Clock for Env {
    fn now(&self) -> SystemTime {
        self.lock().time_of_day()
    }

    fn elapsed(&self) -> Duration {
        self.lock().elapsed
    }

    fn sleep(&self, time: Duration) {
        if !self.dead() {
            stand_still(Wait::Until(self.elapsed() + time));
        }
    }

    fn random(&self) -> u64 {
        next(&mut self.lock().random)
    }
}

impl Threads for Env {
    fn spawn(&self, _name: &str, thread: impl FnOnce(&Env) + Send + 'static) {
        Env::spawn(self, thread);
    }

    fn wait(&self, bell: &Arc<Bell>, heard: u64, at_most: Duration) {
        if !self.dead() {
            let (bell, until) = (bell.clone(), self.elapsed() + at_most);
            stand_still(Wait::For(Box::new(move |_| bell.heard() != heard), Some(until)));
        }
    }
}

impl Drop for File {
    fn drop(&mut self) {
        self.env.with(|w| w.close(self.id));
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.env.with(|w| w.watches[self.id] = None);
    }
}

// ---- What the world does

impl World {
    pub(crate) fn steps(&self) -> usize {
        self.steps
    }

    /// The run up to now: how to have it again, and its story, if it is kept.
    pub(crate) fn so_far(&self) -> String {
        let story = self.story.as_ref().map(|s| s.join("\n  ")).unwrap_or_default();
        format!("{} steps; to run it again: {:?}\n  {story}", self.steps, self.choices.picks())
    }

    /// When a flush that begins now is over, if it takes any time.
    fn flushed_at(&self, env: &Env, at: &At) -> Option<Duration> {
        let volume = match at {
            At::Path(path) | At::Paths(path, _) => {
                self.disk.volume_at(&env.place(self, path, false).unwrap_or_default())
            }
            At::File(id) => self.disk.volume_of(self.handles[*id].as_ref().expect("it is open").node),
        };
        let takes = self.disk.settings(volume).flush_takes;
        (!takes.is_zero()).then(|| self.elapsed + takes)
    }

    fn hangs_until(&self, place: impl Fn(&World, &Path) -> Result<String>, at: &At) -> Option<Duration> {
        let hanging = self.hangs.iter().filter(|(_, until)| *until > self.elapsed);
        let paths = match at {
            At::Path(path) => [Some(*path), None],
            At::Paths(from, to) => [Some(*from), Some(*to)],
            At::File(_) => [None, None],
        };
        let is_it = |path: &str| paths.iter().flatten().any(|p| place(self, p).is_ok_and(|p| p == path));
        hanging.filter(|(path, _)| is_it(path)).map(|(_, until)| *until).max()
    }

    fn time_of_day(&self) -> SystemTime {
        let since = (START + self.elapsed).as_nanos() as i128 + self.ahead as i128 * 1_000_000_000;
        SystemTime::UNIX_EPOCH + Duration::from_nanos(since as u64)
    }

    fn handle(&mut self, id: usize) -> &mut Handle {
        self.handles[id].as_mut().expect("a file is closed only when it is dropped")
    }

    fn path_of(&self, id: usize) -> Option<String> {
        self.disk.path_below(ROOT, self.handles[id].as_ref()?.node)
    }

    fn wrote_file(&self, id: usize) -> Option<Happened> {
        let holds = self.disk.content(self.handles[id].as_ref()?.node)?.to_vec();
        Some(Happened::Wrote { path: self.path_of(id)?, holds })
    }

    fn close(&mut self, id: usize) {
        if let Some(handle) = self.handles[id].take() {
            self.disk.close(handle.node, handle.written);
        }
    }

    fn can_lock(&self, id: usize) -> bool {
        let Some(mine) = &self.handles[id] else {
            return true;
        };
        !self
            .handles
            .iter()
            .enumerate()
            .any(|(i, h)| i != id && h.as_ref().is_some_and(|h| h.locks && h.node == mine.node))
    }

    fn refuse_held(&self, program: usize, path: &str) -> Result<()> {
        let mut held = self.handles.iter().flatten().filter(|h| h.holds && h.program != program).peekable();
        if held.peek().is_none() {
            return Ok(());
        }
        let node = self.disk.node_at(path, true).ok();
        let refuses = |h: &Handle| self.disk.settings(self.disk.volume_of(h.node)).held_refuses;
        if held.any(|h| Some(h.node) == node && refuses(h)) { fail(EBUSY) } else { Ok(()) }
    }

    fn odd(&mut self) -> bool {
        self.running && self.choices.choose(Sort::Oddity, 2) == 1
    }

    fn fault(&mut self, program: usize, volume: usize, call: Call) -> Option<Fault> {
        if !self.running || self.limits.faults == 0 || !self.programs[program].tested {
            return None;
        }
        let fits = |fault: &Fault| match fault {
            Fault::NoSpace => matches!(call, Call::Write | Call::Open | Call::Name),
            Fault::Denied => matches!(call, Call::Open | Call::Rename | Call::Name | Call::List),
            Fault::Busy => matches!(call, Call::Open | Call::Rename),
            Fault::Io => matches!(call, Call::Read | Call::Write | Call::Flush | Call::List),
            Fault::LostAnswer => matches!(call, Call::Rename | Call::Name),
        };
        let faults: Vec<Fault> = self.disk.settings(volume).faults.iter().copied().filter(fits).collect();
        let picked = self.choices.choose(Sort::Oddity, faults.len() + 1);
        let fault = *faults.get(picked.checked_sub(1)?)?;
        self.limits.faults -= 1;
        Some(fault)
    }

    fn write(&mut self, id: usize, at: usize, bytes: &[u8]) -> Result<usize> {
        let Handle { node, write, .. } = *self.handle(id);
        if !write {
            return fail(EBADF);
        }
        let short = bytes.len() > 1 && self.disk.settings(self.disk.volume_of(node)).short_io && self.odd();
        let n = self.disk.write(node, at, if short { &bytes[..bytes.len() / 2] } else { bytes })?;
        self.handle(id).written = true;
        self.detail(|| format!(" at {at}: {:?}", String::from_utf8_lossy(&bytes[..n])));
        Ok(n)
    }

    fn stat(&mut self, node: Node) -> Stat {
        if self.disk.settings(self.disk.volume_of(node)).numbers == Numbers::Changing && self.odd() {
            self.disk.new_number(node);
        }
        self.disk.stat(node)
    }

    /// Tells the watches of what the call has changed, in time and rightly, or not.
    fn note_changes(&mut self, program: usize) {
        let changed = std::mem::take(&mut self.disk.changed);
        self.news |= !changed.is_empty();
        if self.programs[program].afar {
            return;
        }
        for i in 0..self.watches.len() {
            let Some(watch) = &self.watches[i] else {
                continue;
            };
            let odd = self.disk.settings(self.disk.volume_of(watch.folder)).notices;
            if odd.silent {
                continue;
            }
            for (folder, name) in &changed {
                let watch = self.watches[i].as_mut().unwrap();
                let Some(below) = self.disk.path_below(watch.folder, *folder) else {
                    continue;
                };
                let named = |path: String| {
                    Notice::At(if watch.relative { path.trim_start_matches('/').into() } else { path.into() })
                };
                let is_new_folder = |n: &Node| odd.used_up && self.disk.content(*n).is_none();
                let whole = format!("{}/{name}", self.disk.path_below(ROOT, *folder).unwrap_or_default());
                let new = self.disk.node_at(&whole, false).ok().filter(is_new_folder);
                watch.unwatched.extend(new);
                if watch.unwatched.contains(folder) {
                    continue;
                }
                if new.is_some() {
                    watch.waiting.push_back((self.elapsed, Notice::NotAll));
                }
                let folder = format!("{}{below}", watch.path);
                let (notice, whole) = (named(format!("{folder}/{name}")), named(folder));
                if watch.waiting.back().is_some_and(|w| w.1 == notice) {
                    continue; // as Linux does with two alike
                }
                let kinds = [(odd.missing, 1), (odd.doubled, 2), (odd.late, 3), (odd.merged, 4), (odd.overflow, 5)];
                let kinds: Vec<usize> = kinds.iter().filter(|k| k.0 && self.running).map(|k| k.1).collect();
                let picked = self.choices.choose(Sort::Oddity, kinds.len() + 1);
                let mut put = |later: u64, notice: Notice| {
                    let due = self.elapsed + Duration::from_secs(later);
                    let place = watch.waiting.partition_point(|w| w.0 <= due);
                    watch.waiting.insert(place, (due, notice));
                };
                match picked.checked_sub(1).map_or(0, |p| kinds[p]) {
                    0 => put(0, notice),
                    1 => self.notices_missed = true,
                    2 => {
                        put(0, notice.clone());
                        put(0, notice);
                    }
                    3 => put(3, notice),
                    4 => put(0, whole),
                    _ => watch.waiting = VecDeque::from([(self.elapsed, Notice::Everywhere)]),
                }
            }
        }
    }

    fn notice_due(&self, id: usize) -> Option<Duration> {
        self.watches[id].as_ref()?.waiting.front().map(|w| w.0)
    }

    fn detail(&mut self, detail: impl FnOnce() -> String) {
        if self.story.is_some() {
            self.detail = detail();
        }
    }

    fn tell(&mut self, program: usize, line: impl FnOnce() -> String) {
        if let Some(story) = &mut self.story {
            let at = self.elapsed.as_secs_f64();
            story.push(format!("{at:10.5} {}: {}", self.programs[program].name, line()));
        }
    }

    /// The system takes back what the program had.
    fn end_life(&mut self, program: usize) {
        self.programs[program].life += 1;
        self.programs[program].deaths.push(self.elapsed);
        for id in 0..self.handles.len() {
            if self.handles[id].as_ref().is_some_and(|h| h.program == program) {
                self.close(id);
            }
        }
        for watch in &mut self.watches {
            watch.take_if(|w| w.program == program);
        }
    }

    fn lose_power(&mut self) {
        let World { disk, choices, .. } = self;
        disk.volumes().for_each(|v| disk.lose_power(v, &mut |of| choices.choose(Sort::Oddity, of)));
    }
}

fn error_name(e: &Error) -> String {
    let names = [
        (EACCES, "EACCES"),
        (EBADF, "EBADF"),
        (EBUSY, "EBUSY"),
        (EEXIST, "EEXIST"),
        (EINVAL, "EINVAL"),
        (EIO, "EIO"),
        (EISDIR, "EISDIR"),
        (ELOOP, "ELOOP"),
        (ENAMETOOLONG, "ENAMETOOLONG"),
        (ENOENT, "ENOENT"),
        (ENOSPC, "ENOSPC"),
        (ENOTDIR, "ENOTDIR"),
        (ENOTEMPTY, "ENOTEMPTY"),
        (EWOULDBLOCK, "EWOULDBLOCK"),
        (EXDEV, "EXDEV"),
    ];
    names.iter().find(|n| Some(n.0) == e.raw_os_error()).map_or_else(|| e.to_string(), |n| n.1.into())
}

// ---- Whose turn it is

type Main = Rc<dyn Fn(&Env)>;

/// One run of one world.
pub struct Sim {
    world: Arc<Mutex<World>>,
    pub limits: Limits,
    mains: Vec<Option<Main>>,
    tasks: Vec<Task>,
    /// The program that made the last step, and its task.
    last: (usize, u64),
    next_task: u64,
}

struct Task {
    id: u64,
    program: usize,
    coroutine: Option<Coroutine<(), Wait, (), DefaultStack>>,
    wait: Wait,
}

enum Disaster {
    /// The program, and how long it is off.
    Kill(usize, Duration),
    PowerLoss,
    Clock(i64),
}

impl Sim {
    pub(crate) fn new(choices: Choices, story: bool) -> Sim {
        let world = World {
            disk: Disk::new(SystemTime::UNIX_EPOCH + START),
            programs: Vec::new(),
            texts: Vec::new(),
            gone: Vec::new(),
            looks: HashMap::new(),
            news: false,
            elapsed: Duration::ZERO,
            choices,
            ahead: 0,
            running: false,
            limits: Limits::default(),
            steps: 0,
            handles: Vec::new(),
            watches: Vec::new(),
            notices_missed: false,
            started: Vec::new(),
            random: 1,
            story: story.then(Vec::new),
            events: None,
            last_done: false,
            hangs: vec![],
            detail: String::new(),
        };
        let mut sim = Sim {
            world: Arc::new(Mutex::new(world)),
            limits: Limits::default(),
            mains: Vec::new(),
            tasks: Vec::new(),
            last: (0, 0),
            next_task: 0,
        };
        sim.add("before", false, false, None);
        crate::hangs::watch(&sim.world);
        sim
    }

    pub(crate) fn world(&self) -> MutexGuard<'_, World> {
        self.world.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The world outside of a run, as somebody named "before" sees it.
    pub fn env(&self) -> Env {
        Env { world: self.world.clone(), program: 0, life: 0, inside: None }
    }

    pub fn choose(&self, of: usize) -> usize {
        self.env().choose(of)
    }

    /// A program under test. It can be killed, and starts again after a death: `Env::life` says for the how manyth time.
    pub fn program(&mut self, name: &str, main: impl Fn(&Env) + 'static) {
        self.add(name, true, false, Some(Rc::new(main)));
    }

    /// Another program on this machine. It dies only with the power, and does not come back.
    pub fn other(&mut self, name: &str, main: impl Fn(&Env) + 'static) {
        self.add(name, false, false, Some(Rc::new(main)));
    }

    /// A program on another machine that has the same drive.
    pub fn afar(&mut self, name: &str, main: impl Fn(&Env) + 'static) {
        self.add(name, false, true, Some(Rc::new(main)));
    }

    fn add(&mut self, name: &str, tested: bool, afar: bool, main: Option<Main>) {
        let program = Program { name: name.into(), tested, afar, life: 0, deaths: Vec::new() };
        self.world().programs.push(program);
        self.mains.push(main);
    }

    /// Runs all programs added since the last run to their ends. All that was prepared is on the medium before.
    /// Fails if some wait for ever, or go on for ever.
    pub fn run(&mut self) -> std::result::Result<(), String> {
        assert!(self.tasks.is_empty(), "a run that failed can't go on");
        {
            let mut w = self.world();
            w.disk.keep_all();
            w.limits = self.limits;
            w.running = true;
            w.news = false;
        }
        for program in 0..self.mains.len() {
            if self.world().programs[program].life == 0 {
                self.start(program, Wait::No);
            }
        }
        loop {
            let started = std::mem::take(&mut self.world().started);
            for (program, start) in started {
                self.add_task(program, Wait::No, start);
            }
            if let Some(disaster) = self.disaster() {
                self.strike(disaster);
                continue;
            }
            let Some(turn) = self.whose_turn()? else {
                break;
            };
            self.step(turn);
            let mut w = self.world();
            w.steps += 1;
            if w.steps > w.limits.steps {
                return Err(format!("no end after {} steps", w.limits.steps));
            }
        }
        self.mains.iter_mut().for_each(|m| *m = None);
        self.world().running = false;
        Ok(())
    }

    fn start(&mut self, program: usize, wait: Wait) {
        if let Some(main) = self.mains[program].clone() {
            self.add_task(program, wait, move |env: &Env| main(env));
        }
    }

    fn add_task(&mut self, program: usize, wait: Wait, main: impl FnOnce(&Env) + 'static) {
        let env = Env { world: self.world.clone(), program, life: self.world().programs[program].life, inside: None };
        let stack =
            STACKS.with_borrow_mut(Vec::pop).unwrap_or_else(|| DefaultStack::new(STACK).expect("memory for a stack"));
        let coroutine = Coroutine::with_stack(stack, move |back: &Yielder<(), Wait>, ()| {
            CURRENT.set(back);
            main(&env);
        });
        self.next_task += 1;
        self.tasks.push(Task { id: self.next_task, program, coroutine: Some(coroutine), wait });
    }

    fn step(&mut self, turn: usize) {
        let task = &mut self.tasks[turn];
        self.last = (task.program, task.id);
        let coroutine = task.coroutine.as_mut().expect("only `drop` takes it");
        let result = coroutine.resume(());
        CURRENT.set(std::ptr::null());
        match result {
            CoroutineResult::Yield(wait) => task.wait = wait,
            CoroutineResult::Return(()) => drop(self.tasks.remove(turn)),
        }
    }

    /// The task that goes on. Time passes only here (and a little with each call).
    fn whose_turn(&mut self) -> std::result::Result<Option<usize>, String> {
        let mut w = self.world.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            let now = w.elapsed;
            let ready = |t: &Task| match &t.wait {
                Wait::No => true,
                Wait::Until(time) => *time <= now,
                Wait::For(condition, until) | Wait::AtOnce(condition, until) => {
                    until.is_some_and(|u| u <= now) || condition(&w)
                }
            };
            let mut able: Vec<usize> = (0..self.tasks.len()).filter(|i| ready(&self.tasks[*i])).collect();
            if let Some(first) = able.iter().find(|i| matches!(self.tasks[**i].wait, Wait::AtOnce(..))) {
                return Ok(Some(*first));
            }
            // the same goes on, else the next after it
            let next = able.iter().position(|i| self.tasks[*i].id >= self.last.1).unwrap_or(0);
            able.rotate_left(next);

            let times = self.tasks.iter().filter_map(|t| match t.wait {
                Wait::Until(time) | Wait::For(_, Some(time)) | Wait::AtOnce(_, Some(time)) => Some(time),
                _ => None,
            });
            let notices = (0..w.watches.len()).filter_map(|id| w.notice_due(id));
            let later = times.chain(notices).filter(|t| *t > now).min();
            if able.is_empty() {
                let Some(later) = later else {
                    let waiting: Vec<&str> = self.tasks.iter().map(|t| &*w.programs[t.program].name).collect();
                    return if waiting.is_empty() {
                        Ok(None)
                    } else {
                        Err(format!("waits for ever: {}", waiting.join(", ")))
                    };
                };
                w.elapsed = later;
                continue;
            }
            let laggards = w.limits.laggards && later.is_some();
            let ways = if w.limits.in_turn { 1 } else { able.len() + usize::from(laggards) };
            let picked = w.choices.choose(Sort::Turn, ways);
            if picked < able.len() {
                return Ok(Some(able[picked]));
            }
            w.elapsed = later.unwrap();
            // those that could go on have stood still; now a sleeper goes first
            let woken = |t: &Task| matches!(t.wait, Wait::Until(time) | Wait::For(_, Some(time)) | Wait::AtOnce(_, Some(time)) if time == w.elapsed);
            if let Some(i) = self.tasks.iter().position(woken) {
                return Ok(Some(i));
            }
        }
    }

    /// Offered only where it could matter: a kill after a step of the program, or after something changed, or while others see its lock; a loss
    /// of power after something changed.
    fn disaster(&mut self) -> Option<Disaster> {
        let mut w = self.world();
        let w = &mut *w;
        let mut all = Vec::new();
        let runs = |p: usize| self.tasks.iter().any(|t| t.program == p);
        let tested_stepped = w.programs[self.last.0].tested && runs(self.last.0);
        if w.limits.power_losses > 0 && w.news {
            all.push(Disaster::PowerLoss);
        }
        if w.limits.kills > 0 {
            let locks = |p: usize| w.handles.iter().flatten().any(|h| h.program == p && h.locks);
            let able = |p: &usize| w.programs[*p].tested && runs(*p) && (*p == self.last.0 || w.news || locks(*p));
            for p in (0..w.programs.len()).filter(able) {
                all.push(Disaster::Kill(p, Duration::from_secs(1)));
                if self.tasks.iter().any(|t| t.program != p) {
                    all.push(Disaster::Kill(p, Duration::from_secs(3600)));
                }
            }
        }
        if w.limits.clock_jumps > 0 && tested_stepped {
            all.extend([Disaster::Clock(-3600), Disaster::Clock(86400)]);
        }
        w.news = false;
        match w.choices.choose(Sort::Disaster, all.len() + 1) {
            0 => None,
            picked => Some(all.swap_remove(picked - 1)),
        }
    }

    fn strike(&mut self, disaster: Disaster) {
        match disaster {
            Disaster::Clock(by) => {
                let mut w = self.world();
                w.limits.clock_jumps -= 1;
                w.ahead += by;
                w.tell(0, || format!("---- the clock is set by {by} s"));
            }
            Disaster::Kill(program, off) => {
                let mut w = self.world();
                w.limits.kills -= 1;
                w.tell(program, || "---- is killed".into());
                w.happened(program, true, || Some(Happened::Killed));
                let again = w.elapsed + off;
                drop(w);
                self.kill(program);
                self.start(program, Wait::Until(again));
            }
            Disaster::PowerLoss => {
                let mut w = self.world();
                w.limits.power_losses -= 1;
                w.tell(0, || "---- the power is lost".into());
                let near: Vec<usize> = (1..w.programs.len()).filter(|p| !w.programs[*p].afar).collect();
                w.forgive_unflushed();
                w.handles.iter_mut().flatten().for_each(|h| h.written = false); // closing flushes nothing now
                drop(w);
                near.iter().for_each(|p| self.kill(*p));
                let mut w = self.world();
                w.lose_power();
                let left =
                    w.disk.files_below("/", false).into_iter().map(|(path, holds)| (path, holds.to_vec())).collect();
                w.happened(0, true, || Some(Happened::PowerLost(left)));
                w.elapsed += Duration::from_secs(60);
                let tested: Vec<usize> = near.into_iter().filter(|p| w.programs[*p].tested).collect();
                drop(w);
                tested.into_iter().for_each(|p| self.start(p, Wait::No));
                let mut w = self.world();
                let left: Vec<String> = shown(&w.disk);
                w.tell(0, || format!("---- and is back. {}", left.join(" ")));
            }
        }
    }

    fn kill(&mut self, program: usize) {
        self.world().end_life(program);
        self.world().started.retain(|s| s.0 != program);
        self.tasks.retain(|t| t.program != program);
    }

    /// The choices, the steps and the story of the run.
    pub(crate) fn end(mut self) -> (Choices, usize, Vec<String>) {
        CURRENT.set(std::ptr::null());
        (0..self.mains.len()).for_each(|p| self.kill(p));
        let mut w = self.world();
        let left = shown(&w.disk);
        let mut story = w.story.take().unwrap_or_default();
        story.push(format!("in the end: {}", left.join(" ")));
        (std::mem::replace(&mut w.choices, Choices::given(Vec::new())), w.steps, story)
    }
}

fn shown(disk: &Disk) -> Vec<String> {
    let files = disk.files_below("/", false).into_iter();
    files.map(|(path, c)| format!("{path} {:?}", String::from_utf8_lossy(&c[..c.len().min(200)]))).collect()
}

/// Never built into its caller: on Windows the whole process ended there without a word, or did not, by how the code around
/// this call was laid out (`deleted_unsaved`, four times of four).
#[inline(never)]
fn unwind(coroutine: &mut Coroutine<(), Wait, ()>) {
    coroutine.force_unwind();
}

/// Ends the task: a coroutine that is not at its end is unwound, so that the program's destructors run.
impl Drop for Task {
    fn drop(&mut self) {
        if let Some(mut coroutine) = self.coroutine.take() {
            if !coroutine.done() {
                unwind(&mut coroutine);
            }
            STACKS.with_borrow_mut(|s| s.push(coroutine.into_stack()));
        }
    }
}
