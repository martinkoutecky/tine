//! A desk: one page, its file, and the versions the file has held, as the authority keeps them. Whoever is tried
//! (`take_in`, or a careless one) is handed in. After each foreign version is checked what always holds.
//!
//! Outlines are written as in `situations.md`: `⏎` is a line break in the file, `⇥` one level.
use acts::Told;
use foreign::{Seen, Taken, Version};
use page::{Kind, closing_all, exchanges, in_file, is_word, on_page, opening_hidden, read, words};
use rules::{
    Block, BlockId, Change, Edit, Fresh, Letters, Page, PageId, Pages, Place, Run, Spot, Stamp, Stamps, apply,
};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::time::Duration;

pub type TakeIn = fn(&Seen, &mut Stamps) -> Taken;
pub type Row = Vec<Arc<Block>>;

pub const PAGE: PageId = PageId(Stamp::new(0, 1));
/// A page that blocks of ours can go to.
pub const OTHER: PageId = PageId(Stamp::new(0, 2));
/// Who makes my letters.
const ME: u32 = 7;
pub const YOUNG: Duration = Duration::from_secs(600);
pub const fn minutes(n: u64) -> Duration {
    Duration::from_secs(60 * n)
}

/// How a word becomes another: typed anew as a whole, or only the letters that differ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Typing {
    Words,
    Letters,
}

/// Which rule does not hold, and how it shows.
#[derive(Clone, Debug)]
pub struct Fault {
    pub rule: &'static str,
    pub what: String,
}
pub fn fault<T>(rule: &'static str, what: impl Into<String>) -> Result<T, Fault> {
    Err(Fault { rule, what: what.into() })
}

/// A text the file has held.
#[derive(Clone)]
pub struct Stood {
    pub row: Row,
    pub ours: bool,
    pub since: Duration,
    /// When it was written over.
    pub until: Option<Duration>,
    /// It came a second time and was taken as it is; its writer had read all that stood before (D7).
    pub is_meant: bool,
}

#[derive(Clone)]
pub struct Desk {
    take_in: TakeIn,
    pub pages: Pages,
    pub typing: Typing,
    /// Everybody writes the same few words, so nobody can say whose a word is.
    pub words_are_few: bool,
    me: Stamps,
    core: Stamps,
    /// Who makes the letters that were typed before the last start.
    earlier: Stamps,
    pub now: Duration,
    /// All of them, oldest first; the last is what the file holds.
    pub stood: Vec<Stood>,
    /// Foreign texts, and the page as it was when they had been taken in (D7, `Seen::before`).
    came: Vec<(String, Duration, Arc<Page>)>,
    pub told: Vec<Told>,
    /// What went to the kept texts: words of mine, and old lines of his (D8).
    pub kept: Vec<String>,
    /// All that was kept since the page was opened.
    pub drawer: Vec<String>,
    pub log: Vec<String>,
    /// How often a foreign version was taken in and the page then written back, since I last changed it (D13).
    rounds: u32,
    has_taken_in: bool,
    /// The last foreign version was taken as it is, so that the page comes to rest (D13).
    pub came_to_rest: bool,
}

/// D13: so often a page is written back; then the next foreign version is taken as it is.
const ROUNDS: u32 = 5;

impl Desk {
    /// The page before it has a file.
    pub fn new(take_in: TakeIn, typing: Typing) -> Self {
        let mut core = Stamps::given(Run::new(Stamp::new(0, 10), u32::MAX >> 1));
        let mut pages = Pages::default();
        for id in [PAGE, OTHER] {
            pages.put(Arc::new(Page::new(id, "page".to_owned(), Kind::Markdown, core.block())));
        }
        Desk {
            take_in,
            pages,
            typing,
            words_are_few: false,
            me: Stamps::of(ME),
            core,
            earlier: Stamps::of(1),
            now: Duration::ZERO,
            // there is no file: handed in as a version without even a head (`foreign::Version`)
            stood: vec![Stood { row: vec![], ours: false, since: Duration::ZERO, until: None, is_meant: false }],
            came: vec![],
            told: vec![],
            kept: vec![],
            drawer: vec![],
            log: vec![],
            rounds: 0,
            has_taken_in: false,
            came_to_rest: false,
        }
    }

    fn note(&mut self, what: &str, outline: &str) {
        self.log.push(format!("{what:<34}{}", brief(outline)));
    }

    pub fn page(&self) -> &Arc<Page> {
        self.pages.get(PAGE).expect("it is always there")
    }
    pub fn shown(&self) -> String {
        outline(&standing(self.page()))
    }

