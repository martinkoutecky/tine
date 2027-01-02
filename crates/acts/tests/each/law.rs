//! The law of all acts (12, C16), tried by machine on random pages of both languages: whatever an act does not name is still
//! there and still means the same, also when the file is read again; Undo gives back the same bytes; and nothing changes
//! outside the section in which it was done (C15). A new act does not compile here until it has its line in `every!`, and then
//! the test asks for a way to do it in `Hand::does`.
use super::small::*;
use acts::*;
use page::{
    Chosen, DateKind, Day, Direction, Directory, Field, Filters, Formatting, Heading, InItsPlace, Kept, Kind,
    LookChange, Moment, Priority, PropertyName, Settings, SlotKind, Span, State, View, copied, meaning, print_of,
    print_of_page, slots,
};
use rules::{Block, BlockId, Change, Edit, Letters, Page, PageId, Pages, Place, Run, Spot, Stamps, apply};
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::sync::Arc;

macro_rules! every {
    ($($name:ident)*) => {
        pub(crate) const EVERY: &[&str] = &[$(stringify!($name)),*];
        fn name_of(what: &What) -> &'static str {
            match what { $(What::$name(_) => stringify!($name)),* }
        }
    };
}
every! {
    Add
    ArrangeToday
    Attach
    BeginDay
    Capture
    Carry
    Check
    Complete
    Correct
    CreatePage
    Cut
    Cycle
    Delete
    DeletePage
    Duplicate
    Enter
    EnterInText
    Erase
    Filter
    Fold
    Format
    GiveId
    Indent
    InsertTemplate
    Instead
    Join
    JoinLines
    Keep
    KeepSearch
    Leave
    LinkMentions
    LinkToDay
    MakeTemplate
    Move
    MoveNotes
    MoveToEnd
    Nest
    NewBlock
    Number
    OfCore
    Outdent
    Paste
    PutTitleBack
    Refer
    RemovePicture
    RenameAlias
    RenameField
    RenamePage
    Replace
    Resize
    Retitle
    Rewrite
    SetAnswerLook
    SetCells
    SetColour
    SetDate
    SetDirection
    SetHeading
    SetIcon
    SetLanguage
    SetPriority
    SetProperty
    SetQueryTitle
    SetState
    Shift
    Sort
    SplitLines
    Switch
    TakeBack
    TakeOut
    Tick
    TurnReference
    Type
    Unsign
}
pub(crate) const TEMPLATES: (PageId, &str, &str) =
    (PageId(rules::Stamp::new(0, 5)), "pages/t.md", "- <% today %>\n  template:: form\n  mood::\n\t- DOING tea\n");
/// What is of the core is no act, only the authority does it; where a page is created, a search kept or today arranged nothing has stood; no block here refers to another; and none says the name of a page.
pub(crate) const NOT_TRIED: [&str; 6] =
    ["ArrangeToday", "CreatePage", "KeepSearch", "LinkMentions", "OfCore", "TurnReference"];

/// The same numbers each time.
pub(crate) struct Chance(pub(crate) u64);

impl Chance {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
    pub(crate) fn is(&mut self, one_in: usize) -> bool {
        self.below(one_in) == 0
    }
    pub(crate) fn of<'a, T>(&mut self, all: &'a [T]) -> &'a T {
        &all[self.below(all.len())]
    }
}

/// What a page says, piece by piece; each piece that `Made` puts there has a number of its own, so it is there once.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Fact {
    /// Of the words, those with a number.
    Word(String),
    Code(String),
    Property(PropertyName, String),
    Date(String, String),
    Record(String),
}

/// With the block that says it.
type Facts = Vec<(BlockId, Fact)>;

/// With all its lines.
fn in_its_file(block: &Block, kind: Kind) -> Arc<Block> {
    page::opened(&Arc::new(block.clone()), kind, &mut Stamps::of(77))
}

fn facts_of(block: &Block, kind: Kind) -> Vec<Fact> {
    let block = &*in_its_file(block, kind);
    let (text, said) = (block.text(), meaning(block, kind));
    let mut facts = Vec::new();
    // which fold a block has, and that it is numbered, may go with it, and so may an id that was given here, as no link needs it
    let may_go = |p: &page::Property| match &p.name {
        name if *name == PropertyName::ID => p.value.contains("-0002-"),
        name => [PropertyName::COLLAPSED, PropertyName::NUMBERED].contains(name),
    };
    for property in said.property_lines().iter().filter(|p| !may_go(p)) {
        facts.push(Fact::Property(property.name.clone(), property.value.trim().to_owned()));
    }
    // in Markdown signs say it, in Org a line
    if let Some(level) = said.heading.filter(|_| kind == Kind::Markdown) {
        facts.push(Fact::Property(PropertyName::HEADING, level.to_string()));
    }
    for date in &said.dates {
        facts.push(Fact::Date(date.spelled.clone(), date.value.clone()));
    }
    for record in &said.records {
        let lines = text[record.clone()].lines().filter(|l| !l.trim().starts_with(':') && !l.trim().is_empty());
        facts.extend(lines.map(|l| Fact::Record(line_of_record(l))));
    }
    let mut own: Vec<Range<usize>> = said.own_ranges().cloned().collect();
    own.extend(said.dates.iter().filter_map(|d| Some(d.parts_of_date(text)?.0)));
    let words = numbered(text).filter(|w| !own.iter().any(|o| o.start <= w.start && w.end <= o.end));
    facts.extend(words.map(|w| {
        let word = text[w.clone()].to_owned();
        if said.code.iter().any(|c| c.lines.start <= w.start && w.end <= c.lines.end) {
            Fact::Code(word)
        } else {
            Fact::Word(word)
        }
    }));
    facts
}

/// `word12` with its sample, also with other letters around it.
fn numbered(text: &str) -> impl Iterator<Item = Range<usize>> {
    let begins = |word: &'static str| text.match_indices(word).map(move |(at, _)| at..at + word.len());
    ["word", "code", "behind"].into_iter().flat_map(begins).filter_map(|begin| {
        let digits = text[begin.end..].bytes().take_while(u8::is_ascii_digit).count();
        let end = begin.end + digits;
        let n = text[begin.end..end].parse().ok()?;
        let sample = sim_signs::sample(n);
        Some(begin.start..if text[end..].starts_with(sample) { end + sample.len() } else { end })
    })
}

/// A span of time that ran may have come to an end; else it is the same.
fn is_still(was: &Fact, is: &Fact) -> bool {
    match (was, is) {
        (Fact::Record(was), Fact::Record(is)) if was.starts_with("CLOCK: [2") && !was.contains("--") => {
            is.starts_with(was)
        }
        _ => was == is,
    }
}

/// A line of a record; the sign before a state is another one in the other language.
fn line_of_record(line: &str) -> String {
    let line = line.trim();
    line.strip_prefix("* ").map_or_else(|| line.to_owned(), |rest| format!("- {rest}"))
}

fn facts(pages: &Pages) -> Facts {
    let of = |page: &Page| {
        let kind = page.kind();
        let row: Vec<_> = page.row().iter().filter(|b| b.is_here()).cloned().collect();
        row.into_iter().flat_map(move |b| facts_of(&b, kind).into_iter().map(move |f| (b.id, f))).collect::<Vec<_>>()
    };
    pages.iter().flat_map(|p| of(p)).collect()
}

fn sorted(facts: &Facts) -> Vec<Fact> {
    let mut all: Vec<_> = facts.iter().map(|f| f.1.clone()).collect();
    all.sort();
    all
}

fn picture(kind: Kind) -> &'static str {
    if kind == Kind::Org { "[[../assets/a.png]]" } else { "![](../assets/a.png)" }
}

/// Makes pages.
pub(crate) struct Made {
    pub(crate) chance: Chance,
    pub(crate) kind: Kind,
    pub(crate) count: usize,
    pub(crate) ids: Vec<String>,
}

impl Made {
    fn next(&mut self) -> usize {
        self.count += 1;
        self.count
    }
    /// No other line has it.
    fn day(&mut self) -> String {
        let n = self.next() as u16;
        Day::new(2030 + n / 336, (n / 28 % 12 + 1) as u8, (n % 28 + 1) as u8).unwrap().as_said("yyyy-MM-dd E")
    }

    fn record(&mut self) -> Vec<String> {
        let mut lines = vec![":LOGBOOK:".to_owned()];
        for _ in 0..self.chance.below(4) {
            let n = self.next();
            let (hour, minute) = (n % 23, n % 60);
            let star = if self.kind == Kind::Org { "-" } else { "*" };
            lines.push(match self.chance.below(6) {
                0 => format!(
                    "CLOCK: [2026-07-07 Tue {hour:02}:{minute:02}:00]--[2026-07-07 Tue 23:59:00] =>  0{n}:00:00"
                ),
                1 => format!("{star} State \"DONE\" from \"TODO\" [2026-07-07 Tue 14:30] {n}"),
                2 => format!("- Note taken on [2026-07-07 Tue 14:30] \\\\ {n}"),
                3 => format!("CLOCK: [yesterday {n}]"),
                4 => format!("  further in {}", sim_signs::word(n)),
                _ => format!("CLOCK: [2026-07-07 Tue 14:30]--[later {n}]"),
            });
        }
        lines.push(":END:".to_owned());
        lines
    }

    fn properties(&mut self) -> Vec<String> {
        let mut pairs = Vec::new();
        for _ in 0..=self.chance.below(2) {
            let n = self.next();
            match self.chance.below(10) {
                0 => pairs.push(("collapsed".to_owned(), "true".to_owned())),
                1 => pairs.push(("logseq.order-list-type".to_owned(), "number".to_owned())),
                2 => pairs.push(("tine.author".to_owned(), format!("who{n}"))),
                3 => {
                    // the same name in two spellings, twice
                    pairs.push((format!("my_p{n}"), format!("value{n}a")));
                    pairs.push((format!("My-p{n}"), format!("value{n}b")));
                }
                4 | 5 => {
                    let id = format!("6a3f0c1e-0001-4c2b-9d5a-{n:012}");
                    if !pairs.iter().any(|p| p.0 == "id") {
                        self.ids.push(id.clone());
                        pairs.push(("id".to_owned(), id));
                    }
                }
                6 | 7 => {
                    // no words of his, but nobody else can say them again
                    let names = ["background-color", "heading", "card-repeats", "tine.view", "hl-page", "Tine.X"];
                    let name = self.chance.of(&names).to_string();
                    if !pairs.iter().any(|p| p.0 == name) {
                        pairs.push((name, format!("kept{n}")));
                    }
                }
                _ => pairs.push((format!("p{n}"), format!("value{}", sim_signs::word(n)))),
            }
        }
        // Markdown may have a drawer, too
        let is_drawer = self.kind == Kind::Org || self.chance.is(4);
        let line = |(name, value)| if is_drawer { format!(":{name}: {value}") } else { format!("{name}:: {value}") };
        let mut lines: Vec<String> = pairs.into_iter().map(line).collect();
        if is_drawer {
            lines.insert(0, ":PROPERTIES:".to_owned());
            lines.push(":END:".to_owned());
        }
        lines
    }

