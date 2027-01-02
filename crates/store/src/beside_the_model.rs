//! The store and the storage rules as a small program (`sim/model`), side by side: whatever the store does to files and
//! logs in a simulated run is told to the model, which says whether the rules allow it to come next.
//!
//! The model knows two pages, `P` and `Q`, and as texts sets of the words `a` to `e`, each as it was, with `+` (ours) or
//! with `*` (another program's); so these are the lines of the pages here.

#[allow(unreachable_pub, dead_code)]
#[path = "../tests/caller/mod.rs"]
mod caller;

use crate::line::{self, EntryLine};
use crate::log::content_of;
use crate::text::Was;
use crate::{FilePath, Held, Message, Number, Sizes, Ticket};
use caller::{Deed::*, *};
use sim_model::follow::{Follow, Seen};
use sim_model::store::recall;
use sim_model::text::{File, Text};
use sim_model::world::{self as model, Call, Line, Luck, Name, PATHS, Spare};
use sim_world::*;
use std::collections::BTreeMap;
use std::time::Duration;

const P: &str = "pages/p.md";
const Q: &str = "pages/q.md";

fn path_of(path: &str) -> Option<model::Path> {
    [P, Q].iter().position(|p| *p == path).map(|i| PATHS[i])
}

/// Words that another program has not written to their end are left out.
fn text_of(bytes: &[u8]) -> Text {
    let is_word = |w: &&str| matches!(w.as_bytes(), [b'a'..=b'e'] | [b'a'..=b'e', b'+' | b'*']);
    std::str::from_utf8(bytes)
        .unwrap()
        .lines()
        .filter(is_word)
        .fold(Text::default(), |text, word| text | Text::of(word))
}
fn file_of(held: &Held) -> File {
    held.as_deref().map(text_of)
}
fn number_of(n: Number) -> model::Number {
    (n.log * 100 + n.count) as model::Number
}

/// Where the store keeps its things, by their names.
enum Place {
    /// What the model knows, too.
    Known(Name),
    Log(u32),
    Kept,
    /// Of no interest: tries what the drive can do, large frames of a log, the table of drawers.
    Other,
}

fn place_of(path: &str) -> Place {
    let numbered = |name: &str| {
        let mut parts = name.rsplitn(3, '-');
        let (count, log) = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
        Some(number_of(Number { log, count }))
    };
    let name = path.rsplit('/').next().unwrap_or(path);
    let known = if let Some(page) = path.strip_prefix("/graph/pages/") {
        path_of(&format!("pages/{page}")).map(Name::Page)
    } else if path.contains("/.tine-tmp/") {
        match name.strip_suffix(".part") {
            Some(part) => part.split_once('.').and_then(|(n, _)| numbered(n)).map(|n| Name::Part(n, 0)),
            None => numbered(name).map(Name::Temp),
        }
    } else if path.contains("/.recycle/") {
        crate::trash::number_of(name).map(number_of).map(Name::Trash)
    } else if path.contains("/kept/") {
        return Place::Kept;
    } else {
        return name.strip_suffix(".log").and_then(|n| n.parse().ok()).map_or(Place::Other, Place::Log);
    };
    known.map_or(Place::Other, Place::Known)
}

/// Tells the model what has happened in one run.
struct Teller {
    follow: Follow,
    files: BTreeMap<String, Vec<u8>>,
    /// As many lines of each log were told already.
    told: BTreeMap<u32, usize>,
    /// All texts there have been: of some the log keeps only fingerprints.
    texts: Vec<Held>,
    tickets: BTreeMap<Ticket, Vec<Number>>,
    /// The drive has no lasting numbers, or may refuse to tell them; so a graph may be recognised by its path only.
    may_doubt: bool,
    /// A log of a process before that this one has not flushed yet.
    old_log: Option<u32>,
    story: Vec<String>,
}

type Told = Result<(), String>;