    /// The file as it is when the page is opened, an hour ago.
    pub fn open(&mut self, file: &str) {
        let row = read(file.as_bytes(), Kind::Markdown, &mut self.core).row;
        self.pages.put(Arc::new(Page::of(
            PAGE,
            "page".to_owned(),
            Kind::Markdown,
            on_page(&row, Kind::Markdown, page::Quiet::USUAL),
        )));
        self.stood = vec![Stood { row, ours: false, since: self.now, until: None, is_meant: false }];
        self.wait(60);
        self.log.clear();
        self.note("the file", file);
    }

    pub fn wait(&mut self, n: u64) {
        self.now += minutes(n);
        self.log.push(format!("{n} minutes pass"));
    }

    /// I change something on the page.
    pub fn mine(&mut self, change: impl FnOnce(&Pages, &mut Stamps) -> Edit) {
        let edit = change(&self.pages, &mut self.me);
        self.i_did(edit);
    }

    /// A line comes from another page: its letters are those of a file.
    pub fn carry(&mut self, place: Act, line: &str) {
        let edit = act(&self.pages, place, line, Typing::Words, &mut self.core);
        self.i_did(edit);
    }

    fn i_did(&mut self, edit: Edit) {
        self.pages = apply(&self.pages, &edit);
        (self.rounds, self.has_taken_in) = (0, false);
        let shown = self.shown();
        self.note("I change it to", &shown);
    }

    /// I change the page to this outline, block by block and word by word.
    pub fn write(&mut self, wanted: &str) {
        let wanted_row = read(wanted.as_bytes(), Kind::Markdown, &mut Stamps::of(99)).row;
        let typing = self.typing;
        self.mine(|pages, stamps| {
            let page = pages.get(PAGE).expect("it is always there");
            let old: Vec<_> = standing(page).split_off(1);
            let pairs = align(&old, &wanted_row[1..]);
            let want = |(b, from): (&Arc<Block>, Option<usize>)| Want {
                from: from.map(|i| old[i].id),
                depth: b.depth,
                text: b.text().to_owned(),
            };
            let blocks: Vec<Want> = wanted_row[1..].iter().zip(pairs).map(want).collect();
            arrange(pages, Some(wanted_row[0].text()), &blocks, typing, stamps)
        });
        assert_eq!(says(&standing(self.page())), says(&wanted_row), "the desk itself: my change went wrong");
    }

    /// The page goes into the file.
    pub fn save(&mut self) {
        let row = standing(self.page());
        if self.stood.last().is_none_or(|s| says(&s.row) != says(&row)) {
            self.note(&format!("saved, version {}", self.stood.len()), &outline(&row));
            self.holds(Stood { row, ours: true, since: self.now, until: None, is_meant: false });
            self.rounds += u32::from(std::mem::take(&mut self.has_taken_in));
        }
    }

    fn holds(&mut self, version: Stood) {
        self.stood.last_mut().into_iter().for_each(|s| s.until = Some(self.now));
        self.stood.push(version);
    }

    /// Tine is closed and started again: the versions are read from the log, the page from its file.
    pub fn restart(&mut self) {
        self.save();
        let mut last: Option<Row> = None;
        for s in self.stood.iter_mut().filter(|s| !s.row.is_empty()) {
            s.is_meant = false;
            let maker = if s.ours { &mut self.earlier } else { &mut self.core };
            let new = read(outline(&s.row).as_bytes(), Kind::Markdown, maker).row;
            s.row = last.map_or(new.clone(), |l| foreign::adopt(&l, &new));
            last = Some(s.row.clone());
        }
        let row = on_page(&last.unwrap_or_default(), Kind::Markdown, page::Quiet::USUAL);
        self.pages.put(Arc::new(Page::of(PAGE, "page".to_owned(), Kind::Markdown, row)));
        self.came.clear(); // "after a restart the first time counts anew" (D7)
        (self.rounds, self.has_taken_in) = (0, false);
        self.note("Tine is started again", "");
    }

    /// Whether its writer can have read this version (T6): the last one, or one written over in the last ten minutes.
    pub fn is_candidate(&self, version: usize) -> bool {
        let meant = self.stood.iter().rposition(|s| s.is_meant).unwrap_or(0);
        version >= meant && self.stood.get(version).is_some_and(|s| s.until.is_none_or(|u| self.now - u < YOUNG))
    }

    /// Is this the second time that this text comes within ten minutes, and in the place of one of mine (D7)?
    pub fn came_before(&self, file: &str) -> bool {
        self.first_time(file).is_some()
    }
    fn first_time(&self, file: &str) -> Option<&Arc<Page>> {
        let is_over_mine = self.stood.last().is_some_and(|s| s.ours);
        let first = self.came.iter().rev().find(|c| c.0 == file && self.now - c.1 < YOUNG);
        first.filter(|_| is_over_mine).map(|c| &c.2)
    }

