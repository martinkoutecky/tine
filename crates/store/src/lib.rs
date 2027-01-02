//! The one writer: the only code that creates, changes, moves or deletes a file. design/14-store.md
//!
//! It knows paths, bytes and errands. Whoever wants a file changed logs an errand, and the store does the rest by
//! itself. Every call returns at once; what comes of it is sent as a `Message`.
//!
//! `desk` decides what is done next and makes no call to the system; `lanes` are the threads that ask it. `errand` is the
//! way of one text into its file (D3, D5), `log` the files of the log and `line` what stands in them, `drawer` Tine's own
//! folder, `graph` the user's, `eyes` looks, `add` puts in files, `trash` lists what was deleted and brings it back, `part`
//! reads parts of them, `backup` copies all notes, `history` keeps what stood in the files. `guide` makes the
//! Guide, and `first_copy` copies somebody's folder before anything is written there. `machine` is the real system (Windows:
//! `machine_windows`), `clock` its time and threads, and `watch` its notices; the simulator is another.

mod add;
mod backup;
mod clock;
mod desk;
mod drawer;
mod errand;
mod eyes;
mod first_copy;
mod git_files;
mod graph;
mod guide;
mod history;
mod inventory;
pub use inventory::Inventory;
mod lanes;
mod line;
mod log;
#[cfg_attr(windows, path = "machine_windows.rs")]
mod machine;
mod opening;
pub mod outside;
mod part;
mod site;
mod text;
mod trash;
mod unused;
pub use unused::Named;
mod watch;
mod words;

/// Its tests see what stands in the log, and use the caller of the tests outside, who knows this crate by its name.
#[cfg(test)]
mod beside_the_model;
#[cfg(test)]
mod costs;
#[cfg(test)]
extern crate self as store;

pub use add::{in_two, numbered};
pub use backup::is_a_note;
pub use history::texts_in;
pub use opening::Sizes;
pub use part::{Part, Parts};
pub use trash::was_of;
pub use words::*;

use calls::System;
use desk::{BackupJob, Desk};
use drawer::Own;
use lanes::Shared;
use std::io::Read;
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::Duration;

/// Where the texts lie that are to be swapped in, and those that were swapped out, below the graph's folder.
const TEMPS: &str = "logseq/.tine-tmp";
const TRASH: &str = "logseq/.recycle";

/// The writer of one graph. When it is dropped, it finishes the call it is at, lets the lock go and sends `Closed`.
/// What is still owed stays owed, in the log: to have it done before, `hurry` and wait for `Quiet`.
pub struct Store {
    shared: Arc<Shared>,
    parts: Parts,
    own: Own,
    now: Box<dyn Fn() -> desk::Moment + Send + Sync>,
}

/// Opens a graph on this computer. `drawers`: Tine's folder of drawers. Messages go to `queue` from now on.
pub fn open<M: From<Message> + Send + 'static>(
    graph: &Path,
    drawers: &Path,
    may_lack_lock: bool,
    queue: Sender<M>,
) -> Result<(Store, Opened), NotOpened> {
    let sizes = Sizes {
        save_takes: asked_ms("TINE_TEST_SAVE_MS").unwrap_or_default(),
        young: asked_ms("TINE_TEST_YOUNG_MS").unwrap_or(Sizes::USUAL.young),
        ..Sizes::USUAL
    };
    let asked = |name| std::env::var(name).ok().filter(|_| cfg!(debug_assertions));
    let first_copy = std::env::var("TINE_TEST_COPY").map_or(true, |copy| copy != "no").then(|| first_copy::ForTests {
        room: asked("TINE_TEST_COPY_ROOM").and_then(|room| room.parse().ok()),
        takes: asked_ms("TINE_TEST_COPY_MS").unwrap_or_default(),
    });
    open_with(machine::Machine::default(), graph, drawers, may_lack_lock, queue, sizes, first_copy)
}

