//! The log on the drive (D2, D5, D11; 14, M4 and M5): files with room set aside in advance, each a row of frames.
//!
//! `000012.log` is one log file, `000012-3.part` a frame of it that was too large to stand in it. A frame is whole or,
//! by its checksum, nothing, and nothing is written behind one that is not known to be flushed; so a log ends where the
//! first broken frame stands. Each checksum builds on the one before, so that nothing left over from a failed append can
//! ever follow on what is written in its place. A frame that is whole and still can't be read, as the file beside it is damaged,
//! is another thing: it was flushed, and what stands behind it counts. Such a log is never thrown away; it ends as
//! `000012.damaged`. What is owed stands in the newest log that has an opening; older ones are kept for the
//! versions and answers in them. One that is given up is called `000012.past` from then on: no start reads it any more, and
//! its texts go to the history when there is time (`history.rs`).

use crate::line::{AsideLine, ErrandLine, Line, OwedLine, Reader, Said, Writer};
use crate::text::Was;
use crate::{Answer, FilePath, Held, Number, Why};
use calls::{Files, Make, Open, Rename, read_all, write_all};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{ErrorKind, Result};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use xxhash_rust::xxh3::xxh3_64_with_seed;

/// Length of the content and its checksum.
const HEAD: usize = 12;
/// So many times its room may lie beside a log; then a new one begins, and this one can go to the history.
const MOST_BESIDE: usize = 16;
const NEW: Open = Open { write: true, make: Make::New, empty: false, follow: false };
const READ: Open = Open { write: false, make: Make::No, empty: false, follow: false };

/// The folder of one drawer's logs.
pub(crate) struct Logs<S: Files> {
    system: S,
    folder: PathBuf,
    /// Bytes set aside for each log file.
    room: usize,
    current: Option<Log<S>>,
}

struct Log<S: Files> {
    number: u32,
    file: S::File,
    end: usize,
    /// The checksum of the last frame.
    last: u64,
    said: Said,
    large: u32,
    /// The bytes of the large frames.
    beside: usize,
    /// It takes only lines that must always go in: an append has failed, or it is an older process's (M4).
    is_left: bool,
}

/// What stands in a log file.
pub(crate) struct Content {
    pub(crate) lines: Vec<Line>,
    /// Frames that are whole and can't be read.
    pub(crate) damaged: usize,
    /// The first of them is the opening.
    lacks_opening: bool,
    end: usize,
    last: u64,
    said: Said,
}

pub(crate) enum NotAppended {
    /// Nothing of it stands in a log.
    Surely(Why),
    /// It may stand there, whole or not. A new log's opening says what is true (D2), or a line that takes its place.
    Perhaps(Why),
    /// Nothing was written: a new log has to be begun.
    NoRoom,
}

impl<S: Files> Logs<S> {
    pub(crate) fn new(system: S, folder: PathBuf, room: usize) -> Logs<S> {
        Logs { system, folder, room, current: None }
    }

    fn path(&self, number: u32) -> PathBuf {
        self.folder.join(format!("{number:06}.log"))
    }

    /// The numbers of all log files, in their order.
    pub(crate) fn numbers(system: &S, folder: &Path) -> Result<Vec<u32>> {
        numbers(system, folder, ".log")
    }

    /// The same of those that were given up and have not gone to the history yet.
    pub(crate) fn past(system: &S, folder: &Path) -> Result<Vec<u32>> {
        numbers(system, folder, ".past")
    }

    /// The number of the log that is written to.
    pub(crate) fn current(&self) -> Option<u32> {
        self.current.as_ref().map(|log| log.number)
    }

    /// The name of a new log. From here on an older writer sees that it is replaced (D1). It is to be flushed before the
    /// first line.
    pub(crate) fn name_first(&self, number: u32) -> Result<S::File> {
        self.system.open(&self.path(number), NEW)
    }

    /// The same, and it is flushed.
    pub(crate) fn name(&self, number: u32) -> Result<S::File> {
        let file = self.name_first(number)?;
        self.system.flush_folder(&self.folder)?;
        Ok(file)
    }

    /// Nothing was written into it.
    pub(crate) fn unname(&self, number: u32) {
        drop(self.system.remove(&self.path(number)));
    }