    /// Another program has written the file. `known`: the version it had read, if somebody can tell.
    pub fn theirs(&mut self, file: &str, known: Option<usize>) -> Result<(), Fault> {
        self.note("another program writes", file);
        (self.told, self.kept, self.came_to_rest) = (vec![], vec![], false);
        let new = read(file.as_bytes(), Kind::Markdown, &mut self.core).row;
        if self.stood.last().is_some_and(|s| says(&s.row) == says(&new)) {
            return Ok(()); // no event (D12)
        }
        let (now, before) = (self.now, self.pages.clone());
        let candidates: Vec<usize> = (0..self.stood.len()).filter(|&i| self.is_candidate(i)).collect();
        let version = |&i: &usize| {
            let s = &self.stood[i];
            Version { row: s.row.clone(), ours: s.ours, age: now - s.since }
        };
        let versions: Vec<Version> = candidates.iter().map(version).collect();
        let read = known.map(|k| candidates.iter().position(|&i| i == k).expect("the desk itself: too old"));
        let second = self.first_time(file).cloned();
        self.came_to_rest = self.rounds >= ROUNDS && known.is_none();
        let second = if self.came_to_rest { Some(self.page().clone()) } else { second };
        let seen = Seen {
            page: self.page(),
            versions: &versions,
            new: &new,
            read,
            before: second.as_deref(),
            young: YOUNG,
            quiet: page::Quiet::USUAL,
        };
        let mut stamps = Stamps::given(self.core.rest());
        let taken = catch_unwind(AssertUnwindSafe(|| (self.take_in)(&seen, &mut stamps)));
        let Ok(mut taken) = taken else { return fault("panic", "take_in panicked") };
        // 13: "a pure function"; a seed repeats a run only if it is one
        let once_more = (self.take_in)(&seen, &mut self.core.clone());
        let is_pure = format!("{taken:?}") == format!("{once_more:?}");
        self.core = stamps;
        self.pages = apply(&before, &taken.edit);
        let shown = self.shown();
        self.note("the page is now", &shown);
        let mut kept = [&taken.kept[..], &taken.old].concat();
        if self.came_to_rest {
            // the caller keeps all that falls off, of whatever age
            kept = fallen_off(before.get(PAGE).expect("there"), &new);
            taken.told = kept.first().map(|_| Told::Kept { page: PAGE }).into_iter().collect();
            self.note("so that it comes to rest", "");
        }
        if !kept.is_empty() {
            self.note("kept", &kept.join(" | "));
        }
        self.drawer.extend(kept.iter().cloned());
        (self.told, self.kept) = (taken.told.clone(), kept);
        let old_text = self.is_old_text(&new, second.is_some());
        self.holds(Stood { row: taken.base.clone(), ours: false, since: now, until: None, is_meant: second.is_some() });
        if self.came_to_rest {
            self.came.clear();
            (self.rounds, self.has_taken_in) = (0, false);
            if says(&standing(self.page())) != says(&new) {
                return fault("rest", "after five rounds his text is not taken as it is (D13)");
            }
        } else {
            self.has_taken_in = true;
        }
        self.came.retain(|c| second.is_none() && c.0 != file); // who writes the same twice had read all before
        if says(&standing(self.page())) != says(&taken.base) {
            self.came.push((file.to_owned(), now, self.page().clone())); // it was not left as it came (D7)
        }

        if !is_pure {
            let other = apply(&before, &once_more.edit);
            let other = outline(&standing(other.get(PAGE).expect("there")));
            return fault("pure", format!("the same question once more is answered with {}", brief(&other)));
        }
        spells_the_file(&new, &taken.base)?;
        each_once(&self.pages, &taken.base)?;
        told_is_true(before.get(PAGE).expect("there"), self.page(), &taken, self.kept.is_empty())?;
        if !self.words_are_few {
            letters_stay(before.get(PAGE).expect("there"), self.page())?;
        }
        // empty bullets are twins (Q11)
        let written = |page: &Page| {
            says(&standing(page))
                .into_iter()
                .enumerate()
                .filter(|(i, b)| *i == 0 || !b.1.is_empty())
                .map(|b| b.1)
                .collect::<Vec<_>>()
        };
        if known.is_none() && old_text && written(before.get(PAGE).expect("there")) != written(self.page()) {
            return fault("stale", "an older version of ours came back, and the page is another now");
        }
        self.come_again(file)
    }

    /// It spells a version since which only we have written, and comes for the first time.
    fn is_old_text(&self, new: &Row, second: bool) -> bool {
        let since_the_last_foreign = self.stood.iter().rposition(|s| !s.ours).unwrap_or(0);
        let is_it = |i: usize| self.is_candidate(i) && says(&self.stood[i].row) == says(new);
        !second && (since_the_last_foreign..self.stood.len()).any(is_it)
    }

