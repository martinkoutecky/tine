//! Runs by chance: small pages, few words, my changes, and a writer who has read any of the versions. What must hold is
//! known here because the run knows what the writer had read; `take_in` has to work it out.
use crate::desk::*;
use page::{Kind, on_page, read};
use rules::{Edit, Page, Pages, Stamps, apply};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

/// The same row of numbers each time.
pub struct Chance(u64);
impl Chance {
    pub fn new(seed: u64) -> Self {
        let mut chance = Chance(seed ^ 0x9e37_79b9_7f4a_7c15);
        for _ in 0..4 {
            chance.below(2);
        }
        chance
    }
    pub fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(0x1405_7b7e_f767_814f);
        (self.0 >> 33) as usize % n
    }
    fn one<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len())]
    }
}

/// Which words there are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Words {
    /// Each word is typed once in the whole run, so nothing about it is in doubt.
    Unique,
    /// The page begins with the same few words again and again; what is typed is unique.
    Twins,
    /// Everything is written with three words.
    Few,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Mine(Act),
    /// The same, but if a word becomes another, Tine saves in the middle of it.
    MineSlowly(Act),
    /// I bring a line of a file here from another page, behind the block with this number.
    Carry(usize),
    /// He and I write the same word, neither from the other: another device began the day by the same template.
    Both(usize),
    /// Another program reads the file and puts a line of its own behind the block with this number; the writer knows nothing of it.
    Agent(usize),
    /// A program that has nothing to do with the page puts a text back that another program had written before, as `git checkout`
    /// does with a branch: the one with this number.
    Back(usize),
    Save,
    Wait(u64),
    Restart,
    /// The writer reads the file.
    Read,
    /// The writer changes his copy.
    His(Act),
    /// He writes a word anew that I have removed, as a block behind the block with this number.
    HisOld(usize),
    /// The writer writes his copy into the file.
    Write,
    /// The text he wrote last comes once more.
    Again,
}

#[derive(Clone, Debug)]
pub struct Run {
    words: Words,
    typing: Typing,
    /// Depth and number of words of each block.
    page: Vec<(u16, usize)>,
    steps: Vec<Step>,
    /// I change no line that is there.
    whole_lines: bool,
}

const MINE: [What; 16] = {
    use What::*;
    [Append, Append, Append, Begin, Replace, Replace, Replace, Cut, New, New, Child, Delete, Split, Join, Indent, Up]
};
const HIS: [What; 16] = {
    use What::*;
    [Append, Append, Begin, Replace, Replace, Replace, Cut, New, New, Child, Delete, Delete, Split, Join, Outdent, Up]
};

/// All letters of `word` stand in `other`, in this order.
fn is_within(word: &str, other: &str) -> bool {
    let mut there = other.chars();
    word.chars().all(|c| there.any(|o| o == c))
}

impl Run {
    pub fn by_chance(words: Words, seed: u64) -> Self {
        let mut chance = Chance::new(seed);
        let c = &mut chance;
        let blocks = 1 + c.below(4);
        let page = (0..blocks).map(|_| (c.below(2) as u16, [0, 1, 1, 2, 2, 3][c.below(6)])).collect();
        let typing = c.one(&[Typing::Words, Typing::Letters]);
        let mut steps = Vec::new();
        let act = |c: &mut Chance, kinds: &[What]| Act { what: c.one(kinds), block: c.below(6), word: c.below(4) };
        for _ in 0..1 + c.below(3) {
            for _ in 0..c.below(6) {
                steps.push(match c.below(12) {
                    0..5 => Step::Mine(act(c, &MINE)),
                    5 => Step::MineSlowly(Act { what: What::Replace, ..act(c, &MINE) }),
                    6..9 => Step::Save,
                    9 => Step::Read,
                    10 => Step::Wait([1, 2, 4, 11][c.below(4)]),
                    _ => Step::His(act(c, &HIS)),
                });
            }
            if c.below(12) == 0 {
                steps.push(Step::Restart);
            }
            (0..c.below(3)).for_each(|_| steps.push(Step::His(act(c, &HIS))));
            if c.below(6) == 0 {
                steps.push(Step::HisOld(c.below(6)));
            }
            steps.push(Step::Write);
            if c.below(4) == 0 {
                steps.extend([Step::Save, Step::Again]);
            }
        }
        Run { words, typing, page, steps, whole_lines: false }
    }

    /// The same, and lines come here from another page, and both write a word alike.
    pub fn with_lines_from_elsewhere(seed: u64) -> Self {
        let mut run = Run::by_chance(Words::Unique, seed);
        let mut chance = Chance::new(!seed);
        for _ in 0..1 + chance.below(3) {
            let at = chance.below(run.steps.len());
            run.steps.insert(at, Step::Carry(chance.below(6)));
            if chance.below(2) == 0 {
                run.steps.insert(at, Step::Both(chance.below(6)));
            }
        }
        run
    }

