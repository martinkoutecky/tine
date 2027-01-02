//! One situation, and what must hold after each of its runs.

use crate::tine::{Ended, tine};
use crate::window::Deed;
use crate::words::Words;
use crate::{DRAWERS, GRAPH, PAGES, file_of};
use sim_world::{Clock, Limits, Place, Settings, Sim, by_chance, every, replay};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;
use std::time::Duration;
use store::Sizes;

#[derive(Clone, Copy)]
pub struct Case {
    pub drive: fn() -> Settings,
    /// The drive of Tine's own folder.
    pub home: fn() -> Settings,
    pub windows: usize,
    /// The pages that each window shows; those not named here show all.
    pub shown: &'static [&'static [&'static str]],
    /// Which window does what in which row, in the first life. (Then `by_chance` more, in each life.)
    pub script: &'static [(usize, Deed, usize)],
    pub by_chance: usize,
    /// The pages link to each other.
    pub links: bool,
    /// What stands before the first bullet of a.
    pub head: &'static str,
    /// Once the other programs have stopped, check the files before asking a new window what it sees.
    pub walk_away: bool,
    pub losses: usize,
    /// So many commands add a word to the first page, before the windows do anything.
    pub adds: usize,
    /// An act over so many files makes a backup first (D11).
    pub many: usize,
    /// A second Tine opens the graph after a while; only where locks don't work does it get in (D1).
    pub second: bool,
    pub others: fn(&mut Sim, Words),
    pub limits: Limits,
    pub sizes: Sizes,
    /// If there are several, each run takes one of these for `Sizes::young`; a text may then stand anywhere where the user can
    /// find it, and be it in the history (D11).
    pub young: &'static [Duration],
    /// False: to see that it is needed.
    pub has_history: bool,
    /// Between the last deed and the end. The other programs must have done all they do by then.
    pub rest: Duration,
}

pub const NOTHING: Limits =
    Limits { kills: 0, power_losses: 0, faults: 0, clock_jumps: 0, laggards: false, in_turn: false, steps: 100_000 };

pub const USUAL: Case = Case {
    drive: Settings::ext4,
    home: Settings::ext4,
    windows: 2,
    shown: &[],
    script: &[],
    second: false,
    by_chance: 0,
    links: false,
    head: "",
    walk_away: false,
    losses: 0,
    adds: 0,
    many: 10,
    others: |_, _| {},
    limits: NOTHING,
    sizes: Sizes { log: 16 * 1024, readers: 1, ..Sizes::USUAL },
    young: &[Sizes::USUAL.young],
    has_history: true,
    rest: Duration::from_secs(25),
};

impl Case {
    pub fn run(&self, sim: &mut Sim) -> Result<(), String> {
        let env = sim.env();
        env.set("/", |s| *s = (self.home)());
        env.mount(GRAPH, (self.drive)()).map_err(|e| e.to_string())?;
        let (words, ended) = (Words::default(), Rc::<RefCell<Ended>>::default());
        let link = |name: &str| if self.links { format!(" [[{name}]]") } else { String::new() };
        let a = format!("{}- s1z{}\n\t- s2z\n- s3z{}\n", self.head, link("b"), link("a"));
        words.stand_there(&env, &file_of(PAGES[0]), &a);
        words.stand_there(&env, &file_of(PAGES[1]), &format!("- s4z{}\n", link("a")));
        let any_time = self.any_time();
        let young = if any_time { self.young[sim.choose(self.young.len())] } else { self.young[0] };
        let case = Case { sizes: Sizes { young, ..self.sizes }, ..*self };
        sim.program("tine", tine(case, words.clone(), ended.clone()));
        if self.second {
            let tine = tine(case, words.clone(), ended.clone());
            sim.program("second", move |env| {
                env.sleep(Duration::from_millis(500 * env.choose(12) as u64));
                tine(env);
            });
        }
        (self.others)(sim, words.clone());
        sim.limits = Limits { in_turn: sim.limits.in_turn, ..self.limits };
        sim.run()?;

        let ended = ended.borrow();
        if ended.lives == 0 {
            return Err(format!("no life came to its end; not opened: {:?}", ended.not_opened));
        }
        let env = sim.env();
        // Of two that write in turn nobody can say who came last.
        let mut paths = env.files(&format!("{GRAPH}/pages"));
        paths.sort();
        let all: BTreeSet<&String> = paths.iter().chain(ended.texts.keys()).collect();
        for path in all.into_iter().filter(|_| !self.second) {
            let (file, page) = (env.text(path), ended.texts.get(path));
            if file.as_deref().unwrap_or_default() != page.map_or("", String::as_str) {
                return Err(format!("{path} holds {file:?}, but the page is {page:?}"));
            }
        }
        let mut all = places(sim);
        if any_time && self.has_history {
            let texts = store::texts_in(&env.files(DRAWERS), |path| env.bytes(path));
            env.put("/history", &String::from_utf8_lossy(&texts));
            all.push(Place::plain("/history"));
        }
        // Safe once is safe for ever; and twice is one too many, except where two Tines do not know of each other.
        let files: Vec<(&str, String)> =
            paths.iter().map(|path| (path.as_str(), env.text(path).unwrap_or_default())).collect();
        if !self.second
            && !any_time
            && let Some(word) = words.doubled(&files)
        {
            return Err(format!("{word} stands twice: {files:?}"));
        }
        sim.check(&all, Duration::ZERO)
    }