    /// Chapter 12, Truth ("the same text: nothing is reported"), D3 ("another look is no second coming").
    fn come_again(&mut self, file: &str) -> Result<(), Fault> {
        let last = self.stood.last().expect("just written");
        let version = [Version { row: last.row.clone(), ours: false, age: Duration::ZERO }];
        let mut stamps = Stamps::given(self.core.rest());
        let new = read(file.as_bytes(), Kind::Markdown, &mut stamps).row;
        let seen = Seen {
            page: self.page(),
            versions: &version,
            new: &new,
            read: Some(0),
            before: None,
            young: YOUNG,
            quiet: page::Quiet::USUAL,
        };
        let taken = catch_unwind(AssertUnwindSafe(|| (self.take_in)(&seen, &mut stamps)));
        let Ok(taken) = taken else { return fault("panic", "take_in panicked at the same file again") };
        let after = apply(&self.pages, &taken.edit);
        let after = after.get(PAGE).expect("there");
        if says(&standing(after)) != says(&standing(self.page())) {
            return fault("again", format!("the same file once more makes it {}", brief(&outline(&standing(after)))));
        }
        // that a line of his is old may be said again (D8); whoever asks does not ask twice (D12)
        if taken.told.iter().any(|t| !matches!(t, Told::Kept { .. })) {
            return fault("again", format!("the same file once more tells {:?}, keeps {:?}", taken.told, taken.kept));
        }
        Ok(())
    }
}

/// The blocks of the page of which his text lacks a word, each whole.
fn fallen_off(page: &Page, his: &Row) -> Vec<String> {
    let mut there: HashMap<String, usize> = HashMap::new();
    his.iter().flat_map(|b| words_of(b.text())).for_each(|w| *there.entry(w).or_default() += 1);
    let mut lacks = |b: &&Arc<Block>| {
        let taken = |w: &String| there.get_mut(w).filter(|n| **n > 0).map(|n| *n -= 1).is_some();
        words_of(b.text()).iter().map(taken).filter(|is_there| !is_there).count() > 0
    };
    standing(page).iter().filter(|b| lacks(b)).map(|b| b.text().to_owned()).collect()
}

// --- what always holds

/// The interface, "the new text with the stamps its letters have on the page"; chapter 12, "it is taken as it is".
fn spells_the_file(new: &Row, base: &Row) -> Result<(), Fault> {
    if says(new) != says(base) {
        return fault("base", format!("base is {}, not the file", brief(&outline(base))));
    }
    Ok(())
}

/// R1, chapter 12 "never doubled": no block and no letter is two, and a letter of the file that is on the page is that letter.
fn each_once(pages: &Pages, base: &Row) -> Result<(), Fault> {
    for row in [standing(pages.get(PAGE).expect("there")), base.clone()] {
        let mut seen = HashSet::new();
        if let Some(b) = row.iter().find(|b| !seen.insert(b.id.0)) {
            return fault("stamps", format!("two blocks are one: {:?}", b.text()));
        }
        let mut seen = HashSet::new();
        if let Some(b) = row.iter().find(|b| letters(b).iter().any(|l| !seen.insert(l.0))) {
            return fault("stamps", format!("a letter stands twice, once in {:?}", b.text()));
        }
    }
    let on_page: HashMap<Stamp, u8> =
        standing(pages.get(PAGE).expect("there")).iter().flat_map(|b| letters(b)).collect();
    for b in base {
        if letters(b).iter().any(|(s, c)| on_page.get(s).is_some_and(|p| p != c)) {
            return fault("stamps", format!("a letter of {:?} is another on the page", b.text()));
        }
    }
    Ok(())
}