    /// The same, and a third one writes in between.
    pub fn with_an_agent(seed: u64) -> Self {
        let mut run = Run::with_lines_from_elsewhere(seed);
        let mut chance = Chance::new(seed.rotate_left(32) ^ 0x5bd1);
        for _ in 0..1 + chance.below(2) {
            let at = chance.below(run.steps.len());
            run.steps.insert(at, Step::Agent(chance.below(6)));
            if chance.below(2) == 0 {
                run.steps.insert(at, Step::Save);
            }
        }
        run
    }

    /// Other programs change, take away and put back, and I write only lines of my own. So each line of the page is one that
    /// somebody has written.
    pub fn back_and_forth(seed: u64) -> Self {
        let mut chance = Chance::new(seed);
        let c = &mut chance;
        let page = (0..1 + c.below(3)).map(|_| (c.below(2) as u16, 1 + c.below(3))).collect();
        let mut steps = Vec::new();
        let types_at = c.below(3); // in a third of the runs nobody writes here
        for _ in 0..2 + c.below(4) {
            if types_at > 0 && c.below(3) == 0 {
                let what = if c.below(2) == 0 { What::New } else { What::Child };
                steps.push(Step::Mine(Act { what, block: c.below(6), word: 0 }));
                steps.extend((c.below(3) > 0).then_some(Step::Save));
            }
            if c.below(3) == 0 {
                steps.push(Step::Back(c.below(6)));
                continue;
            }
            steps.extend((c.below(4) > 0).then_some(Step::Read));
            for _ in 0..1 + c.below(2) {
                let what = c.one(&[What::Replace, What::Replace, What::Append, What::Cut, What::Delete, What::New]);
                steps.push(Step::His(Act { what, block: c.below(6), word: c.below(4) }));
            }
            steps.push(Step::Write);
        }
        Run { words: Words::Unique, typing: Typing::Words, page, steps, whole_lines: true }
    }

    /// Runs with one thing less.
    fn smaller(&self) -> Vec<Run> {
        let mut all = Vec::new();
        for i in 0..self.steps.len() {
            let mut run = self.clone();
            run.steps.remove(i);
            all.push(run);
        }
        for i in 0..self.page.len() {
            let mut run = self.clone();
            run.page.remove(i);
            all.push(run);
            for less in [(0, self.page[i].1), (self.page[i].0, self.page[i].1.saturating_sub(1))] {
                let mut run = self.clone();
                run.page[i] = less;
                all.push(run);
            }
        }
        for i in 0..self.steps.len() {
            let (Step::Mine(act) | Step::MineSlowly(act) | Step::His(act)) = self.steps[i] else { continue };
            for less in
                [Act { block: act.block.saturating_sub(1), ..act }, Act { word: act.word.saturating_sub(1), ..act }]
            {
                let mut run = self.clone();
                run.steps[i] = match self.steps[i] {
                    Step::Mine(_) => Step::Mine(less),
                    Step::MineSlowly(_) => Step::MineSlowly(less),
                    _ => Step::His(less),
                };
                all.push(run);
            }
        }
        all.retain(|r| r.page != self.page || r.steps != self.steps);
        all
    }

    /// The smallest run found that breaks the same rule.
    pub fn smallest(self, take_in: TakeIn, rule: &str) -> Run {
        let mut run = self;
        while let Some(less) = run.smaller().into_iter().find(|r| r.go(take_in).fault.is_some_and(|f| f.rule == rule)) {
            run = less;
        }
        run
    }

    pub fn go(&self, take_in: TakeIn) -> Went {
        let mut run = Running::new(self, take_in);
        let mut fault = None;
        for step in &self.steps {
            if let Err(f) = run.step(*step) {
                fault = Some(f);
                break;
            }
        }
        Went { fault, log: run.desk.log }
    }
}

pub struct Went {
    pub fault: Option<Fault>,
    pub log: Vec<String>,
}

struct Running {
    whole_lines: bool,
    words: Words,
    desk: Desk,
    his: Copied,
    /// The version his copy began from.
    read: usize,
    last_written: Option<String>,
    count: usize,
    /// My words, and when I typed them.
    typed: BTreeMap<String, (Duration, usize)>,
    /// Words that I took off the page.
    removed: BTreeSet<String>,
    /// Words that stood there more than once, and I have removed one of them.
    thinned: BTreeSet<String>,
    ever: BTreeSet<String>,
    /// When each text of his came for the first time, counted in my changes.
    came: BTreeMap<String, usize>,
    changes: usize,
    /// Words that he and I have written, each alone.
    alike: BTreeSet<String>,
    /// Words of the third one.
    agents: BTreeSet<String>,
}

/// A page of somebody who only has the text.
struct Copied {
    pages: Pages,
    stamps: Stamps,
}
impl Copied {
    fn of(text: &str, stamps: &mut Stamps) -> Self {
        let row = read(text.as_bytes(), Kind::Markdown, stamps).row;
        let mut pages = Pages::default();
        pages.put(Arc::new(Page::of(
            PAGE,
            "copy".to_owned(),
            Kind::Markdown,
            on_page(&row, Kind::Markdown, page::Quiet::USUAL),
        )));
        Copied { pages, stamps: stamps.clone() }
    }
    fn shown(&self) -> String {
        outline(&standing(self.pages.get(PAGE).expect("just put")))
    }
}

