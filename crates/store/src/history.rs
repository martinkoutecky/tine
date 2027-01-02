//! The history (D11): every text that Tine wrote into a file, wrote over or took in, whatever its age, up to a bound in bytes.
//!
//! A log that is given up has its texts copied here at leisure, sorted by page: one file for what one log has of one page,
//! which is whole by itself, never changed, and can go without the others; what other programs wrote has one of its own, if
//! it takes much, as it goes first where it fills the room. So the bound can take from the page that uses
//! most, though each log speaks of many. A file is a row of frames as in a log, and all that is asked of it before it is
//! read stands in its name.

use crate::desk::{Whose, loosely};
use crate::drawer::make_folder;
use crate::line::{Line, Said, StoodLine, Writer};
use crate::log::{add_line, all_logs, each_line, is_missing, keep_damaged, read_log, remove_damaged, remove_past};
use crate::text::print_of;
use crate::{FilePath, Held, Hindrance, History, OldVersion, Older, Reading, VersionId, Why, Words};
use calls::{Files, Make, Open, Rename, read_all, write_all};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Result as Done;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

const READ: Open = Open { write: false, make: Make::No, empty: false, follow: false };
const ENDING: &str = "texts";
/// An empty file with a time in its name: everything that was let go for want of room is from before then.
const GONE: &str = "gone-";
/// What a file takes on a drive is a multiple of this.
const PAGE: u64 = 4096;
/// Behind the name of a file that holds only what other programs wrote.
const OTHERS: &str = "-others";
/// Of the two files of one log and page, the one that does not have its newest text.
const BEFORE: &str = "-before";
/// Less than this of one log and page isn't worth a file of its own: it goes with what Tine wrote.
const MUCH: usize = 16 * 1024;

pub(crate) struct Shelves<'a, S> {
    pub(crate) system: &'a S,
    /// Where the logs are.
    pub(crate) logs: &'a Path,
    pub(crate) folder: PathBuf,
    /// The number of this process: what it has not finished bears it, as another may be at the same (D1).
    pub(crate) session: u32,
    pub(crate) room: u64,
    /// Asked before each file.
    pub(crate) may_go_on: &'a dyn Fn() -> Result<(), Why>,
}

/// What one log has of one page.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Batch {
    page: Name,
    log: u32,
    /// Milliseconds since 1970.
    first: u64,
    last: u64,
    /// False: Tine wrote some of it, or it is from before the two were kept apart.
    is_of_others: bool,
    /// The same log has a newer text of the page, in the other of the two files.
    is_before: bool,
    texts: u64,
    /// The log by which it came to this page from another file's name; 0: it was here from the start.
    moved: u32,
    /// Of its newest text, so that one is looked for only where another stands in the file; 0: its name doesn't say it.
    print: u128,
    bytes: u64,
}

/// Of whom something is, in the names of the files.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Name {
    /// The place, however it is spelled (M6).
    place: String,
    /// The print of its path as it is spelled; 0: it is from before the files said that, and may hold what stood under
    /// several spellings.
    spelled: u128,
}

impl Name {
    fn of(path: &FilePath) -> Name {
        let place = format!("{:032x}", print_of(loosely(path).as_bytes()).0);
        Name { place, spelled: print_of(path.as_str().as_bytes()).0 }
    }
}

/// `Whose`, by names.
struct Past<'a> {
    own: Name,
    beside: BTreeSet<u128>,
    whose: &'a Whose,
}

impl Past<'_> {
    fn of(whose: &Whose) -> Past<'_> {
        let beside = whose.beside.iter().map(|path| Name::of(path).spelled).collect();
        Past { own: Name::of(&whose.page), beside, whose }
    }

    fn has(&self, name: &Name) -> bool {
        name.place == self.own.place && !self.beside.contains(&name.spelled)
    }

    /// Where the name of the file doesn't say it.
    fn may_have(&self, name: &Name, stood: &StoodLine) -> bool {
        name.spelled != 0 || !self.whose.beside.contains(&stood.path)
    }
}