    /// Goes on in this new log; the opening and the lines are flushed together. If it fails, the log before stays the
    /// current one only when nothing of this one can ever be read.
    pub(crate) fn begin(&mut self, number: u32, file: S::File, lines: &[Line]) -> std::result::Result<(), NotAppended> {
        let (said, last) = (Said::new(), number.into());
        let mut log = Log { number, file, end: 0, last, said, large: 0, beside: 0, is_left: false };
        let set_aside = write_all(&self.system, &log.file, 0, &vec![0; self.room]);
        if let Err(e) = set_aside.and_then(|()| self.system.flush(&log.file)) {
            drop(self.system.remove(&self.path(number)));
            return Err(NotAppended::Surely(e.into()));
        }
        let failure = match self.write(&mut log, lines, usize::MAX) {
            Ok(()) => {
                self.current = Some(log);
                return Ok(());
            }
            Err(NotAppended::Surely(why) | NotAppended::Perhaps(why)) => why,
            Err(NotAppended::NoRoom) => crate::Hindrance::Full.into(),
        };
        let removed = self.system.remove(&self.path(number)).and_then(|()| self.system.flush_folder(&self.folder));
        if removed.is_ok() {
            return Err(NotAppended::Surely(failure));
        }
        self.current = None;
        Err(NotAppended::Perhaps(failure))
    }

    /// Appends the lines and flushes them. The last sixteenth of the room is for lines that must always go in (M4). What
    /// failed is written over by the next append.
    pub(crate) fn append(&mut self, lines: &[Line], must: bool) -> std::result::Result<(), NotAppended> {
        let Some(mut log) = self.current.take_if(|log| must || !log.is_left) else { return Err(NotAppended::NoRoom) };
        if !must && log.beside > MOST_BESIDE * self.room {
            self.current = Some(log);
            return Err(NotAppended::NoRoom);
        }
        let room = if must { self.room } else { self.room - self.room / 16 };
        let result = self.write(&mut log, lines, room);
        log.is_left |= matches!(result, Err(NotAppended::Perhaps(_)));
        self.current = Some(log);
        result
    }

    /// No new log can be made: an older process's goes on, behind its last whole line.
    pub(crate) fn go_on_with(&mut self, number: u32) -> Result<()> {
        let Content { end, last, said, .. } = self.read(number)?;
        let file = self.system.open(&self.path(number), Open { write: true, ..READ })?;
        self.current = Some(Log { number, file, end, last, said, large: 0, beside: 0, is_left: true });
        Ok(())
    }

    /// The lines that an older process has not flushed count too, once they have been read (M4).
    pub(crate) fn flush(&self, number: u32) -> Result<()> {
        self.system.flush(&self.system.open(&self.path(number), Open { write: true, ..READ })?)
    }

    fn write(&self, log: &mut Log<S>, lines: &[Line], room: usize) -> std::result::Result<(), NotAppended> {
        let (mut frames, mut last) = (Vec::new(), log.last);
        let mut new = Said::new();
        for line in lines {
            let mut writer = Writer::new(&log.said, &mut new);
            writer.line(line);
            let bytes = writer.bytes;
            let mut content = [&[HERE][..], &bytes].concat();
            if content.len() > self.room / 4 {
                self.write_large(log, &bytes).map_err(|e| NotAppended::Surely(e.into()))?;
                content = [&[BESIDE][..], &log.large.to_le_bytes()[..]].concat();
            }
            last = add_frame(&mut frames, last, &content);
        }
        if log.end + frames.len() > room {
            return Err(NotAppended::NoRoom);
        }
        let written = write_all(&self.system, &log.file, log.end as u64, &frames);
        written.and_then(|()| self.system.flush(&log.file)).map_err(|e| NotAppended::Perhaps(e.into()))?;
        (log.end, log.last) = (log.end + frames.len(), last);
        log.said.extend(new);
        Ok(())
    }

    fn write_large(&self, log: &mut Log<S>, bytes: &[u8]) -> Result<()> {
        let file = loop {
            log.large += 1;
            // One that has the name already is left from a failed append.
            match self.system.open(&large_path(&self.folder, log.number, log.large), NEW) {
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
                result => break result?,
            }
        };
        let content = [&checksum(log.number.into(), bytes).to_le_bytes(), bytes].concat();
        write_all(&self.system, &file, 0, &content)?;
        self.system.flush(&file)?;
        self.system.flush_folder(&self.folder)?;
        log.beside += content.len();
        Ok(())
    }

    /// The lines of one log file, as far as they are whole.
    fn read(&self, number: u32) -> Result<Content> {
        let bytes = read_all(&self.system, &self.system.open(&self.path(number), READ)?)?;
        content_of(number, &bytes, |count| read_beside(&self.system, &self.folder, number, count))
    }