/// What is compared when a file has come: my page before, the version he had read (if it may still count), his file, and
/// the page now.
struct Rows<'a> {
    before: &'a Row,
    version: Option<&'a Row>,
    file: &'a Row,
    after: &'a Row,
}

fn word_count(row: &Row) -> BTreeMap<String, usize> {
    let mut count = BTreeMap::new();
    row.iter().flat_map(|b| words_of(b.text())).for_each(|w| *count.entry(w).or_default() += 1);
    count
}

impl Running {
    fn new(run: &Run, take_in: TakeIn) -> Self {
        let mut count = 0;
        let mut deepest = 0;
        let mut text = String::new();
        for &(depth, n) in &run.page {
            let depth = depth.min(deepest);
            deepest = depth + 1;
            let mut word = || {
                count += 1;
                if run.words == Words::Unique {
                    format!("{}{}{}", sim_signs::token(count), count, sim_signs::token(count))
                } else {
                    sim_signs::short(count % 2).to_owned()
                }
            };
            let line = (0..n).map(|_| word()).collect::<Vec<_>>().join(" ");
            text += &format!("{}- {line}\n", "\t".repeat(depth.into()));
        }
        let mut desk = Desk::new(take_in, run.typing);
        desk.words_are_few = run.words == Words::Few;
        desk.open(&text);
        let his = Copied::of(&text, &mut Stamps::of(50));
        let ever = words_of(&text).into_iter().collect();
        Running {
            whole_lines: run.whole_lines,
            words: run.words,
            desk,
            his,
            read: 0,
            last_written: None,
            count,
            typed: BTreeMap::new(),
            removed: BTreeSet::new(),
            thinned: BTreeSet::new(),
            ever,
            came: BTreeMap::new(),
            changes: 0,
            alike: BTreeSet::new(),
            agents: BTreeSet::new(),
        }
    }

    /// A new word. One that takes the place of another begins and ends as that one did, to tempt whoever joins letters.
    fn word(&mut self, who: char, pages: &Pages, act: Act) -> String {
        self.count += 1;
        if self.words == Words::Few {
            return sim_signs::short(self.count % 3).to_owned();
        }
        let page = pages.get(PAGE).expect("there");
        let blocks: Vec<_> = page.blocks().collect();
        let old = (act.what == What::Replace && !blocks.is_empty())
            .then(|| words_of(blocks[act.block % blocks.len()].text()))
            .filter(|w| !w.is_empty())
            .map(|w| w[act.word % w.len()].clone());
        match old {
            Some(old) if old.chars().count() > 2 => {
                let (first, last) = (old.chars().next().expect("a word"), old.chars().next_back().expect("a word"));
                format!("{first}{who}{}{last}", self.count)
            }
            _ => format!("{who}{}{}", self.count, sim_signs::token(self.count)),
        }
    }

    fn i_write(&mut self, a: Act, word: &str) {
        let typing = self.desk.typing;
        self.i_do(word, |desk| desk.mine(|pages, stamps| act(pages, a, word, typing, stamps)));
    }

    fn i_do(&mut self, word: &str, change: impl FnOnce(&mut Desk)) {
        let before = word_count(&standing(self.desk.page()));
        change(&mut self.desk);
        let after = word_count(&standing(self.desk.page()));
        self.changes += 1;
        self.typed.retain(|w, _| after.contains_key(w)); // if it comes back, it is from his file
        // of two I took mine away; the other stands in a line that he wrote, in his letters
        let row = standing(self.desk.page());
        self.typed.retain(|w, _| after.get(w) >= before.get(w) || stands_in_my_letters(&row, w));
        // if it stood there already, one of the two may be his
        if after.contains_key(word) && !before.contains_key(word) {
            self.typed.insert(word.to_owned(), (self.desk.now, self.changes));
            self.ever.insert(word.to_owned());
        }
        self.thinned.extend(before.iter().filter(|b| after.get(b.0).is_some_and(|n| n < b.1)).map(|b| b.0.clone()));
        self.removed.extend(before.into_keys().filter(|w| !after.contains_key(w)));
    }