impl Batch {
    /// Among those of its page.
    fn place(&self) -> (u32, bool, u64) {
        (self.log, !self.is_before, self.last)
    }

    fn name(&self) -> String {
        let Batch { page: Name { place, spelled }, log, first, last, texts, moved, print, .. } = self;
        let before = if self.is_before { BEFORE } else { "" };
        let spelled = if *spelled > 0 { format!("-s{spelled:032x}") } else { String::new() };
        let moved = if *moved > 0 { format!("-{moved}") } else { String::new() };
        let print = if *print > 0 { format!("-p{print:032x}") } else { String::new() };
        let others = if self.is_of_others { OTHERS } else { "" };
        format!("{place}-{log}-{first}-{last}-{texts}{moved}{print}{spelled}{before}{others}.{ENDING}")
    }

    /// Where it goes by what this log says. Not twice, if that is done anew after a crash.
    fn moved_by(&self, sorted: &Sorted) -> Option<Batch> {
        let page = sorted.goes(&self.page).filter(|_| self.log.max(self.moved) < sorted.log)?;
        Some(Batch { page, moved: sorted.log, ..self.clone() })
    }

    fn from_name(name: &str) -> Option<Batch> {
        let name = name.strip_suffix(ENDING)?.strip_suffix('.')?;
        let (name, is_of_others) = name.strip_suffix(OTHERS).map_or((name, false), |name| (name, true));
        let (name, is_before) = name.strip_suffix(BEFORE).map_or((name, false), |name| (name, true));
        let (name, spelled) = name.split_once("-s").unwrap_or((name, "0"));
        let (name, print) = name.split_once("-p").unwrap_or((name, "0"));
        let print = u128::from_str_radix(print, 16).ok()?;
        let spelled = u128::from_str_radix(spelled, 16).ok()?;
        let mut parts = name.split('-');
        let page = Name { place: parts.next()?.to_owned(), spelled };
        let mut number = || parts.next()?.parse::<u64>().ok();
        let (log, first, last, texts) = (number()?.try_into().ok()?, number()?, number()?, number()?);
        let moved = number().unwrap_or(0).try_into().ok()?;
        Some(Batch { page, log, first, last, is_of_others, is_before, texts, moved, print, bytes: 0 })
    }
}

/// It stays when older ones go.
fn id_of(log: u32, text: &[u8]) -> String {
    format!("{log}-{:032x}", print_of(text).0)
}

/// What the history has of one page.
#[derive(Default)]
struct OfPage {
    /// The oldest first.
    row: Vec<Batch>,
    bytes: u64,
    /// So much of it is of other programs and may go: all but the newest text of the page.
    of_others: u64,
    has_several: bool,
}

impl OfPage {
    fn count(&mut self) {
        self.row.sort_by_key(Batch::place);
        let newest = self.row.len().saturating_sub(1);
        let may_go = |(at, b): &(usize, &Batch)| b.is_of_others && (*at < newest || b.texts > 1);
        self.of_others = self.row.iter().enumerate().filter(may_go).map(|(_, b)| b.bytes).sum();
        self.bytes = self.row.iter().map(|b| b.bytes).sum();
        self.has_several = self.row.iter().map(|b| b.texts).sum::<u64>() > 1;
    }
}

/// The texts of one page, while they are read out of a log.
struct Row {
    log: u32,
    frames: Vec<u8>,
    end: u64,
    said: Said,
    newest: Held,
    first: u64,
    last: u64,
    texts: u64,
}

impl Row {
    fn new(log: u32) -> Row {
        Row {
            log,
            frames: vec![],
            end: log.into(),
            said: Said::new(),
            newest: None,
            first: u64::MAX,
            last: 0,
            texts: 0,
        }
    }

    /// One that stands there already is not a new one.
    fn add(&mut self, stood: StoodLine) {
        if stood.holds.is_some() && self.newest != stood.holds {
            self.push(stood);
        }
    }

