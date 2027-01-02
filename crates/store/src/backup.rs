//! Backups: zips of all notes, which any program can open (14, M7; chapter 12). Each holds `tine-backup.json`, which says
//! what is in it. The next one reads every file, whatever its time says, and takes over the packed bytes of those that hold
//! the same.

use crate::drawer::make_folder;
use crate::eyes::{self, There};
use crate::graph::{Graph, Seen};
use crate::log::is_missing;
use crate::text::print_of;
use crate::{BackedUp, Backup, BackupState, BackupWish, FilePath, Hindrance, InBackup, Why};
use calls::{Files, Kind, Make, Open, Rename, System};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, BufReader, BufWriter, Error, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use zip::result::ZipError;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

const CONTENTS: &str = "tine-backup.json";
/// Of `tine-backup.json`. A higher one was made by a newer Tine.
const FORMAT: u32 = 1;
/// A file that is being written is read again so often, after such a pause.
const TRIES: usize = 5;
const PAUSE: Duration = Duration::from_millis(200);
/// The newest ones, which stay whatever their days.
const STAY: usize = 3;
/// In seconds.
const DAY: u64 = 86400;

/// What stands in `tine-backup.json`, all but the format itself, which is read first.
#[derive(Default, Serialize, Deserialize)]
struct Contents {
    format: u32,
    /// Milliseconds since 1970.
    made: u64,
    why: String,
    lasting: bool,
    files: Vec<Copied>,
    missing: Vec<String>,
}

#[derive(Deserialize)]
struct Format {
    format: u32,
}

/// One file as it was when it was copied.
#[derive(PartialEq, Serialize, Deserialize)]
struct Copied {
    path: String,
    print: String,
    len: u64,
}

impl Copied {
    fn new(path: &FilePath, text: &[u8]) -> Copied {
        Copied { path: path.to_string(), print: print(text), len: text.len() as u64 }
    }
}

/// The folder with the backups of one graph, whether that is open or gone.
pub(crate) struct Shelf<'a, S> {
    pub(crate) system: &'a S,
    pub(crate) folder: &'a Path,
    /// Asked before each file.
    pub(crate) may_go_on: &'a dyn Fn() -> Result<(), Why>,
}

/// Makes the backups of the open graph.
pub(crate) struct Backups<'a, S> {
    pub(crate) shelf: Shelf<'a, S>,
    pub(crate) graph: &'a Graph<S>,
}

/// The shelves of all graphs lie here, each under the name of its drawer.
pub(crate) fn shelves(drawers: &Path) -> PathBuf {
    drawers.join("backups")
}

/// Only one that is there: the name comes from the caller.
pub(crate) fn shelf_of<S: Files>(system: &S, shelves: &Path, drawer: &str) -> io::Result<PathBuf> {
    let is_one = system.list(shelves)?.iter().any(|l| l.name == drawer && l.kind == Kind::Folder);
    is_one.then(|| shelves.join(drawer)).ok_or(ErrorKind::NotFound.into())
}

type Archive<S> = ZipArchive<BufReader<InZip<S>>>;

/// An older backup, to take over from it what has not changed.
struct Old<S: System> {
    archive: Archive<S>,
    /// With their places in the archive.
    files: BTreeMap<String, Copied>,
    backup: Backup,
}