    fn step(&mut self, step: Step) -> Result<(), Fault> {
        match step {
            Step::Mine(a) => {
                let word = self.word('ž', &self.desk.pages.clone(), a);
                self.i_write(a, &word);
                Ok(())
            }
            Step::MineSlowly(a) => {
                let word = self.word('ž', &self.desk.pages.clone(), a);
                // the old word without its last letter
                let before = standing(self.desk.page());
                let edit = act(&self.desk.pages, a, &word, Typing::Words, &mut Stamps::of(98));
                let after = apply(&self.desk.pages, &edit);
                let after = word_count(&standing(after.get(PAGE).expect("there")));
                let old =
                    word_count(&before).into_keys().filter(|w| !after.contains_key(w) && w.chars().count() > 2).min();
                if let Some(old) = old.filter(|_| self.words != Words::Few) {
                    let last = old.chars().next_back().map_or(0, char::len_utf8);
                    self.i_write(a, &old[..old.len() - last]);
                    self.desk.save();
                }
                self.i_write(a, &word);
                Ok(())
            }
            Step::Carry(block) => {
                let a = Act { what: What::New, block, word: 0 };
                let word = self.word('ž', &self.desk.pages.clone(), a);
                self.i_do(&word, |desk| desk.carry(a, &word));
                Ok(())
            }
            Step::Both(block) => {
                let a = Act { what: What::New, block, word: 0 };
                let word = self.word('ž', &self.desk.pages.clone(), a);
                self.i_write(a, &word);
                let edit = act(&self.his.pages, a, &word, Typing::Words, &mut self.his.stamps);
                self.his.pages = apply(&self.his.pages, &edit);
                self.desk.log.push(format!("he writes {word:?}, too"));
                self.alike.insert(word);
                Ok(())
            }
            Step::Agent(block) => {
                let last = self.desk.stood.len() - 1;
                let mut copy = Copied::of(&outline(&self.desk.stood[last].row), &mut Stamps::of(60));
                let a = Act { what: What::New, block, word: 0 };
                let word = self.word('α', &copy.pages, a);
                let edit = act(&copy.pages, a, &word, Typing::Words, &mut copy.stamps);
                copy.pages = apply(&copy.pages, &edit);
                self.ever.insert(word.clone());
                self.desk.log.push(format!("an agent adds {word:?}"));
                self.comes(&copy.shown(), Some(last))?;
                self.agents.insert(word);
                self.changes += 1; // a text from before that isn't meant to take this away
                Ok(())
            }
            Step::Back(n) => {
                let last = self.desk.stood.len() - 1;
                let of_others: Vec<usize> = (0..last).filter(|i| !self.desk.stood[*i].ours).collect();
                let Some(at) = of_others.get(n % of_others.len().max(1)).copied() else { return Ok(()) };
                self.desk.log.push(format!("version {at} is put back"));
                self.comes(&outline(&self.desk.stood[at].row), Some(at))
            }
            Step::Save => {
                self.desk.save();
                Ok(())
            }
            Step::Wait(n) => {
                if n > 5 {
                    self.desk.save(); // after a second, or a minute at worst
                }
                self.desk.wait(n);
                Ok(())
            }
            Step::Restart => {
                self.desk.restart();
                self.came.clear();
                Ok(())
            }
            Step::Read => {
                self.read = self.desk.stood.len() - 1;
                let text = outline(&self.desk.stood[self.read].row);
                self.his = Copied::of(&text, &mut self.his.stamps);
                self.desk.log.push(format!("he reads version {}", self.read));
                Ok(())
            }
            Step::His(a) => {
                let word = self.word('𝒳', &self.his.pages.clone(), a);
                let edit: Edit = act(&self.his.pages, a, &word, Typing::Words, &mut self.his.stamps);
                self.his.pages = apply(&self.his.pages, &edit);
                self.ever.insert(word);
                Ok(())
            }
            Step::HisOld(block) => {
                let there = word_count(&standing(self.his.pages.get(PAGE).expect("there")));
                // only one that he can have read
                let had_read = &self.desk.stood[..=self.read.min(self.desk.stood.len() - 1)];
                let was_read = |w: &&String| had_read.iter().any(|s| word_count(&s.row).contains_key(*w));
                let old = self.removed.iter().filter(|w| !there.contains_key(*w)).filter(was_read).min().cloned();
                if let Some(old) = old.filter(|_| self.words == Words::Unique) {
                    let a = Act { what: What::New, block, word: 0 };
                    let edit = act(&self.his.pages, a, &old, Typing::Words, &mut self.his.stamps);
                    self.his.pages = apply(&self.his.pages, &edit);
                    self.desk.log.push(format!("he writes {old:?} anew"));
                    self.typed.remove(&old); // now it is his
                }
                Ok(())
            }
            Step::Write => {
                let text = self.his.shown();
                let versions = self.desk.stood.len();
                self.desk.log.push(format!("he had read version {}", self.read));
                self.comes(&text, Some(self.read))?;
                if self.desk.stood.len() > versions {
                    self.read = versions; // he goes on with what he has written
                }
                self.last_written = Some(text);
                Ok(())
            }
            Step::Again => match self.last_written.clone() {
                Some(text) => self.comes(&text, None),
                None => Ok(()),
            },
        }
    }