/// Chapter 12: "a notice says so", "you are told", "one quiet line says so"; Exact: the second wording follows the first
/// as a block of its own, without its `id::`, and that of the head is the last bullet of the page.
fn told_is_true(before: &Page, page: &Page, taken: &Taken, is_nothing_kept: bool) -> Result<(), Fault> {
    let is_here = |id: BlockId| page.block(id).is_some_and(|b| b.is_here());
    for told in &taken.told {
        match told {
            Told::TwoWordings { mine, other, .. } => {
                if !is_here(*other) || before.block(*other).is_some_and(|b| b.is_here()) {
                    return fault("told", "the other wording is no new block on the page");
                }
                let at = page.position(*other).expect("just seen");
                let Some(mine) = mine else {
                    let last = page.blocks().next_back().expect("just seen");
                    let ok = last.id == *other;
                    return if ok { Ok(()) } else { fault("told", "the head's other wording is not the last bullet") };
                };
                if !is_here(*mine) {
                    return fault("told", "the first wording is not on the page");
                }
                let first = page.position(*mine).expect("just seen");
                let depth = page.row()[first].depth;
                let between = page.row()[first + 1..at.max(first + 1)].iter().filter(|b| b.is_here());
                let others: Vec<BlockId> = taken.told.iter().filter_map(other_of).collect();
                if at < first
                    || page.row()[at].depth != depth
                    || between.clone().any(|b| b.depth <= depth && !others.contains(&b.id))
                {
                    return fault("told", "the other wording does not stand under the first");
                }
                let ids = |b: &Block| b.text().lines().filter(|l| l.starts_with("id::")).count();
                if ids(&page.row()[at]) > 0 {
                    return fault("told", "the other wording has an id::");
                }
            }
            Told::Stayed { blocks, .. } if blocks.is_empty() || !blocks.iter().all(|b| is_here(*b)) => {
                return fault("told", "told that a block stayed that is not on the page");
            }
            _ => {}
        }
    }
    if taken.told.iter().any(|t| matches!(t, Told::Kept { .. })) == is_nothing_kept {
        return fault("told", format!("told {:?}, kept {:?}, old {:?}", taken.told, taken.kept, taken.old));
    }
    Ok(())
}
fn other_of(told: &Told) -> Option<BlockId> {
    if let Told::TwoWordings { other, .. } = told { Some(*other) } else { None }
}

/// Does this word stand there in letters that I typed?
pub fn stands_in_my_letters(row: &Row, word: &str) -> bool {
    let is_it = |b: &Arc<Block>, part: Range<usize>| {
        &b.text()[part.clone()] == word && runs_to_stamps(&b.letters(part)).iter().all(|s| s.writer() == ME)
    };
    row.iter().any(|b| words(b.text()).into_iter().any(|part| is_it(b, part)))
}

/// R1, chapter 02 "Your place": a word of mine that is still there is still my word, so the cursor in it stands.
fn letters_stay(before: &Page, page: &Page) -> Result<(), Fault> {
    let count = |row: &Row, w: &str| row.iter().flat_map(|b| words_of(b.text())).filter(|x| x == w).count();
    let (old, new) = (standing(before), standing(page));
    let there: HashSet<Stamp> = new.iter().flat_map(|b| letters(b)).map(|l| l.0).collect();
    for b in &old {
        for part in words(b.text()).into_iter().filter(|r| is_word(&b.text()[r.clone()])) {
            let word = &b.text()[part.clone()];
            let stamps = runs_to_stamps(&b.letters(part.clone()));
            let mine = stamps.iter().all(|s| s.writer() == ME);
            if mine && count(&new, word) >= count(&old, word) && !stamps.iter().all(|s| there.contains(s)) {
                return fault("place", format!("{word:?} stands there, but not the letters I typed"));
            }
        }
    }
    Ok(())
}

// --- rows as text

/// The page as it goes into its file: what its blocks hide is there, too.
pub fn standing(page: &Page) -> Row {
    let clean = |b: &Arc<Block>| {
        let text = b.text().to_owned();
        Arc::new(Block::of(b.id, b.depth, text.clone(), b.letters(0..text.len())))
    };
    in_file(page).iter().filter(|b| b.is_here()).map(clean).collect()
}

/// Each block's depth and text; blanks at the end of a line count for nothing.
pub fn says(row: &[Arc<Block>]) -> Vec<(u16, String)> {
    let text = |b: &Block| b.text().lines().map(str::trim_end).collect::<Vec<_>>().join("\n");
    row.iter().map(|b| (b.depth, text(b))).collect()
}

/// The row as a file.
pub fn outline(row: &[Arc<Block>]) -> String {
    let Some((head, blocks)) = row.split_first() else { return String::new() };
    let mut out = head.text().to_owned();
    if !out.is_empty() {
        out.push_str("\n\n");
    }
    for b in blocks {
        let tabs = "\t".repeat(b.depth.into());
        out.push_str(&format!("{tabs}- {}\n", b.text().replace('\n', &format!("\n{tabs}  "))));
    }
    out
}

/// As `situations.md` writes it.
pub fn brief(outline: &str) -> String {
    outline.trim_end_matches('\n').replace('\n', "⏎").replace('\t', "⇥")
}
pub fn file(brief: &str) -> String {
    let text = brief.replace('⏎', "\n").replace('⇥', "\t");
    if text.is_empty() { text } else { text + "\n" }
}

pub fn words_of(text: &str) -> Vec<String> {
    words(text).into_iter().map(|r| text[r].to_owned()).filter(|w| is_word(w)).collect()
}

fn runs_to_stamps(runs: &[Run]) -> Vec<Stamp> {
    runs.iter().flat_map(|r| (0..r.len).map(|n| r.first.plus(n))).collect()
}
pub fn letters(block: &Block) -> Vec<(Stamp, u8)> {
    runs_to_stamps(&block.letters(0..block.text().len())).into_iter().zip(block.text().bytes()).collect()
}