impl<S: System> Shelf<'_, S> {
    /// The oldest first.
    pub(crate) fn list(&self) -> Result<Vec<Backup>, Why> {
        let mut names = self.names()?;
        names.retain(|name| name.ends_with(".zip"));
        names.sort_unstable();
        Ok(names.into_iter().map(|name| self.what_is(name)).collect())
    }

    /// All its files or this one, each compared with what is said of it.
    pub(crate) fn read(&self, name: &str, only: Option<&FilePath>) -> Result<BackedUp, Why> {
        let mut archive = self.open(&self.path_of(name)?)?;
        let contents = contents_of(&mut archive)?;
        let mut files = vec![];
        for copied in contents.files.iter().filter(|c| only.is_none_or(|only| c.path == only.as_str())) {
            (self.may_go_on)()?;
            let text = read_entry(&mut archive, &copied.path)?;
            match FilePath::new(&copied.path) {
                Some(path) if print(&text) == copied.print => files.push((path, text.into())),
                _ => return Err(damaged().into()),
            }
        }
        Ok(BackedUp { files, missing: contents.missing })
    }

    /// Which of them hold a text of this file. Of one that can't be read nobody knows it, and the list of all says so.
    pub(crate) fn that_hold(&self, path: &FilePath) -> Result<Vec<InBackup>, Why> {
        let mut names = self.names()?;
        names.retain(|name| name.ends_with(".zip"));
        names.sort_unstable();
        let mut all: Vec<(InBackup, String)> = vec![];
        for name in names.into_iter().rev() {
            (self.may_go_on)()?;
            let contents = self.open(&self.folder.join(&name)).and_then(|mut archive| contents_of(&mut archive));
            let Ok(Contents { made, files, .. }) = contents else { continue };
            let Some(copied) = files.into_iter().find(|c| c.path == path.as_str()) else { continue };
            if all.last().is_none_or(|(_, newer)| *newer != copied.print) {
                let made = SystemTime::UNIX_EPOCH + Duration::from_millis(made);
                all.push((InBackup { path: path.clone(), backup: name, made, len: copied.len }, copied.print));
            }
        }
        Ok(all.into_iter().map(|(one, _)| one).collect())
    }

    pub(crate) fn remove(&self, name: &str) -> Result<Vec<Backup>, Why> {
        self.system.remove(&self.path_of(name)?)?;
        self.system.flush_folder(self.folder)?;
        self.list()
    }

    /// All of them, and what is left of tries that were cut off; nothing that somebody else has put there.
    pub(crate) fn clear(&self) -> Result<(), Why> {
        for name in self.names()?.iter().filter(|name| name.ends_with(".zip") || name.ends_with(".zip.part")) {
            self.system.remove(&self.folder.join(name))?;
        }
        self.system.flush_folder(self.folder)?;
        let _ = self.system.remove_folder(self.folder); // only if it is empty
        Ok(())
    }

    fn names(&self) -> io::Result<Vec<String>> {
        match self.system.list(self.folder) {
            Err(e) if is_missing(&e) => Ok(vec![]),
            listed => Ok(listed?.into_iter().map(|l| l.name).collect()),
        }
    }

    /// Only of one that is there: the name comes from the caller.
    fn path_of(&self, name: &str) -> io::Result<PathBuf> {
        let is_one = name.ends_with(".zip") && self.names()?.iter().any(|n| n == name);
        is_one.then(|| self.folder.join(name)).ok_or(ErrorKind::NotFound.into())
    }

    fn open(&self, path: &Path) -> io::Result<Archive<S>> {
        let how = Open { write: false, make: Make::No, empty: false, follow: false };
        ZipArchive::new(BufReader::new(InZip::open(self.system, path, how)?)).map_err(plain)
    }

    /// By what it says itself. Whether each of its files is whole only shows when they are read.
    fn what_is(&self, name: String) -> Backup {
        let contents = self.open(&self.folder.join(&name)).and_then(|mut archive| contents_of(&mut archive));
        let state = match &contents {
            Ok(_) => BackupState::Whole,
            Err(e) if e.kind() == ErrorKind::Unsupported => BackupState::Newer,
            Err(e) if e.raw_os_error().is_some() => BackupState::Unreadable,
            Err(_) => BackupState::Damaged,
        };
        contents.unwrap_or_default().described(name, state)
    }

    fn open_old(&self, backup: &Backup) -> io::Result<Old<S>> {
        let mut archive = self.open(&self.folder.join(&backup.name))?;
        let files = contents_of(&mut archive)?.files.into_iter().map(|copied| (copied.path.clone(), copied)).collect();
        Ok(Old { archive, files, backup: backup.clone() })
    }

    /// Is all in it that is said to be, and whole?
    fn read_again(&self, path: &Path, contents: &Contents) -> Result<(), Why> {
        let mut archive = self.open(path)?;
        if archive.len() != contents.files.len() + 1 {
            return Err(damaged().into());
        }
        for copied in &contents.files {
            (self.may_go_on)()?;
            if print(&read_entry(&mut archive, &copied.path)?) != copied.print {
                return Err(damaged().into());
            }
        }
        contents_of(&mut archive)?;
        Ok(())
    }
}