    fn comes(&mut self, text: &str, had_read: Option<usize>) -> Result<(), Fault> {
        let before = standing(self.desk.page());
        let versions = self.desk.stood.len();
        let second = self.desk.came_before(text);
        let had_read = had_read.filter(|&v| self.desk.is_candidate(v));
        let version = had_read.map(|v| self.desk.stood[v].row.clone());
        let result = self.desk.theirs(text, None);
        if self.desk.stood.len() == versions {
            return result; // no event, or it panicked
        }
        let first_came = self.came.get(text).copied();
        self.came.insert(text.to_owned(), self.changes);
        // chapter 12, the exceptions: a copy read more than ten minutes ago; then my letters may be taken for his
        let is_excused = |f: &Fault| f.rule == "place" && had_read.is_none();
        result.or_else(|f| if is_excused(&f) { Ok(()) } else { Err(f) })?;
        let after = standing(self.desk.page());
        let file = self.desk.stood.last().expect("just written").row.clone();
        if self.desk.came_to_rest {
            // D13: his text as it is, "all that falls off the page by it, of whatever age, goes to the kept texts"
            let (now, kept) = (word_count(&after), words_of(&self.desk.kept.join("\n")));
            if let Some(w) = word_count(&before).keys().find(|w| !now.contains_key(*w) && !kept.contains(w)) {
                return fault("lost", format!("{w:?} fell off when the page came to rest, and it is not kept"));
            }
            self.came.clear();
            self.removed.retain(|w| !now.contains_key(w));
            return Ok(());
        }
        if second && first_came == Some(self.changes) && says(&after) != says(&file) {
            // chapter 12: "the same old text coming a second time is taken as it is"
            return fault("twice", "the same text came a second time, and the page is not that text");
        }
        if self.words != Words::Few {
            let first = first_came.filter(|_| second);
            let rows = Rows { before: &before, version: version.as_ref(), file: &file, after: &after };
            if self.whole_lines {
                self.lines_are_whole(&rows)?;
            }
            self.words_are_there(&rows, first)?;
            if !self.may_be_stale(&file) {
                order_stays(&rows)?;
            }
        }
        let now = word_count(&after);
        self.removed.retain(|w| !now.contains_key(w));
        // what he has written himself as well, and is in the file by him, he can take away
        let his = word_count(&file);
        self.typed.retain(|w, _| !(self.alike.contains(w) && his.contains_key(w)));
        Ok(())
    }

    /// T6: a text that is one of my versions word for word can't be told from a stale copy of it.
    fn may_be_stale(&self, file: &Row) -> bool {
        let stood = &self.desk.stood[..self.desk.stood.len() - 1];
        (0..stood.len()).any(|i| stood[i].ours && self.desk.is_candidate(i) && says(&stood[i].row) == says(file))
    }

    /// T7: "between two texts of other programs nothing is ever ours".
    fn lines_are_whole(&self, rows: &Rows) -> Result<(), Fault> {
        if self.changes == 0 && says(rows.after) != says(rows.file) {
            return fault("theirs", "nobody has written here, and the page is not his text");
        }
        let is_known = |b: &Arc<rules::Block>| {
            let mut all = self.desk.stood.iter().flat_map(|s| &s.row).chain(rows.before);
            all.any(|other| other.text().trim_end() == b.text().trim_end())
        };
        match rows.after.iter().find(|b| !is_known(b)) {
            Some(b) => fault("glued", format!("nobody wrote the line {:?}", b.text())),
            None => Ok(()),
        }
    }

