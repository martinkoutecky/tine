//! The two places Tine writes to, as plain values: the drive with the notes, and its own folder (log, kept texts), which
//! may be another drive. A call is one step; what a loss of power may leave is listed in full by `after_power`.

use crate::text::{File, MINE, NOTHING, THEIRS, Text};
use std::collections::BTreeMap;
use std::fmt;

/// Two pages are enough: every action over several files is one over two.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum Path {
    P,
    Q,
}
pub const PATHS: [Path; 2] = [Path::P, Path::Q];

/// The number of an errand: a hundred times the number of the log file it was first written in, and a count. So two
/// writers never use the same one.
pub type Number = u16;

/// One start of Tine.
pub type Life = u8;

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum Name {
    Page(Path),
    /// `n.part`; and whose, else two writers who go on with the same errand write into one file.
    Part(Number, Life),
    /// `n`
    Temp(Number),
    /// In `logseq/.recycle/`, under a name that holds `n`.
    Trash(Number),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Folder {
    Pages,
    Temps,
    Trash,
}

impl Line {
    /// The highest number in it.
    pub fn number(&self) -> Number {
        match self {
            Line::Entry(entry) => entry.errands.iter().map(|e| e.n).max().unwrap_or(0),
            Line::Begins(all, entry) => all.owed.iter().chain(&entry.errands).map(|e| e.n).max().unwrap_or(0),
            Line::Finished(_, n) | Line::Loose(_, n) | Line::Tried(n) => *n,
            Line::Void(numbers) => numbers.iter().copied().max().unwrap_or(0),
        }
    }
}

impl Name {
    pub fn number(self) -> Number {
        match self {
            Name::Page(_) => 0,
            Name::Part(n, _) | Name::Temp(n) | Name::Trash(n) => n,
        }
    }
    fn folder(self) -> Folder {
        match self {
            Name::Page(_) => Folder::Pages,
            Name::Part(..) | Name::Temp(_) => Folder::Temps,
            Name::Trash(_) => Folder::Trash,
        }
    }
}

/// *Make this file, which holds `from`, hold `to`.*
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Errand {
    pub n: Number,
    pub path: Path,
    pub from: File,
    pub to: File,
    /// The log could not take it (D10).
    pub loose: bool,
    /// Errands with the same number here are one action (D4).
    pub act: Option<Number>,
}

impl fmt::Debug for Errand {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}: {:?} {} -> {}", self.n, self.path, shown(self.from), shown(self.to))?;
        write!(f, "{}", if self.loose { ", loose" } else { "" })?;
        self.act.map_or(Ok(()), |act| write!(f, ", act {act}"))
    }
}
pub fn shown(file: File) -> String {
    file.map_or("no file".into(), |t| format!("{t:?}"))
}

/// What was found in a page's file, or in what was swapped out of it.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Sighting {
    pub path: Path,
    /// The page itself, or the number under which it lies.
    pub name: Name,
    pub held: File,
    /// Another program wrote that. Else it is what was expected there.
    pub foreign: bool,
}
impl fmt::Debug for Sighting {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{} in {:?}{}", shown(self.held), self.name, if self.foreign { ", foreign" } else { "" })
    }
}

/// D2: what is appended at once. Whole or, by its checksum, nothing.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct Entry {
    /// Other programs' versions, from which the errands follow. If one was found in the page's file itself, whatever was
    /// owed for that page before is over.
    pub taken_in: Vec<Sighting>,
    pub errands: Vec<Errand>,
}