/// For the tests of the whole app, which want to see what is there while a file is saved, and what comes after ten minutes.
fn asked_ms(name: &str) -> Option<Duration> {
    let asked = std::env::var(name).ok().filter(|_| cfg!(debug_assertions))?;
    asked.parse().ok().map(Duration::from_millis)
}

/// The same in any world of files: this is how the simulator runs it. Nothing is copied before the first write there.
pub fn open_in<S: System, M: From<Message> + Send + 'static>(
    system: S,
    graph: &Path,
    drawers: &Path,
    may_lack_lock: bool,
    queue: Sender<M>,
    sizes: Sizes,
) -> Result<(Store, Opened), NotOpened> {
    open_with(system, graph, drawers, may_lack_lock, queue, sizes, None)
}

fn open_with<S: System, M: From<Message> + Send + 'static>(
    system: S,
    graph: &Path,
    drawers: &Path,
    may_lack_lock: bool,
    queue: Sender<M>,
    sizes: Sizes,
    first_copy: Option<first_copy::ForTests>,
) -> Result<(Store, Opened), NotOpened> {
    let (shared, parts, own, opened) =
        opening::open(system.clone(), graph, drawers, may_lack_lock, queue, sizes, first_copy)?;
    let now = Box::new(move || lanes::moment_of(&system));
    Ok((Store { shared, parts, own, now }, opened))
}

impl Store {
    fn ask<T>(&self, what: impl FnOnce(&mut Desk) -> T) -> T {
        self.shared.at_desk(what)
    }

    /// D2, D4. An entry that takes something in has to be handed in before anything else about these files.
    pub fn log(&self, entry: Entry) -> Logging {
        self.ask(|desk| desk.log(entry))
    }

    /// These errands never happen (D10): all of them, or none if one is done already, or if a later one that is not among
    /// them was built on one. The answer names them, or nothing. Always possible, also with a full disk.
    pub fn void(&self, errands: &[Number]) -> Ticket {
        self.ask(|desk| desk.void(errands))
    }

    /// The log cannot take a change of one file: it is saved all the same, and afterwards the log says that what was owed
    /// for this file before is void (D10). If it fails it is tried again, until a newer call for the same file, or an
    /// entry for it that is flushed. Not for deletions: the caller refuses those while the log takes nothing.
    pub fn loose(&self, errand: Errand) -> Number {
        let now = (self.now)();
        self.ask(|desk| desk.loose(errand, now))
    }

    /// Carries out what is owed for these files, or for all, without the pause of D10.
    pub fn hurry(&self, files: Option<&[FilePath]>) {
        self.ask(|desk| desk.hurry(files));
    }

    /// D10: these files are to hold more than any errand in the log says, and that comes soon; or not any more.
    pub fn goes_on(&self, files: &[&FilePath], goes_on: bool) {
        self.shared.tell_desk(|desk| desk.goes_on(files, goes_on));
    }

    /// T3: is the file as it was last seen? It is read only if there is a sign that it is not.
    pub fn look(&self, files: &[FilePath]) -> Ticket {
        self.ask(|desk| desk.look(files))
    }

    /// D12, when Tine comes to the front: all files that were ever read, these first. Only changes are told.
    pub fn look_everywhere(&self, first: &[FilePath]) {
        let now = (self.now)();
        self.ask(|desk| desk.look_everywhere(first, now));
    }

    /// D12: lists the graph anew and reads every file that was ever read, whatever its length and time say, these first.
    /// Answered like a look; what has come before is told before.
    pub fn reread(&self, first: &[FilePath]) -> Ticket {
        let now = (self.now)();
        self.ask(|desk| desk.reread(first, now))
    }

    /// A mark that changes with every change of the graph, ours or another's. `None`: nobody can tell, or a file is owed.
    pub fn changes_so_far(&self) -> Option<(u64, u32)> {
        self.ask(|desk| desk.changes_so_far())
    }

    /// In this order, one message for each.
    pub fn read(&self, files: &[FilePath]) {
        self.ask(|desk| desk.read(files));
    }