impl Teller {
    fn new(files: BTreeMap<String, Vec<u8>>, drive: &Settings) -> Teller {
        let pages = [P, Q].map(|p| files.get(&format!("/graph/{p}")).map(|b| text_of(b)));
        let texts = files.values().map(|b| Some(b[..].into())).chain([None]).collect();
        let (told, tickets) = (BTreeMap::new(), BTreeMap::new());
        let may_doubt = drive.numbers == Numbers::Changing || !drive.faults.is_empty();
        let follow = Follow::new(pages, drive.rename_swap);
        Teller { follow, files, told, texts, tickets, may_doubt, old_log: None, story: vec![] }
    }

    fn tell(&mut self, seen: Seen) -> Told {
        self.story.push(format!("{seen:?}"));
        self.follow.saw(seen).map_err(|no| format!("{}\n{no}", self.story.join("\n")))
    }

    fn event(&mut self, event: Event) -> Told {
        let luck = match (event.failed, event.done) {
            (false, _) => Luck::Good,
            (true, true) => Luck::FailsYetDone,
            (true, false) => Luck::Fails,
        };
        match event.what {
            Happened::Wrote { path, holds } => {
                if event.done {
                    self.texts.push(Some(holds[..].into()));
                    self.files.insert(path.clone(), holds);
                }
                match place_of(&path) {
                    Place::Known(name) if !event.tested => self.tell_other(&path, name),
                    Place::Log(n) if event.done && !self.told.contains_key(&n) => {
                        self.told.insert(n, 0);
                        self.tell(Seen::Call(Call::MakeLog(n as u8, 0), luck))
                    }
                    _ => Ok(()),
                }
            }
            Happened::Flushed(path) if path.ends_with("/log") => self.tell(Seen::Call(Call::FlushLogFolder, luck)),
            Happened::Flushed(path) => match place_of(&path) {
                Place::Log(n) => {
                    self.old_log.take_if(|old| *old == n);
                    self.tell_lines(n, luck)?;
                    if self.told[&n] > 0 { self.tell(Seen::Call(Call::FlushLog(n as u8), luck)) } else { Ok(()) }
                }
                Place::Kept => {
                    let text = std::str::from_utf8(&self.files[&path]).unwrap();
                    let text = text_of(text.split_once("\n\n").map_or("", |(_, text)| text).as_bytes());
                    self.tell(Seen::Call(Call::Keep(text), luck))
                }
                _ => Ok(()),
            },
            Happened::Renamed(from, to, how) => self.renamed(from, to, how, luck, event.tested),
            Happened::Removed(path) => {
                let file = if event.done { self.files.remove(&path) } else { None };
                match place_of(&path) {
                    Place::Known(name) if !event.tested => self.tell_other(&path, name),
                    Place::Known(Name::Part(..)) | Place::Other | Place::Kept => Ok(()),
                    Place::Known(name) => self.tell(Seen::Call(Call::Remove(name), luck)),
                    Place::Log(n) => self.tell_dropped(n, file.is_some(), luck),
                }
            }
            Happened::Killed => {
                // What stands in a log, flushed or not, is what the next process reads.
                for n in self.logs() {
                    self.tell_lines(n, Luck::FailsYetDone)?;
                }
                self.old_log = self.last_log();
                self.tell(Seen::Killed)
            }
            Happened::PowerLost(left) => {
                self.files = left.into_iter().collect();
                let known = |(path, bytes): (&String, &Vec<u8>)| match place_of(path) {
                    Place::Known(Name::Part(..)) => None,
                    Place::Known(name) => Some((name, text_of(bytes))),
                    _ => None,
                };
                let files = self.files.iter().filter_map(known).collect();
                let logs: Vec<_> = self.logs().into_iter().map(|n| (n, self.lines(n))).collect();
                self.told = logs.iter().map(|(n, lines)| (*n, lines.len())).collect();
                let logs = logs.into_iter().filter(|(_, lines)| !lines.is_empty());
                let logs = logs.map(|(n, lines)| (n as u8, lines)).collect();
                self.old_log = self.last_log();
                self.tell(Seen::PowerLost { files, logs })
            }
            Happened::Noted(what) => match *what.downcast().expect("only the caller notes something") {
                caller::Told::Logged(logging) => {
                    self.tickets.insert(logging.ticket, logging.errands);
                    Ok(())
                }
                caller::Told::Loose(n, errand) => {
                    let Some(path) = path_of(errand.path.as_str()) else { return Ok(()) };
                    // The caller may not know what the file holds; the store does.
                    let from = self.files.get(&format!("/graph/{}", errand.path)).map(|b| text_of(b));
                    let n = number_of(n);
                    self.tell(Seen::Loose(model::Errand {
                        n,
                        path,
                        from,
                        to: file_of(&errand.to),
                        loose: true,
                        act: None,
                    }))
                }
                caller::Told::Said(Message::Flushed(ticket)) => {
                    let numbers = self.tickets.remove(&ticket).unwrap_or_default();
                    numbers.into_iter().try_for_each(|n| self.tell(Seen::Flushed(number_of(n))))
                }
                caller::Told::Said(Message::Finished(_, n, _)) => self.tell(Seen::Finished(number_of(n))),
                caller::Told::Said(_) => Ok(()),
            },
        }
    }