    fn dates(&mut self) -> Vec<String> {
        let mut lines = Vec::new();
        let repeat = if self.chance.is(3) { " +1w" } else { "" };
        let scheduled = format!("SCHEDULED: <{}{repeat}>", self.day());
        let deadline = format!("DEADLINE: <{}>", self.day());
        match self.chance.below(5) {
            0 => lines.push(scheduled),
            1 => lines.push(deadline),
            2 => lines.push(format!("{scheduled} {deadline}")),
            3 => lines.extend([scheduled, deadline]),
            _ => {}
        }
        if self.chance.is(3) {
            lines.push(format!("CLOSED: [{} 14:00]", self.day()));
        }
        if let Some(last) = lines.last_mut()
            && self.chance.is(3)
        {
            *last += &format!(" behind{}", self.next_word());
        }
        lines
    }

    fn next_word(&mut self) -> String {
        sim_signs::word(self.next())
    }

    fn words(&mut self) -> String {
        match self.chance.below(5) {
            0 => format!("word{} word{}", self.next_word(), self.next_word()),
            2 if self.chance.is(2) => format!("{{{{query [[word{}]]}}}}", self.next_word()),
            2 => format!("{{{{query [[word{}]] {{:title \"word{}\" :a 1}}}}}}", self.next_word(), self.next_word()),
            1 => format!("*word{}* and word{}", self.next_word(), self.next_word()),
            _ => match self.next() {
                n if n % 9 == 0 => format!("word{} {}", sim_signs::word(n), picture(self.kind)),
                n => format!("word{}", sim_signs::word(n)),
            },
        }
    }

    pub(crate) fn block(&mut self) -> String {
        let states = ["", "", "", "TODO ", "DOING ", "DONE ", "LATER ", "[#A] ", "TODO [#B] "];
        let state = *self.chance.of(&states);
        let words = if self.chance.is(5) { String::new() } else { self.words() };
        let mut lines = vec![format!("{state}{words}")];
        if self.kind == Kind::Markdown && self.chance.is(8) {
            lines = vec![format!("```\ncode{}\n```", self.next_word())];
        } else if self.kind == Kind::Markdown && self.chance.is(12) {
            return format!("> word{}", self.next_word()); // what else stands below it would be read as part of it
        } else {
            if self.chance.is(3) {
                lines.extend(self.dates());
            }
            if self.chance.is(2) {
                lines.extend(self.properties());
            }
        }
        // in Org a line of its own that begins with stars is a heading as soon as the word between them is erased, as if typed
        let is_org = self.kind == Kind::Org;
        let below = |words: String| if is_org { words.replace('*', "") } else { words };
        for _ in 0..[0, 0, 1, 1, 1, 2][self.chance.below(6)] {
            lines.extend(self.record());
        }
        match self.chance.below(8) {
            0 | 1 => lines.push(below(self.words())),
            2 => lines.extend([below(self.words()), below(self.words())]),
            3 => {
                let mark = *self.chance.of(&["", "[ ] ", "[x] "]);
                lines.extend([format!("- {mark}word{}", self.next_word()), format!("- word{}", self.next_word())]);
            }
            4 => lines.push(format!("```\ncode{}\n```", self.next_word())),
            _ => {}
        }
        lines.join("\n")
    }

    /// What stands before the first block, if anything, in one of the forms of chapter 13.
    pub(crate) fn head(&mut self) -> String {
        if !self.chance.is(3) {
            return String::new();
        }
        let n = self.next();
        let form = match self.kind {
            Kind::Org => "#+of{}: value{}\n#+with: value{}\n",
            Kind::Markdown => match self.chance.below(4) {
                0 => "---\nof{}: value{}\nwith: value{}\n---\n",
                2 => "---\nof{}: value{}\nline of his {}\n---\n", // another program's, and no front matter for us
                _ => "of{}:: value{}\nwith:: value{}\n",
            },
        };
        let said = form.replacen("{}", &n.to_string(), 2).replacen("{}", &self.next().to_string(), 1);
        // and a line that a program keeps there for itself
        let said = match said.strip_suffix("\n---\n") {
            Some(front) if n.is_multiple_of(2) && !front.contains("line of his") => {
                format!("{front}\ncreated-at: 1783400000000\n---\n")
            }
            _ => said,
        };
        let words = if self.chance.is(2) { format!("word{}\n", self.next_word()) } else { String::new() };
        if self.kind == Kind::Org { said + &words } else { format!("{said}{words}\n") }
    }

    pub(crate) fn page(&mut self, kind: Kind) -> String {
        self.kind = kind;
        self.head() + &self.blocks()
    }

    pub(crate) fn blocks(&mut self) -> String {
        let (kind, mut page, mut depth) = (self.kind, String::new(), 0);
        for i in 0..5 {
            depth = if i == 0 { 0 } else { self.chance.below(depth + 2) };
            let block = self.block();
            let (first, next) = match kind {
                Kind::Org => (format!("{} ", "*".repeat(depth + 1)), String::new()),
                Kind::Markdown => (format!("{}- ", "\t".repeat(depth)), format!("{}  ", "\t".repeat(depth))),
            };
            page.push_str(&format!("{first}{}\n", block.replace('\n', &format!("\n{next}"))));
        }
        page
    }
}

/// Which facts may go by it, as it names them.
pub(crate) type Named = Box<dyn Fn(BlockId, &Fact) -> bool>;

fn nothing() -> Named {
    Box::new(|_, _| false)
}

/// With this word a block of `cost.rs` begins that stands there to make the page long.
pub(crate) const FILLER: &str = "filler";

/// Whoever acts.
pub(crate) struct Hand<'a> {
    pub(crate) g: &'a Graph,
    pub(crate) chance: &'a mut Chance,
}