    /// For files that are no notes (M9). They need not be held beyond a read.
    pub fn parts(&self) -> Parts {
        self.parts.clone()
    }

    /// Where the doors keep what belongs to this graph on this device.
    pub fn own(&self) -> Own {
        self.own.clone()
    }

    /// What was cut last, for the next start (D11).
    pub fn keep_last_cut(&self, what: Unplaced) -> Ticket {
        self.ask(|desk| desk.log(Entry { last_cut: Some(what), ..Entry::default() }).ticket)
    }

    pub fn kept(&self) -> Ticket {
        self.ask(Desk::kept)
    }

    /// These pages, called as in `Unplaced::belongs_to`, have other names from now on: their kept texts go along, as their
    /// history does with `Entry::moved`.
    pub fn renamed(&self, names: &[(String, String)]) {
        self.ask(|desk| desk.renamed(names));
    }

    /// The id of a text that is to be kept.
    pub fn names_kept(&self) -> KeptId {
        self.ask(|desk| KeptId(desk.number()))
    }

    /// Only because the user said so (D11).
    pub fn forget(&self, text: KeptId) -> Ticket {
        self.ask(|desk| desk.forget(text))
    }

    /// Puts a file into `assets/`, under this name or, if it is taken, one like it; the very same
    /// bytes under such a name are not stored twice. Only when `Added` has come may a link to it be written. `content` must not wait for anybody, as the lock is not let go before a read of it returns; as long as
    /// nothing has come it says `Interrupted`, and is asked again unless the graph is being closed.
    /// `approved`: what `outside::attachments` has given, if the user agreed to it. Without that, or if the link leads
    /// elsewhere by now, nothing is written through it, and the answer is `LeadsOut`.
    pub fn add(&self, name: &str, content: Box<dyn Read + Send>, approved: Option<&Path>) -> Ticket {
        self.ask(|desk| desk.add(name, content, approved.map(Path::to_path_buf)))
    }

    /// What lies in the graph's trash, this device's and others'.
    pub fn trash(&self) -> Ticket {
        self.ask(Desk::trash)
    }

    /// Brings a file out of the trash: to this path or, if there is one already, to a name like it. What it says is told
    /// as any other file that has come. `name`: as `trash` gives it.
    pub fn put_back(&self, name: &str, to: FilePath) -> Ticket {
        self.ask(|desk| desk.put_back(name, to))
    }

    /// Brings a file that is no note into the trash, unless some file of the graph names it or can't be read, or it lies outside.
    /// What is still owed to a file isn't looked at, nor what is written there meanwhile.
    pub fn discard(&self, path: FilePath) -> Ticket {
        self.ask(|desk| desk.discard(path))
    }

    /// Copies all notes as they are in their files: what is still owed is not in it, so `hurry` and wait for `Quiet`
    /// before (D11). If nothing has changed since the last backup, that one is the answer.
    pub fn backup(&self, wish: BackupWish) -> Ticket {
        self.ask(|desk| desk.about_backups(BackupJob::Make(wish)))
    }

    /// The oldest first.
    pub fn backups(&self) -> Ticket {
        self.ask(|desk| desk.about_backups(BackupJob::List))
    }

    /// All its files, or this one, to be put back by errands. Not if anything in it is damaged. `drawer`: of another graph, or
    /// of this one before it moved, as `backups_of_others` says.
    pub fn read_backup(&self, drawer: Option<&str>, name: &str, only: Option<&FilePath>) -> Ticket {
        self.ask(|desk| desk.about_backups(BackupJob::Read(drawer.map(String::from), name.into(), only.cloned())))
    }

    /// Which backups of this graph hold a text of this file.
    pub fn in_backups(&self, path: &FilePath) -> Ticket {
        self.ask(|desk| desk.about_backups(BackupJob::ThatHold(path.clone())))
    }