    /// D5: what the logs up to this one say.
    pub(crate) fn remember(&self, up_to: u32) -> Result<Remembered> {
        let mut all = Remembered::default();
        for number in Self::numbers(&self.system, &self.folder)?.into_iter().filter(|n| *n <= up_to) {
            all.add_log(number, self.read(number)?);
        }
        Ok(all)
    }

    /// D11: no start reads these any more. One rename each, and nothing is copied: so a save never waits for it, and at every
    /// moment the texts have one place. The oldest first, as a newer one may hold the end of what an older one began.
    pub(crate) fn give_up(&self, up_to: u32) -> Result<()> {
        for number in Self::numbers(&self.system, &self.folder)?.into_iter().filter(|n| *n <= up_to) {
            self.system.rename(&self.path(number), &past_path(&self.folder, number), Rename::Over)?;
            self.system.flush_folder(&self.folder)?;
        }
        Ok(())
    }
}

fn numbers<S: Files>(system: &S, folder: &Path, ending: &str) -> Result<Vec<u32>> {
    let listed = system.list(folder)?;
    let mut all: Vec<u32> = listed.iter().filter_map(|l| l.name.strip_suffix(ending)?.parse().ok()).collect();
    all.sort_unstable();
    Ok(all)
}

fn past_path(folder: &Path, number: u32) -> PathBuf {
    folder.join(format!("{number:06}.past"))
}

fn large_path(folder: &Path, number: u32, count: u32) -> PathBuf {
    folder.join(format!("{number:06}-{count}.part"))
}