impl Hand<'_> {
    fn page(&self) -> &Page {
        self.g.pages.get(self.g.page).unwrap()
    }
    /// Not those that only make the page long.
    fn blocks(&self, page: PageId) -> Vec<BlockId> {
        let page = self.g.pages.get(page).unwrap();
        page.blocks().filter(|b| !b.text().starts_with(FILLER)).map(|b| b.id).collect()
    }
    /// One that lies in the section.
    fn block(&mut self) -> BlockId {
        let all = match self.g.within {
            None => self.blocks(self.g.page),
            Some(root) => {
                let under = self.under(&[root]);
                if under.len() > 1 { under[1..].to_vec() } else { under }
            }
        };
        *self.chance.of(&all)
    }
    pub(crate) fn some(&mut self) -> Vec<BlockId> {
        let one = self.block();
        let all = self.blocks(self.g.page);
        let next = all.iter().skip_while(|b| **b != one).nth(1);
        let is_inside = |b: &&BlockId| self.g.within.is_none_or(|root| self.under(&[root]).contains(b));
        let next = next.filter(is_inside).copied();
        [one].into_iter().chain(next.filter(|_| self.chance.is(2))).collect()
    }
    /// They, and all that is under them.
    fn under(&self, blocks: &[BlockId]) -> Vec<BlockId> {
        let page = self.page();
        let mut all = Vec::new();
        for block in blocks {
            let at = page.position(*block).unwrap();
            all.extend(page.row()[at..page.end_of(at)].iter().filter(|b| b.is_here()).map(|b| b.id));
        }
        all.sort_by_key(|b| page.position(*b));
        all.dedup();
        all
    }
    pub(crate) fn seen(&self, blocks: &[BlockId]) -> Vec<Seen> {
        let kind = self.page().kind();
        blocks.iter().map(|b| Seen { block: *b, print: print_of(self.page().block(*b).unwrap(), kind) }).collect()
    }
    fn elsewhere(&self) -> Place {
        Place { page: self.g.other, under: None, after: self.blocks(self.g.other).last().copied() }
    }
    /// A word of the block, and what it is.
    fn word(&mut self, block: BlockId) -> Option<(Letters, String, usize)> {
        let kind = self.page().kind();
        let block = self.page().block(block).unwrap().clone();
        let words: Vec<_> = numbered(block.text())
            // before this sign it is no beginning of a quote, which would take in the lines below: as if typed there
            .filter(|w| !block.text()[w.end..].trim_start_matches('*').starts_with('>'))
            // nor before a star that would begin a block in Org, if the word before it goes
            .filter(|w| {
                let (above, below) = (&block.text()[..w.start], &block.text()[w.end..]);
                !(below.trim_start_matches('*').len() < below.len()
                    && below.trim_start_matches('*').starts_with(' ')
                    && (above.is_empty() || above.ends_with('\n')))
            })
            .filter(|w| facts_of(&block, kind).contains(&Fact::Word(block.text()[w.clone()].to_owned())))
            .collect();
        let word = (!words.is_empty()).then(|| self.chance.of(&words).clone())?;
        let letters = Letters { page: self.g.page, block: block.id, runs: block.letters(word.clone()) };
        Some((letters, block.text()[word.clone()].to_owned(), word.start))
    }
    fn picture(&mut self) -> Option<Letters> {
        let block = self.block();
        let own = self.page().block(block)?;
        let sign = picture(self.page().kind());
        let at = own.text().find(sign)?;
        Some(Letters { page: self.g.page, block, runs: own.letters(at..at + sign.len()) })
    }
    /// Where one writes: before or behind a word.
    pub(crate) fn spot(&mut self) -> Option<Spot> {
        let block = self.block();
        if self.page().block(block)?.text().is_empty() {
            return Some(Spot { page: self.g.page, block, behind: None });
        }
        let (_, word, at) = self.word(block)?;
        let at = if self.chance.is(2) { at } else { at + word.len() };
        Some(Spot { page: self.g.page, block, behind: self.page().block(block).unwrap().behind(at) })
    }

    /// Right before a line of a block that holds a date or begins a record.
    fn before_own_line(&mut self) -> Option<Spot> {
        let (page, id) = (self.g.page, self.block());
        let block = self.page().block(id)?;
        let mut starts = block.text().match_indices('\n').map(|(at, _)| at + 1);
        let is_own =
            |at: &usize| ["SCHEDULED:", "DEADLINE:", ":LOGBOOK:"].iter().any(|s| block.text()[*at..].starts_with(s));
        let at = starts.find(is_own)?;
        Some(Spot { page, block: id, behind: block.behind(at) })
    }

    /// An act of this name, and what it names. `None`: this page has nothing for it.
    pub(crate) fn does(&mut self, name: &str) -> Option<(What, Named)> {
        let page = self.g.page;
        let of = |blocks: Vec<BlockId>| -> Named { Box::new(move |b, _| blocks.contains(&b)) };
        let words_of = |block: BlockId| -> Named {
            Box::new(move |b, f| b == block && matches!(f, Fact::Word(_) | Fact::Code(_)))
        };
        let this_word = |word: String| -> Named { Box::new(move |_, f| *f == Fact::Word(word.clone())) };
        // what belonged to a block alone (02)
        let alone = |blocks: Vec<BlockId>| -> Named {
            Box::new(move |b, f| blocks.contains(&b) && matches!(f, Fact::Property(n, _) if n.goes_with_its_block()))
        };
        // the next time of a task that repeats
        let repeats = || -> Named { Box::new(|_, f| matches!(f, Fact::Date(_, when) if when.contains('+'))) };
        let states = [None, Some(State::Todo), Some(State::Doing), Some(State::Done), Some(State::Waiting)];
        Some(match name {
            "Add" => {
                let place = self.chance.is(2).then(|| self.elsewhere());
                (
                    What::Add(Add {
                        page: self.g.other,
                        place,
                        text: "- new\n\t- under".into(),
                        author: None,
                        sent: None,
                    }),
                    nothing(),
                )
            }
            "Attach" => {
                let at = match self.chance.below(3) {
                    0 => PasteAt::Blocks { page, blocks: vec![self.block()] },
                    _ => PasteAt::Spot(self.spot()?),
                };
                let file = |file: &str, name: &str| Attached { number: 0, name: name.into(), file: Some(file.into()) };
                let files = vec![file("assets/red.png", "red.png"), file("assets/a b_2.pdf", "a [b].pdf")];
                (What::Attach(Attach { at, instead_of: None, files }), nothing())
            }
            "BeginDay" => {
                if self.g.pages.get(self.g.day).unwrap().blocks().count() > 0 {
                    return None; // each day once
                }
                let blocks = vec![(0, "TODO morning".to_owned()), (1, "tea".to_owned())];
                (What::BeginDay(BeginDay { page: self.g.day, blocks }), nothing())
            }
            "Capture" => {
                let to = self.g.directory.name_of(self.g.other).unwrap().to_owned();
                (What::Capture(Capture { page, to }), nothing())
            }
            "Carry" => {
                let with_outline = self.chance.is(2);
                let from = if self.chance.is(2) { FromDays::LastWithNotes } else { FromDays::Last(7) };
                (What::Carry(Carry { from, with_outline, under_heading: self.chance.is(2) }), nothing())
            }
            "Check" => {
                let block = self.block();
                let own = self.page().block(block).unwrap();
                let at = own.text().find("[ ]").or_else(|| own.text().find("[x]"))?;
                let letters = Letters { page, block, runs: own.letters(at..at + 3) };
                (What::Check(Check { letters }), nothing())
            }
            "Complete" => {
                let block = self.block();
                let (letters, word, at) = self.word(block)?;
                let at = Spot { page, block, behind: self.page().block(block).unwrap().behind(at) };
                let into = [Chosen::Page("There".into()), Chosen::Tag("there".into())];
                let (into, with_blank) = (self.chance.of(&into).clone(), self.chance.is(2));
                (What::Complete(Complete { at, letters, into, with_blank }), this_word(word))
            }
            "Cut" | "Delete" => {
                let some = self.some();
                if self.g.within == Some(some[0]) {
                    return None; // the section goes with it
                }
                let blocks = self.under(&some);
                let seen = self.seen(&blocks);
                let cut = What::Cut(Cut { page, blocks: seen.clone(), unseen: false });
                let what = if name == "Cut" { cut } else { What::Delete(Delete { page, blocks: seen, unseen: false }) };
                (what, of(blocks))
            }
            "Correct" => {
                let (kind, block) = (self.page().kind(), self.block());
                let own = &*in_its_file(self.page().block(block).unwrap(), kind);
                let clock = meaning(own, kind).clocks.first()?.clone();
                let line = own.text()[clock.line.clone()].trim().to_owned();
                let (old, new) = (
                    clock.span(),
                    Span { from: Moment { hour: 0, minute: 1, ..clock.span().from }, to: clock.span().to },
                );
                let this: Named = Box::new(move |b, f| b == block && *f == Fact::Record(line_of_record(&line)));
                (What::Correct(Correct { page, block, old, before: 0, new }), this)
            }
            "Cycle" => (What::Cycle(Cycle { page, blocks: self.some() }), repeats()),
            "DeletePage" => {
                let print = print_of_page(self.page());
                let all = self.page().row().iter().map(|b| b.id).collect();
                (What::DeletePage(DeletePage { page, print, called: None }), of(all))
            }
            "Enter" => (What::Enter(Enter { spot: self.spot()? }), nothing()),
            "EnterInText" => (What::EnterInText(EnterInText { spot: self.spot()? }), nothing()),
            "Erase" => {
                let block = self.block();
                let (letters, word, _) = self.word(block)?;
                (What::Erase(Erase { letters }), this_word(word))
            }
            "Filter" => {
                let filters = Filters { with: vec!["x".into()], without: vec![] };
                (What::Filter(Filter { page, filters }), nothing())
            }
            "Fold" => (What::Fold(Fold::one(page, self.block(), self.chance.is(2))), nothing()),
            "Format" => {
                let block = self.block();
                let (letters, _, _) = self.word(block)?;
                let at = Spot { page, block, behind: None };
                (What::Format(Format { at, letters: Some(letters), how: Formatting::Bold }), nothing())
            }
            "GiveId" => {
                let blocks = self.some();
                let mut id = |b| (b, format!("6a3f0c1e-0002-4c2b-9d5a-{:012}", self.chance.below(1 << 30)).into());
                let ids = blocks.into_iter().map(&mut id).collect();
                (What::GiveId(GiveId { page, ids }), nothing())
            }
            "Indent" => (What::Indent(Indent { page, blocks: self.some() }), nothing()),
            "InsertTemplate" => {
                let at = match self.chance.below(3) {
                    0 => PasteAt::Blocks { page, blocks: vec![self.block()] },
                    _ => PasteAt::Spot(self.spot()?),
                };
                (What::InsertTemplate(InsertTemplate { at, name: "Form".into() }), nothing())
            }
            "Instead" => {
                let block = self.block();
                let (letters, word, _) = self.word(block)?;
                let then = What::SetState(SetState { page, blocks: vec![block], state: *self.chance.of(&states) });
                let (word, dates) = (this_word(word), repeats());
                let named: Named = Box::new(move |b, f| word(b, f) || dates(b, f));
                (What::Instead(Instead { letters, then: Box::new(then) }), named)
            }
            "Join" => {
                let lower = self.block();
                let all = self.blocks(page);
                let at = all.iter().position(|b| *b == lower).unwrap();
                let upper = at.checked_sub(1).map(|i| all[i]);
                let both: Vec<_> = upper.into_iter().chain([lower]).collect();
                (What::Join(Join { page, upper, lower }), alone(both))
            }
            "JoinLines" => {
                let blocks = self.some();
                (What::JoinLines(JoinLines { page, blocks: blocks.clone() }), alone(blocks))
            }
            "Duplicate" => {
                (What::Duplicate(Duplicate { page, blocks: self.some(), below: self.chance.is(2) }), nothing())
            }
            "NewBlock" => {
                let at = *self.chance.of(&[NewAt::Above, NewAt::Behind, NewAt::Under, NewAt::AsRow]);
                (What::NewBlock(NewBlock { page, blocks: self.some(), at }), nothing())
            }
            "Refer" => {
                let id = format!("6a3f0c1e-0002-4c2b-9d5a-{:012}", self.chance.below(1 << 30));
                let to = self.elsewhere();
                (What::Refer(Refer { page, blocks: vec![(self.block(), id.as_str().into())], to }), nothing())
            }
            "Keep" => (What::Keep(Keep { page: self.g.other, kept: vec![Kept::Page("There".into())] }), nothing()),
            "Leave" => (What::Leave(Leave { page, block: self.block(), state: None, astray: 0 }), nothing()),
            "LinkMentions" => {
                let to = "Tea".to_owned(); // whoever brings a name into the texts here has it tried
                let named = page::Named::of(&to, &Directory::new(&Settings::default()), &Settings::default());
                let on = self.page();
                let found = on.blocks().find_map(|own| {
                    let part = named.in_block(own, on.kind(), &Settings::default()).into_iter().next()?.part;
                    Some(Letters { page, block: own.id, runs: own.letters(part) })
                })?;
                (What::LinkMentions(LinkMentions { to, letters: vec![found] }), nothing())
            }
            "LinkToDay" => (What::LinkToDay(LinkToDay { spot: self.spot()?, day: Day::new(2026, 8, 1) }), nothing()),
            "MakeTemplate" => {
                let name = self.chance.is(4).then_some("Another").or(Some("there")).map(str::to_owned);
                let (block, with_parent) = (self.block(), self.chance.is(2));
                let ours = [PropertyName::TEMPLATE, PropertyName::TEMPLATE_WITH_PARENT];
                let named = move |b, f: &Fact| b == block && matches!(f, Fact::Property(n, _) if ours.contains(n));
                (What::MakeTemplate(MakeTemplate { page, block, name, with_parent }), Box::new(named))
            }
            "MoveNotes" => (What::MoveNotes(MoveNotes { page, to: self.elsewhere().page }), nothing()),
            "Move" => {
                let blocks = self.some();
                let after = self.block();
                let to = match self.chance.below(2) {
                    0 if self.g.within.is_none() => self.elsewhere(),
                    _ => Place { page, under: Some(after), after: None },
                };
                (What::Move(Move { page, blocks, to }), nothing())
            }
            "MoveToEnd" => {
                let to = if self.chance.is(2) { page } else { OTHER };
                (What::MoveToEnd(MoveToEnd { page, blocks: self.some(), to }), nothing())
            }
            "Nest" => {
                let spot = self.spot()?;
                (What::Nest(Nest { page, block: spot.block, spot, over: None, out: self.chance.is(2) }), nothing())
            }
            "Number" => (What::Number(Number { page, blocks: self.some(), on: None }), nothing()),
            "Outdent" => (What::Outdent(Outdent { page, blocks: self.some() }), nothing()),
            "Paste" => {
                let text = "- one\n  p:: 1\n- two\n\t- three".to_owned();
                let at = match self.chance.below(3) {
                    0 => PasteAt::Blocks { page, blocks: vec![self.block()] },
                    _ => PasteAt::Spot(self.spot()?),
                };
                let text = if self.chance.is(3) { "words".to_owned() } else { text };
                (What::Paste(Paste { at, text, instead_of: None, clip: None, is_plain: false }), nothing())
            }
            "RenameAlias" => {
                let (alias, name) = ("Other".into(), "Another".into());
                (What::RenameAlias(RenameAlias { page, alias, name, is_sure: true }), nothing())
            }
            "RenameField" => {
                let old = PropertyName::of("there");
                let blocks = self.some();
                let rows = blocks.iter().map(|block| FieldRow { page, block: Some(*block) }).collect();
                let named = {
                    let old = old.clone();
                    move |b, f: &Fact| blocks.contains(&b) && matches!(f, Fact::Property(n, _) if *n == old)
                };
                let what = RenameField { rows, old, new: "another".into(), page, block: self.block() };
                (What::RenameField(what), Box::new(named))
            }
            "RenamePage" => (
                What::RenamePage(RenamePage {
                    page,
                    name: "Another".into(),
                    is_sure: true,
                    into: vec![],
                    takes_alias: false,
                    had: None,
                }),
                nothing(),
            ),
            "Replace" => {
                let mut blocks = self.some();
                blocks.dedup();
                let found: Vec<_> = blocks.into_iter().filter_map(|block| self.word(block)).collect();
                if found.is_empty() {
                    return None;
                }
                let words: Vec<_> = found.iter().map(|f| Fact::Word(f.1.clone())).collect();
                let parts = found.into_iter().map(|f| f.0).collect();
                let text = (*self.chance.of(&["ộther", ""])).to_owned();
                (What::Replace(Replace { parts, text }), Box::new(move |_, f| words.contains(f)))
            }
            "Resize" => {
                let width = *self.chance.of(&[None, Some(50)]);
                (What::Resize(Resize { letters: self.picture()?, width }), nothing())
            }
            "RemovePicture" => (
                What::RemovePicture(RemovePicture { letters: self.picture()?, file: "assets/a.png".into() }),
                nothing(),
            ),
            "Retitle" => (What::Retitle(Retitle { page, old: "Before".into() }), nothing()),
            "PutTitleBack" => {
                let title: Named = Box::new(|_, f| matches!(f, Fact::Property(n, _) if *n == PropertyName::TITLE));
                (What::PutTitleBack(PutTitleBack { page, title: "Before".into() }), title)
            }
            "Rewrite" => {
                let block = self.block();
                let texts = ["TODO other\nwords", "```\nother\n```", "> other", "", "other\n- one\n- two"];
                let text = (*self.chance.of(&texts)).to_owned();
                let by = self.chance.is(2).then(|| "me".to_owned());
                let named = if by.is_some() { alone(vec![block]) } else { nothing() };
                let words = words_of(block);
                // the signs of a heading stand among the words; a line that says it stays
                let is_in_signs = self.page().block(block).is_some_and(|b| {
                    self.page().kind() == Kind::Markdown && meaning(b, Kind::Markdown).heading.is_some()
                });
                let signs = move |b, f: &Fact| {
                    is_in_signs && b == block && matches!(f, Fact::Property(n, _) if *n == PropertyName::HEADING)
                };
                let named: Named = Box::new(move |b, f| words(b, f) || named(b, f) || signs(b, f));
                (What::Rewrite(Rewrite { page, block, text, author: by }), named)
            }
            "SetAnswerLook" => {
                let block = self.block();
                let table = LookChange::View(self.chance.is(2).then_some(View::Table));
                let change = if self.chance.is(2) { LookChange::Sample(Some(3)) } else { table };
                let named = move |b, f: &Fact| {
                    let of_look = |n: &PropertyName| ["tine.view", "tine.sample"].contains(&n.as_page());
                    b == block && matches!(f, Fact::Property(n, _) if of_look(n))
                };
                (
                    What::SetAnswerLook(SetAnswerLook { page, block, of_pages: self.chance.is(2), change }),
                    Box::new(named),
                )
            }
            "SetDate" => {
                let to = if self.chance.is(2) { NewDate::Off } else { NewDate::Day(Day::new(2026, 8, 1).unwrap()) };
                let which = *self.chance.of(&[DateKind::Scheduled, DateKind::Deadline]);
                let blocks = self.some();
                let of: Named = {
                    let blocks = blocks.clone();
                    Box::new(move |b, f| blocks.contains(&b) && matches!(f, Fact::Date(n, _) if *n == which.name()))
                };
                (What::SetDate(SetDate { page, blocks, which, to }), of)
            }
            "SetIcon" => {
                let icon = self.chance.is(2).then(|| "🛖".to_owned());
                let its_icon: Named = Box::new(
                    |_, f| matches!(f, Fact::Property(n, _) if [PropertyName::ICON, PropertyName::LOGSEQS_ICON].contains(n)),
                );
                (What::SetIcon(SetIcon { page, icon }), its_icon)
            }
            "SetLanguage" => {
                let block = self.block();
                let own = self.page().block(block)?;
                let line = page::codes(own, self.page().kind()).into_iter().next()?.first;
                let letters = Letters { page, block, runs: own.letters(line) };
                let language = (*self.chance.of(&["", "rust", "c++"])).to_owned();
                (What::SetLanguage(SetLanguage { letters, language }), nothing())
            }
            "SetPriority" => {
                let priority = *self.chance.of(&[None, Some(Priority::A), Some(Priority::C)]);
                (What::SetPriority(SetPriority { page, blocks: self.some(), priority }), nothing())
            }
            "SetProperty" => {
                let (block, name) = (self.block(), PropertyName::of("there"));
                let value = self.chance.is(4).then(|| "x".to_owned());
                let old = name.clone();
                let named = move |b, f: &Fact| b == block && matches!(f, Fact::Property(n, _) if *n == old);
                (What::SetProperty(SetProperty { page, block: Some(block), name, value, sent: None }), Box::new(named))
            }
            "SetCells" => {
                let (block, name) = (self.block(), PropertyName::of("there"));
                let to = if self.chance.is(4) { "x".to_owned() } else { String::new() };
                let field = Field::Property(name.clone());
                let kind = self.page().kind();
                let was = page::written(
                    self.page().block(block).unwrap(),
                    kind,
                    &field,
                    &page::Settings::default().properties,
                )?
                .was;
                let named = move |b, f: &Fact| b == block && matches!(f, Fact::Property(n, _) if *n == name);
                let cell = NewCell { page, block: Some(block), field, was, or: None, to };
                (What::SetCells(SetCells { cells: vec![cell], off: None }), Box::new(named))
            }
            "SetQueryTitle" => {
                let (kind, block) = (self.page().kind(), self.block());
                let query = page::queries(self.page().block(block).unwrap(), kind).into_iter().next()?;
                let title = (*self.chance.of(&["", "Práce \"1\" } "])).to_owned();
                let old = query.title.unwrap_or_default();
                let words: Named = Box::new(move |b, f| b == block && matches!(f, Fact::Word(w) if old.contains(w)));
                (What::SetQueryTitle(SetQueryTitle { page, block, title }), words)
            }
            "SetState" => {
                (What::SetState(SetState { page, blocks: self.some(), state: *self.chance.of(&states) }), repeats())
            }
            "SetHeading" | "SetColour" => {
                let blocks = self.some();
                let line = if name == "SetHeading" { "heading" } else { "background-color" };
                let named: Named = {
                    let blocks = blocks.clone();
                    Box::new(move |b, f| {
                        blocks.contains(&b) && matches!(f, Fact::Property(n, _) if *n == PropertyName::of(line))
                    })
                };
                let heading = *self.chance.of(&[None, Some(Heading::Auto), Some(Heading::Level(2))]);
                let colour = self.chance.is(2).then(|| "red".to_owned());
                let what = match name {
                    "SetHeading" => What::SetHeading(SetHeading { page, blocks, heading }),
                    _ => What::SetColour(SetColour { page, blocks, colour }),
                };
                (what, named)
            }
            "SetDirection" => {
                let direction = *self.chance.of(&[None, Some(Direction::LeftToRight), Some(Direction::RightToLeft)]);
                (What::SetDirection(SetDirection { page, blocks: self.some(), direction }), nothing())
            }
            "Shift" => {
                (What::Shift(Shift { page, blocks: self.some(), down: self.chance.is(2), day: None }), nothing())
            }
            "Sort" => {
                let under = self.block();
                let all = self.under(&[under]);
                let depth = self.page().block(under).unwrap().depth + 1;
                let mut left: Vec<_> =
                    all.into_iter().filter(|b| self.page().block(*b).unwrap().depth == depth).collect();
                let mut blocks = Vec::new();
                while !left.is_empty() {
                    blocks.push(left.swap_remove(self.chance.below(left.len())));
                }
                (What::Sort(Sort { lists: vec![Sorted { page, under, blocks }] }), nothing())
            }
            "SplitLines" => (What::SplitLines(SplitLines { page, block: self.block() }), nothing()),
            "Switch" => (What::Switch(Switch { page, block: self.block() }), nothing()),
            "TakeBack" => {
                // an agent has taken a block away, and before that written one that has changed since
                let sign = if self.page().kind() == Kind::Org { "*" } else { "-" };
                let file = self.page().file.as_ref()?.rsplit('/').next()?.to_owned();
                let after = bytes(&self.g.pages).into_iter().find(|b| b.0 == page)?.2;
                let writes = vec![Write { before: Some(format!("{after}{sign} back\n")), after: Some(after) }];
                (What::TakeBack(TakeBack { pages: vec![Written { page, file, writes }] }), nothing())
            }
            "TakeOut" => {
                let block = self.block();
                if self.g.within == Some(block) {
                    return None;
                }
                (What::TakeOut(TakeOut { page, block: self.seen(&[block])[0] }), of(vec![block]))
            }
            "Tick" => (What::Tick(Tick { page, block: self.block() }), repeats()),
            "TurnReference" => {
                let on = self.page();
                let letters = on.blocks().find_map(|own| {
                    let of = slots(own, on.kind());
                    let it = of.iter().find(|slot| matches!(slot.what, SlotKind::Reference(_)))?;
                    Some(Letters { page, block: own.id, runs: own.letters(it.from..it.to) })
                })?;
                let ways = [InItsPlace::Words, InItsPlace::Embed, InItsPlace::Label, InItsPlace::Nothing];
                (What::TurnReference(TurnReference { letters, into: *self.chance.of(&ways) }), nothing())
            }
            "Type" => {
                let sample = sim_signs::sample(self.chance.0 as usize);
                let text = (*self.chance.of(&[" x ", "> ", "* ", "- ", sample])).to_owned();
                let spot = if self.chance.is(2) { self.before_own_line() } else { None };
                (What::Type(Type { spot: spot.or_else(|| self.spot())?, text, instead_of: None }), nothing())
            }
            "Unsign" => {
                let blocks = self.some();
                (What::Unsign(Unsign { page, blocks: blocks.clone() }), alone(blocks))
            }
            _ => panic!("say here how {name} is done, and what it names"),
        })
    }

    /// Cut here and pasted into any other row, empty or not, or on the other page: nothing is named.
    fn cut_and_paste(&mut self) -> (What, What) {
        let one = self.block();
        let blocks = self.under(&[one]);
        let cut = Cut { page: self.g.page, blocks: self.seen(&blocks), unseen: false };
        let text = copied(self.page(), &[self.page().position(one).unwrap()]);
        let page = if self.chance.is(2) { self.g.page } else { self.g.other };
        let rows: Vec<_> = self.blocks(page).into_iter().filter(|b| !blocks.contains(b)).collect();
        let (page, to) = match (page, rows.is_empty()) {
            (_, false) if page == self.g.page => (page, *self.chance.of(&rows)),
            _ => (self.g.other, *self.blocks(self.g.other).last().unwrap()),
        };
        let row = self.g.pages.get(page).unwrap().block(to).unwrap();
        let end = Spot { page, block: to, behind: row.behind(row.text().len()) };
        let clip = Clip { page: self.g.page, blocks, is_mine: true };
        (
            What::Cut(cut),
            What::Paste(Paste { at: PasteAt::Spot(end), text, instead_of: None, clip: Some(clip), is_plain: false }),
        )
    }
}