    /// Then only the texts count, and not where they stand.
    pub(crate) fn any_time(&self) -> bool {
        self.young.len() > 1
    }

    /// Every run with up to two oddities, as far as it goes; then some by chance.
    pub fn try_all(&self) {
        self.tries(400, 400);
    }

    /// The simplest runs, one after the other.
    pub fn first(&self, runs: usize) {
        let searched = every(&|sim| self.run(sim), 1, runs * times());
        if let Some(failure) = searched.failure {
            panic!("{:?}: {failure}", self.script);
        }
    }

    pub fn tries(&self, orderly: usize, by: usize) {
        let times = times();
        let run = |in_turn: bool| {
            move |sim: &mut Sim| {
                sim.limits.in_turn = in_turn;
                self.run(sim)
            }
        };
        if let Ok(picks) = std::env::var("AGAIN") {
            let picks: Vec<u32> = picks.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect();
            match replay(&run(false), &picks) {
                Some(failure) => panic!("{failure}"),
                None => return,
            }
        }
        let searched = every(&run(true), 2, orderly * times);
        println!("{} runs, {}", searched.runs, if searched.complete { "all there are" } else { "not all" });
        if let Some(failure) = searched.failure {
            panic!("{failure}");
        }
        if let Some(failure) = by_chance(&run(false), 0..(by * times) as u64) {
            panic!("by chance: {failure}");
        }
    }
}

fn times() -> usize {
    std::env::var("TIMES").ok().and_then(|t| t.parse().ok()).unwrap_or(1)
}

/// Where the user finds his texts.
fn places(sim: &Sim) -> Vec<Place> {
    let mut all: Vec<Place> = ["pages", "logseq/.recycle"].map(|f| Place::plain(&format!("{GRAPH}/{f}"))).into();
    let files = sim.env().files(DRAWERS);
    let mut kept: Vec<String> =
        files.iter().filter_map(|f| Some(format!("{}/kept", f.split_once("/kept/")?.0))).collect();
    kept.dedup();
    all.extend(kept.iter().map(|folder| Place::plain(folder)));
    let zips = files.into_iter().filter(|f| f.ends_with(".zip"));
    all.extend(zips.map(|below| Place { below, read: unpacked }));
    all
}

/// All texts in a backup, one after the other.
fn unpacked(zip: &[u8]) -> Vec<u8> {
    let mut all = vec![];
    if let Ok(mut archive) = zip::ZipArchive::new(std::io::Cursor::new(zip)) {
        for i in 0..archive.len() {
            let _ = archive.by_index(i).map(|mut file| std::io::copy(&mut file, &mut all));
        }
    }
    all
}