    fn tell_other(&mut self, path: &str, name: Name) -> Told {
        let file = self.files.get(path).map(|b| text_of(b));
        self.tell(Seen::Other(name, file))
    }

    fn tell_dropped(&mut self, n: u32, is_done: bool, luck: Luck) -> Told {
        // One without a line was never relied on by anybody.
        let is_told = is_done && self.told.remove(&n).is_some_and(|lines| lines > 0);
        if is_told { self.tell(Seen::Call(Call::DropLog(n as u8), luck)) } else { Ok(()) }
    }

    fn renamed(&mut self, from: String, to: String, how: Rename, luck: Luck, tested: bool) -> Told {
        if luck != Luck::Fails {
            let (moved, there) = (self.files.remove(&from), self.files.remove(&to));
            self.files.extend(moved.map(|bytes| (to.clone(), bytes)));
            self.files.extend(there.filter(|_| how == Rename::Swap).map(|bytes| (from.clone(), bytes)));
        }
        // The model knows no history: a log that is given up is gone to it, as nobody reads it any more.
        if let Place::Log(n) = place_of(&from) {
            return self.tell_dropped(n, luck != Luck::Fails, luck);
        }
        let (Place::Known(a), Place::Known(b)) = (place_of(&from), place_of(&to)) else {
            // Another program's rename from a file of its own.
            let known = [from, to].into_iter().filter(|_| !tested);
            let known: Vec<_> = known
                .filter_map(|path| match place_of(&path) {
                    Place::Known(name) => Some((path, name)),
                    _ => None,
                })
                .collect();
            return known.into_iter().try_for_each(|(path, name)| self.tell_other(&path, name));
        };
        if !tested {
            self.tell_other(&from, a)?;
            return self.tell_other(&to, b);
        }
        if let (Name::Part(..), Name::Temp(n)) = (a, b) {
            let bytes = self.files.get(if luck == Luck::Fails { &from } else { &to }).expect("it was written");
            return self.tell(Seen::Whole(n, text_of(bytes), luck));
        }
        let call = match how {
            Rename::Over => Call::RenameOver(a, b),
            Rename::IfFree => Call::RenameIfFree(a, b),
            Rename::Swap => Call::Swap(a, b),
        };
        self.tell(Seen::Call(call, luck))
    }

    // ---- The logs

    fn logs(&self) -> Vec<u32> {
        let number = |path: &String| if let Place::Log(n) = place_of(path) { Some(n) } else { None };
        self.files.keys().filter_map(number).collect()
    }

    fn last_log(&self) -> Option<u32> {
        self.logs().into_iter().filter(|n| self.told.get(n).is_some_and(|told| *told > 0)).max()
    }

    /// The lines that were not told yet. The model hears of a line only when it is flushed, or when that has failed: one
    /// that failed may be written over.
    fn tell_lines(&mut self, n: u32, luck: Luck) -> Told {
        let mut lines = self.lines(n);
        let told = self.told.get(&n).copied().unwrap_or(0);
        // One that failed is told again if it is flushed later, or read.
        self.told.insert(n, if luck == Luck::Fails { told } else { lines.len() });
        lines.drain(..told.min(lines.len()));
        // The flush before that comes to nothing also if the old log can't even be opened for it.
        if let (0, Some(old)) = (told, self.old_log.take()) {
            self.tell(Seen::Call(Call::FlushLog(old as u8), Luck::Fails))?;
        }
        if let (0, true, Some(Line::Begins(memory, _))) = (told, self.may_doubt, lines.first()) {
            self.tell_doubts(n, memory)?;
        }
        if let [Line::Begins(_, first), Line::Entry(entry), ..] = &mut lines[..] {
            *first = std::mem::take(entry); // one line in the model
            lines.remove(1);
        }
        lines
            .into_iter()
            .try_for_each(|line| self.tell(Seen::Call(Call::Append(n as u8, vec![line], Spare::Yes), luck)))
    }