/// Is a further line of what was cut the sign of a block on the page where it is pasted?
fn begins_a_block_there(g: &Graph, what: &What) -> bool {
    let What::Paste(Paste { at, clip: Some(clip), .. }) = what else { return false };
    let to = match at {
        PasteAt::Spot(spot) => spot.page,
        PasteAt::Blocks { page, .. } => *page,
    };
    let sign = if g.pages.get(to).unwrap().kind() == Kind::Org { '*' } else { '-' };
    let begins =
        |line: &str| line.starts_with(sign) && line.trim_start_matches(sign).chars().next().is_none_or(|c| c == ' ');
    let text = |b: &BlockId| g.pages.remembered_block(clip.page, *b).map(|(page, i)| page.row()[i].text().to_owned());
    clip.blocks.iter().filter_map(text).any(|text| text.lines().skip(1).any(begins))
}

fn bytes(pages: &Pages) -> Vec<(PageId, Option<String>, String)> {
    let written = |p: &Page| {
        let done = page::write(p, &page::Look::new(p.kind()), &mut rules::Stamps::of(20));
        let texts = || p.row().iter().map(|b| b.text().to_owned()).collect::<Vec<_>>();
        String::from_utf8(done.unwrap_or_else(|e| panic!("no file can say it: {e:?} {:?}", texts())).bytes).unwrap()
    };
    pages.iter().map(|p| (p.id, p.file.clone(), written(p))).collect()
}