// --- changes of the page

/// A block as it is to stand: one that is there, or a new one.
#[derive(Clone)]
pub struct Want {
    pub from: Option<BlockId>,
    pub depth: u16,
    pub text: String,
}

/// Which old block each new one is: equal ones, matched from the end; else, between these, whatever shares a word, or
/// stands in the same place; what is left and equal has moved.
pub fn align(old: &[Arc<Block>], new: &[Arc<Block>]) -> Vec<Option<usize>> {
    let cost = |a: &Block, b: &Block| match () {
        () if a.text() == b.text() => 0,
        () if words_of(a.text()).iter().any(|w| words_of(b.text()).contains(w)) => 2,
        () => 3,
    };
    let mut table = vec![vec![0; new.len() + 1]; old.len() + 1];
    for i in 0..=old.len() {
        for j in 0..=new.len() {
            table[i][j] = match (i, j) {
                (0, n) | (n, 0) => 2 * n,
                _ => (table[i - 1][j - 1] + cost(&old[i - 1], &new[j - 1]))
                    .min(table[i - 1][j] + 2)
                    .min(table[i][j - 1] + 2),
            };
        }
    }
    let mut pairs = vec![None; new.len()];
    let (mut i, mut j) = (old.len(), new.len());
    while i > 0 && j > 0 {
        if table[i][j] == table[i - 1][j - 1] + cost(&old[i - 1], &new[j - 1]) {
            (i, j) = (i - 1, j - 1);
            pairs[j] = Some(i);
        } else if table[i][j] == table[i - 1][j] + 2 {
            i -= 1;
        } else {
            j -= 1;
        }
    }
    for j in 0..new.len() {
        let is_free = |i: &usize| !pairs.contains(&Some(*i)) && old[*i].text() == new[j].text();
        if pairs[j].is_none() && !new[j].text().is_empty() {
            pairs[j] = (0..old.len()).find(is_free);
        }
    }
    pairs
}

struct Draft {
    pages: Pages,
    edit: Vec<Change>,
}
impl Draft {
    fn make(&mut self, change: Change) {
        self.edit.push(change.clone());
        self.pages = apply(&self.pages, &Edit(vec![change]));
    }
    fn page(&self) -> &Page {
        self.pages.get(PAGE).expect("it is always there")
    }
}

/// The edit after which the page is this row.
pub fn arrange(pages: &Pages, head: Option<&str>, wanted: &[Want], typing: Typing, stamps: &mut Stamps) -> Edit {
    let mut draft = Draft { pages: pages.clone(), edit: vec![] };
    // it is said with all lines, also those that nobody sees on the page
    for block in draft.page().row().to_vec().iter().filter(|b| b.is_here() && b.hides_any()) {
        opening_hidden(PAGE, block, Kind::Markdown, stamps).0.0.into_iter().for_each(|change| draft.make(change));
    }
    if let Some(text) = head {
        retype(&mut draft, pages.get(PAGE).expect("there").head().id, text, typing, stamps);
    }
    let mut wanted = wanted.to_vec();
    for i in 1..wanted.len() {
        // Enter in the middle of a block: the letters go along
        let ((Some(id), None) | (None, Some(id))) = (wanted[i - 1].from, wanted[i].from) else { continue };
        let block = draft.page().block(id).expect("it is one of the page's").clone();
        let at = wanted[i - 1].text.len();
        if at == 0 || wanted[i].text.is_empty() || block.text() != format!("{} {}", wanted[i - 1].text, wanted[i].text)
        {
            continue;
        }
        let new = stamps.block();
        let part = |r| Letters { page: PAGE, block: id, runs: block.letters(r) };
        let place = draft.page().place_of(draft.page().position(id).expect("there"));
        let fresh = Fresh { id: new, depth: 0, text: String::new(), first: stamps.one() };
        draft.make(Change::Erase { letters: part(at..at + 1) });
        draft.make(Change::Put { place: Place { after: Some(id), ..place }, blocks: vec![fresh] });
        let to = Spot { page: PAGE, block: new, behind: None };
        draft.make(Change::Take { letters: part(at + 1..block.text().len()), to });
        (wanted[i - 1].from, wanted[i].from) = (Some(id), Some(new)); // the front stays the block
    }
    for i in 0..wanted.len() {
        // Backspace at the start of a block: its letters go to the one above, whichever of the two is to stay
        let Some(id) = wanted[i].from else { continue };
        let row: Vec<Arc<Block>> = draft.page().blocks().cloned().collect();
        // a word of it may be another by now
        let is_like = |front: &str, text: &str| {
            front.ends_with(' ') && front.split(' ').next() == text.split(' ').next() && !front.starts_with(' ')
        };
        let is_joined = |two: &&[Arc<Block>]| {
            let is_free = |b: &Block| b.id == id || wanted.iter().all(|w| w.from != Some(b.id));
            two.iter().any(|b| b.id == id)
                && two.iter().all(|b| !b.text().is_empty() && is_free(b))
                && wanted[i].text.strip_suffix(two[1].text()).is_some_and(|front| is_like(front, two[0].text()))
        };
        let Some([block, next]) = row.windows(2).find(is_joined) else { continue };
        let first = stamps.one();
        let spot = Spot { page: PAGE, block: block.id, behind: block.behind(block.text().len()) };
        draft.make(Change::Type { spot, first, text: " ".into() });
        let letters = Letters { page: PAGE, block: next.id, runs: next.letters(0..next.text().len()) };
        draft.make(Change::Take { letters, to: Spot { behind: Some(first), ..spot } });
        wanted[i].from = Some(block.id);
    }
    let gone = |b: &&Arc<Block>| wanted.iter().all(|w| w.from != Some(b.id));
    let gone: Vec<BlockId> = draft.page().blocks().filter(gone).map(|b| b.id).collect();
    if !gone.is_empty() {
        draft.make(Change::Remove { page: PAGE, blocks: gone });
    }
    let mut above: Vec<(u16, BlockId)> = Vec::new();
    for w in &wanted {
        let after = above.iter().rev().take_while(|a| a.0 >= w.depth).find(|a| a.0 == w.depth).map(|a| a.1);
        let under = above.iter().rev().find(|a| a.0 < w.depth).map(|a| a.1);
        let place = Place { page: PAGE, under, after };
        let id = match w.from {
            Some(id) => {
                let position = draft.page().position(id).expect("it is one of the page's");
                if draft.page().place_of(position) != place {
                    draft.make(Change::Move { page: PAGE, roots: vec![id], place });
                }
                retype(&mut draft, id, &w.text, typing, stamps);
                id
            }
            None => {
                let id = stamps.block();
                let first = stamps.take(w.text.len()).first;
                draft.make(Change::Put { place, blocks: vec![Fresh { id, depth: 0, text: w.text.clone(), first }] });
                id
            }
        };
        above.push((w.depth, id));
    }
    let closes = closing_all(draft.page(), page::Quiet::USUAL);
    closes.0.into_iter().for_each(|change| draft.make(change));
    Edit(draft.edit)
}