impl<S: System> Backups<'_, S> {
    /// `holds`: told which are missing once those wished first are read.
    pub(crate) fn make(&self, wish: &BackupWish, holds: &dyn Fn(Vec<String>)) -> Result<Backup, Why> {
        let there = self.look(wish)?;
        if !wish.first.is_empty() {
            let unread = there.first.iter().filter(|(_, read)| matches!(read, OfFile::CannotBe));
            holds(there.closed.iter().cloned().chain(unread.map(|(path, _)| path.to_string())).collect());
        }
        let Shelf { system, folder, .. } = self.shelf;
        let midnight = system.now().checked_sub(wish.since_midnight).unwrap_or(SystemTime::UNIX_EPOCH);
        make_folder(system, folder)?;
        for name in self.shelf.names()?.iter().filter(|name| name.ends_with(".part")) {
            system.remove(&folder.join(name))?; // of a try that was cut off; nobody else writes here
        }
        // The last one may be the answer, and whoever made it may have been killed before this.
        system.flush_folder(folder)?;
        let before = self.shelf.list()?;
        let last = before.iter().rev().find(|b| b.state == BackupState::Whole);
        let made = match last.map(|last| self.shelf.open_old(last)).transpose() {
            Ok(Some(old)) => match self.write(wish, &there, Some(old), &before) {
                // What was taken over from the last one was damaged: all is read anew.
                Err(why) if why.kind == Hindrance::Failed => self.write(wish, &there, None, &before),
                made => made,
            },
            _ => self.write(wish, &there, None, &before),
        }?;
        self.let_the_oldest_go(before, &made, wish, midnight);
        Ok(made)
    }

    // ---- Making one

    /// What lies there now, and of those wished first what is in them.
    fn look(&self, wish: &BackupWish) -> Result<Found, Why> {
        let There::Folder { files, closed, .. } = eyes::explore(self.graph, "")? else {
            return Err(Hindrance::FolderGone.into());
        };
        let files: BTreeSet<FilePath> = files.into_iter().filter(|path| is_a_note(path.as_str())).collect();
        let mut first = BTreeMap::new();
        for path in wish.first.iter().filter(|path| files.contains(*path)) {
            (self.shelf.may_go_on)()?;
            first.insert(path.clone(), self.text_of(path));
        }
        Ok(Found { files, closed, first })
    }

    fn write(&self, wish: &BackupWish, there: &Found, old: Option<Old<S>>, before: &[Backup]) -> Result<Backup, Why> {
        let Shelf { system, folder, .. } = self.shelf;
        let now = system.now();
        let name = free_name(now, before);
        let part = folder.join(format!("{name}.part"));
        let how = Open { write: true, make: Make::IfMissing, empty: true, follow: false };
        let file = InZip::open(system, &part, how)?;
        let mut zip = ZipWriter::new(BufWriter::new(file));

        let result = self.fill(&mut zip, wish, there, old, now).and_then(|filled| match filled {
            Filled::NothingNew(last) => {
                // its files may have gone bad since it was made, and then it is no answer
                let path = folder.join(&last.name);
                let contents = contents_of(&mut self.shelf.open(&path)?)?;
                self.shelf.read_again(&path, &contents)?;
                Ok(Err(last))
            }
            Filled::With(contents) => {
                let file = zip.finish().map_err(plain)?.into_inner().map_err(|e| e.into_error())?;
                system.flush(&file.file)?;
                self.shelf.read_again(&part, &contents)?;
                system.rename(&part, &folder.join(&name), Rename::Over)?;
                system.flush_folder(folder)?;
                Ok(Ok(contents.described(name, BackupState::Whole)))
            }
        });
        if !matches!(result, Ok(Ok(_))) {
            drop(system.remove(&part)); // else the next one does it
        }
        result.map(|made| made.unwrap_or_else(|last| last))
    }

    fn fill<W: Write + Seek>(
        &self,
        zip: &mut ZipWriter<W>,
        wish: &BackupWish,
        there: &Found,
        mut old: Option<Old<S>>,
        now: SystemTime,
    ) -> Result<Filled, Why> {
        let made = (nanos(now) / 1_000_000, wish.why.clone(), wish.lasting);
        let mut contents =
            Contents { format: FORMAT, made: made.0, why: made.1, lasting: made.2, ..Contents::default() };
        contents.missing = there.closed.clone();
        for path in &there.files {
            (self.shelf.may_go_on)()?;
            let read = there.first.get(path).cloned().unwrap_or_else(|| self.text_of(path));
            match self.copy(zip, path, read, old.as_mut())? {
                One::Copied(copied) => contents.files.push(copied),
                One::Gone => {}
                One::CannotBeRead => contents.missing.push(path.to_string()),
            }
        }
        // If the drive was pulled out meanwhile, all files are missing.
        self.graph.is_there()?;
        if let Some(Old { files, backup, .. }) = old {
            let is_same = |copied: &Copied| files.get(&copied.path).is_some_and(|old| old == copied);
            let nothing_new = contents.files.len() == files.len()
                && contents.files.iter().all(is_same)
                && contents.missing == backup.missing;
            if nothing_new && (backup.lasting || !wish.lasting) {
                return Ok(Filled::NothingNew(backup));
            }
        }
        zip.start_file(CONTENTS, options(now)).map_err(plain)?;
        serde_json::to_writer_pretty(&mut *zip, &contents).map_err(Error::from)?;
        Ok(Filled::With(contents))
    }

    fn copy<W: Write + Seek>(
        &self,
        zip: &mut ZipWriter<W>,
        path: &FilePath,
        read: OfFile,
        old: Option<&mut Old<S>>,
    ) -> Result<One, Why> {
        let old = old.and_then(|old| Some((&mut old.archive, old.files.get(path.as_str())?)));
        let (text, modified) = match read {
            OfFile::Text(text, modified) => (text, modified),
            OfFile::Gone => return Ok(One::Gone),
            OfFile::CannotBe => return Ok(One::CannotBeRead),
        };
        let copied = Copied::new(path, &text);
        match old {
            Some((archive, before)) if *before == copied => take_over(zip, archive, path)?,
            _ => {
                zip.start_file(path.as_str(), options(modified)).map_err(plain)?;
                zip.write_all(&text)?;
            }
        }
        Ok(One::Copied(copied))
    }

    fn text_of(&self, path: &FilePath) -> OfFile {
        match self.read_quiet(path) {
            Ok(Some(Seen { holds: Some(text), stamp: Some(stamp), .. })) => OfFile::Text(text, stamp.modified),
            Ok(Some(_)) => OfFile::Gone,
            Ok(None) | Err(_) => OfFile::CannotBe,
        }
    }

    fn read_quiet(&self, path: &FilePath) -> io::Result<Option<Seen>> {
        for _ in 0..TRIES {
            match self.graph.read(path.as_ref()) {
                Ok(None) => self.shelf.system.sleep(PAUSE),
                read => return read,
            }
        }
        Ok(None)
    }

    /// What can't be removed goes the next time. Whoever opens the graph ten times in an afternoon still finds yesterday.
    /// The newest to which nothing was missing stays, and one with a file that all newer ones miss.
    fn let_the_oldest_go(&self, before: Vec<Backup>, made: &Backup, wish: &BackupWish, midnight: SystemTime) {
        let Shelf { system, folder, .. } = self.shelf;
        let mut newest_first: Vec<Backup> = before.into_iter().filter(|b| b.name != made.name).collect();
        newest_first.push(made.clone());
        newest_first.retain(|b| b.state == BackupState::Whole && !b.lasting && wish.spares.as_ref() != Some(&b.name));
        newest_first.reverse();
        // By its name the new one is not the last, if the clock was put back.
        newest_first.sort_by_key(|b| b.name != made.name);
        let days_ago = |b: &Backup| midnight.duration_since(b.made).map_or(0, |before| 1 + before.as_secs() / DAY);
        let keep = wish.keep.max(1);
        let mut stays = which_stay(&newest_first);
        while newest_first.len() > keep {
            let is_last_of_its_day = |i: usize| {
                let day = days_ago(&newest_first[i]);
                newest_first[..i].iter().all(|newer| days_ago(newer) != day)
            };
            let may_go: Vec<usize> = (STAY.min(keep)..newest_first.len()).filter(|i| !stays[*i]).collect();
            let of_a_full_day = may_go.iter().rfind(|i| !is_last_of_its_day(**i));
            let Some(&goes) = of_a_full_day.or(may_go.last()) else { break };
            stays.remove(goes);
            drop(system.remove(&folder.join(&newest_first.remove(goes).name)));
        }
    }
}