    /// N1: a graph recognised only by its path may be another one; what was owed for a file that holds nothing of it, and
    /// with nothing under its number, is kept for the user and forgotten. The model knows one graph only; it is told that these were struck out.
    fn tell_doubts(&mut self, n: u32, now: &model::Memory) -> Told {
        let logs: Vec<_> = self.logs().into_iter().filter(|m| *m < n).map(|m| (m as u8, self.lines(m))).collect();
        let Some((last, _)) = logs.last() else { return Ok(()) };
        let owed = recall(&logs, &[]).owed;
        let there = PATHS.map(|path| self.files.get(&format!("/graph/{}", [P, Q][path as usize])).map(|b| text_of(b)));
        let is_strange = |path| {
            let there = there[path as usize];
            let is_begun = |n| {
                self.files.keys().any(|f| matches!(place_of(f), Place::Known(Name::Temp(m) | Name::Trash(m)) if m == n))
            };
            !owed.iter().filter(|e| e.path == path).any(|e| [e.from, e.to].contains(&there) || is_begun(e.n))
        };
        let is_gone = |e: &&model::Errand| !now.owed.iter().any(|o| o.n == e.n) && is_strange(e.path);
        let gone: Vec<_> = owed.iter().filter(is_gone).map(|e| e.n).collect();
        if gone.is_empty() {
            return Ok(());
        }
        self.tell(Seen::Call(Call::Append(*last, vec![Line::Void(gone)], Spare::Yes), Luck::Good))?;
        self.tell(Seen::Call(Call::FlushLog(*last), Luck::Good))
    }

    fn lines(&self, n: u32) -> Vec<Line> {
        let (path, bytes) =
            self.files.iter().find(|(path, _)| matches!(place_of(path), Place::Log(m) if m == n)).unwrap();
        let folder = path.rsplit_once('/').unwrap().0;
        let beside = |count| Ok(self.files.get(&format!("{folder}/{n:06}-{count}.part")).cloned());
        let content = content_of(n, bytes, beside).unwrap();
        let of_the_history = |line: &line::Line| matches!(line, line::Line::Stood(_) | line::Line::Moved(..)); // the model knows none
        content.lines.into_iter().filter(|line| !of_the_history(line)).map(|line| self.line(line)).collect()
    }

    fn line(&self, line: line::Line) -> Line {
        let page = |path: &FilePath| path_of(path.as_str()).expect("a page the model knows");
        let errand = |n, path, from, to, act| model::Errand {
            n: number_of(n),
            path: page(path),
            from: file_of(from),
            to: file_of(to),
            loose: false,
            act,
        };
        match line {
            line::Line::Opening(owed, asides) => {
                let is_of_an_act = |o: &line::OwedLine| owed.iter().any(|p| p.act == o.act && p.number != o.number);
                let act = |o| if is_of_an_act(o) || o.act != o.number { Some(number_of(o.act)) } else { None };
                let memory = model::Memory {
                    owed: owed.iter().map(|o| errand(o.number, &o.path, &o.from, &o.to, act(o))).collect(),
                    tried: owed.iter().filter(|o| o.tried).map(|o| number_of(o.number)).collect(),
                    looked_at: asides.iter().map(|aside| self.looked_at(aside)).collect(),
                };
                Line::Begins(memory, model::Entry::default())
            }
            line::Line::Entry(entry) => {
                let of_the_act: Vec<Number> = entry.act().iter().map(|e| e.number).collect();
                let EntryLine { seen, errands, .. } = entry;
                let taken_in = seen.iter().map(|s| {
                    let name = s.out_by.map_or(Name::Page(page(&s.path)), |n| Name::Temp(number_of(n)));
                    model::Sighting { path: page(&s.path), name, held: file_of(&s.holds), foreign: true }
                });
                let act = |n| of_the_act.first().filter(|_| of_the_act.contains(&n)).map(|first| number_of(*first));
                let errands = errands.iter().map(|e| errand(e.number, &e.path, &e.from, &e.to, act(e.number)));
                Line::Entry(model::Entry { taken_in: taken_in.collect(), errands: errands.collect() })
            }
            line::Line::Tried(n) => Line::Tried(number_of(n)),
            line::Line::Finished(path, n) => Line::Finished(page(&path), number_of(n)),
            line::Line::Void(numbers) => Line::Void(numbers.into_iter().map(number_of).collect()),
            line::Line::Loose(path, n) => Line::Loose(page(&path), number_of(n)),
            line::Line::Stood(_) | line::Line::Moved(..) => unreachable!("left out"),
        }
    }