/// Exchanges the words that are others now.
fn retype(draft: &mut Draft, id: BlockId, text: &str, typing: Typing, stamps: &mut Stamps) {
    let old = draft.page().block(id).expect("it is there").text().to_owned();
    let (a, b) = (words(&old), words(text));
    let pieces = |t: &str, w: &[Range<usize>]| w.iter().map(|r| t[r.clone()].to_owned()).collect::<Vec<_>>();
    for x in exchanges(&pieces(&old, &a), &pieces(text, &b)).into_iter().rev() {
        let bytes = |t: &str, w: &[Range<usize>], r: Range<usize>| {
            let from = w.get(r.start).map_or(t.len(), |w| w.start);
            from..if r.is_empty() { from } else { w[r.end - 1].end }
        };
        exchange(draft, id, bytes(&old, &a, x.old), &text[bytes(text, &b, x.new)], typing, stamps);
    }
}

/// Puts a text in the place of a part of a block.
fn exchange(draft: &mut Draft, id: BlockId, part: Range<usize>, new: &str, typing: Typing, stamps: &mut Stamps) {
    let block = draft.page().block(id).expect("it is there").clone();
    let (mut part, mut new) = (part, new);
    if typing == Typing::Letters {
        let same = |(a, b): &(char, char)| a == b;
        let old = &block.text()[part.clone()];
        let front: usize = old.chars().zip(new.chars()).take_while(same).map(|c| c.0.len_utf8()).sum();
        (part.start, new) = (part.start + front, &new[front..]);
        let old = &block.text()[part.clone()];
        let back: usize = old.chars().rev().zip(new.chars().rev()).take_while(same).map(|c| c.0.len_utf8()).sum();
        (part.end, new) = (part.end - back, &new[..new.len() - back]);
    }
    let spot = Spot { page: PAGE, block: id, behind: block.behind(part.start) };
    let runs = block.letters(part);
    if !new.is_empty() {
        let first = stamps.take(new.len()).first;
        draft.make(Change::Type { spot, first, text: new.to_owned() });
    }
    if !runs.is_empty() {
        draft.make(Change::Erase { letters: Letters { page: PAGE, block: id, runs } });
    }
}

/// One of the things one does to an outline; the numbers are taken modulo what there is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Act {
    pub what: What,
    pub block: usize,
    pub word: usize,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Append,
    Begin,
    Replace,
    Cut,
    New,
    Child,
    Delete,
    Split,
    Join,
    Indent,
    Outdent,
    Up,
}