/// By what each says is missing. One that may go makes no difference to the others.
fn which_stay(newest_first: &[Backup]) -> Vec<bool> {
    let is_whole = |b: &Backup| b.missing.is_empty();
    let newest_whole = newest_first.iter().position(is_whole);
    // What all so far miss; nobody asks about the newest, which stays.
    let mut missed = newest_first.first().map_or(vec![], |b| b.missing.iter().collect::<Vec<_>>());
    let one = |(i, backup): (usize, &Backup)| {
        let before = missed.len();
        missed.retain(|path| backup.missing.iter().any(|m| Path::new(path).starts_with(m)));
        missed.len() < before || newest_whole == Some(i)
    };
    newest_first.iter().enumerate().map(one).collect()
}

/// The graph as a backup meets it.
struct Found {
    /// The notes, in the order of the backup.
    files: BTreeSet<FilePath>,
    /// Folders that could not be read.
    closed: Vec<String>,
    first: BTreeMap<FilePath, OfFile>,
}

#[derive(Clone)]
enum OfFile {
    /// And when it was written.
    Text(Arc<[u8]>, SystemTime),
    /// Since the files were listed.
    Gone,
    CannotBe,
}

enum Filled {
    With(Contents),
    /// This one holds the same.
    NothingNew(Backup),
}