    fn looked_at(&self, aside: &line::AsideLine) -> model::Sighting {
        let n = number_of(aside.number);
        let was: Option<&Was> = aside.known.last();
        let held = was.and_then(|was| self.texts.iter().find(|text| was.is(text))).and_then(file_of);
        let name = if aside.in_trash { Name::Trash(n) } else { Name::Temp(n) };
        model::Sighting { path: path_of(aside.path.as_str()).unwrap(), name, held, foreign: false }
    }
}

// ---- The runs

struct Case {
    drive: fn() -> Settings,
    /// The drive of Tine's own folder.
    home: fn() -> Settings,
    deeds: &'static [Deed],
    others: fn(&mut Sim),
    limits: Limits,
    sizes: Sizes,
}

const EDITS: &[Deed] = &[Type(P, "c+"), Pause(1500), Type(P, "d+")];
const ACTS: &[Deed] = &[Move("b", P, Q), Type(P, "c+"), Pause(1500), Delete(Q)];
const NOTHING: Limits =
    Limits { kills: 0, power_losses: 0, faults: 0, clock_jumps: 0, laggards: false, in_turn: false, steps: 20_000 };
const KILLS: Limits = Limits { kills: 2, ..NOTHING };
const USUAL: Case =
    Case { drive: Settings::ext4, home: Settings::ext4, deeds: EDITS, others: |_| {}, limits: KILLS, sizes: SMALL };

impl Case {
    fn run(&self, sim: &mut Sim) -> Result<(), String> {
        let env = sim.env();
        env.set("/", |s| *s = (self.home)());
        env.mount("/graph", (self.drive)()).map_err(|e| e.to_string())?;
        env.put("/graph/pages/p.md", "a\nb\n");
        env.put("/graph/pages/q.md", "e\n");
        let files = env.files("/graph").into_iter().map(|path| (path.clone(), env.text(&path).unwrap().into()));
        let mut teller = Teller::new(files.collect(), &(self.drive)());
        sim.program("tine", tine(self.sizes, self.deeds, caller::Shared::default()));
        (self.others)(sim);
        sim.limits = self.limits;
        sim.record();
        let ran = sim.run();
        sim.events().into_iter().try_for_each(|event| teller.event(event))?;
        ran
    }

    fn try_all(&self) {
        let in_turn = Case { limits: Limits { in_turn: true, ..self.limits }, ..*self };
        let searched = every(&|sim: &mut Sim| in_turn.run(sim), 2, 1000 * times());
        println!("{} runs, {}", searched.runs, if searched.complete { "all there are" } else { "not all" });
        if let Some(failure) = searched.failure {
            panic!("{failure}");
        }
        if let Some(failure) = by_chance(&|sim: &mut Sim| self.run(sim), 0..(300 * times()) as u64) {
            panic!("by chance: {failure}");
        }
    }
}

fn times() -> usize {
    std::env::var("TIMES").ok().and_then(|t| t.parse().ok()).unwrap_or(1)
}

fn refusing(settings: Settings) -> Settings {
    use Fault::*;
    Settings { faults: vec![NoSpace, Denied, Busy, Io, LostAnswer], ..settings }
}