/// Its facts, when the files are read again.
fn read_again(pages: &Pages) -> Facts {
    let mut again = Pages::default();
    for (id, file, text) in bytes(pages) {
        let Some(file) = file else { continue };
        again.put(std::sync::Arc::new(as_page(id, &file, &text, &mut rules::Stamps::of(21))));
    }
    facts(&again)
}

/// Whatever has put a block between two points of a numbered list has made it one (02).
fn without_its_number(pages: &Pages, edit: &Edit, what: &What) -> Option<BlockId> {
    let came = edit.0.iter().flat_map(|change| match change {
        Change::Put { blocks, .. } => blocks.iter().filter(|b| b.depth == 0).map(|b| b.id).collect(),
        Change::Move { roots, .. } if matches!(what, What::Move(_) | What::MoveToEnd(_) | What::Paste(_)) => {
            roots.clone()
        }
        _ => vec![],
    });
    came.into_iter().find(|block| {
        let Some((page, at)) = pages.iter().find_map(|p| Some((p, p.position(*block)?))) else { return false };
        if at == 0 || !page.row()[at].is_here() {
            return false;
        }
        let is_point = |b: &Block| meaning(b, page.kind()).is_numbered();
        let depth = page.row()[at].depth;
        let mut below = page.row()[at + 1..].iter().filter(|b| b.is_here()).take_while(|b| b.depth >= depth);
        let below = below.find(|b| b.depth == depth);
        let above = page.sister_above(at).map(|i| &page.row()[i]);
        !is_point(&page.row()[at]) && above.is_some_and(|b| is_point(b)) && below.is_some_and(|b| is_point(b))
    })
}

/// A block that stands under another one than before although the act says nothing of it: it names it as one that moves. Under a
/// block that goes nothing may be left: where it came to, the act would not have said.
fn without_its_parent(before: &Pages, after: &Pages, edit: &Edit) -> Option<String> {
    let parents = |pages: &Pages| -> HashMap<BlockId, (PageId, Option<BlockId>)> {
        let of = |page: &std::sync::Arc<Page>| {
            let under = |at: usize| page.parent(at).map(|i| page.row()[i].id);
            let here = page.row().iter().enumerate().skip(1).filter(|(_, b)| b.is_here());
            here.map(|(at, b)| (b.id, (page.id, under(at)))).collect::<Vec<_>>()
        };
        pages.iter().flat_map(of).collect()
    };
    let moves = |c: &Change| if let Change::Move { roots, .. } = c { roots.clone() } else { vec![] };
    let moved: Vec<BlockId> = edit.0.iter().flat_map(moves).collect();
    let was = parents(before);
    let under = |(_, parent): &(PageId, Option<BlockId>)| *parent;
    let is_lost = |(block, now): &(&BlockId, &(PageId, Option<BlockId>))| {
        was.get(*block).is_some_and(|was| under(was) != under(now)) && !moved.contains(block)
    };
    let now = parents(after);
    let lost: Vec<_> = now.iter().filter(is_lost).map(|(b, now)| (b, was[b], now)).collect();
    (!lost.is_empty()).then(|| format!("{lost:?}"))
}

/// What an edit has split off the section's own block: new blocks, made empty, with letters of it.
fn split_off(edit: &Edit, root: BlockId) -> Vec<BlockId> {
    let new = |change: &Change| match change {
        Change::Put { blocks, .. } => blocks.iter().filter(|b| b.text.is_empty()).map(|b| b.id).collect(),
        _ => vec![],
    };
    let new: Vec<BlockId> = edit.0.iter().flat_map(new).collect();
    let mut pieces = vec![root];
    for change in &edit.0 {
        if let Change::Take { letters, to } = change
            && pieces.contains(&letters.block)
            && new.contains(&to.block)
        {
            pieces.push(to.block);
        }
    }
    pieces.split_off(1)
}

/// The same without these pieces, and without what stood in the section and stands under one of them now.
fn outside_but(pages: &Pages, root: BlockId, pieces: &[BlockId], before: &Pages) -> Vec<(BlockId, u16, String)> {
    let page = pages.get(PAGE).unwrap();
    let was = before.get(PAGE).unwrap();
    let section = was.position(root).map(|at| at..was.end_of(at)).unwrap();
    let was_inside = |id: BlockId| was.position(id).is_some_and(|at| section.contains(&at));
    let under: Vec<_> = pieces.iter().filter_map(|p| page.position(*p)).map(|at| at..page.end_of(at)).collect();
    let is_under = |id: BlockId| page.position(id).is_some_and(|at| under.iter().any(|part| part.contains(&at)));
    let mut rows = outside(pages, root);
    rows.retain(|(id, ..)| !(pieces.contains(id) || was_inside(*id) && is_under(*id)));
    rows
}

/// All rows but those of the section, each with what is above it.
fn outside(pages: &Pages, root: BlockId) -> Vec<(BlockId, u16, String)> {
    let page = pages.get(PAGE).unwrap();
    let at = page.position(root).unwrap();
    let (from, to) = (at, page.end_of(at));
    let row = page.row().iter().enumerate().filter(|(i, b)| b.is_here() && !(from < *i && *i < to));
    row.map(|(i, b)| (b.id, b.depth, if i == at { String::new() } else { b.text().to_owned() })).collect()
}

/// Rounds: `ROUNDS=150000 cargo test -p acts --release law`.
#[test]
fn what_an_act_does_not_name_stays() {
    let rounds = std::env::var("ROUNDS").map_or(4000, |n| n.parse().unwrap());
    let from = std::env::var("FROM").map_or(1, |n| n.parse().unwrap());
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut faults: BTreeMap<String, (usize, String)> = BTreeMap::new();
    for round in from..from + rounds {
        let found = std::panic::catch_unwind(|| {
            let mut counts = Vec::new();
            (one_round(round, &mut counts), counts)
        });
        let (fault, done) = found.unwrap_or_else(|_| (Some(("panic".to_owned(), format!("round {round}"))), vec![]));
        done.into_iter().for_each(|name| *counts.entry(name).or_default() += 1);
        if let Some((kind, text)) = fault {
            let known = faults.entry(kind).or_insert_with(|| (0, text));
            known.0 += 1;
        }
    }
    println!("{counts:?}");
    let many = faults.len();
    for (kind, (count, text)) in &faults {
        println!("\n==== {kind}: {count} times; {text}");
    }
    assert!(many == 0, "{:?}", faults.iter().map(|(kind, (n, _))| format!("{kind}: {n}")).collect::<Vec<_>>());
    let is_done = |name: &&&str| counts.contains_key(**name) || NOT_TRIED.contains(name);
    let not_done: Vec<_> = EVERY.iter().filter(|name| !is_done(name)).collect();
    assert!(not_done.is_empty() || rounds < 3000, "never done: {not_done:?}");
}

/// The window calls new letters and blocks by its stamps, the core by the same ones as far as they suffice, and goes on with its
/// own: however many were given, the pages say the same and no stamp is there twice.
#[test]
fn stamps_never_run_out() {
    let rounds = std::env::var("ROUNDS").map_or(2000, |n| n.parse().unwrap());
    let (mut short, mut ahead) = (BTreeMap::<&str, usize>::new(), 0);
    for round in 1..=rounds {
        let mut made =
            Made { chance: Chance(0x9e37_79b9_7f4a_7c15 ^ round), kind: Kind::Markdown, count: 0, ids: vec![] };
        let kind = *made.chance.of(&[Kind::Markdown, Kind::Org]);
        let first = made.page(kind);
        let folder = if round.is_multiple_of(3) { "journals/2026_07_0" } else { "pages/" };
        let mut g = Graph::at(&format!("{folder}6.{}", if kind == Kind::Org { "org" } else { "md" }), &first);
        g.and(OTHER, &format!("{folder}7.md"), "- there\n");
        g.and(DAY, "journals/2026_08_01.md", "");
        g.and(TEMPLATES.0, TEMPLATES.1, TEMPLATES.2);
        if g.pages.get(PAGE).unwrap().blocks().count() == 0 {
            continue;
        }
        let mut chance = made.chance;
        let ways: Vec<_> = EVERY.iter().filter(|n| !NOT_TRIED.contains(n)).collect();
        let name = **chance.of(&ways);
        let Some((what, _)) = (Hand { g: &g, chance: &mut chance }).does(name) else { continue };
        let mut wish = g.wish(what);
        let home = |page: &Page| match g.directory.file_for(&page.name) {
            page::FileFor::Free(file) => Some(file),
            page::FileFor::Taken(_) | page::FileFor::LeftOut => None,
        };
        let own = rules::Stamps::of(40);
        let core = World {
            pages: &g.pages,
            directory: Some(&g.directory),
            settings: &g.settings,
            stamps: Some(&own),
            uses: None,
            gone: None,
            shut: &[],
            home: Some(&home),
        };
        let seek = match act(core, &wish) {
            Outcome::Seeks(seek) => Some(seek.everywhere(&g.pages)),
            _ => None,
        };
        let core = World { uses: seek.as_ref(), ..core };
        let Outcome::Edited(whole) = act(core, &wish) else { continue };
        let whole = apply(&g.pages, &whole.edit);
        // a window that can do it sends those it took, and it is the same with them
        let window = World { directory: None, stamps: None, uses: None, home: None, ..core };
        let (here, taken) = act_and_count(window, &wish);
        let given = wish.given.stamps;
        if matches!(here, Outcome::Edited(_)) {
            wish.given.stamps.len = taken;
            assert_eq!(act(window, &wish), here, "round {round}: {name}");
            ahead += 1;
        }
        for len in [0, 1, taken / 2, taken.saturating_sub(1)] {
            wish.given.stamps = Run::new(given.first, len);
            let Outcome::Edited(done) = act(core, &wish) else { panic!("round {round}: {name} with {len} stamps") };
            let after = apply(&g.pages, &done.edit);
            assert_eq!(bytes(&after), bytes(&whole), "round {round}: {name} with {len} stamps\n{first}");
            let all = after.iter().flat_map(|p| p.row().to_vec());
            let mut runs: Vec<Run> = all.flat_map(|b| b.letters(0..b.text().len())).collect();
            runs.sort_by_key(|run| run.first);
            let twice = runs.windows(2).find(|two| two[0].last() >= two[1].first);
            assert!(twice.is_none(), "round {round}: {name} with {len} stamps: {twice:?}");
            if own.taken_since(rules::Stamp::new(40, 0)) > 0 {
                *short.entry(name).or_default() += 1;
            }
            assert!(!matches!(act(window, &wish), Outcome::Edited(e) if e.edit != done.edit), "round {round}: {name}");
        }
    }
    println!("{ahead} in the window; {short:?}");
    assert!(ahead > 0 && ["Enter", "Paste", "Type"].iter().all(|n| short.contains_key(n)), "{short:?}");
}