enum One {
    Copied(Copied),
    /// Since the files were listed.
    Gone,
    CannotBeRead,
}

impl Contents {
    fn described(self, name: String, state: BackupState) -> Backup {
        let Contents { made, why, lasting, files, missing, .. } = self;
        let made = SystemTime::UNIX_EPOCH + Duration::from_millis(made);
        Backup { name, state, made, why, lasting, files: files.len(), missing }
    }
}

/// Pages, settings, looks and what was marked in PDFs; no attachments, and nothing that was made from the notes.
pub fn is_a_note(path: &str) -> bool {
    let is_made = is_export(path);
    let ending = path.rsplit_once('.').map(|(_, ending)| ending.to_lowercase());
    let kinds: &[&str] =
        if Path::new(path).starts_with("assets") { &["edn"] } else { &["md", "markdown", "org", "edn", "css"] };
    !is_made && ending.is_some_and(|e| kinds.contains(&&*e))
}

pub(crate) fn is_export(path: &str) -> bool {
    ["publish", "published-queries"].iter().any(|folder| Path::new(path).starts_with(folder))
}

fn free_name(now: SystemTime, before: &[Backup]) -> String {
    let (day, [hour, minute, second]) = day_and_time(now);
    let time = format!("{}-{:02}-{:02}T{hour:02}-{minute:02}-{second:02}Z", day.0, day.1, day.2);
    let mut names = (1..).map(|n| if n == 1 { format!("{time}.zip") } else { format!("{time}_{n}.zip") });
    names.find(|name| before.iter().all(|b| b.name != *name)).expect("they never end")
}