    fn push(&mut self, stood: StoodLine) {
        self.newest = stood.holds.clone();
        (self.first, self.last) = (self.first.min(stood.at), self.last.max(stood.at));
        self.texts += 1;
        let mut new = Said::new();
        let mut writer = Writer::new(&self.said, &mut new);
        writer.line(&Line::Stood(stood));
        self.end = add_line(&mut self.frames, self.end, &writer.bytes);
        self.said.extend(new);
    }

    fn batch(&self, page: &Name) -> Batch {
        let Row { log, first, last, texts, .. } = *self;
        let print = self.newest.as_ref().map_or(0, |text| print_of(text).0);
        Batch {
            page: page.clone(),
            log,
            first,
            last,
            is_of_others: false,
            is_before: false,
            texts,
            moved: 0,
            print,
            bytes: 0,
        }
    }

    /// Its files. What Tine wrote is apart from what others did, if that saves much when theirs goes.
    fn files(self, page: &Name) -> Done<Vec<(Batch, Vec<u8>)>> {
        let (mut ours, mut theirs) = (Row::new(self.log), Row::new(self.log));
        self.each(|stood| if stood.ours { ours.push(stood) } else { theirs.push(stood) })?;
        let of_others = |row: Row| (Batch { is_of_others: true, ..row.batch(page) }, row.frames);
        Ok(if ours.texts == 0 {
            vec![of_others(self)]
        } else if self.frames.len() < ours.frames.len() + MUCH {
            vec![(self.batch(page), self.frames)]
        } else {
            let is_ours = ours.newest == self.newest;
            let (ours, mut theirs) = ((ours.batch(page), ours.frames), of_others(theirs));
            theirs.0.is_before = is_ours;
            vec![(Batch { is_before: !is_ours, ..ours.0 }, ours.1), theirs]
        })
    }

    fn each(&self, mut on_text: impl FnMut(StoodLine)) -> Done<()> {
        each_text(self.log, &self.frames, &mut on_text)
    }
}

fn each_text(log: u32, frames: &[u8], on_text: &mut impl FnMut(StoodLine)) -> Done<()> {
    let one = |line| {
        if let Line::Stood(stood) = line {
            on_text(stood)
        }
    };
    each_line(log, frames, |_| Ok(None), one).map(drop)
}

/// What a log has for the history.
struct Sorted {
    log: u32,
    /// By the page's last name in this log.
    rows: BTreeMap<Name, Row>,
    /// In their order: the user has renamed these pages, and the texts of older logs go along.
    moves: Vec<Move>,
    is_damaged: bool,
}

struct Move {
    from: Name,
    to: Name,
    /// See `Line::Moved`.
    is_alone: bool,
}

impl Move {
    fn takes(&self, name: &Name) -> bool {
        *name == self.from || self.is_alone && name.place == self.from.place
    }
}

impl Sorted {
    fn add(&mut self, line: Line) -> Done<()> {
        if let Line::Moved(from, to, is_alone) = &line {
            return self.moves_on(Move { from: Name::of(from), to: Name::of(to), is_alone: *is_alone });
        }
        for stood in stood(line) {
            self.rows.entry(Name::of(&stood.path)).or_insert_with(|| Row::new(self.log)).add(stood);
        }
        Ok(())
    }

    fn moves_on(&mut self, moved: Move) -> Done<()> {
        if moved.from == moved.to {
            return Ok(());
        }
        let goes: Vec<Name> = self.rows.keys().filter(|n| moved.takes(n) && **n != moved.to).cloned().collect();
        for name in goes {
            let Some(mut row) = self.rows.remove(&name) else { continue };
            if let Some(there) = self.rows.remove(&moved.to) {
                there.each(|stood| row.add(stood))?;
            }
            self.rows.insert(moved.to.clone(), row);
        }
        self.moves.push(moved);
        Ok(())
    }