    /// The backups of all other graphs, also of those that have moved or are gone (chapter 12).
    pub fn backups_of_others(&self) -> Ticket {
        self.ask(|desk| desk.about_backups(BackupJob::OfOthers))
    }

    /// Only because the user said so, who has given that graph up; not if somebody has it open. The answer is `Shelves`:
    /// those that are left.
    pub fn remove_backups_of(&self, drawer: &str) -> Ticket {
        self.ask(|desk| desk.about_backups(BackupJob::RemoveAllOf(drawer.into())))
    }

    /// Files that are no pages, and of which nothing is owed, are to hold this; what they hold now goes to the trash. Each
    /// is whole at any moment. `note` is written down before the first of them, and is `Opened::noted` until `strike`; if it
    /// can't be, no file changes.
    pub fn replace(&self, files: Vec<(FilePath, Arc<[u8]>)>, note: Arc<[u8]>) -> Ticket {
        self.ask(|desk| desk.replace(files, note))
    }

    /// What the note is about has come to its end. There is no answer, and it may be lost if this process ends.
    pub fn strike(&self) {
        self.ask(|desk| desk.strike());
    }

    /// Only because the user said so. The answer is `Backups`: those that are left.
    pub fn remove_backup(&self, name: &str) -> Ticket {
        self.ask(|desk| desk.about_backups(BackupJob::Remove(name.into())))
    }

    /// How far back the texts go that Tine wrote or wrote over, of all pages or of one. Those of the last minutes stand in
    /// the logs and are not counted.
    pub fn history(&self, page: Option<&FilePath>) -> Ticket {
        self.ask(|desk| desk.history(page))
    }

    /// The texts of one page, those in the history and those that still stand in the logs; also what it had before it was
    /// renamed here (`Entry::moved`).
    pub fn versions(&self, page: &FilePath, reading: Reading) -> Ticket {
        self.ask(|desk| desk.versions(page, reading))
    }

    /// Is one of these texts of other programs word for word an older one that the history has? Then what Tine wrote after it
    /// went, however long ago. `words`: how often each stands in a text. Asked of what the logs have given up, so after they
    /// are sorted; of a page of which only the history knows what stood there, it costs a file's name unless something else
    /// stands there now.
    pub fn took_back(&self, all: Vec<Older>, words: fn(&FilePath, &[u8]) -> Words) -> Ticket {
        self.ask(|desk| desk.took_back(all, words))
    }

    /// `Err` if it has been let go meanwhile.
    pub fn read_version(&self, page: &FilePath, id: &VersionId) -> Ticket {
        self.ask(|desk| desk.version(page, id))
    }

    /// Only because the user said so: the history and the kept texts go, all or those of one page, which has this path and
    /// whose kept texts belong to this name. What is owed for them is done first, and what was swapped out has gone, so the
    /// answer takes its time; if this process ends before, the next one does it. Not the trash and the backups. The answer is `Emptied`, or `Failed`, and then not all is gone.
    pub fn empty(&self, page: Option<&FilePath>, belongs_to: &str) -> Ticket {
        self.ask(|desk| desk.empty(page, belongs_to))
    }

    /// The user has read where the copy before the first write is (`FirstCopy::Whole`), or goes on without it or what is still
    /// missing in it (`Stuck`). It is never made again.
    pub fn strike_copy(&self) {
        self.ask(Desk::strike_copy);
    }

    /// Nothing may be written into the graph yet, by nobody: the copy before the first write isn't made.
    pub fn waits_for_copy(&self) -> bool {
        self.ask(|desk| desk.waits_for_copy())
    }

    /// What is not in the files yet, in the order it was wished.
    pub fn owed(&self) -> Vec<Debt> {
        let now = (self.now)();
        self.ask(|desk| desk.owed(now))
    }

    /// Where others find this process (N2).
    pub fn set_address(&self, address: &str) {
        self.ask(|desk| desk.set_address(address));
    }

    pub fn close(self) {}
}

impl Drop for Store {
    fn drop(&mut self) {
        self.ask(Desk::close);
    }
}