/// In UTC: year, month and day; hour, minute and second.
fn day_and_time(time: SystemTime) -> ((u16, u8, u8), [u8; 3]) {
    let seconds = nanos(time) / 1_000_000_000;
    let mut days = seconds / DAY;
    let mut year = 1970;
    let is_leap = |year: u64| year.is_multiple_of(4) && !year.is_multiple_of(100) || year.is_multiple_of(400);
    let days_of = |year: u64| if is_leap(year) { 366 } else { 365 };
    while days >= days_of(year) {
        days -= days_of(year);
        year += 1;
    }
    let mut month = 0;
    let months = [31, if is_leap(year) { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    while days >= months[month] {
        days -= months[month];
        month += 1;
    }
    let clock = [seconds / 3600 % 24, seconds / 60 % 60, seconds % 60].map(|n| n as u8);
    ((year as u16, month as u8 + 1, days as u8 + 1), clock)
}

/// Up to the year 2554; before 1970 all is one.
fn nanos(time: SystemTime) -> u64 {
    time.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |since| since.as_nanos() as u64)
}

fn print(text: &[u8]) -> String {
    format!("{:032x}", print_of(text).0)
}

// ---- Zip

/// A file of the zip library's kind on any system of files.
struct InZip<S: System> {
    system: S,
    file: S::File,
    at: u64,
}

impl<S: System> InZip<S> {
    fn open(system: &S, path: &Path, how: Open) -> io::Result<InZip<S>> {
        Ok(InZip { system: system.clone(), file: system.open(path, how)?, at: 0 })
    }
}

impl<S: System> Read for InZip<S> {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        let n = self.system.read(&self.file, self.at, into)?;
        self.at += n as u64;
        Ok(n)
    }
}

impl<S: System> Write for InZip<S> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let n = self.system.write(&self.file, self.at, bytes)?;
        self.at += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<S: System> Seek for InZip<S> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let (from, by) = match to {
            SeekFrom::Start(at) => (at, 0),
            SeekFrom::Current(by) => (self.at, by),
            SeekFrom::End(by) => (self.system.stat_file(&self.file)?.len, by),
        };
        self.at = from.checked_add_signed(by).ok_or(ErrorKind::InvalidInput)?;
        Ok(self.at)
    }
}

fn options(modified: SystemTime) -> SimpleFileOptions {
    let ((year, month, day), [hour, minute, second]) = day_and_time(modified);
    let time = zip::DateTime::from_date_and_time(year, month, day, hour, minute, second);
    SimpleFileOptions::default().last_modified_time(time.unwrap_or_default())
}

fn take_over<S: System, W: Write + Seek>(
    zip: &mut ZipWriter<W>,
    archive: &mut Archive<S>,
    path: &FilePath,
) -> io::Result<()> {
    let at = archive.index_for_name(path.as_str()).ok_or_else(damaged)?;
    zip.raw_copy_file(archive.by_index_raw(at).map_err(plain)?).map_err(plain)
}

fn read_entry<S: System>(archive: &mut Archive<S>, path: &str) -> io::Result<Vec<u8>> {
    let mut text = vec![];
    archive.by_name(path).map_err(plain)?.read_to_end(&mut text)?;
    Ok(text)
}

/// `Unsupported`: a newer Tine has made it.
fn contents_of<S: System>(archive: &mut Archive<S>) -> io::Result<Contents> {
    let json = read_entry(archive, CONTENTS)?;
    match serde_json::from_slice::<Format>(&json)?.format {
        FORMAT => Ok(serde_json::from_slice(&json)?),
        _ => Err(ErrorKind::Unsupported.into()),
    }
}

fn damaged() -> Error {
    Error::new(ErrorKind::InvalidData, "the backup is damaged")
}

fn plain(e: ZipError) -> Error {
    match e {
        ZipError::Io(e) => e,
        _ => damaged(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_in_utc() {
        let of = |seconds| day_and_time(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds));
        assert_eq!(of(0), ((1970, 1, 1), [0, 0, 0]));
        assert_eq!(of(951_827_696), ((2000, 2, 29), [12, 34, 56]));
        assert_eq!(of(1_798_761_599), ((2026, 12, 31), [23, 59, 59]));
    }

    #[test]
    fn what_a_backup_holds() {
        let yes = ["pages/a.md", "journals/2026_12_29.org", "x/B.MARKDOWN", "logseq/config.edn", "logseq/custom.css"];
        let no = [
            "assets/a.png",
            "publish/index.css",
            "published-queries/q.md",
            "assets/film",
            "logseq/tine-graph-id",
            "assets/a.md",
            "assets/x/b.org",
            "assets/c.css",
        ];
        assert!(yes.iter().all(|p| is_a_note(p)) && is_a_note("assets/paper.edn"));
        assert!(!no.iter().any(|p| is_a_note(p)));
    }
}