    fn words_are_there(&self, rows: &Rows, first_came: Option<usize>) -> Result<(), Fault> {
        let (before, version) = (word_count(rows.before), rows.version.map(word_count));
        let (file, now) = (word_count(rows.file), word_count(rows.after));
        let kept = words_of(&self.desk.kept.join("\n"));
        // D8: a line of a third program that he had not read goes only with a word, if his copy is seen to be older; an empty
        // page is taken for one being written, and a word that both wrote for one that he had read
        let misleads = |v: &BTreeMap<String, usize>| v.is_empty() || file.keys().any(|w| self.alike.contains(w));
        if let Some(version) = version.as_ref().filter(|v| !misleads(v)) {
            let last = &self.desk.stood[self.desk.stood.len() - 2].row; // what he wrote over
            let lacks = |w: &&String| !version.contains_key(*w) && !file.contains_key(*w);
            let is_older = word_count(last).keys().any(|w| self.typed.contains_key(w) && lacks(&w));
            let went = |w: &&String| before.contains_key(*w) && !now.contains_key(*w) && !kept.contains(w);
            if let Some(w) = self.agents.iter().filter(lacks).find(went).filter(|_| is_older) {
                return fault("agents", format!("{w:?} went off the page, he had not read it, and nobody is told"));
            }
        }
        // T7: "a word is never put together from two"
        if let Some(w) = now.keys().find(|w| !self.ever.contains(*w)) {
            return fault("mixed", format!("nobody wrote {w:?}"));
        }
        for (w, (when, change)) in &self.typed {
            if !before.contains_key(w) || now.contains_key(w) {
                continue;
            }
            // he wrote on in my word: all my letters stand there, in this order
            if file.keys().any(|his| now.contains_key(his) && is_within(w, his)) {
                continue;
            }
            // chapter 12: "What you typed since is still there"; "nothing anyone wrote disappears because two changes met"
            let of_others = &self.desk.stood[..self.desk.stood.len() - 1];
            let is_his = || of_others.iter().any(|s| !s.ours && word_count(&s.row).contains_key(w));
            let had_seen = version.as_ref().is_none_or(|v| v.contains_key(w))
                || first_came.is_some_and(|c| *change <= c)
                || self.whole_lines && is_his(); // his texts all come from one hand
            let is_kept = words_of(&self.desk.drawer.join("\n")).contains(w);
            if !had_seen {
                // what is older than ten minutes stands in the history (D8)
                let rule = if is_kept || self.desk.now - *when >= YOUNG { "mine" } else { "lost" };
                return fault(rule, format!("I typed {w:?}, he had not seen it, and it is off the page"));
            }
            // chapter 12: "a sentence you typed in the last ten minutes ... leads to a copy in the list of unsaved texts" (D8)
            if self.desk.now - *when < YOUNG && !is_kept {
                return fault("lost", format!("I typed {w:?} a moment ago, and it is neither on the page nor kept"));
            }
        }
        let may_be_stale = self.may_be_stale(rows.file);
        for w in file.keys().filter(|_| !may_be_stale) {
            // chapter 12: "Both changes are there"; T7: what a foreign version took away and his file holds is back
            // where it stood twice I may have removed one, and he the other
            if !now.contains_key(w) && !self.removed.contains(w) && !self.thinned.contains(w) {
                return fault(
                    "theirs",
                    format!("his file has {w:?}, I have not removed it, and it is not on the page"),
                );
            }
        }
        // D8: "nothing vanishes silently"; where he had read a version older than ten minutes, protection ends (01)
        let his_lines = if rows.version.is_some() { &rows.file[1..] } else { &[] };
        for b in his_lines {
            let line = words_of(b.text());
            let is_gone = !line.is_empty() && line.iter().all(|w| !now.contains_key(w));
            if !is_gone || line.iter().all(|w| kept.contains(w)) {
                continue;
            }
            let has_it = |i: &usize| self.desk.stood[*i].row.iter().any(|x| x.text() == b.text());
            // a line of mine that only has more words has not removed his
            let lacks = |i: usize| {
                let holds = |x: &Arc<rules::Block>| line.iter().all(|w| words_of(x.text()).contains(w));
                self.desk.stood[i].ours && !self.desk.stood[i].row.iter().any(holds)
            };
            let candidates: Vec<usize> =
                (0..self.desk.stood.len() - 1).filter(|&i| self.desk.is_candidate(i)).collect();
            let is_old = match candidates.iter().rposition(has_it) {
                Some(at) => candidates[at..].iter().any(|&i| lacks(i)),
                // He wrote this line. All words in it that I had not removed are on the page (rule "theirs"); that it brings
                // back only one that I had changed is a limit (01, "Where protection ends").
                None => false,
            };
            if is_old {
                return fault("silent", format!("his line {:?} is old, and neither on the page nor kept", b.text()));
            }
        }
        for (w, &n) in &now {
            // chapter 12: "never lost, doubled or moved to the wrong place"
            let others = self.desk.told.iter().filter(|t| match t {
                acts::Told::TwoWordings { other, .. } => {
                    rows.after.iter().any(|b| b.id == *other && words_of(b.text()).contains(w))
                }
                _ => false,
            });
            // if a block that I removed is back, so is what I had written in it
            let was = usize::from(self.removed.contains(w));
            let may = before.get(w).max(file.get(w)).copied().unwrap_or(0).max(was) + others.count();
            if n > may && !self.alike.contains(w) && self.typed.contains_key(w) | (self.words == Words::Unique) {
                return fault("doubled", format!("{w:?} stands there {n} times"));
            }
        }
        for w in &kept {
            if now.contains_key(w) && self.typed.contains_key(w) && !file.contains_key(w) {
                return fault("kept", format!("{w:?} is kept as if it had gone, and stands on the page"));
            }
        }
        Ok(())
    }
}