    /// Where the texts go that were at this name before this log. `None`: they stay.
    fn goes(&self, name: &Name) -> Option<Name> {
        let now = self.moves.iter().fold(name, |now, moved| if moved.takes(now) { &moved.to } else { now });
        (now != name).then(|| now.clone())
    }
}

/// All texts of which a line of the log says that they stood in a file, or were to.
fn stood(line: Line) -> Vec<StoodLine> {
    let one =
        |at, path: &FilePath, ours, holds: &Held| StoodLine { at, path: path.clone(), ours, holds: holds.clone() };
    match line {
        Line::Entry(entry) => {
            let at = entry.at;
            // also what was only taken in: the next program may write over it without having read it
            let seen = entry.seen.iter().map(|s| one(at, &s.path, false, &s.holds));
            let errands = &entry.errands;
            let written =
                errands.iter().flat_map(|e| [one(at, &e.path, false, &e.from), one(at, &e.path, true, &e.to)]);
            seen.chain(written).collect()
        }
        Line::Stood(stood) => vec![stood],
        // what an opening says, an entry has said before, or a line behind it says it
        Line::Opening(..) | Line::Moved(..) | Line::Tried(_) | Line::Finished(..) | Line::Void(_) | Line::Loose(..) => {
            vec![]
        }
    }
}