/// On a page that is held in pieces an act does what it does on the whole one, or says that it isn't all here; and the pieces
/// say then what the whole page has there. So nobody who writes an act has to think of them: this finds what he forgot.
#[test]
fn on_pieces_of_a_page_it_is_the_same_or_not_here() {
    let rounds = std::env::var("ROUNDS").map_or(3000, |n| n.parse().unwrap());
    let (mut same, mut faults) = (BTreeMap::<&str, usize>::new(), BTreeMap::<String, (usize, String)>::new());
    for round in 1..=rounds {
        let mut made =
            Made { chance: Chance(0x9e37_79b9_7f4a_7c15 ^ round), kind: Kind::Markdown, count: 0, ids: vec![] };
        let kind = *made.chance.of(&[Kind::Markdown, Kind::Org]);
        let first = made.page(kind);
        let folder = if round.is_multiple_of(3) { "journals/2026_07_0" } else { "pages/" };
        let mut g = Graph::at(&format!("{folder}6.{}", if kind == Kind::Org { "org" } else { "md" }), &first);
        g.and(OTHER, &format!("{folder}7.md"), "- there\n\t- under\n- and there\n");
        g.and(DAY, "journals/2026_08_01.md", "");
        g.and(TEMPLATES.0, TEMPLATES.1, TEMPLATES.2);
        let mut chance = made.chance;
        // first something happens there: blocks go, letters stand elsewhere
        let before = ["Join", "Delete", "Enter", "Move", "Outdent"];
        let ways: Vec<_> = EVERY.iter().filter(|n| !NOT_TRIED.contains(n)).collect();
        let mut names: Vec<&str> = (0..chance.below(4)).map(|_| *chance.of(&before)).collect();
        names.push(**chance.of(&ways));
        let mut last = None;
        while let Some((name, left)) = names.split_first() {
            last = None;
            if g.pages.get(PAGE).unwrap().blocks().next().is_none() {
                break;
            }
            let Some((what, _)) = (Hand { g: &g, chance: &mut chance }).does(name) else { break };
            let wish = g.wish(what);
            if left.is_empty() {
                last = Some((*name, wish));
            } else if let Outcome::Edited(done) = done(&g.pages, &g.directory, &g.settings, &wish) {
                g.pages = apply(&g.pages, &done.edit);
            }
            names = left.to_vec();
        }
        let Some((name, wish)) = last else { continue };
        let window = |pages: &Pages| {
            let (none, settings) = (None, &g.settings);
            act(
                World { pages, directory: none, settings, stamps: None, uses: None, gone: None, shut: &[], home: None },
                &wish,
            )
        };
        let whole = window(&g.pages);
        for _ in 0..6 {
            let mut held = Pages::default();
            for page in g.pages.iter() {
                let many = 1 + chance.below(3);
                let any = |_| page.row()[chance.below(page.row().len())].id;
                let pieces: Vec<BlockId> = (0..many).map(any).collect();
                held.put(std::sync::Arc::new(page.cut(&pieces)));
            }
            let here = window(&held);
            let is_right = |done: &Edited| {
                let (by_edit, after) = (apply(&held, &done.edit), apply(&g.pages, &done.edit));
                by_edit.iter().all(|p| **p == p.as_cut(after.get(p.id).unwrap()))
            };
            let law = match &here {
                Outcome::NotHere => continue,
                _ if here != whole => "another outcome",
                Outcome::Edited(done) if !is_right(done) => "other rows",
                _ => {
                    *same.entry(name).or_default() += 1;
                    continue;
                }
            };
            let text =
                || format!("round {round}, {:?}\n{first}\nheld {held:?}\nwhole {whole:?}\nhere {here:?}", wish.what);
            faults.entry(format!("{name}: {law}")).or_insert_with(|| (0, text())).0 += 1;
        }
    }
    println!("{same:?}");
    faults.iter().for_each(|(kind, (n, text))| println!("\n==== {kind}: {n} times; {text}"));
    assert!(faults.is_empty(), "{:?}", faults.keys().collect::<Vec<_>>());
    // most of what one does in a row is done on pieces too
    assert!(["Enter", "Type", "Format", "Move"].iter().all(|n| same.contains_key(n)), "{same:?}");
}

/// C11: what was wished before its sender heard of a cut, and is done after it, brings no part of what was cut back.
#[test]
fn what_comes_after_a_cut_wakes_nothing() {
    let rounds = std::env::var("ROUNDS").map_or(4000, |n| n.parse().unwrap());
    let mut late: BTreeMap<&str, usize> = BTreeMap::new();
    for round in 1..=rounds {
        let mut made =
            Made { chance: Chance(0x9e37_79b9_7f4a_7c15 ^ round), kind: Kind::Markdown, count: 0, ids: vec![] };
        let first = made.page(Kind::Markdown);
        let mut g = Graph::at("pages/a.md", &first);
        g.and(OTHER, "pages/b.md", "- there\n");
        g.and(DAY, "journals/2026_08_01.md", "");
        g.and(TEMPLATES.0, TEMPLATES.1, TEMPLATES.2);
        let mut chance = made.chance;
        if g.pages.get(PAGE).unwrap().blocks().count() == 0 {
            continue;
        }
        let ways: Vec<_> = EVERY.iter().filter(|n| !NOT_TRIED.contains(n)).collect();
        let name = **chance.of(&ways);
        let mut hand = Hand { g: &g, chance: &mut chance };
        let Some((what, _)) = hand.does(name) else { continue };
        // all of the page, or one block with what is under it
        let cut = if hand.chance.is(2) {
            hand.blocks(PAGE)
        } else {
            let one = hand.block();
            hand.under(&[one])
        };
        let seen = hand.seen(&cut);
        let wish = g.wish(what.clone());
        let cutting = g.wish(What::Cut(Cut { page: PAGE, blocks: seen, unseen: false }));
        g.takes(&cutting);
        let cut: GoneBlocks = cut.into_iter().collect();
        let world = World {
            pages: &g.pages,
            directory: Some(&g.directory),
            settings: &g.settings,
            stamps: None,
            uses: None,
            gone: Some(&cut),
            shut: &[],
            home: None,
        };
        let outcome = match act(world, &wish) {
            Outcome::Seeks(seek) => act(World { uses: Some(&seek.everywhere(&g.pages)), ..world }, &wish),
            outcome => outcome,
        };
        let edit = match outcome {
            Outcome::Edited(done) => done.edit,
            Outcome::TooLate(_) => {
                *late.entry(name_of(&what)).or_default() += 1;
                continue;
            }
            _ => continue,
        };
        let after = apply(&g.pages, &edit);
        let back = after.iter().flat_map(|p| p.blocks()).find(|b| cut.contains(&b.id));
        assert!(back.is_none(), "round {round}: {what:?} brings back {:?}\n{first}", back.map(|b| b.text()));
    }
    // the law was put to the test: these would have woken what was cut
    println!("{late:?}");
    assert!(["Enter", "Type"].iter().all(|n| late.contains_key(n)), "{late:?}");
}

/// W7: in the empty row under a page, whose block never was, every act does what it does in an empty block that stands
/// there, if that puts something in; else it does nothing there.
#[test]
fn in_the_empty_row_it_is_as_in_an_empty_block() {
    const ROW: BlockId = BlockId(rules::Stamp::new(9, 0));
    // it names no block, but the texts of the files before and after
    let is_left_out = |name: &&str| NOT_TRIED.contains(name) || *name == "TakeBack";
    let mut made: BTreeMap<&str, usize> = BTreeMap::new();
    let mut faults = Vec::new();
    for (path, first) in [("pages/a.md", ""), ("pages/a.md", "- a\n\t- b\n"), ("pages/a.org", "* a\n** b\n")] {
        for (name, n) in EVERY.iter().filter(|n| !is_left_out(n)).flat_map(|name| (1..=20).map(move |n| (name, n))) {
            let mut g = Graph::at(path, first);
            g.and(OTHER, "pages/b.md", "- there\n");
            g.and(DAY, "journals/2026_08_01.md", "");
            let bare = g.pages.clone();
            let after = bare.get(PAGE).unwrap().blocks().rfind(|b| b.depth == 0).map(|b| b.id);
            let place = Place { page: PAGE, under: None, after };
            g.pages = apply(&bare, &Edit(vec![Change::Put { place, blocks: vec![rules::Fresh::empty(ROW)] }]));
            g.within = Some(ROW); // so that the hand takes this one
            let Some((what, _)) = (Hand { g: &g, chance: &mut Chance(0x9e37_79b9_7f4a_7c15 ^ n) }).does(name) else {
                continue;
            };
            g.within = None;
            let mut wish = g.wish(what);
            wish.given.cursor = Cursor::At(Spot { page: PAGE, block: ROW, behind: None });
            let done = |g: &Graph| match g.outcome(&wish) {
                Outcome::Edited(done) => (apply(&g.pages, &done.edit), Some(done.cursor)),
                _ => (g.pages.clone(), None),
            };
            let in_block = done(&g);
            g.pages = bare;
            let in_row = done(&g);
            // the same, or the same without the row where it has stayed empty
            let is_same = bytes(&in_block.0) == bytes(&in_row.0) && in_block.1 == in_row.1;
            let left =
                in_block.0.iter().find_map(|p| p.remembered_block(ROW).filter(|b| b.text().is_empty()).map(|_| p.id));
            let without = left.map(|page| apply(&in_block.0, &Edit(vec![Change::Remove { page, blocks: vec![ROW] }])));
            if is_same {
                *made.entry(name).or_default() += 1;
            } else if without.is_none_or(|pages| bytes(&pages) != bytes(&in_row.0)) {
                faults.push(format!(
                    "{name} on {first:?}: {:?}\n  in a block {:?} {:?}\n  in the row {:?} {:?}",
                    wish.what,
                    bytes(&in_block.0),
                    in_block.1,
                    bytes(&in_row.0),
                    in_row.1
                ));
            }
        }
    }
    println!("{made:?}");
    faults.dedup_by_key(|f| f.split(':').next().unwrap().to_owned());
    assert!(faults.is_empty(), "{}", faults.join("\n"));
    assert!(
        ["SetState", "SetHeading", "SetDate", "NewBlock", "Paste", "Type"].iter().all(|n| made.contains_key(n)),
        "{made:?}"
    );
}