/// Chapter 12: "never lost, doubled or moved to the wrong place". Blocks that stand alike in the version read, in the file
/// and on my page, in the same order everywhere, are there once and in this order.
fn order_stays(rows: &Rows) -> Result<(), Fault> {
    let Rows { before, version, file, after } = *rows;
    let Some(version) = version else { return Ok(()) };
    let places = |row: &Row, text: &str| -> Vec<usize> { (1..row.len()).filter(|&i| row[i].text() == text).collect() };
    let mut quiet: Vec<(&str, [usize; 4])> = Vec::new();
    for b in &version[1..] {
        let there = [version, file, before].map(|row| places(row, b.text()));
        let [[v], [f], [m]] = there.each_ref().map(|p| &p[..]) else { continue };
        if words_of(b.text()).is_empty() {
            continue;
        }
        // words of mine may have come into the line, if the version read was in doubt
        let words = words_of(b.text());
        let all = word_count(version);
        if words.iter().any(|w| all[w] > 1) {
            continue; // twins (Q11)
        }
        let holding = |row: &Row| -> Vec<usize> {
            (1..row.len()).filter(|&i| words.iter().all(|w| words_of(row[i].text()).contains(w))).collect()
        };
        // other lines may have had its words, too: the first wording of two, if he has split the second
        let lines = holding(after);
        if lines.is_empty() || lines.len() > holding(before).len() {
            let n = lines.len();
            return fault("order", format!("nobody touched {:?}, and it stands there {n} times", b.text()));
        }
        let (([a], _) | (_, [a])) = (&places(after, b.text())[..], &lines[..]) else { continue };
        quiet.push((b.text(), [*v, *f, *m, *a]));
    }
    for x in &quiet {
        for y in &quiet {
            let is_above = [0, 1, 2].iter().all(|&i| x.1[i] < y.1[i]);
            if is_above && x.1[3] > y.1[3] {
                return fault("order", format!("{:?} stood above {:?} everywhere, and stands below it", x.0, y.0));
            }
        }
    }
    Ok(())
}

/// Two Tines at work on one page for a while, then at rest; `two.py` in `scratch/repair-opus3` is the same for the model, and
/// the numbers of `design/00` and Q19 were counted with its mixture of changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Between {
    /// Both have the same folder open (S030).
    OneFile,
    /// A sync carries whole files to and fro, also old ones (S029).
    Sync,
    /// Both have the same folder open, and an agent writes what it read some time ago.
    Agent,
}

#[derive(Clone, Debug, Default)]
pub struct Counted {
    pub runs: usize,
    pub typed: usize,
    /// Off the page and in no kept text.
    pub lost: usize,
    pub off_but_kept: usize,
    pub mixed: usize,
    pub doubled: usize,
    /// One run for each kind of fault, as a story.
    pub examples: BTreeMap<&'static str, (u64, Vec<String>)>,
}
impl Counted {
    pub fn add(&mut self, other: Counted) {
        self.runs += other.runs;
        self.typed += other.typed;
        self.lost += other.lost;
        self.off_but_kept += other.off_but_kept;
        self.mixed += other.mixed;
        self.doubled += other.doubled;
        for (kind, example) in other.examples {
            let shorter = self.examples.get(kind).is_none_or(|e| e.1.len() > example.1.len());
            if shorter {
                self.examples.insert(kind, example);
            }
        }
    }
}

struct Device {
    desk: Desk,
    /// Which of the two files it has open.
    file: usize,
}