impl<S: Files> Shelves<'_, S> {
    /// Copies the texts of a log that was given up, and removes it once all of them are here for certain. After a failure
    /// it is still there, and the same is done anew. `without`: nobody wants those of this page any more. Answers whether
    /// something in it can't be read: then it stays, too.
    pub(crate) fn sort_in(&self, log: u32, without: Option<&Whose>) -> Result<bool, Why> {
        let mut sorted = match self.sorted(log) {
            Err(e) if is_missing(&e) => return Ok(false), // it is done already
            sorted => sorted?,
        };
        let without = without.map(Past::of);
        sorted.rows.retain(|name, row| row.texts > 0 && !without.as_ref().is_some_and(|past| past.has(name)));
        let goes = |batch: Batch| batch.moved_by(&sorted).map(|to| (batch, to));
        let moved: Vec<(Batch, Batch)> = match sorted.moves.is_empty() {
            true => vec![],
            false => self.batches()?.0.into_iter().filter_map(goes).collect(),
        };
        let rows = sorted.rows;
        if !rows.is_empty() || !moved.is_empty() {
            make_folder(self.system, &self.folder)?;
            for (page, row) in rows {
                (self.may_go_on)()?;
                for (batch, frames) in row.files(&page)? {
                    self.put(&batch, &frames)?;
                }
            }
            for (from, to) in moved {
                self.system.rename(&self.folder.join(from.name()), &self.folder.join(to.name()), Rename::Over)?;
            }
            self.system.flush_folder(&self.folder)?;
        }
        (self.may_go_on)()?;
        match sorted.is_damaged {
            true => keep_damaged(self.system, self.logs, log)?,
            false => remove_past(self.system, self.logs, log)?,
        }
        Ok(sorted.is_damaged)
    }

    fn sorted(&self, log: u32) -> Done<Sorted> {
        let mut sorted = Sorted { log, rows: BTreeMap::new(), moves: vec![], is_damaged: false };
        let mut all = Ok(());
        sorted.is_damaged = read_log(self.system, self.logs, log, |line| {
            if all.is_ok() {
                all = sorted.add(line);
            }
        })?;
        all.map(|()| sorted)
    }

    /// Under a name of its own until it is whole, so that whatever has the right name is.
    fn put(&self, batch: &Batch, bytes: &[u8]) -> Done<()> {
        let name = self.folder.join(batch.name());
        let unfinished = self.folder.join(format!("{}.{}", batch.name(), self.session));
        let write = || {
            let how = Open { write: true, make: Make::IfMissing, empty: true, follow: false };
            let file = self.system.open(&unfinished, how)?;
            write_all(self.system, &file, 0, bytes)?;
            self.system.flush(&file)?;
            if read_all(self.system, &self.system.open(&unfinished, READ)?)? != bytes {
                return Err(std::io::Error::other("what was written is not what is read"));
            }
            self.system.rename(&unfinished, &name, Rename::Over)
        };
        write().inspect_err(|_| drop(self.system.remove(&unfinished)))
    }

    /// Everything here, by page and the oldest first; and until when something was let go. What a process before has left
    /// unfinished is removed.
    fn batches(&self) -> Done<(Vec<Batch>, Option<u64>)> {
        let listed = match self.system.list(&self.folder) {
            Err(e) if is_missing(&e) => return Ok((vec![], None)),
            listed => listed?,
        };
        let (mut all, mut gone) = (vec![], None);
        for name in listed.into_iter().map(|l| l.name) {
            if let Some(until) = name.strip_prefix(GONE).and_then(|n| n.parse().ok()) {
                gone = gone.max(Some(until));
            } else if let Some(batch) = Batch::from_name(&name) {
                let len = self.system.stat(&self.folder.join(&name))?.len;
                all.push(Batch { bytes: len.div_ceil(PAGE) * PAGE, ..batch });
            } else {
                self.system.remove(&self.folder.join(&name))?;
            }
        }
        all.sort_unstable();
        Ok((all, gone))
    }

    /// Lets go what is too much. As long as what other programs wrote takes more than half of the room, the page that has most
    /// of it loses the oldest of that; else the page that uses most loses its oldest text, whoever wrote it. The newest text of
    /// a page goes only when no page has two. So what is written into one page again and again pushes out neither the other
    /// pages nor what was typed on that one, and what was written on the phone can still be looked up. What is older the logs
    /// say, never the clock.
    pub(crate) fn keep_within(&self) -> Result<(), Why> {
        let (all, mut gone) = self.batches()?;
        let mut bytes: u64 = all.iter().map(|b| b.bytes).sum();
        let mut of_others: u64 = all.iter().filter(|b| b.is_of_others).map(|b| b.bytes).sum();
        let mut pages = BTreeMap::<Name, OfPage>::new();
        all.into_iter().for_each(|batch| pages.entry(batch.page.clone()).or_default().row.push(batch));
        pages.values_mut().for_each(OfPage::count);
        while bytes > self.room {
            (self.may_go_on)()?;
            let is_theirs = of_others > self.room / 2 && pages.values().any(|page| page.of_others > 0);
            let uses = |page: &OfPage| if is_theirs { (true, page.of_others) } else { (page.has_several, page.bytes) };
            let Some(page) = pages.values_mut().max_by_key(|page| uses(page)) else { break };
            let at = if is_theirs { page.row.iter().position(|b| b.is_of_others) } else { None }.unwrap_or(0);
            let oldest = page.row.remove(at);
            if gone.is_none_or(|gone| gone < oldest.last) {
                self.says_gone(oldest.last, gone)?;
                gone = Some(oldest.last);
            }
            let is_newest = at == page.row.len();
            let newest = if is_newest && oldest.texts > 1 { self.cut(&oldest)? } else { None };
            let stays = newest.as_ref().map_or(0, |b| b.bytes);
            page.row.extend(newest);
            page.count();
            bytes = bytes + stays - oldest.bytes;
            if oldest.is_of_others {
                of_others = of_others + stays - oldest.bytes;
            }
            self.system.remove(&self.folder.join(oldest.name()))?;
            pages.retain(|name, page| *name != oldest.page || !page.row.is_empty());
        }
        Ok(())
    }

    /// Before anything goes: else, after a crash, more would seem to be here than is.
    fn says_gone(&self, until: u64, before: Option<u64>) -> Done<()> {
        let how = Open { write: true, make: Make::IfMissing, empty: false, follow: false };
        let place = |until: u64| self.folder.join(format!("{GONE}{until}"));
        drop(self.system.open(&place(until), how)?);
        self.system.flush_folder(&self.folder)?;
        before.map_or(Ok(()), |before| self.system.remove(&place(before)))
    }

    /// Its newest text in a file of its own; `None`: it holds none, whatever its name says.
    fn cut(&self, batch: &Batch) -> Done<Option<Batch>> {
        let mut newest = None;
        self.read(batch, None, |stood| newest = Some(stood))?;
        let mut row = Row::new(batch.log);
        newest.into_iter().for_each(|stood| row.add(stood));
        if row.texts == 0 {
            return Ok(None);
        }
        let bytes = (row.frames.len() as u64).div_ceil(PAGE) * PAGE;
        let Batch { moved, is_of_others, is_before, .. } = *batch;
        let cut = Batch { bytes, moved, is_of_others, is_before, ..row.batch(&batch.page) };
        self.put(&cut, &row.frames)?;
        self.system.flush_folder(&self.folder)?;
        Ok(Some(cut))
    }

    /// Only the texts of this page, if one is asked for.
    fn read(&self, batch: &Batch, of: Option<&Past>, mut on_text: impl FnMut(StoodLine)) -> Done<()> {
        let bytes = read_all(self.system, &self.system.open(&self.folder.join(batch.name()), READ)?)?;
        each_text(batch.log, &bytes, &mut |stood| {
            if of.is_none_or(|past| past.may_have(&batch.page, &stood)) {
                on_text(stood)
            }
        })
    }

    /// The texts of one page in the order in which they stood there, with the numbers of their logs.
    fn read_in_turn(&self, batches: &[&Batch], of: &Past, mut on_text: impl FnMut(u32, StoodLine)) -> Done<()> {
        for of_log in batches.chunk_by(|a, b| a.log == b.log) {
            if let [batch] = of_log {
                self.read(batch, Some(of), |stood| on_text(batch.log, stood))?;
                continue;
            }
            let mut all = vec![];
            of_log.iter().try_for_each(|batch| self.read(batch, Some(of), |stood| all.push(stood)))?;
            all.sort_by_key(|stood| (stood.at, stood.ours)); // an entry says first what stood there, then what Tine wrote
            all.into_iter().for_each(|stood| on_text(of_log[0].log, stood));
        }
        Ok(())
    }

    /// Of all pages, or of one.
    pub(crate) fn how_far(&self, page: Option<&Whose>, waiting: usize) -> Result<History, Why> {
        let (mut all, gone) = self.batches()?;
        let page = page.map(Past::of);
        all.retain(|b| page.as_ref().is_none_or(|page| page.has(&b.page)));
        let sum = |of: fn(&Batch) -> u64| all.iter().map(of).sum();
        let oldest = all.iter().map(|b| b.first).min();
        // Of what Tine wrote on a page the oldest goes first, so what is left of it has no gaps.
        let since = match page {
            Some(_) => all.iter().filter(|b| !b.is_of_others).map(|b| b.first).min().or(oldest),
            None => oldest.map(|oldest| gone.map_or(oldest, |g| g.max(oldest))),
        };
        let time = |ms| SystemTime::UNIX_EPOCH + Duration::from_millis(ms);
        Ok(History {
            bytes: sum(|b| b.bytes),
            room: self.room,
            texts: sum(|b| b.texts),
            since: since.map(time),
            waiting,
        })
    }

    /// The texts of a page, the newest first; also those that still stand in the logs.
    pub(crate) fn versions(&self, page: &Whose, reading: &Reading) -> Result<Vec<OldVersion>, Why> {
        let mut all = vec![];
        self.each_of(page, |log, stood| {
            let Some(text) = &stood.holds else { return };
            let id = VersionId(id_of(log, text));
            let at = SystemTime::UNIX_EPOCH + Duration::from_millis(stood.at);
            let had = (reading.had)(&reading.words, text);
            let version = OldVersion { id, at, ours: stood.ours, len: text.len() as u64, changed: None, had };
            all.push((print_of(text), (reading.lines)(text), version));
        })?;
        all.sort_by_key(|(.., version)| version.at);
        // a new log begins with what the one before has said
        all.dedup_by_key(|(print, ..)| *print);
        for i in 1..all.len() {
            all[i].2.changed = Some((reading.changed)(&all[i - 1].1, &all[i].1));
        }
        Ok(all.into_iter().rev().map(|(.., version)| version).collect())
    }

    /// The words that Tine wrote after such a text stood in its file for the first time, and that went as it came back. Only
    /// what the logs have given up is asked: what stands in them the caller knows. One for each, in their order; `None`: it could not be read.
    pub(crate) fn took_back(&self, all: &[(Older, Whose)], words: fn(&FilePath, &[u8]) -> Words) -> Vec<Option<Words>> {
        let mut of_places = BTreeMap::<String, Vec<Batch>>::new();
        let Ok((there, _)) = self.batches() else { return vec![None; all.len()] };
        there.into_iter().for_each(|b| of_places.entry(b.page.place.clone()).or_default().push(b));
        let of_one = |(older, whose): &(Older, Whose)| {
            let past = Past::of(whose);
            let Some(batches) = of_places.get(&past.own.place) else { return Some(Words::new()) };
            (self.may_go_on)().ok()?;
            let mut batches: Vec<&Batch> = batches.iter().filter(|b| past.has(&b.page)).collect();
            batches.sort_unstable_by_key(|b| b.place());
            self.went_with(older, &batches, &past, |text| words(&older.path, text)).ok()
        };
        all.iter().map(of_one).collect()
    }

    fn went_with(&self, older: &Older, batches: &[&Batch], of: &Past, words: impl Fn(&[u8]) -> Words) -> Done<Words> {
        // What this process has written may have come after it.
        let is_asked = |b: &&Batch| older.gone.is_some() || b.log < self.session;
        let batches: Vec<&Batch> = batches.iter().copied().filter(is_asked).collect();
        let is_newest = |b: &&Batch| b.print == print_of(&older.holds).0;
        if older.gone.is_none() && batches.last().is_none_or(is_newest) {
            return Ok(Words::new());
        }
        let his = words(&older.holds);
        let (mut before, mut typed) = (None::<Words>, BTreeSet::new());
        self.read_in_turn(&batches, of, |_, stood| {
            let Some(text) = &stood.holds else { return };
            if *text == older.holds {
                before = Some(his.clone());
            } else if let Some(before) = &mut before {
                let now = words(text);
                let came = now.iter().filter(|(word, n)| before.get(*word).is_none_or(|had| had < *n));
                typed.extend(came.filter(|_| stood.ours).map(|(word, _)| word.clone()));
                *before = now;
            }
        })?;
        let Some(mut newest) = before else { return Ok(Words::new()) };
        newest.retain(|word, n| his.get(word).is_none_or(|has| has < n));
        let mut gone = older.gone.clone().unwrap_or(newest);
        gone.retain(|word, _| typed.contains(word));
        Ok(gone)
    }

    pub(crate) fn version(&self, page: &Whose, id: &VersionId) -> Result<Arc<[u8]>, Why> {
        let mut found = None;
        self.each_of(page, |log, stood| {
            found = found.take().or(stood.holds.filter(|text| id_of(log, text) == id.0));
        })?;
        let gone = || Why { kind: Hindrance::Failed, detail: "this version is not in the history any more".into() };
        found.ok_or_else(gone)
    }

    /// With the number of its log; the logs in their order.
    fn each_of(&self, page: &Whose, mut on_text: impl FnMut(u32, StoodLine)) -> Done<()> {
        let page = Past::of(page);
        // Their files bear the names they had before.
        let mut batches: Vec<(Batch, Name)> = self.batches()?.0.into_iter().map(|b| (b.clone(), b.page)).collect();
        let mut rows: Vec<(Name, Row)> = vec![];
        for log in all_logs(self.system, self.logs)? {
            let sorted = match self.sorted(log) {
                Err(e) if is_missing(&e) => continue,
                sorted => sorted?,
            };
            let older = batches.iter_mut().filter(|(b, _)| b.log.max(b.moved) < log).map(|(_, now)| now);
            for now in older.chain(rows.iter_mut().map(|(now, _)| now)) {
                *now = sorted.goes(now).unwrap_or_else(|| now.clone());
            }
            rows.extend(sorted.rows);
        }
        let mut of_page: Vec<&Batch> = batches.iter().filter(|(_, now)| page.has(now)).map(|(b, _)| b).collect();
        of_page.sort_by_key(|batch| batch.log);
        self.read_in_turn(&of_page, &page, &mut on_text)?;
        rows.iter().filter(|(of, _)| page.has(of)).try_for_each(|(_, row)| row.each(|stood| on_text(row.log, stood)))
    }

    /// Because the user said so. The logs in `past` have been given up; what they say of other pages stays, and all that is
    /// younger than the log `up_to`.
    pub(crate) fn empty(&self, page: Option<&Whose>, up_to: u32, past: &[u32]) -> Result<(), Why> {
        let (older, newer): (Vec<u32>, Vec<u32>) = past.iter().partition(|log| **log <= up_to);
        for log in &older {
            match page {
                Some(_) => drop(self.sort_in(*log, page)?),
                None => remove_past(self.system, self.logs, *log)?,
            }
        }
        if page.is_none() {
            remove_damaged(self.system, self.logs, up_to)?;
        }
        let page = page.map(Past::of);
        // One that came to this name after the wish is of another page.
        let goes = |b: &&Batch| b.log <= up_to && page.as_ref().is_none_or(|p| p.has(&b.page) && b.moved <= up_to);
        for batch in self.batches()?.0.iter().filter(goes) {
            if let Some(page) = &page
                && self.leaves_what_is_beside(batch, page)?
            {
                continue;
            }
            self.system.remove(&self.folder.join(batch.name()))?;
        }
        match self.system.flush_folder(&self.folder) {
            Err(e) if !is_missing(&e) => return Err(e.into()),
            _ => {}
        }
        newer.iter().try_for_each(|log| self.sort_in(*log, None).map(drop))
    }

    /// From a file that doesn't say under which spelling its texts stood, those of other files stay, in one of their own.
    /// `true`: all of it stays.
    fn leaves_what_is_beside(&self, batch: &Batch, page: &Past) -> Done<bool> {
        if batch.page.spelled != 0 || page.beside.is_empty() {
            return Ok(false);
        }
        let mut stays = Row::new(batch.log);
        self.read(batch, None, |stood| {
            // what has come along under another name belongs to nobody knows whom
            if !page.may_have(&batch.page, &stood) || Name::of(&stood.path).place != batch.page.place {
                stays.push(stood)
            }
        })?;
        if stays.texts > 0 && stays.texts < batch.texts {
            let Batch { moved, is_of_others, is_before, .. } = *batch;
            self.put(&Batch { moved, is_of_others, is_before, ..stays.batch(&batch.page) }, &stays.frames)?;
            self.system.flush_folder(&self.folder)?;
        }
        Ok(stays.texts == batch.texts)
    }
}

/// All texts in the logs and the history among these files, one behind the other: for tests that ask whether a text still
/// stands somewhere.
pub fn texts_in(files: &[String], read: impl Fn(&str) -> Option<Vec<u8>>) -> Vec<u8> {
    let mut all = vec![];
    for path in files {
        let (folder, name) = path.rsplit_once('/').unwrap_or_default();
        let of_log = || [".log", ".past"].iter().find_map(|ending| name.strip_suffix(ending)?.parse().ok());
        let Some(log) = Batch::from_name(name).map(|b| b.log).or_else(of_log) else { continue };
        let beside = |count| Ok(read(&format!("{folder}/{log:06}-{count}.part")));
        let texts = |line| {
            stood(line).into_iter().filter_map(|s| s.holds).for_each(|text| all.extend([&text[..], b"\n"].concat()))
        };
        drop(each_line(log, &read(path).unwrap_or_default(), beside, texts));
    }
    all
}