/// What went wrong first, if anything.
fn one_round(round: u64, counts: &mut Vec<&'static str>) -> Option<(String, String)> {
    let mut made = Made { chance: Chance(0x9e37_79b9_7f4a_7c15 ^ round), kind: Kind::Markdown, count: 0, ids: vec![] };
    let kinds = [Kind::Markdown, Kind::Org];
    let (here, there) = (*made.chance.of(&kinds), *made.chance.of(&kinds));
    // sometimes yesterday and today, for what goes from day to day
    let folder = if round.is_multiple_of(3) { "journals/2026_07_0" } else { "pages/" };
    let path = |name: &str, kind| format!("{folder}{name}.{}", if kind == Kind::Org { "org" } else { "md" });
    let first = made.page(here);
    let mut g = Graph::at(&path("6", here), &first);
    g.and(OTHER, &path("7", there), if there == Kind::Org { "* there\n" } else { "- there\n" });
    // each id is needed
    let links: String = made.ids.iter().map(|id| format!("- (({id}))\n")).collect();
    g.and(PageId(rules::Stamp::new(0, 3)), "pages/c.md", &links);
    g.and(DAY, "journals/2026_08_01.md", "");
    g.and(TEMPLATES.0, TEMPLATES.1, TEMPLATES.2);
    if round.is_multiple_of(4) {
        // what he wants hidden is as safe as what programs keep for themselves (05)
        g.hides((0..200).step_by(2).map(|n| PropertyName::of(&format!("p{n}"))));
    }
    let mut chance = made.chance;
    let mut done: Vec<What> = Vec::new();
    for _ in 0..3 {
        if [PAGE, OTHER].iter().any(|page| g.pages.get(*page).unwrap().blocks().count() == 0) {
            break;
        }
        let ways: Vec<_> = EVERY.iter().filter(|n| !NOT_TRIED.contains(n)).collect();
        let name = **chance.of(&ways);
        g.within = None;
        let goes_elsewhere = [
            "Add",
            "BeginDay",
            "Capture",
            "Carry",
            "DeletePage",
            "Filter",
            "Keep",
            "MoveNotes",
            "MoveToEnd",
            "RenameAlias",
            "PutTitleBack",
            "RenamePage",
            "Retitle",
            "SetIcon",
            "TakeBack",
        ]
        .contains(&name);
        if chance.is(3) && !goes_elsewhere {
            let all = Hand { g: &g, chance: &mut chance }.blocks(PAGE);
            g.within = Some(*chance.of(&all));
        }
        let mut hand = Hand { g: &g, chance: &mut chance };
        let mut whats = Vec::new();
        if name == "Paste" && g.within.is_none() && hand.chance.is(2) {
            let (cut, paste) = hand.cut_and_paste();
            whats.extend([(cut, None), (paste, None)]);
        } else if let Some((what, named)) = hand.does(name) {
            whats.push((what, Some(named)));
        }
        let start = facts(&g.pages);
        let mut named_all = nothing();
        for (what, named) in whats {
            let is_half = matches!(what, What::Cut(_)) && named.is_none();
            if let Some(named) = named {
                named_all = named;
            }
            let wish = g.wish(what.clone());
            let before = g.pages.clone();
            let outcome = g.outcome(&wish);
            let Outcome::Edited(edited) = outcome else {
                // before the properties of a page nothing can stand, and no line that begins a block there can go to a page of the
                // other kind: he is told, and the clipboard has it
                let is_told = match &outcome {
                    Outcome::Refused(Reason::OverProperties) => true,
                    Outcome::Refused(Reason::SaysOtherwiseThere { .. }) => begins_a_block_there(&g, &what),
                    _ => false,
                };
                if !is_told && done.last().is_some_and(|w| matches!(w, What::Cut(_))) && matches!(what, What::Paste(_))
                {
                    return Some((
                        "Paste: cut and not taken".into(),
                        format!("round {round}: {outcome:?}\n{first}\n{done:?}"),
                    ));
                }
                break;
            };
            counts.push(name_of(&what));
            let edit = edited.edit.clone();
            let (cursor, given) = (edited.cursor.clone(), wish.given.cursor.clone());
            let links_are_told = edited.told.iter().any(|t| matches!(t, Told::LinksDoNotFollow { .. }));
            g.make(edited);
            done.push(what.clone());
            let written = |p: &Page| page::write(p, &page::Look::new(p.kind()), &mut rules::Stamps::of(20));
            if let Some((page, block)) = g.pages.iter().find_map(|p| Some((p, written(p).err()?))) {
                let texts: Vec<_> = page.blocks().map(|b| (b.id == block, b.depth, b.text())).collect();
                let what = done.last().unwrap();
                let text = format!("round {round}, {:?}: {texts:?}\n{first}\n{done:?}", page.file);
                return Some((format!("{}: no file can say it", name_of(what)), text));
            }
            let fault = |law: &str, more: String| {
                let texts = bytes(&g.pages).into_iter().take(2).map(|b| b.2).collect::<Vec<_>>().join("=====\n");
                let was = bytes(&before).into_iter().take(2).map(|b| b.2).collect::<Vec<_>>().join("=====\n");
                let what = done.last().unwrap();
                let text = format!("round {round}, within {:?}: {more}\n{was}---- {what:?}\n{texts}", g.within);
                Some((format!("{}: {law}", name_of(what)), text))
            };
            if !is_half {
                let now = facts(&g.pages);
                let is_gone = |(block, fact): &&(BlockId, Fact)| {
                    let is_told =
                        links_are_told && matches!(fact, Fact::Property(name, _) if *name == PropertyName::ID);
                    !now.iter().any(|(_, f)| is_still(fact, f)) && !named_all(*block, fact) && !is_told
                };
                let gone: Vec<_> = start.iter().filter(is_gone).map(|f| f.1.clone()).collect();
                if !gone.is_empty() {
                    return fault("it is gone", format!("{gone:?}"));
                }
                let count = |facts: &Facts, fact: &Fact| facts.iter().filter(|f| f.1 == *fact).count();
                let is_word = |f: &Fact| matches!(f, Fact::Word(_) | Fact::Code(_));
                let says_again = matches!(what, What::Duplicate(_) | What::Carry(Carry { with_outline: true, .. }));
                if !says_again
                    && let Some((_, twice)) =
                        now.iter().find(|(_, f)| is_word(f) && count(&now, f) > count(&start, f).max(1))
                {
                    return fault("it is there twice", format!("{twice:?}"));
                }
            }
            let (now, again) = (sorted(&facts(&g.pages)), sorted(&read_again(&g.pages)));
            if now != again {
                let lost: Vec<_> = now.iter().filter(|f| !again.contains(f)).collect();
                let new: Vec<_> = again.iter().filter(|f| !now.contains(f)).collect();
                return fault("the file says otherwise", format!("{lost:?} became {new:?}"));
            }
            let is_gone = matches!(what, What::DeletePage(_)) || between_lines(&g.pages).is_some();
            if let Some(lines) = between_lines(&before).filter(|_| !is_gone) {
                return fault("something came in between the lines of another program", lines);
            }
            if undone(&before, &edit) != bytes(&before) {
                return fault("Undo", String::new());
            }
            if cursor != given
                && let Some(broken) = broken_by_a_letter(&g, &cursor, round)
            {
                return fault("a letter at the cursor", broken);
            }
            if let Some(lost) = without_its_parent(&before, &g.pages, &edit) {
                return fault("another parent", lost);
            }
            if let Some(block) = without_its_number(&g.pages, &edit, &what) {
                return fault("no number", format!("{block:?} stands in a numbered list"));
            }
            // a line of the section's own block that is read as a heading becomes a block beside it: the file says where
            let is_split = |root| match &what {
                What::Leave(leave) => leave.block == root,
                What::SetProperty(set) => set.block == Some(root),
                What::SetCells(set) => set.cells[0].block == Some(root),
                What::MakeTemplate(make) => make.block == root,
                _ => false,
            };
            if let Some(root) = g.within
                && let pieces = if is_split(root) { split_off(&edit, root) } else { vec![] }
                && let (was, now) = (outside(&before, root), outside_but(&g.pages, root, &pieces, &before))
                && was != now
            {
                let gone: Vec<_> = was.iter().filter(|row| !now.contains(row)).collect();
                let new: Vec<_> = now.iter().filter(|row| !was.contains(row)).collect();
                return fault("outside of the section", format!("root {root:?}: {gone:?} became {new:?}"));
            }
        }
    }
    None
}

/// Wherever one types outside of the lines that are the block's own, and right behind them, they stay whole and its own.
#[test]
fn a_letter_anywhere_breaks_no_record() {
    let (mut behind, mut faults) = (0, BTreeMap::new());
    for round in 1..=4000u64 {
        let mut made =
            Made { chance: Chance(0x9e37_79b9_7f4a_7c15 ^ round), kind: Kind::Markdown, count: 0, ids: vec![] };
        let kind = *made.chance.of(&[Kind::Markdown, Kind::Org]);
        let g = Graph::at(if kind == Kind::Org { "pages/6.org" } else { "pages/6.md" }, &made.page(kind));
        let blocks: Vec<_> = g.pages.get(PAGE).unwrap().blocks().cloned().collect();
        for block in blocks {
            let own = page::own_in_file(&block, kind);
            let ends = own.iter().map(|(_, l)| l.end);
            let is_within = |at: usize| own.iter().any(|(_, l)| l.start <= at && at < l.end);
            let any = made.chance.below(block.text().len() + 1);
            let any = Some(any).filter(|at| block.text().is_char_boundary(*at) && !is_within(*at));
            for at in ends.chain(any) {
                behind += usize::from(own.iter().any(|(_, l)| l.end == at));
                let spot = Spot { page: PAGE, block: block.id, behind: block.behind(at) };
                if let Some(broken) = broken_by_a_letter(&g, &Cursor::At(spot), round) {
                    let known = faults
                        .entry(block.text()[..at].lines().last().unwrap_or("").len())
                        .or_insert((0, String::new()));
                    *known = (known.0 + 1, format!("round {round}, at {at} of {:?}: {broken}", block.text()));
                }
            }
        }
    }
    assert!(behind > 1000, "{behind}");
    assert!(faults.is_empty(), "{faults:#?}");
}