/// Does it with real edits, as letters that go along; `word` is what is typed, if something is.
pub fn act(pages: &Pages, act: Act, word: &str, typing: Typing, stamps: &mut Stamps) -> Edit {
    let mut draft = Draft { pages: pages.clone(), edit: vec![] };
    let page = draft.page().clone();
    let blocks: Vec<Arc<Block>> = page.blocks().cloned().collect();
    let put = |place, stamps: &mut Stamps| {
        let (id, first) = (stamps.block(), stamps.take(word.len()).first);
        Change::Put { place, blocks: vec![Fresh { id, depth: 0, text: word.to_owned(), first }] }
    };
    if blocks.is_empty() {
        draft.make(put(Place { page: PAGE, under: None, after: None }, stamps));
        return Edit(draft.edit);
    }
    let n = act.block % blocks.len();
    let (block, id) = (blocks[n].clone(), blocks[n].id);
    let position = page.position(id).expect("just seen");
    let own = page.place_of(position);
    let text = block.text().to_owned();
    let tokens: Vec<Range<usize>> = words(&text).into_iter().filter(|r| is_word(&text[r.clone()])).collect();
    let token = (!tokens.is_empty()).then(|| tokens[act.word % tokens.len().max(1)].clone());
    let blank = if text.is_empty() { "" } else { " " };
    let children = page.row()[position + 1..page.end_of(position)].iter().filter(|b| b.is_here()).count();
    match (act.what, token) {
        (What::Append, _) => {
            exchange(&mut draft, id, text.len()..text.len(), &format!("{blank}{word}"), typing, stamps)
        }
        (What::Begin, _) => exchange(&mut draft, id, 0..0, &format!("{word}{blank}"), typing, stamps),
        (What::Replace, Some(t)) => exchange(&mut draft, id, t, word, typing, stamps),
        (What::Cut, Some(t)) => {
            let part = if t.start > 0 { t.start - 1..t.end } else { 0..(t.end + 1).min(text.len()) };
            exchange(&mut draft, id, part, "", typing, stamps);
        }
        (What::New, _) => draft.make(put(Place { after: Some(id), ..own }, stamps)),
        (What::Child, _) => draft.make(put(Place { page: PAGE, under: Some(id), after: None }, stamps)),
        (What::Delete, _) => {
            let part = &blocks[n..=n + children];
            draft.make(Change::Remove { page: PAGE, blocks: part.iter().map(|b| b.id).collect() });
        }
        (What::Split, Some(t)) if t.start > 0 => {
            exchange(&mut draft, id, t.start - 1..t.start, "", typing, stamps);
            let (new, first) = (stamps.block(), stamps.one());
            let fresh = Fresh { id: new, depth: 0, text: String::new(), first };
            draft.make(Change::Put { place: Place { after: Some(id), ..own }, blocks: vec![fresh] });
            let letters = Letters { page: PAGE, block: id, runs: block.letters(t.start..text.len()) };
            draft.make(Change::Take { letters, to: Spot { page: PAGE, block: new, behind: None } });
        }
        (What::Join, _) if n > 0 && children == 0 => {
            let upper = &blocks[n - 1];
            let end = upper.text().len();
            if end > 0 && !text.is_empty() {
                exchange(&mut draft, upper.id, end..end, " ", typing, stamps);
            }
            let end = draft.page().block(upper.id).expect("there").text().len();
            let behind = draft.page().block(upper.id).expect("there").behind(end);
            let letters = Letters { page: PAGE, block: id, runs: block.letters(0..text.len()) };
            draft.make(Change::Take { letters, to: Spot { page: PAGE, block: upper.id, behind } });
            draft.make(Change::Remove { page: PAGE, blocks: vec![id] });
        }
        (What::Indent, _) => {
            if let Some(i) = page.sister_above(position) {
                let above = &page.row()[i];
                let last = page.row()[i + 1..position].iter().rfind(|b| b.is_here() && b.depth == above.depth + 1);
                let place = Place { page: PAGE, under: Some(above.id), after: last.map(|b| b.id) };
                draft.make(Change::Move { page: PAGE, roots: vec![id], place });
            }
        }
        (What::Outdent, _) => {
            if let Some(i) = page.parent(position) {
                let place = Place { after: Some(page.row()[i].id), ..page.place_of(i) };
                draft.make(Change::Move { page: PAGE, roots: vec![id], place });
            }
        }
        (What::Up, _) => {
            if let Some(above) = page.sister_above(position) {
                let place = page.place_of(above);
                draft.make(Change::Move { page: PAGE, roots: vec![id], place });
            }
        }
        _ => {}
    }
    Edit(draft.edit)
}