pub fn long_run(take_in: TakeIn, between: Between, seed: u64) -> Result<Counted, (Fault, Vec<String>)> {
    let mut chance = Chance::new(seed);
    let c = &mut chance;
    let [a, b, d, e, f] = std::array::from_fn(|i| format!("s{i}{}", sim_signs::token(i)));
    let begin =
        [format!("- {a} {b}\n"), format!("- {d}\n"), "- \n".into(), format!("- {e} {f}\n")][..1 + c.below(4)].concat();
    let mut files = [begin.clone(), begin.clone()];
    let mut devices = [0, 1].map(|n| {
        let mut desk = Desk::new(take_in, Typing::Words);
        desk.open(&begin);
        Device { desk, file: if between == Between::Sync { n } else { 0 } }
    });
    let mut log = vec![format!("the file                          {}", brief(&begin))];
    let (mut typed, mut gone, mut count) = (Vec::new(), BTreeSet::new(), 0);
    let (mut stale, mut carried): (Option<String>, BTreeSet<(usize, String)>) = (None, BTreeSet::new());

    let look = |d: &mut Device, files: &[String; 2], log: &mut Vec<String>| {
        let result = d.desk.theirs(&files[d.file], None);
        log.push(format!("  its page                        {}", brief(&d.desk.shown())));
        // the same file once more is tried in the short runs; no caller asks it, and here the words are counted
        result.or_else(|f| if f.rule == "again" { Ok(()) } else { Err((f, log.clone())) })?;
        if d.desk.page().blocks().count() > 100 {
            return Err((Fault { rule: "rest", what: "the page grows without end".to_owned() }, log.clone()));
        }
        Ok(())
    };
    let save = |d: &mut Device, files: &mut [String; 2], log: &mut Vec<String>| {
        look(d, files, log)?;
        d.desk.save();
        files[d.file] = d.desk.shown();
        Ok(())
    };
    let word = |count: &mut usize, who: char| {
        *count += 1;
        format!("{who}{count}{}", sim_signs::token(*count))
    };
    for _ in 0..3 + c.below(12) {
        match (c.below(10), between) {
            (0..7, _) => {
                let n = c.below(2);
                let what = match c.below(10) {
                    0..3 => c.one(&[What::New, What::Child]),
                    3..8 => What::Append,
                    8 => What::Delete,
                    _ => What::Cut,
                };
                let a = Act { what, block: c.below(8), word: 0 };
                let w = word(&mut count, ['é', 'y'][n]);
                let d = &mut devices[n];
                let before = word_count(&standing(d.desk.page()));
                d.desk.mine(|pages, stamps| act(pages, a, &w, Typing::Words, stamps));
                let after = word_count(&standing(d.desk.page()));
                gone.extend(before.into_keys().filter(|w| !after.contains_key(w)));
                if after.contains_key(&w) {
                    typed.push(w);
                }
                log.push(format!(
                    "{} changes its page to             {}",
                    ["laptop", "phone"][n],
                    brief(&d.desk.shown())
                ));
                if c.below(5) > 0 {
                    log.push(format!("{} saves", ["laptop", "phone"][n]));
                    save(&mut devices[n], &mut files, &mut log)?;
                }
            }
            (_, Between::Sync) => {
                let from = c.below(2);
                if carried.insert((1 - from, files[from].clone())) {
                    files[1 - from] = files[from].clone();
                    log.push(format!(
                        "sync brings the {}              {}",
                        ["phone", "laptop"][from],
                        brief(&files[from])
                    ));
                    save(&mut devices[1 - from], &mut files, &mut log)?;
                }
            }
            (_, Between::Agent) => match stale.take() {
                None => {
                    log.push("the agent reads".to_owned());
                    stale = Some(files[0].clone());
                }
                Some(text) => {
                    let w = word(&mut count, '𝒴');
                    let mut lines: Vec<&str> = text.lines().collect();
                    let line = format!("- {w}");
                    lines.insert(c.below(lines.len() + 1), &line);
                    files[0] = lines.join("\n") + "\n";
                    typed.push(w);
                    log.push(format!("the agent writes                  {}", brief(&files[0])));
                    let n = c.below(2);
                    log.push(format!("{} saves", ["laptop", "phone"][n]));
                    save(&mut devices[n], &mut files, &mut log)?;
                }
            },
            _ => {
                let n = c.below(2);
                log.push(format!("{} looks", ["laptop", "phone"][n]));
                look(&mut devices[n], &files, &mut log)?;
            }
        }
    }
    log.push("nobody writes any more".to_owned());
    let mut rests = false;
    let ours = |d: &Device| d.desk.stood.iter().filter(|s| s.ours).count();
    let written = [0, 1].map(|n| ours(&devices[n]));
    for _ in 0..12 {
        let before = files.clone();
        for n in 0..2 {
            save(&mut devices[n], &mut files, &mut log)?;
            if between == Between::Sync {
                files[1 - n] = files[n].clone();
            }
        }
        rests = files == before && devices.iter().all(|d| d.desk.shown() == files[0]);
        if rests {
            break;
        }
    }
    if !rests {
        // chapter 12 "never doubled"; S029: "it comes to rest, both devices showing the same"
        return Err((Fault { rule: "rest", what: "it does not come to rest".to_owned() }, log));
    }
    if let Some(n) = [0, 1].into_iter().find(|&n| ours(&devices[n]) - written[n] > 5) {
        let n = ours(&devices[n]) - written[n];
        // D13: "each writes five times at most after the last thing somebody did on it"
        return Err((Fault { rule: "rest", what: format!("one of them wrote {n} times more") }, log));
    }
    let mut counted = Counted { runs: 1, typed: typed.len(), ..Counted::default() };
    let now = word_count(&standing(devices[0].desk.page()));
    let drawer: Vec<String> = devices.iter().flat_map(|d| words_of(&d.desk.drawer.join("\n"))).collect();
    let known = words_of(&begin);
    let mut example = |kind, w: &str| {
        let mut story = log.clone();
        story.push(format!("{kind}: {w}"));
        counted.examples.insert(kind, (seed, story));
    };
    for w in typed.iter().filter(|w| !now.contains_key(*w) && !gone.contains(*w)) {
        if drawer.contains(w) {
            counted.off_but_kept += 1;
        } else {
            counted.lost += 1;
            example("lost", w);
        }
    }
    for (w, n) in &now {
        if !typed.contains(w) && !known.contains(w) {
            counted.mixed += 1;
            example("mixed", w);
        } else if *n > 1 {
            counted.doubled += 1;
            example("doubled", w);
        }
    }
    Ok(counted)
}

/// Does something for each seed, on several threads; the results in the order of the threads.
pub fn side_by_side<T: Send>(seeds: u64, what: impl Fn(&mut dyn Iterator<Item = u64>) -> T + Sync) -> Vec<T> {
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get().min(6)) as u64;
    std::thread::scope(|scope| {
        let what = &what;
        let start = |t: u64| scope.spawn(move || what(&mut (0..seeds).filter(|s| s % threads == t)));
        let all: Vec<_> = (0..threads).map(start).collect();
        all.into_iter().map(|t| t.join().expect("a thread of the test")).collect()
    })
}