/// Words that go, also those in front of a star that then begins its line: it is a star of his, no other block.
#[test]
fn words_that_go_break_no_record() {
    let (mut tried, mut faults) = (0, Vec::new());
    for round in 1..=1500u64 {
        let mut made = Made { chance: Chance(0x51_7cc1_b727_220a ^ round), kind: Kind::Org, count: 0, ids: vec![] };
        let kind = Kind::Org;
        made.kind = kind;
        let g = Graph::at(if kind == Kind::Org { "pages/6.org" } else { "pages/6.md" }, &made.page(kind));
        let blocks: Vec<_> = g.pages.get(PAGE).unwrap().blocks().cloned().collect();
        for block in blocks {
            let own = page::own_in_file(&block, kind);
            let starts = std::iter::once(0).chain(block.text().match_indices('\n').map(|(at, _)| at + 1));
            for at in starts.filter(|at| !own.iter().any(|(_, l)| l.start < *at && *at <= l.end)) {
                let sign = *made.chance.of(&["* ", "** "]);
                let spot = Spot { page: PAGE, block: block.id, behind: block.behind(at) };
                // above such a line it is a line of its own
                let end = if own.iter().any(|(_, l)| l.start == at) { "two\n" } else { "" };
                let word = format!("erase{} ", sim_signs::word(round as usize));
                let types = What::Type(Type { spot, text: format!("{word}{sign}{end}"), instead_of: None });
                let Some(typed) = after(&g, &types, &g.pages, 9) else { continue };
                let now = typed.get(PAGE).unwrap().block(block.id).unwrap().clone();
                let at = now.text().find(&word).unwrap();
                let letters = Letters { page: PAGE, block: block.id, runs: now.letters(at..at + word.len()) };
                let Some(after) = after(&g, &What::Erase(Erase { letters }), &typed, 10) else { continue };
                tried += 1;
                let (was, is, again) = (named(&facts(&typed)), named(&facts(&after)), named(&read_again(&after)));
                let its = |pages: &Pages| -> Vec<String> {
                    let block = &*in_its_file(pages.get(PAGE).unwrap().block(block.id).unwrap(), kind);
                    page::own_in_file(block, kind).into_iter().map(|(_, l)| block.text()[l].to_owned()).collect()
                };
                let (was_its, is_its) = (its(&typed).join("\n"), its(&after).join("\n"));
                if was != is || is != again || was_its.len() > is_its.len() {
                    faults.push(format!(
                        "round {round}: {:?}\nbecame {:?}\n{was:?}\n{is:?}\n{again:?}",
                        now.text(),
                        after.get(PAGE).unwrap().block(block.id).unwrap().text()
                    ));
                }
            }
        }
    }
    faults.sort_by_key(String::len);
    assert!(faults.is_empty(), "{} of {tried}\n{}", faults.len(), faults[..faults.len().min(12)].join("\n\n"));
}

/// The next letter where an act has left the cursor is a word, or in a value: each property, date and record is still there, and
/// the file says the same.
fn broken_by_a_letter(g: &Graph, cursor: &Cursor, round: u64) -> Option<String> {
    let Cursor::At(spot) = cursor else { return None };
    let types = What::Type(Type { spot: *spot, text: sim_signs::sample(round as usize).into(), instead_of: None });
    let after = after(g, &types, &g.pages, 9)?;
    let (was, now, again) = (named(&facts(&g.pages)), named(&facts(&after)), named(&read_again(&after)));
    let is_same = was == now && now == again;
    (!is_same).then(|| format!("{was:?} became {now:?}, in the file {again:?}\n{:?}", bytes(&after)[0]))
}

fn after(g: &Graph, what: &What, pages: &Pages, writer: u32) -> Option<Pages> {
    let stamps = rules::Stamps::of(writer).take(ENOUGH);
    let given = Given {
        time: g.time,
        stamps,
        cursor: Cursor::Stays,
        within: g.within,
        composition: None,
        pressed: None,
        links: vec![],
    };
    let wish = Wish {
        what: what.clone(),
        given,
        from: g.from.clone(),
        because_of: None,
        expects: Expects::Nothing,
        may_change: MayChange::Everything,
    };
    let Outcome::Edited(done) = done(pages, &g.directory, &g.settings, &wish) else { return None };
    Some(apply(pages, &done.edit))
}

/// The lines `---` that `Made::head` makes with something between that is no property: no act by chance is done there, so they
/// stay as they are, wherever they go.
fn between_lines(pages: &Pages) -> Option<String> {
    let texts = pages.iter().flat_map(|p| p.row()).filter(|b| b.is_here()).map(|b| b.text().to_owned());
    let whole = |text: String| {
        let from = text.find("---\nof")?;
        let lines: Vec<_> = text[from..].lines().take(4).collect();
        (lines.len() == 4 && lines[2].starts_with("line of his") && lines[3] == "---").then(|| lines.join("\n"))
    };
    texts.filter_map(whole).next()
}

/// The properties, dates and records, without the values that may have changed.
fn named(facts: &Facts) -> Vec<Fact> {
    let name = |fact: &Fact| match fact {
        Fact::Property(name, _) => Some(Fact::Property(name.clone(), String::new())),
        Fact::Date(name, _) => Some(Fact::Date(name.clone(), String::new())),
        Fact::Record(_) => Some(fact.clone()),
        _ => None,
    };
    let mut all: Vec<_> = facts.iter().filter_map(|(_, fact)| name(fact)).collect();
    all.sort();
    all
}

fn undone(before: &Pages, edit: &Edit) -> Vec<(PageId, Option<String>, String)> {
    let after = apply(before, edit);
    let back = Back::of(before, edit);
    assert!(back.stands(&after));
    bytes(&apply(&after, &back.reverse(&after)))
}

/// A property that one does not want to see fares as one that programs keep for themselves: the same acts at the same places
/// leave the same words, the same cursor and the same file, but for its name.
#[test]
fn his_hidden_lines_fare_as_those_of_programs() {
    const OF_A_PROGRAM: &str = "created-at";
    const HIS: &str = "my-feeling";
    /// An empty row that is joined or taken out takes a program's line with it; what he wrote himself stays, on the other row.
    const GOES_WITH_AN_EMPTY_ROW: [&str; 3] = ["Join", "JoinLines", "TakeOut"];
    const SOURCES: [(&str, &str); 9] = [
        ("pages/6.md", "- plain\n- NAME:: 17\n- tail\n"),
        ("pages/6.md", "- top\n- NAME:: 17\n  the words\n- tail\n"),
        ("pages/6.md", "- top\n- the words\n  NAME:: 17\n  more\n\t- NAME:: 17\n- tail\n"),
        ("pages/6.md", "- NAME:: 17\n  seen:: 3\n\t- child\n- TODO\n  NAME:: 17\n"),
        ("pages/6.md", "- > quoted\n  NAME:: 17\n- ```\n  code\n  ```\n  NAME:: 17\n- last\n  seen:: 1\n  NAME:: 17\n"),
        ("pages/6.md", "NAME:: 17\nicon:: x\n\n- a\n- b\n"),
        ("pages/6.org", "* plain\n* \n:PROPERTIES:\n:NAME: 17\n:END:\n* tail\n"),
        ("pages/6.org", "* TODO words\n:PROPERTIES:\n:seen: 3\n:NAME: 17\n:END:\nmore\n** tail\n"),
        ("pages/6.org", "#+NAME: 17\n#+ICON: x\n\n* a\n* b\n"),
    ];
    let rounds = std::env::var("ROUNDS").map_or(6000, |n| n.parse().unwrap());
    let from = std::env::var("FROM").map_or(1, |n| n.parse().unwrap());
    let mut faults: BTreeMap<String, (usize, String)> = BTreeMap::new();
    for round in from..from + rounds {
        let mut both = [OF_A_PROGRAM, HIS].map(|name| {
            let (path, source) = SOURCES[round as usize % SOURCES.len()];
            let mut g = Graph::at(path, &source.replace("NAME", name));
            g.and(OTHER, "pages/7.md", "- there\n");
            g.and(DAY, "journals/2026_08_01.md", "");
            g.and(TEMPLATES.0, TEMPLATES.1, TEMPLATES.2);
            g.hides([PropertyName::of(HIS)].into_iter());
            (g, Chance(0x9e37_79b9_7f4a_7c15 ^ round), vec![])
        });
        for _ in 0..3 {
            let is_bare = |page: PageId| both[0].0.pages.get(page).unwrap().blocks().next().is_none();
            if is_bare(PAGE) || is_bare(OTHER) {
                break;
            }
            let seen = both.each_mut().map(|(g, chance, done)| {
                let ways: Vec<_> =
                    EVERY.iter().filter(|n| !NOT_TRIED.contains(n) && !GOES_WITH_AN_EMPTY_ROW.contains(n)).collect();
                let name = **chance.of(&ways);
                let rows = g.pages.get(PAGE).unwrap().row().to_vec();
                let block = chance.of(&rows).clone();
                // Under a quote the name is words, and half a name is no longer one that the two have in common.
                let named = [OF_A_PROGRAM, HIS].iter().find_map(|n| Some((block.text().find(n)?, n.len())));
                let in_name = |i: usize| named.is_some_and(|(at, len)| at < i && i < at + len);
                let places: Vec<usize> = (block.text().char_indices().map(|(i, _)| i).chain([block.text().len()]))
                    .filter(|i| !in_name(*i))
                    .collect();
                let spot = Spot { page: PAGE, block: block.id, behind: block.behind(*chance.of(&places)) };
                let what = match name {
                    "Enter" => Some(What::Enter(Enter { spot })),
                    "Type" => Some(What::Type(acts::Type { spot, text: "zz".into(), instead_of: None })),
                    _ => (Hand { g, chance }).does(name).map(|(what, _)| what),
                };
                let what = what?;
                let mut wish = g.wish(what);
                wish.given.cursor = acts::Cursor::At(spot);
                done.push(name);
                if let Outcome::Edited(edited) = g.outcome(&wish) {
                    g.make(edited);
                }
                let page = g.pages.get(PAGE).unwrap();
                let words: Vec<_> = page.with_head().map(|b| b.text().replace(HIS, OF_A_PROGRAM)).collect();
                Some((words, g.cursor.clone(), g.text().replace(HIS, OF_A_PROGRAM)))
            });
            if seen[0] != seen[1] {
                let done = &both[0].2;
                let of = format!("{} {:?}", SOURCES[round as usize % SOURCES.len()].0, done.last().unwrap());
                let text = format!("round {round}, {done:?}\n  a program's {:?}\n  his         {:?}", seen[0], seen[1]);
                let known = faults.entry(of).or_insert((0, text.clone()));
                known.0 += 1;
                if text.len() < known.1.len() {
                    known.1 = text;
                }
                break;
            }
        }
    }
    for (of, (count, text)) in &faults {
        println!("\n==== {of}: {count} times; {text}");
    }
    assert!(faults.is_empty(), "{:?}", faults.iter().map(|(of, (n, _))| format!("{of}: {n}")).collect::<Vec<_>>());
}