#[test]
fn undisturbed() {
    for drive in [Settings::ext4, Settings::android, Settings::exfat] {
        for deeds in [EDITS, ACTS] {
            Case { drive, deeds, limits: NOTHING, ..USUAL }.try_all();
        }
    }
}

mod disasters {
    use super::*;
    const POWER: Limits = Limits { power_losses: 1, kills: 1, ..NOTHING };
    const FAULTS: Limits = Limits { faults: 2, kills: 1, ..NOTHING };
    const ONE_KILL: Limits = Limits { kills: 1, ..NOTHING };

    #[test]
    fn killed_at_edits() {
        USUAL.try_all();
    }
    #[test]
    fn killed_at_acts() {
        Case { deeds: ACTS, ..USUAL }.try_all();
    }
    #[test]
    fn killed_without_a_swap() {
        Case { drive: Settings::android, deeds: ACTS, ..USUAL }.try_all();
    }
    #[test]
    fn killed_with_many_logs() {
        Case { sizes: TINY, ..USUAL }.try_all();
    }
    #[test]
    fn power_lost() {
        Case { deeds: ACTS, limits: POWER, ..USUAL }.try_all();
    }
    #[test]
    fn power_lost_on_exfat() {
        Case { drive: Settings::exfat, deeds: ACTS, limits: POWER, ..USUAL }.try_all();
    }
    #[test]
    fn struck_out() {
        const DEEDS: &[Deed] = &[Move("b", P, Q), StrikeOut(P), Type(P, "c+"), Pause(1200), Delete(P), StrikeOut(P)];
        Case { deeds: DEEDS, ..USUAL }.try_all();
        Case { drive: || refusing(Settings::ext4()), deeds: DEEDS, limits: FAULTS, ..USUAL }.try_all();
    }

    const BESIDE: &[Deed] = &[Type(P, "c+"), Pause(1100), Delete(P), Pause(1100), Type(Q, "a+")];
    fn beside(others: fn(&mut Sim)) {
        for drive in [Settings::ext4, Settings::android] {
            Case { drive, deeds: BESIDE, others, limits: ONE_KILL, ..USUAL }.try_all();
        }
    }
    fn at_some_time(env: &Env) {
        env.sleep(Duration::from_millis(1000 + 25 * env.choose(60) as u64));
    }
    #[test]
    fn beside_logseq() {
        beside(|sim| {
            sim.other("logseq", |env| {
                at_some_time(env);
                drop(actors::logseq(env, "/graph/pages/p.md".as_ref(), &|text| format!("{text}d*\n")));
            });
        });
    }
    #[test]
    fn beside_an_editor() {
        beside(|sim| {
            sim.other("editor", |env| {
                at_some_time(env);
                drop(actors::editor_by_rename(env, "/graph/pages/p.md".as_ref(), &|text| format!("{text}d*\n")));
            });
        });
    }

    #[test]
    fn no_room_for_the_log() {
        const TYPING: &[Deed] =
            &[Type(P, "c+"), Pause(900), Type(P, "d+"), Pause(900), Type(Q, "a+"), NextLife, Type(P, "e+")];
        let others = |sim: &mut Sim| {
            sim.other("much else", |env| {
                env.sleep(Duration::from_millis(400));
                env.set("/", |s| s.space = Some(0));
                env.sleep(Duration::from_secs(20));
                env.set("/", |s| s.space = None);
            });
        };
        for sizes in [SMALL, TINY] {
            Case { deeds: TYPING, others, limits: ONE_KILL, sizes, ..USUAL }.try_all();
        }
    }
    #[test]
    fn refused() {
        Case { drive: || refusing(Settings::ext4()), deeds: ACTS, limits: FAULTS, ..USUAL }.try_all();
    }
    #[test]
    fn the_log_is_refused() {
        for sizes in [SMALL, TINY] {
            Case { home: || refusing(Settings::ext4()), deeds: ACTS, limits: FAULTS, sizes, ..USUAL }.try_all();
        }
    }
    #[test]
    fn refused_without_a_swap() {
        Case { drive: || refusing(Settings::android()), deeds: ACTS, limits: FAULTS, ..USUAL }.try_all();
    }
}