fn read_beside<S: Files>(system: &S, folder: &Path, number: u32, count: u32) -> Result<Option<Vec<u8>>> {
    match system.open(&large_path(folder, number, count), READ) {
        Ok(file) => read_all(system, &file).map(Some),
        Err(e) if is_missing(&e) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Logs with something in them that can't be read. All else of them is in the history.
fn damaged_path(folder: &Path, number: u32) -> PathBuf {
    folder.join(format!("{number:06}.damaged"))
}

/// All logs that lie there, given up or not; the oldest first.
pub(crate) fn all_logs<S: Files>(system: &S, folder: &Path) -> Result<BTreeSet<u32>> {
    let all = [numbers(system, folder, ".log")?, numbers(system, folder, ".past")?];
    Ok(all.concat().into_iter().collect())
}

/// The lines of a log, given up or not, one after the other: all its texts at once may be more than the memory holds.
/// Answers whether something in it can't be read.
pub(crate) fn read_log<S: Files>(system: &S, folder: &Path, number: u32, on_line: impl FnMut(Line)) -> Result<bool> {
    let of_now = |e| if is_missing(&e) { system.open(&folder.join(format!("{number:06}.log")), READ) } else { Err(e) };
    let open_past = || system.open(&past_path(folder, number), READ);
    // it may have been given up between the two
    let file = open_past().or_else(of_now).or_else(|e| if is_missing(&e) { open_past() } else { Err(e) })?;
    let bytes = read_all(system, &file)?;
    let content = each_line(number, &bytes, |count| read_beside(system, folder, number, count), on_line)?;
    Ok(content.damaged > 0)
}

/// What can be read of it is in the history. It stays with all its parts until the user wants everything gone.
pub(crate) fn keep_damaged<S: Files>(system: &S, folder: &Path, number: u32) -> Result<()> {
    system.rename(&past_path(folder, number), &damaged_path(folder, number), Rename::Over)?;
    system.flush_folder(folder)
}

pub(crate) fn remove_damaged<S: Files>(system: &S, folder: &Path, up_to: u32) -> Result<()> {
    for number in numbers(system, folder, ".damaged")?.into_iter().filter(|n| *n <= up_to) {
        system.remove(&damaged_path(folder, number))?;
        remove_past(system, folder, number)?;
    }
    Ok(())
}

/// Its texts are in the history, or nobody wants them. Afterwards the large frames of it, and of older ones, go.
pub(crate) fn remove_past<S: Files>(system: &S, folder: &Path, number: u32) -> Result<()> {
    match system.remove(&past_path(folder, number)) {
        Err(e) if !is_missing(&e) => return Err(e),
        _ => system.flush_folder(folder)?,
    }
    let mut left = all_logs(system, folder)?;
    left.extend(numbers(system, folder, ".damaged")?);
    for listed in system.list(folder)? {
        let of = listed.name.strip_suffix(".part").and_then(|n| n.split_once('-')?.0.parse().ok());
        // Newer ones are the log's business: it may be writing them.
        if of.is_some_and(|of: u32| of <= number && !left.contains(&of)) {
            system.remove(&folder.join(&listed.name))?;
        }
    }
    Ok(())
}

/// How the content of a frame begins: its line follows, or the count of the file beside it.
const HERE: u8 = 0;
const BESIDE: u8 = 1;

/// `before`: the checksum of the frame before; the number of the log for its first.
fn checksum(before: u64, content: &[u8]) -> u64 {
    xxh3_64_with_seed(content, before)
}

/// Adds a frame behind the one with this checksum, and gives its own.
fn add_frame(frames: &mut Vec<u8>, before: u64, content: &[u8]) -> u64 {
    let sum = checksum(before, content);
    frames.extend((content.len() as u32).to_le_bytes());
    frames.extend(sum.to_le_bytes());
    frames.extend(content);
    sum
}

/// Adds a line that stands in its place, however large it is.
pub(crate) fn add_line(frames: &mut Vec<u8>, before: u64, line: &[u8]) -> u64 {
    add_frame(frames, before, &[&[HERE][..], line].concat())
}

/// What these bytes of a log file say, as far as they are whole. `beside`: the file with a large frame.
pub(crate) fn content_of(
    number: u32,
    bytes: &[u8],
    beside: impl Fn(u32) -> Result<Option<Vec<u8>>>,
) -> Result<Content> {
    let mut lines = vec![];
    let end = each_line(number, bytes, beside, |line| lines.push(line))?;
    Ok(Content { lines, ..end })
}

/// The same, line by line; what it gives has none.
pub(crate) fn each_line(
    number: u32,
    bytes: &[u8],
    beside: impl Fn(u32) -> Result<Option<Vec<u8>>>,
    mut on_line: impl FnMut(Line),
) -> Result<Content> {
    let (said, last) = (Said::new(), number.into());
    let mut content = Content { lines: vec![], damaged: 0, lacks_opening: false, end: 0, last, said };
    while let Some((frame, sum)) = frame_at(bytes, content.end, content.last) {
        let large;
        let bytes = match frame {
            [HERE, bytes @ ..] => Some(bytes),
            [BESIDE, count @ ..] => {
                let count = count.try_into().map(u32::from_le_bytes).ok();
                large = count.map(&beside).transpose()?.flatten().unwrap_or_default();
                let whole = large.split_at_checked(8);
                whole
                    .filter(|(sum, bytes)| *sum == checksum(number.into(), bytes).to_le_bytes())
                    .map(|(_, bytes)| bytes)
            }
            _ => None,
        };
        // A later line that builds on a text in this one can't be read either: it bears a print of the whole.
        match bytes.and_then(|bytes| (Reader { bytes, said: &mut content.said }).line()) {
            Some(line) => on_line(line),
            None => {
                content.lacks_opening |= content.end == 0;
                content.damaged += 1;
            }
        }
        (content.end, content.last) = (content.end + HEAD + frame.len(), sum);
    }
    Ok(content)
}

/// The frame that stands here, and its checksum.
fn frame_at(bytes: &[u8], at: usize, before: u64) -> Option<(&[u8], u64)> {
    let (head, rest) = bytes.get(at..)?.split_at_checked(HEAD)?;
    let len = u32::from_le_bytes(head[..4].try_into().ok()?) as usize;
    let frame = rest.get(..len).filter(|f| !f.is_empty())?;
    let sum = checksum(before, frame);
    (sum.to_le_bytes() == head[4..]).then_some((frame, sum))
}

/// The state of things as the logs tell it.
#[derive(Default)]
pub(crate) struct Remembered {
    pub(crate) owed: Vec<OwedLine>,
    pub(crate) asides: Vec<AsideLine>,
    /// `Entry::moved`, all that these logs say.
    pub(crate) moved: Vec<(FilePath, FilePath)>,
    pub(crate) versions: Vec<OldVersion>,
    pub(crate) answers: Vec<Answer>,
    /// What each file held when it was last known.
    pub(crate) last: BTreeMap<FilePath, Held>,
    /// The time of the youngest entry in each log.
    pub(crate) youngest: BTreeMap<u32, u64>,
    /// The log that says what is owed.
    pub(crate) current: Option<u32>,
    /// The highest log number in any errand's.
    pub(crate) highest: u32,
    /// The logs in which something can't be read.
    pub(crate) damaged: BTreeSet<u32>,
}

pub(crate) struct OldVersion {
    pub(crate) path: FilePath,
    pub(crate) holds: Held,
    pub(crate) ours: bool,
    pub(crate) number: Option<Number>,
    pub(crate) at: u64,
    pub(crate) note: Arc<[u8]>,
}

impl Remembered {
    fn add_log(&mut self, number: u32, Content { lines, damaged, lacks_opening, .. }: Content) {
        self.damaged.extend((damaged > 0).then_some(number));
        // One without an opening was never relied on by anybody. If that can't be read, what the log before says still holds.
        let whole = lacks_opening || matches!(lines.first(), Some(Line::Opening(..)));
        self.youngest.insert(number, 0);
        self.current = if whole { Some(number) } else { self.current };
        for line in lines.into_iter().filter(|_| whole) {
            if let Line::Entry(entry) = &line {
                self.youngest.insert(number, entry.at);
            }
            self.add(line);
        }
    }

    fn add(&mut self, line: Line) {
        self.highest = line.numbers().map(|n| n.log).max().unwrap_or(0).max(self.highest);
        match line {
            Line::Opening(owed, asides) => (self.owed, self.asides) = (owed, asides),
            Line::Entry(entry) => {
                let act: Vec<Number> = entry.act().iter().map(|e| e.number).collect();
                let (at, note) = (entry.at, entry.note);
                self.answers.extend(entry.answers);
                for seen in entry.seen {
                    match seen.out_by {
                        Some(n) => {
                            // Of an errand that is owed: another program wrote into our file (M8, H42).
                            if let Some(owed) = self.owed.iter().find(|o| o.number == n)
                                && !self.asides.iter().any(|a| a.number == n)
                            {
                                let (path, known) = (seen.path.clone(), vec![Was::of(&owed.to)]);
                                self.asides.push(AsideLine { number: n, path, in_trash: false, known });
                            }
                            let aside = self.asides.iter_mut().find(|a| a.number == n);
                            aside.into_iter().for_each(|a| a.known.push(Was::of(&seen.holds)));
                        }
                        None => {
                            self.end(|o| o.path == seen.path, None);
                            self.last.insert(seen.path.clone(), seen.holds.clone());
                        }
                    }
                    self.version(seen.path, seen.holds, None, at, &note);
                }
                for ErrandLine { number, path, from, to } in entry.errands {
                    // Another program's text of before the start is said by the first errand that begins from it.
                    if self.versions.iter().rfind(|v| v.path == path).is_none_or(|v| v.holds != from) {
                        self.version(path.clone(), from.clone(), None, at, &note);
                    }
                    self.version(path.clone(), to.clone(), Some(number), at, &note);
                    let since = self.owed.iter().find(|o| o.path == path).map_or(at, |o| o.since);
                    let act = if act.contains(&number) { act[0] } else { number };
                    let note = note.clone();
                    self.owed.push(OwedLine { number, act, path, from, to, note, tried: false, since });
                }
            }
            Line::Tried(n) => self.owed.iter_mut().filter(|o| o.number == n).for_each(|o| o.tried = true),
            Line::Finished(path, n) => {
                if let Some(done) = self.owed.iter().rfind(|o| o.path == path && o.number <= n) {
                    self.last.insert(path.clone(), done.to.clone());
                }
                self.end(|o| o.path == path && o.number <= n, Some(n));
            }
            Line::Void(numbers) => self.end(|o| numbers.contains(&o.number), None),
            Line::Loose(path, n) => {
                self.end(|o| o.path == path && o.number <= n, Some(n));
                self.versions.retain(|v| v.path != path);
                self.last.remove(&path);
            }
            Line::Stood(_) => {}
            Line::Moved(from, to, _) => self.moved.push((from, to)),
        }
    }

    /// These errands are over, the one called `done`, if it is among them, because its text is in the file. What may lie under their numbers
    /// is looked at once more before it goes.
    fn end(&mut self, is_over: impl Fn(&OwedLine) -> bool, done: Option<Number>) {
        let over: Vec<OwedLine> = self.owed.extract_if(.., |o| is_over(o)).collect();
        let Some(first) = over.first().map(|o| Was::of(&o.from)) else { return };
        for OwedLine { number, path, to, .. } in over {
            // Its own text may lie there too: not yet in place, or still, after a torn rename (H39). The last is expected.
            let mut known = vec![Was::of(&to), first.clone()];
            if done != Some(number) {
                known.reverse();
            }
            let before = self.asides.extract_if(.., |a| a.number == number).flat_map(|a| a.known);
            let known = before.chain(known).collect();
            self.asides.push(AsideLine { number, path, in_trash: to.is_none(), known });
        }
    }

    /// `number`: of our errand; else another program wrote it.
    fn version(&mut self, path: FilePath, holds: Held, number: Option<Number>, at: u64, note: &Arc<[u8]>) {
        self.versions.push(OldVersion { path, holds, ours: number.is_some(), number, at, note: note.clone() });
    }
}

pub(crate) fn is_missing(e: &std::io::Error) -> bool {
    matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::line::{EntryLine, SeenLine};

    const NUMBER: Number = Number { log: 1, count: 1 };

    fn page() -> FilePath {
        FilePath::new("pages/a.md").unwrap()
    }

    fn held(text: &str) -> Held {
        Some(text.as_bytes().into())
    }

    fn of_lines(lines: Vec<Line>) -> Content {
        Content { lines, ..content_of(1, &[], |_| Ok(None)).unwrap() }
    }

    /// What is remembered of a log in which the page is to go from "old" to "new", and then this happens.
    fn after(then: Line) -> Remembered {
        let errand = ErrandLine { number: NUMBER, path: page(), from: held("old"), to: held("new") };
        let entry =
            EntryLine { at: 0, note: [].into(), answers: vec![], seen: vec![], errands: vec![errand], apart: 0 };
        let mut all = Remembered::default();
        let lines = vec![Line::Opening(vec![], vec![]), Line::Entry(entry), then];
        all.add_log(1, of_lines(lines));
        all
    }

    fn is_known(all: &Remembered, text: &str) -> bool {
        all.asides[0].known.iter().any(|was| was.is(&held(text)))
    }

    /// Whoever writes next may have read just that one (T6).
    #[test]
    fn what_an_errand_begins_from_stood_in_the_file_before_it() {
        let number = Number { log: 1, count: 2 };
        let errand = ErrandLine { number, path: page(), from: held("theirs"), to: held("ours") };
        let entry =
            EntryLine { at: 0, note: [].into(), answers: vec![], seen: vec![], errands: vec![errand], apart: 0 };
        let all = after(Line::Entry(entry));
        let stood: Vec<_> = all.versions.into_iter().map(|v| (v.holds, v.ours)).collect();
        assert_eq!(stood, [(held("old"), false), (held("new"), true), (held("theirs"), false), (held("ours"), true)]);
    }

    #[test]
    fn our_own_text_under_a_number_is_known_after_a_restart() {
        for over in [Line::Finished(page(), NUMBER), Line::Void(vec![NUMBER])] {
            let all = after(over);
            assert!(is_known(&all, "old") && is_known(&all, "new") && !is_known(&all, "other"));
        }
    }

    /// Else it would be taken in again at each start, until the errand is done (H42).
    #[test]
    fn their_text_under_the_number_of_what_is_owed_is_known_after_a_restart() {
        let seen = SeenLine { path: page(), holds: held("theirs"), out_by: Some(NUMBER) };
        let entry = EntryLine { at: 0, note: [].into(), answers: vec![], seen: vec![seen], errands: vec![], apart: 0 };
        let all = after(Line::Entry(entry));
        assert!(all.owed.len() == 1 && is_known(&all, "theirs"));
    }

    /// Those that were only logged with them wait for no other after a restart either, and older logs know of none.
    #[test]
    fn an_act_is_what_it_was_after_a_restart() {
        let n = |count| Number { log: 1, count };
        let errand = |(count, name)| ErrandLine {
            number: n(count),
            path: FilePath::new(name).unwrap(),
            from: held("old"),
            to: held("new"),
        };
        let errands: Vec<_> = [(1, "a"), (2, "b"), (3, "c"), (4, "d")].map(errand).into();
        let acts = |apart| {
            let (note, answers, seen) = ([].into(), vec![], vec![]);
            let entry = EntryLine { at: 0, note, answers, seen, errands: errands.clone(), apart };
            let mut all = Remembered::default();
            all.add_log(1, of_lines(vec![Line::Opening(vec![], vec![]), Line::Entry(entry)]));
            all.owed.iter().map(|o| o.act.count).collect::<Vec<_>>()
        };
        assert_eq!([acts(0), acts(2), acts(3), acts(4)], [[1, 1, 1, 1], [1, 1, 3, 4], [1, 2, 3, 4], [1, 2, 3, 4]]);
    }
}