/// What a process has to know to go on.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct Memory {
    /// Every errand that is neither finished nor void.
    pub owed: Vec<Errand>,
    /// Those of them for which *tried* was written.
    pub tried: Vec<Number>,
    /// What was swapped out and has not stood still yet, with what of it was taken in last (D3).
    pub looked_at: Vec<Sighting>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Line {
    Entry(Entry),
    /// The first entry of a log file (D2). What older files say about any of this counts no more.
    Begins(Memory, Entry),
    /// The errands of this file up to this number.
    Finished(Path, Number),
    Tried(Number),
    Void(Vec<Number>),
    Loose(Path, Number),
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Call {
    Read(Name),
    /// A new file with the first half of the text; what had the name loses it.
    Begin(Name, Text),
    /// The rest.
    Write(Name, Text),
    Flush(Name),
    RenameIfFree(Name, Name),
    RenameOver(Name, Name),
    Swap(Name, Name),
    Remove(Name),
    FlushFolder(Folder),
    /// All that lies under a number, also in the trash.
    ListNumbers,
    // In Tine's own folder. `spare`: into the room set aside for the lines that must always fit (D10).
    /// The log file with this number, by this process. Its own it makes anew, another's it cannot.
    MakeLog(u8, Life),
    Append(u8, Vec<Line>, Spare),
    FlushLog(u8),
    FlushLogFolder,
    DropLog(u8),
    ReadLogs,
    /// Has another process begun a log file with a higher number than all of this one's?
    IsThereANewerLog(Life),
    /// *tried*, in this process's own logs or older ones.
    WasTried(Number, Life),
    /// A kept text, in a file of its own, flushed with its name.
    Keep(Text),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Spare {
    Yes,
    No,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Answer {
    Well,
    /// Whatever the reason. Whether it was done all the same, one cannot know.
    Failed,
    Holds(File),
    Numbers(Vec<Name>),
    Logs(Vec<(u8, Vec<Line>)>),
    Yes(bool),
}

/// What goes wrong with one call.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Luck {
    Good,
    /// It fails, and nothing has happened.
    Fails,
    /// It says that it failed, but it was done.
    FailsYetDone,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Drive {
    /// Two files can change names in one call.
    pub swap: bool,
    /// A loss of power takes back the newest changes of names first (a journal). Else any of them, if only the changes of
    /// one name keep their order; and flushing a folder keeps what concerns this folder only.
    pub journal: bool,
    /// Of a rename a loss of power may leave one half: the file under both names, or under none (exFAT).
    pub tears: bool,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
struct Content {
    now: Text,
    /// What is on the medium. `None`: nobody knows.
    flushed: Option<Text>,
    /// A flush has failed: later ones say "well" and do nothing.
    spoiled: bool,
    /// Tine has looked at it for the second time: what is written into it later is lost (01, "Where protection ends").
    closed: bool,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
struct Change {
    names: Vec<(Name, Option<usize>)>,
    /// Words of another program that came with it.
    by_other: bool,
    theirs: Text,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum OnMedium {
    Yes,
    NotYet,
    /// A failed flush: never.
    Spoiled,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
struct Log {
    by: Life,
    lines: Vec<(Line, Spare, OnMedium)>,
    /// Its name is on the medium.
    named: bool,
    /// Removed, but this is not on the medium.
    dropped: bool,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct World {
    /// Names in the graph's own folders carry the mark of the drawer.
    marks: bool,
    pub drive: Drive,
    contents: Vec<Content>,
    names: BTreeMap<Name, usize>,
    flushed_names: BTreeMap<Name, usize>,
    /// Changes of names that are not on the medium yet.
    changes: Vec<Change>,
    logs: BTreeMap<u8, Log>,
    pub kept: Text,
    pub notes_full: bool,
    pub own_full: bool,
    /// Without a swap: what Tine read last in each page, and which foreign words fell into the gap before its rename.
    last_read: [File; 2],
    pub fell_into_gap: Text,
    /// Words of other programs that the loss of power took from themselves, as they had not flushed them.
    pub lost_by_themselves: Text,
}

impl World {
    pub fn new(drive: Drive, marks: bool, pages: [File; 2]) -> World {
        let mut world = World {
            marks,
            drive,
            contents: vec![],
            names: BTreeMap::new(),
            flushed_names: BTreeMap::new(),
            changes: vec![],
            logs: BTreeMap::new(),
            kept: NOTHING,
            notes_full: false,
            own_full: false,
            last_read: [None; 2],
            fell_into_gap: NOTHING,
            lost_by_themselves: NOTHING,
        };
        for path in PATHS {
            if let Some(text) = pages[path as usize] {
                let id = world.new_content(text);
                world.names.insert(Name::Page(path), id);
            }
        }
        world.flushed_names = world.names.clone();
        world
    }

    // ---- for the checks and the other programs

    pub fn holds(&self, name: Name) -> File {
        self.names.get(&name).map(|id| self.contents[*id].now)
    }
    pub fn page(&self, path: Path) -> File {
        self.holds(Name::Page(path))
    }
    pub fn trash(&self) -> Text {
        let of = |n: &Name| if matches!(n, Name::Trash(_)) { self.holds(*n) } else { None };
        self.names.keys().filter_map(of).fold(NOTHING, |a, t| a | t)
    }
    pub fn under_numbers(&self) -> Text {
        let of = |n: &Name| if matches!(n, Name::Temp(_) | Name::Part(..)) { self.holds(*n) } else { None };
        self.names.keys().filter_map(of).fold(NOTHING, |a, t| a | t)
    }
    /// Every word that is in some file, in the trash or among the kept texts.
    pub fn anywhere(&self) -> Text {
        self.names.keys().filter_map(|n| self.holds(*n)).fold(self.kept, |a, t| a | t)
    }
    /// For `follow.rs`: this is so now, whoever did it.
    pub fn set(&mut self, name: Name, file: File) {
        let id = file.map(|t| self.new_content(t));
        self.change(vec![(name, id)]);
        self.changes.clear();
    }
    /// For `follow.rs`: what a loss of power has left.
    pub fn left(drive: Drive, files: &[(Name, Text)], logs: &[(u8, Vec<Line>)]) -> World {
        let mut world = World::new(drive, true, [None; 2]);
        files.iter().for_each(|(name, text)| world.set(*name, Some(*text)));
        for (k, lines) in logs {
            let lines = lines.iter().map(|l| (l.clone(), Spare::No, OnMedium::Yes)).collect();
            world.logs.insert(*k, Log { by: 0, lines, named: true, dropped: false });
        }
        world
    }
    /// For `follow.rs`: what a new process reads in the log it takes for good, once it has flushed it itself.
    pub fn forget_failed_flushes(&mut self) {
        let lines = self.logs.values_mut().flat_map(|l| &mut l.lines);
        lines.filter(|(_, _, m)| *m == OnMedium::Spoiled).for_each(|(_, _, m)| *m = OnMedium::NotYet);
    }
    pub fn files(&self) -> Vec<(Name, Text)> {
        self.names.iter().map(|(name, id)| (*name, self.contents[*id].now)).collect()
    }
    pub fn logs(&self) -> Vec<(u8, Vec<Line>)> {
        self.lines(|_| true)
    }
    pub fn unflushed_lines(&self) -> Vec<Line> {
        self.lines(|m| m != OnMedium::Yes).into_iter().flat_map(|(_, lines)| lines).collect()
    }
    pub fn flushed_logs(&self) -> Vec<(u8, Vec<Line>)> {
        self.lines(|m| m == OnMedium::Yes)
    }
    fn lines(&self, which: impl Fn(OnMedium) -> bool) -> Vec<(u8, Vec<Line>)> {
        let there = self.logs.iter().filter(|(_, l)| !l.dropped);
        let lines = |l: &Log| l.lines.iter().filter(|(_, _, m)| which(*m)).map(|(line, _, _)| line.clone()).collect();
        there.map(|(k, l)| (*k, lines(l))).collect()
    }
    pub fn numbers(&self) -> Vec<Name> {
        self.names.keys().filter(|n| matches!(n, Name::Temp(_) | Name::Trash(_))).copied().collect()
    }
    pub fn id(&self, name: Name) -> Option<usize> {
        self.names.get(&name).copied()
    }
    pub fn text(&self, id: usize) -> Text {
        self.contents[id].now
    }
    /// Another program writes into an open file. It is on the medium at once: what others don't flush is their loss.
    pub fn write_into(&mut self, id: usize, text: Text) {
        self.contents[id].now = text;
        self.contents[id].flushed = Some(text);
        // If it made this file itself, and its name is not on the medium yet, it can lose all of it.
        for change in self.changes.iter_mut().filter(|c| c.by_other && c.names.iter().any(|(_, i)| *i == Some(id))) {
            change.theirs = change.theirs | (text - MINE);
        }
    }
    /// Does writing into this file still reach anybody?
    pub fn is_open(&self, id: usize) -> bool {
        !self.contents[id].closed && self.names.values().any(|i| *i == id)
    }
    pub fn close(&mut self, name: Name) {
        if let Some(id) = self.id(name) {
            self.contents[id].closed = true;
        }
    }
    /// Another program puts a new file there, or takes the name away. `its_own`: what is lost by its fault if this does
    /// not get on the medium.
    pub fn put(&mut self, path: Path, text: File, its_own: Text) {
        let id = text.map(|t| self.new_content(t));
        self.change(vec![(Name::Page(path), id)]);
        let change = self.changes.last_mut().unwrap();
        (change.by_other, change.theirs) = (true, its_own);
    }
    fn new_content(&mut self, text: Text) -> usize {
        self.contents.push(Content { now: text, flushed: Some(text), spoiled: false, closed: false });
        self.contents.len() - 1
    }

    /// With the mark of the drawer (M6) the other device's file has a name of its own, and nobody here looks at it.
    pub fn sync(&mut self, name: Name, text: File) {
        if !self.marks {
            let id = text.map(|t| self.new_content(t));
            self.change(vec![(name, id)]);
        }
    }

    /// Forgets contents nobody can reach and counts the rest anew, so that equal worlds are equal values.
    /// `handles`: files that other programs hold open.
    pub fn tidy(&mut self, handles: &mut [Option<usize>]) {
        let mut order: Vec<usize> = vec![];
        let changed = self.changes.iter().flat_map(|c| c.names.iter().filter_map(|(_, id)| *id));
        let held = handles.iter().filter_map(|h| *h);
        for id in self.names.values().copied().chain(self.flushed_names.values().copied()).chain(changed).chain(held) {
            if !order.contains(&id) {
                order.push(id);
            }
        }
        if order.len() == self.contents.len() && order.iter().enumerate().all(|(i, id)| i == *id) {
            return;
        }
        let new = |id: usize| order.iter().position(|o| *o == id).unwrap();
        self.contents = order.iter().map(|id| self.contents[*id].clone()).collect();
        self.names.values_mut().chain(self.flushed_names.values_mut()).for_each(|id| *id = new(*id));
        let changed = self.changes.iter_mut().flat_map(|c| c.names.iter_mut().filter_map(|(_, id)| id.as_mut()));
        changed.chain(handles.iter_mut().filter_map(|h| h.as_mut())).for_each(|id| *id = new(*id));
    }

    // ---- the calls

    pub fn call(&mut self, call: &Call, luck: Luck) -> Answer {
        if luck == Luck::Fails {
            match call {
                Call::Flush(name) => {
                    if let Some(id) = self.id(*name) {
                        self.contents[id].spoiled = true;
                    }
                }
                Call::FlushLog(k) => self.mark_lines(*k, OnMedium::Spoiled),
                _ => {}
            }
            return Answer::Failed;
        }
        let answer = self.perform(call);
        if luck == Luck::FailsYetDone { Answer::Failed } else { answer }
    }

    fn perform(&mut self, call: &Call) -> Answer {
        match call {
            Call::Read(name) => {
                let holds = self.holds(*name);
                if let Name::Page(path) = name {
                    self.last_read[*path as usize] = holds;
                }
                return Answer::Holds(holds);
            }
            Call::Begin(..) | Call::Write(..) if self.notes_full => return Answer::Failed,
            Call::Begin(name, text) => {
                let id = self.new_content(text.first_half());
                self.contents[id].flushed = None;
                self.change(vec![(*name, Some(id))]);
            }
            Call::Write(name, text) => {
                let Some(id) = self.id(*name) else { return Answer::Failed };
                self.contents[id].now = *text;
            }
            Call::Flush(name) => {
                let Some(id) = self.id(*name) else { return Answer::Failed };
                let content = &mut self.contents[id];
                if !content.spoiled {
                    content.flushed = Some(content.now);
                }
            }
            Call::RenameIfFree(from, to) => {
                let Some(id) = self.id(*from) else { return Answer::Failed };
                if self.names.contains_key(to) {
                    return Answer::Failed;
                }
                self.change(vec![(*from, None), (*to, Some(id))]);
            }
            Call::RenameOver(from, to) => {
                let Some(id) = self.id(*from) else { return Answer::Failed };
                if self.id(*to) == Some(id) {
                    return Answer::Well; // POSIX: between two names of one file it does nothing, and says "well"
                }
                if let Name::Page(path) = to {
                    let seen = self.last_read[*path as usize].unwrap_or(NOTHING);
                    let there = self.page(*path).unwrap_or(NOTHING);
                    self.fell_into_gap = self.fell_into_gap | ((there - seen) - MINE);
                }
                self.change(vec![(*from, None), (*to, Some(id))]);
            }
            Call::Swap(a, b) => {
                let (Some(x), Some(y)) = (self.id(*a), self.id(*b)) else { return Answer::Failed };
                self.change(vec![(*a, Some(y)), (*b, Some(x))]);
            }
            Call::Remove(name) => {
                if self.names.contains_key(name) {
                    self.change(vec![(*name, None)]);
                }
            }
            Call::FlushFolder(folder) => {
                let journal = self.drive.journal;
                self.flush_changes(|c| journal || c.names.iter().any(|(n, _)| n.folder() == *folder));
            }
            Call::ListNumbers => return Answer::Numbers(self.numbers()),
            Call::MakeLog(..) | Call::Keep(_) | Call::Append(_, _, Spare::No) if self.own_full => {
                return Answer::Failed;
            }
            Call::MakeLog(k, by) => {
                if self.logs.get(k).is_some_and(|l| l.by != *by) {
                    return Answer::Failed;
                }
                self.logs.insert(*k, Log { by: *by, lines: vec![], named: false, dropped: false });
            }
            Call::Append(k, lines, spare) => {
                let Some(log) = self.logs.get_mut(k).filter(|l| !l.dropped) else { return Answer::Failed };
                // A line that stands there already is not written again: the room set aside must last.
                let new = |l: &&Line| !log.lines.iter().any(|(there, _, m)| there == *l && *m == OnMedium::Yes);
                let new: Vec<_> = lines.iter().filter(new).map(|l| (l.clone(), *spare, OnMedium::NotYet)).collect();
                log.lines.extend(new);
            }
            Call::FlushLog(k) => self.mark_lines(*k, OnMedium::Yes),
            Call::FlushLogFolder => {
                self.logs.retain(|_, l| !l.dropped);
                self.logs.values_mut().for_each(|l| l.named = true);
            }
            Call::DropLog(k) => {
                if let Some(log) = self.logs.get_mut(k) {
                    log.dropped = true;
                }
            }
            Call::ReadLogs => {
                return Answer::Logs(self.logs());
            }
            Call::IsThereANewerLog(life) => {
                let newest = self.logs.values().next_back();
                return Answer::Yes(newest.is_some_and(|l| l.by > *life));
            }
            Call::WasTried(n, life) => {
                let lines = self.logs.values().filter(|l| l.by <= *life).flat_map(|l| &l.lines);
                let tried = lines.fold(false, |tried, (line, _, _)| match line {
                    Line::Begins(memory, _) => memory.tried.contains(n),
                    line => tried || *line == Line::Tried(*n),
                });
                return Answer::Yes(tried);
            }
            Call::Keep(text) => self.kept = self.kept | *text,
        }
        Answer::Well
    }

    fn mark_lines(&mut self, k: u8, as_: OnMedium) {
        let lines = self.logs.get_mut(&k).into_iter().flat_map(|l| &mut l.lines);
        lines.filter(|(_, _, m)| *m == OnMedium::NotYet).for_each(|(_, _, m)| *m = as_);
    }
    fn change(&mut self, names: Vec<(Name, Option<usize>)>) {
        set(&mut self.names, &names);
        let halves = if self.drive.tears { names.chunks(1).map(<[_]>::to_vec).collect() } else { vec![names] };
        let change = |names| Change { names, by_other: false, theirs: NOTHING };
        self.changes.extend(halves.into_iter().map(change));
    }
    /// These changes of names get on the medium, and with each the older ones of the same names.
    fn flush_changes(&mut self, which: impl Fn(&Change) -> bool) {
        let mut chosen: Vec<bool> = self.changes.iter().map(which).collect();
        for i in (0..chosen.len()).rev() {
            chosen[i] |= (i + 1..chosen.len()).any(|j| chosen[j] && share_a_name(&self.changes[i], &self.changes[j]));
        }
        let mut chosen = chosen.into_iter();
        for change in std::mem::take(&mut self.changes) {
            if chosen.next().unwrap() {
                set(&mut self.flushed_names, &change.names);
            } else {
                self.changes.push(change);
            }
        }
    }

    // ---- the loss of power

    /// Is everything about the pages on the medium?
    pub fn pages_flushed(&self) -> bool {
        PATHS.iter().all(|p| {
            let name = Name::Page(*p);
            let changed = self.changes.iter().any(|c| c.names.iter().any(|(n, _)| *n == name));
            !changed && self.id(name).is_none_or(|id| self.contents[id].flushed == Some(self.contents[id].now))
        })
    }

    /// A loss of power may take back a rename of ours.
    pub fn has_unflushed_names(&self) -> bool {
        self.changes.iter().any(|c| !c.by_other)
    }

    /// Every world the loss of power may leave.
    pub fn after_power(&self) -> Vec<World> {
        let mut worlds = vec![];
        for kept in 0..1u32 << self.changes.len() {
            let is_kept = |i: usize| kept & (1 << i) != 0;
            let in_order = (0..self.changes.len()).all(|j| {
                let older = |i| self.drive.journal || share_a_name(&self.changes[i], &self.changes[j]);
                !is_kept(j) || (0..j).all(|i| is_kept(i) || !older(i))
            });
            if in_order {
                let mut world = self.clone();
                let chosen: Vec<_> = (0..self.changes.len()).filter(|i| is_kept(*i)).collect();
                chosen.iter().for_each(|i| set(&mut world.flushed_names, &self.changes[*i].names));
                world.names = world.flushed_names.clone();
                let lost = (0..self.changes.len()).filter(|i| !is_kept(*i)).map(|i| self.changes[i].theirs);
                world.lost_by_themselves = lost.fold(world.lost_by_themselves, |a, t| a | t);
                world.changes.clear();
                // Where renames tear, a file can lose both its names: with it goes what others have just written into it, and
                // what they had made of a page that was on its way to the trash.
                for (name, id) in self.names.iter().filter(|_| self.drive.tears) {
                    if !world.names.values().any(|i| i == id) {
                        let text = self.text(*id);
                        let theirs = if matches!(name, Name::Trash(_)) { text - MINE } else { text & THEIRS };
                        world.lost_by_themselves = world.lost_by_themselves | theirs;
                    }
                }
                worlds.push(world);
            }
        }
        // Content that was not flushed: as it was on the medium, or nothing at all, or all of it by luck.
        for id in 0..self.contents.len() {
            let content = &self.contents[id];
            if content.flushed != Some(content.now) {
                let others = [content.flushed.unwrap_or(NOTHING), content.now];
                worlds = both(worlds, |w, lucky| w.write_into(id, others[usize::from(lucky)]));
            }
        }
        // The log: of the lines not flushed the first so many remain. A line after a torn one can't be read, but the
        // lines in the room set aside stand in a place of their own.
        for (k, log) in &self.logs {
            let loose = log.lines.iter().filter(|(_, _, m)| *m != OnMedium::Yes).count();
            let cut = |remain: usize| {
                let (mut seen, mut torn, mut lines) = (0, false, vec![]);
                for (line, spare, on_medium) in &log.lines {
                    let lost = *on_medium != OnMedium::Yes && {
                        seen += 1;
                        seen > remain
                    };
                    torn |= lost && *spare == Spare::No;
                    if !lost && (*spare == Spare::Yes || !torn) {
                        lines.push((line.clone(), *spare, OnMedium::Yes));
                    }
                }
                lines
            };
            worlds = worlds
                .iter()
                .flat_map(|w| {
                    (0..=loose).map(|remain| {
                        let mut w = w.clone();
                        w.logs.get_mut(k).unwrap().lines = cut(remain);
                        w
                    })
                })
                .collect();
            if log.dropped || !log.named {
                worlds = both(worlds, |w, there| {
                    let log = w.logs.get_mut(k).unwrap();
                    (log.named, log.dropped) = (true, false);
                    if !there {
                        w.logs.remove(k);
                    }
                });
            }
        }
        worlds.iter_mut().for_each(|w| w.contents.iter_mut().for_each(|c| c.spoiled = false));
        worlds
    }
}

fn both(worlds: Vec<World>, change: impl Fn(&mut World, bool)) -> Vec<World> {
    let one = |w: &World, way| {
        let mut w = w.clone();
        change(&mut w, way);
        w
    };
    worlds.iter().flat_map(|w| [one(w, false), one(w, true)]).collect()
}
fn set(names: &mut BTreeMap<Name, usize>, change: &[(Name, Option<usize>)]) {
    for (name, id) in change {
        match id {
            Some(id) => names.insert(*name, *id),
            None => names.remove(name),
        };
    }
}
fn share_a_name(a: &Change, b: &Change) -> bool {
    a.names.iter().any(|(n, _)| b.names.iter().any(|(m, _)| n == m))
}
