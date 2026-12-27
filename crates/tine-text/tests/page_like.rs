//! Pages whose blocks say much the same, as a user's tasks do. Each block has a
//! number the code under test never sees, so the rule needs no words: without a
//! question each change stands in the block with that number, under the parent
//! with that number, and every other block is as the file has it.

use crate::page_cases::{read, rows, write, Rng};
use std::collections::{BTreeMap, HashMap, HashSet};
use tine_base::format::Format;
use tine_text::block_id::BlockId;
use tine_text::doc::{DocBlock, Document};
use tine_text::page_join::{join_files, Joined, Keyed};
use tine_text::text_merge::{join_text, Piece};

#[derive(Clone, Debug)]
pub struct Block {
    pub no: usize,
    pub text: String,
    pub up: usize,
    pub under: Vec<usize>,
}

/// Blocks in the order they were made; the first is the page itself, whose text
/// is the one before its first bullet.
#[derive(Clone, Debug)]
pub struct Page(pub Vec<Block>);

/// What a user's page holds: the first number of what each side adds.
pub const USER: usize = 1000;
pub const PROGRAM: usize = 2000;
/// A block with an `id::` that both add, as one pasted here and delivered there.
const BOTH: usize = 1900;

impl Page {
    pub fn new() -> Self {
        Self(vec![Block {
            no: 0,
            text: String::new(),
            up: 0,
            under: vec![],
        }])
    }

    pub fn add(&mut self, up: usize, at: usize, no: usize, text: &str) -> usize {
        let new = self.0.len();
        let (text, under) = (text.to_owned(), vec![]);
        self.0.push(Block {
            no,
            text,
            up,
            under,
        });
        self.put(new, up, at);
        new
    }

    fn put(&mut self, block: usize, up: usize, at: usize) {
        let under = &mut self.0[up].under;
        under.insert(at.min(under.len()), block);
        self.0[block].up = up;
    }

    fn cut(&mut self, block: usize) {
        let (up, at) = (self.0[block].up, self.at(block));
        self.0[up].under.remove(at);
    }

    fn at(&self, block: usize) -> usize {
        let under = &self.0[self.0[block].up].under;
        under.iter().position(|other| *other == block).unwrap()
    }

    fn is_under(&self, mut block: usize, over: usize) -> bool {
        while block != over && block != 0 {
            block = self.0[block].up;
        }
        block == over
    }

    /// Its blocks as they stand, the page itself first.
    pub fn order(&self) -> Vec<usize> {
        let (mut out, mut left) = (vec![], vec![0]);
        while let Some(block) = left.pop() {
            out.push(block);
            left.extend(self.0[block].under.iter().rev());
        }
        out
    }

    pub fn find(&self, no: usize) -> Option<usize> {
        let mut order = self.order().into_iter();
        order.find(|block| self.0[*block].no == no)
    }

    fn text_of(&self, no: usize) -> Option<&str> {
        self.find(no).map(|at| self.0[at].text.as_str())
    }

    fn over(&self, no: usize) -> Option<usize> {
        self.find(no).map(|at| self.0[self.0[at].up].no)
    }

    /// The numbers and texts of a block and all below it, as they stand.
    fn whole(&self, no: usize) -> Vec<(usize, &str, usize)> {
        let Some(top) = self.find(no) else {
            return vec![];
        };
        let below = self
            .order()
            .into_iter()
            .filter(|at| self.is_under(*at, top));
        let row = |at: usize| (self.0[at].no, &*self.0[at].text, self.0[self.0[at].up].no);
        let mut all: Vec<_> = below.map(row).collect();
        all[0].2 = 0;
        all
    }

    fn times(&self, text: &str) -> usize {
        let order = self.order().into_iter().skip(1);
        order.filter(|at| self.0[*at].text == text).count()
    }

    /// The page, every block with its number for a key.
    pub fn doc(&self, org: bool) -> Document {
        fn under(page: &Page, over: usize, org: bool) -> Vec<DocBlock> {
            let blocks = page.0[over].under.iter();
            let block = |at: &usize| {
                let mut block = DocBlock::new(page.0[*at].text.as_str());
                block.set_org(org);
                block.uuid = key(page.0[*at].no);
                block.children = under(page, *at, org);
                block
            };
            blocks.map(block).collect()
        }
        Document {
            pre_block: Some(self.0[0].text.clone()).filter(|text| !text.is_empty()),
            roots: under(self, 0, org),
            org,
        }
    }
}

pub fn key(no: usize) -> BlockId {
    format!("{no:08}-0000-4000-8000-000000000000")
        .as_str()
        .into()
}

fn number(key: &BlockId) -> usize {
    key.to_string()[..8].parse().unwrap()
}

const VERBS: &[&str] = &["call", "pay", "ask", "send", "plan", "fix"];
const NAMES: &[&str] = &["Ann", "Bob", "Eve", "Joe", "Kim", "Lea"];
const ENDS: &[&str] = &[
    "today",
    "about rent",
    "about the lease",
    "before noon",
    "again",
    "please",
];
const LAST: &[&str] = &["one", "two", "three", "four", "five", "six", "seven"];

/// `rich`: as in a page people use, where most lines are said once.
pub fn line(r: &mut Rng, rich: bool) -> String {
    match r.below(if rich { 14 } else { 7 }) {
        0 => String::new(),
        1 => "TODO buy".into(),
        2 => "note".into(),
        _ => {
            let state = ["", "TODO "][r.below(2)];
            let [verb, name, end] = [VERBS, NAMES, ENDS].map(|words| words[r.below(6)]);
            let last = [String::new(), format!(" {}", LAST[r.below(7)])];
            format!("{state}{verb} {name} {end}{}", last[usize::from(rich)])
        }
    }
}

const ID: &str = "11111111-1111-4111-8111-";

fn id(no: usize, org: bool) -> String {
    match org {
        true => format!("\n:PROPERTIES:\n:id: {ID}{no:012}\n:END:"),
        false => format!("\nid:: {ID}{no:012}"),
    }
}

pub fn page(r: &mut Rng, blocks: usize, rich: bool, ids: bool, org: bool) -> Page {
    let mut page = Page::new();
    if !rich && r.below(4) == 0 {
        page.0[0].text = ["title:: Tasks", "#+TITLE: Tasks"][usize::from(org)].into();
    }
    for no in 1..=blocks {
        let mut up = page.0.len() - 1;
        for _ in 0..r.below(4) {
            up = page.0[up].up;
        }
        let mut text = line(r, rich);
        if ids && r.below(4) == 0 {
            text += &id(no, org);
        }
        page.add(up, 999, no, &text);
    }
    page
}

/// The first line of a text, and the rest.
fn first(text: &str) -> (&str, &str) {
    text.split_at(text.find('\n').unwrap_or(text.len()))
}

fn other_word(r: &mut Rng, text: &str) -> String {
    let (line, rest) = first(text);
    let mut words: Vec<&str> = line.split(' ').collect();
    let new = ["soon", "Max", "now", "really"][r.below(4)];
    if words.len() < 3 || r.below(2) == 0 {
        words.push(new);
    } else {
        let at = words.len() - 1 - r.below(2);
        words[at] = new;
    }
    words.join(" ").trim().to_owned() + rest
}

fn tick(text: &str) -> String {
    match (text.strip_prefix("TODO "), text.strip_prefix("DONE ")) {
        (Some(rest), _) => format!("DONE {rest}"),
        (_, Some(rest)) => format!("TODO {rest}"),
        _ => format!("TODO {text}"),
    }
}

fn some(r: &mut Rng, page: &Page, of: impl Fn(&Block) -> bool) -> Option<usize> {
    let mut all = page.order();
    all.remove(0);
    let few: Vec<_> = all.iter().copied().filter(|at| of(&page.0[*at])).collect();
    let all = if few.is_empty() { all } else { few };
    (!all.is_empty()).then(|| all[r.below(all.len())])
}

fn move_one(r: &mut Rng, page: &mut Page, block: usize) {
    let to = match r.below(3) {
        0 => 0,
        _ => some(r, page, |_| true).unwrap(),
    };
    if !page.is_under(to, block) {
        page.cut(block);
        let at = r.below(page.0[to].under.len() + 1);
        page.put(block, to, at);
    }
}

pub const PROGRAM_DOES: &[&str] = &[
    "edits a line",
    "ticks tasks",
    "appends",
    "moves a block",
    "swaps two",
    "deletes",
    "replaces by a similar one",
    "rewrites a section",
    "changes the words of every line",
    "fills a blank, adds one",
    "moves and edits",
    "swaps equal parents",
    "sets a page property",
];

pub fn program(r: &mut Rng, page: &mut Page, what: &str, next: &mut usize, rich: bool) {
    if what == "sets a page property" {
        let text = &mut page.0[0].text;
        if let Some(at) = text.find("Tasks") {
            text.replace_range(at.., "Tasks of Ann");
        }
        return;
    }
    let Some(at) = some(r, page, |_| true) else {
        return;
    };
    *next += 1;
    let is = |block: &Block, text: &str| block.text == text;
    match what {
        "edits a line" => page.0[at].text = other_word(r, &page.0[at].text.clone()),
        "ticks tasks" => {
            for _ in 0..2 {
                let at = some(r, page, |block| block.text.starts_with("TODO ")).unwrap();
                if page.0[at].text.starts_with("TODO ") {
                    page.0[at].text = tick(&page.0[at].text);
                }
            }
        }
        "appends" => {
            let up = [at, page.0[at].up][r.below(2)];
            page.add(up, 999, *next, &line(r, rich));
        }
        "moves a block" => move_one(r, page, at),
        "moves and edits" => {
            move_one(r, page, at);
            page.0[at].text = other_word(r, &page.0[at].text.clone());
        }
        "swaps two" => {
            let under = &mut page.0[page.0[at].up].under.clone();
            let (a, b) = (r.below(under.len()), r.below(under.len()));
            under.swap(a, b);
            let up = page.0[at].up;
            page.0[up].under = under.clone();
        }
        // With all below them.
        "swaps equal parents" => {
            let order = page.order();
            let equal = |a: &usize, b: &usize| {
                page.0[*a].text == page.0[*b].text && page.0[*a].up == page.0[*b].up && a != b
            };
            let twin = |a: &usize| order.iter().skip(1).find(|b| equal(a, b)).map(|b| (*a, *b));
            let twins: Vec<_> = order.iter().skip(1).filter_map(twin).collect();
            if !twins.is_empty() {
                let (a, b) = twins[r.below(twins.len())];
                let (up, a, b) = (page.0[a].up, page.at(a), page.at(b));
                page.0[up].under.swap(a, b);
            }
        }
        "deletes" => page.cut(at),
        "replaces by a similar one" => {
            let text = other_word(r, first(&page.0[at].text.clone()).0);
            let (up, place) = (page.0[at].up, page.at(at));
            page.cut(at);
            page.add(up, place, *next, &text);
        }
        "rewrites a section" => {
            page.0[at].under.clear();
            for _ in 0..1 + r.below(3) {
                *next += 1;
                page.add(at, 999, *next, &line(r, rich));
            }
        }
        "changes the words of every line" => {
            for at in page.order().into_iter().skip(1) {
                let (line, rest) = first(&page.0[at].text);
                if !line.is_empty() {
                    page.0[at].text = format!("{line} indeed{rest}");
                }
            }
        }
        "fills a blank, adds one" => {
            let blank = some(r, page, |block| is(block, "")).unwrap();
            if is(&page.0[blank], "") {
                page.0[blank].text = line(r, rich);
                page.add(at, 999, *next, "");
            }
        }
        _ => unreachable!(),
    }
}

pub const USER_DOES: &[&str] = &[
    "types in a line",
    "adds at the end",
    "adds in blanks",
    "ticks",
    "indents",
    "deletes",
    "moves",
    "splits",
    "merges",
    "adds a child",
    "fills a blank",
    "types a page property",
];

pub fn user(r: &mut Rng, page: &mut Page, what: &str, next: &mut usize) {
    let (org, new) = (page.0[0].text.starts_with('#'), *next + 1);
    if what == "types a page property" {
        if !page.0[0].text.is_empty() {
            page.0[0].text +=
                [&format!(" mine{new}"), "\nkind:: mine"][r.below(2) * usize::from(!org)];
            *next = new;
        }
        return;
    }
    if what == "adds at the end" {
        *next = new;
        page.add(0, 999, new, &format!("mine{new}"));
        return;
    }
    let blank = |block: &Block| block.text.is_empty();
    let at = match what {
        "adds in blanks" | "fills a blank" => some(r, page, blank),
        "ticks" => some(r, page, |block| block.text.starts_with("TODO ")),
        _ => some(r, page, |_| true),
    };
    let Some(at) = at else { return };
    *next = new;
    let (up, place) = (page.0[at].up, page.at(at));
    let before = place.checked_sub(1).map(|place| page.0[up].under[place]);
    let (line, rest) = first(&page.0[at].text);
    let (line, rest) = (line.to_owned(), rest.to_owned());
    match what {
        "types in a line" => {
            page.0[at].text = format!("{line} typed{new}").trim().to_owned() + &rest;
        }
        "fills a blank" => page.0[at].text = format!("{line}ring{new}") + &rest,
        "adds in blanks" => drop(page.add(up, place + 1, new, &format!("mine{new}"))),
        "adds a child" => drop(page.add(at, 0, new, &format!("mine{new}"))),
        "ticks" => page.0[at].text = tick(&page.0[at].text),
        "indents" => {
            if let Some(to) = before {
                page.cut(at);
                page.put(at, to, 999);
            }
        }
        "deletes" => page.cut(at),
        "moves" => move_one(r, page, at),
        "splits" => {
            if let (Some(space), "") = (line.rfind(' '), &*rest) {
                page.0[at].text = line[..space].into();
                page.add(up, place + 1, new, &line[space + 1..]);
            }
        }
        "merges" => {
            let plain = |at: usize| !page.0[at].text.contains('\n');
            if let Some(to) = before.filter(|to| plain(*to) && plain(at) && !line.is_empty()) {
                if page.0[at].under.is_empty() {
                    page.0[to].text = format!("{} {line}", page.0[to].text);
                    page.cut(at);
                }
            }
        }
        _ => unreachable!(),
    }
}

/// The blocks the user changed, moved, added or removed, and those over them.
struct Did {
    touched: HashSet<usize>,
    near: HashSet<usize>,
}

fn did(was: &Page, mine: &Page) -> Did {
    let numbers = |page: &Page| {
        page.order()
            .into_iter()
            .map(|at| page.0[at].no)
            .collect::<Vec<_>>()
    };
    let order = |page: &Page, no: usize, other: &Page| {
        let up = page.0[page.find(no).unwrap()].up;
        let under = page.0[up].under.iter().map(|at| page.0[*at].no);
        let before = under.take_while(|other| *other != no);
        let stays = |no: &usize| other.over(*no) == Some(page.0[up].no);
        before.filter(stays).collect::<HashSet<_>>()
    };
    let mut touched: HashSet<usize> = numbers(mine).into_iter().filter(|no| *no >= USER).collect();
    for no in numbers(was) {
        let (text, over) = (mine.text_of(no), mine.over(no));
        let moved = over != was.over(no);
        if text != was.text_of(no) || moved {
            touched.insert(no);
        }
    }
    let over = touched
        .iter()
        .flat_map(|no| [was.over(*no), mine.over(*no)]);
    let mut near: HashSet<_> = over.flatten().chain(touched.iter().copied()).collect();
    // Of two that changed places under one, either may be the one that moved.
    let stays = |no: &usize| *no > 0 && mine.find(*no).is_some();
    let other = |no: &usize| order(was, *no, mine) != order(mine, *no, was);
    let moved = numbers(was).into_iter().filter(stays).filter(other);
    near.extend(moved.flat_map(|no| [Some(no), was.over(no)]).flatten());
    Did { touched, near }
}

type Paths = Vec<String>;

/// A page made of `texts`, each under another: every block as its text after
/// those it stands under.
fn paths(
    blocks: &BTreeMap<usize, (usize, String)>,
) -> Result<HashMap<usize, String>, &'static str> {
    let mut out = HashMap::new();
    for no in blocks.keys() {
        let (mut path, mut at) = (vec![], *no);
        while at != 0 {
            let (over, text) = blocks.get(&at).ok_or("under one that is gone")?;
            path.push(plain(text));
            if path.len() > 60 {
                return Err("under itself");
            }
            at = *over;
        }
        path.reverse();
        out.insert(*no, path.join(" / "));
    }
    Ok(out)
}

fn plain(text: &str) -> String {
    text.lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
}

/// The page both sides make when it is known which block is which; `Err` when
/// that has no answer.
fn truth(
    was: &Page,
    mine: &Page,
    file: &Page,
    org: bool,
) -> Result<HashMap<usize, String>, &'static str> {
    let mut out = BTreeMap::new();
    for at in file.order() {
        let block = &file.0[at];
        out.insert(block.no, (file.0[block.up].no, block.text.clone()));
    }
    let did = did(was, mine);
    for no in &did.touched {
        let Some(own) = mine.find(*no) else {
            // Removed, with all that was below it and was not taken out first.
            let over = was.over(*no).unwrap();
            if mine.find(over).is_none() {
                continue;
            }
            if was
                .whole(*no)
                .iter()
                .all(|(no, ..)| file.find(*no).is_none())
            {
                continue;
            }
            if file.whole(*no) != was.whole(*no) {
                return Err("removed, and changed there");
            }
            for (no, ..) in file.whole(*no) {
                if mine.find(no).is_none() {
                    out.remove(&no);
                }
            }
            continue;
        };
        let (own, over) = (&mine.0[own], mine.over(*no).unwrap());
        // One block that both have since: as one, or it is asked about.
        let both = |at: &usize| file.0[*at].text.contains(id(BOTH, org).trim_start());
        let both = file.order().into_iter().find(both);
        let both = both.filter(|at| *no == BOTH || file.0[*at].no != *no);
        if let Some(at) = both.filter(|_| own.text.contains(id(BOTH, org).trim_start())) {
            let there = &file.0[at];
            if *no != BOTH || (&there.text, file.0[there.up].no) != (&own.text, over) {
                return Err("added by both");
            }
            continue;
        }
        if *no >= USER {
            out.insert(*no, (over, own.text.clone()));
            continue;
        }
        let Some(there) = file.text_of(*no) else {
            return Err("changed, and gone there");
        };
        let old = was.text_of(*no).unwrap();
        if own.text != old {
            let mut text = String::new();
            for piece in join_text(old, &own.text, there, org) {
                match piece {
                    Piece::Settled(piece) => text += &piece,
                    Piece::Disputed { .. } => return Err("changed by both"),
                }
            }
            out.get_mut(no).unwrap().1 = text;
        }
        if over != was.over(*no).unwrap() && file.over(*no) != Some(over) {
            if file.over(*no) != was.over(*no) {
                return Err("moved by both");
            }
            out.get_mut(no).unwrap().0 = over;
        }
    }
    paths(&out)
}

/// What the file cannot tell, by "Assumed": the block meant is not there and
/// another one says what it said, or half of it.
fn cannot_tell<'a>(
    was: &Page,
    file: &Page,
    all: impl IntoIterator<Item = &'a usize>,
) -> Option<&'static str> {
    let words = |text: &str| -> Vec<String> {
        let words = first(text).0.split(' ').map(str::to_owned);
        words
            .filter(|word| !["", "TODO", "DONE"].contains(&&**word))
            .collect()
    };
    let half = |a: &str, b: &str| {
        let (a, mut b) = (words(a), words(b));
        let longer = a.len().max(b.len());
        let same = |word: &&String| {
            b.iter()
                .position(|other| other == *word)
                .map(|at| b.remove(at))
                .is_some()
        };
        let shared = a.iter().filter(same).count();
        longer > 0 && 2 * shared >= longer
    };
    let read = |page: &Page, no: usize| -> (Vec<(usize, String)>, Vec<String>) {
        let below = page.whole(no).iter().map(|row| row.1.to_owned()).collect();
        let (mut above, mut at) = (vec![], page.find(no).unwrap());
        while at != 0 {
            at = page.0[at].up;
            above.push((page.0[at].no, page.0[at].text.clone()));
        }
        (above, below)
    };
    // The blocks above are the same ones, or read the same.
    let stands = |page: &Page, other: usize, no: usize| {
        let ((above, below), (old, under)) = (read(page, other), read(was, no));
        let same =
            |((at, text), (no, old)): (&(usize, String), &(usize, String))| at == no || text == old;
        below == under && above.len() == old.len() && above.iter().zip(&old).all(same)
    };
    for no in all.into_iter().filter(|no| (1..USER).contains(*no)) {
        let twin = |other: &usize| other != no && *other != 0 && stands(was, *other, *no);
        if was
            .0
            .iter()
            .any(|block| was.find(block.no).is_some() && twin(&block.no))
        {
            return Some("equal blocks that read the same");
        }
        // The program took it apart and made it of others: the file reads as before.
        let mut order = file.order().into_iter().skip(1);
        if order.any(|at| file.0[at].no != *no && stands(file, file.0[at].no, *no)) {
            return Some("equal blocks that read the same");
        }
        let old = was.text_of(*no).unwrap();
        let there = file.text_of(*no);
        let others = || {
            file.order()
                .into_iter()
                .skip(1)
                .filter(|at| file.0[*at].no != *no)
        };
        // It says so since this write.
        let new = |at: &usize| was.text_of(file.0[*at].no) != Some(&file.0[*at].text);
        let other = |text: &str| others().filter(new).any(|at| file.0[at].text == text);
        if there != Some(old) && !old.is_empty() && other(old) {
            return Some("the same text made anew elsewhere");
        }
        // Two that each have an `id::` are never one.
        let id = |text: &str| text.to_lowercase().contains("id:");
        let like = |text: &str| half(old, text) && !(id(old) && id(text));
        // A blank is only told by where it stands.
        let blank = |at: usize| {
            let block = &file.0[at];
            block.text.is_empty() && Some(file.0[block.up].no) == was.over(*no)
        };
        if old.is_empty() && others().any(blank) {
            return Some("another blank under the same block");
        }
        if there != Some(old) && others().filter(new).any(|at| like(&file.0[at].text)) {
            return Some("a similar one in its place");
        }
    }
    None
}

pub struct Case {
    pub org: bool,
    pub was: Page,
    pub mine: Page,
    pub file: Page,
}

/// What is typed on, what is there, and what is asked about.
struct Sides {
    was: (String, Document),
    mine: (String, Document),
    asked: Vec<BlockId>,
    new: usize,
}

pub enum Outcome {
    /// Whether an answer is due that nobody can give for the user.
    Asks(bool),
    Right,
    Exempt(&'static str),
}

impl Case {
    fn shown(&self, joined: &Joined) -> String {
        let [was, mine, file] =
            [&self.was, &self.mine, &self.file].map(|page| write(&page.doc(self.org)));
        let left = joined.asks.as_ref().map_or("nothing\n", |asks| &asks.text);
        format!(
            "before\n{was}mine\n{mine}file\n{file}joined\n{}asks from\n{left}",
            joined.text
        )
    }

    fn sides(&self) -> Sides {
        let [was, mine] = [&self.was, &self.mine].map(|page| page.doc(self.org));
        Sides {
            was: (write(&was), was),
            mine: (write(&mine), mine),
            asked: vec![],
            new: 90_000_000,
        }
    }

    fn join(&self, sides: &mut Sides) -> Joined {
        let format = [Format::Md, Format::Org][usize::from(self.org)];
        let theirs = write(&self.file.doc(self.org));
        let keyed = |(text, page): &'_ (String, Document)| (text.clone(), page.clone());
        let [was, mine] = [&sides.was, &sides.mine].map(keyed);
        let [was, mine] = [&was, &mine].map(|(text, page)| Keyed {
            text,
            page: Some(page),
        });
        let theirs = Keyed {
            text: &theirs,
            page: None,
        };
        let new = &mut sides.new;
        let mut new_key = || {
            *new += 1;
            key(*new)
        };
        join_files(format, was, mine, theirs, was, &sides.asked, &mut new_key)
    }

    /// Whether the texts read as the pages they are of.
    pub fn reads_back(&self) -> bool {
        [&self.was, &self.mine, &self.file].into_iter().all(|page| {
            let doc = page.doc(self.org);
            let back = read(&write(&doc), self.org);
            back.pre_block.as_deref().unwrap_or_default().trim_end() == page.0[0].text.trim_end()
                && rows(&back) == rows(&doc)
        })
    }

    pub fn check(&self) -> Result<Outcome, String> {
        let joined = self.join(&mut self.sides());
        let fail = |why: &str| format!("{why}\n{}", self.shown(&joined));
        let back = read(&joined.text, self.org);
        let same = |a: &Document, b: &Document| {
            let plain = |page: &Document| {
                rows(page)
                    .into_iter()
                    .map(|(depth, text)| (depth, plain(&text)))
                    .collect::<Vec<_>>()
            };
            plain(a) == plain(b)
        };
        if !same(&back, &joined.page) {
            return Err(fail("its page is not its text"));
        }
        let keyed = keyed(&joined.page).ok_or_else(|| fail("a key stands twice"))?;
        if one_id_twice(&joined) {
            return Err(fail("an id stands on two blocks"));
        }
        let did = did(&self.was, &self.mine);
        let truth = truth(&self.was, &self.mine, &self.file, self.org);
        if joined.asks.is_some() {
            return self
                .answers(&joined, &keyed, &did)
                .map(|()| Outcome::Asks(truth.is_err()))
                .map_err(|why| fail(&why));
        }
        let right = truth
            .as_ref()
            .map_err(|why| (*why).to_owned())
            .and_then(|want| {
                let sorted = |paths: &HashMap<usize, String>| -> Paths {
                    let mut all: Vec<_> = paths
                        .iter()
                        .filter(|(no, _)| **no > 0)
                        .map(|(_, path)| path.clone())
                        .collect();
                    all.sort();
                    all
                };
                if sorted(want) != sorted(&keyed) {
                    return Err("another page than both made".to_owned());
                }
                let head = joined.page.pre_block.as_deref().unwrap_or_default();
                let [was, mine, file] =
                    [&self.was, &self.mine, &self.file].map(|page| &*page.0[0].text);
                if (mine == was && plain(head) != plain(file))
                    || (file == was && plain(head) != plain(mine))
                {
                    return Err("another text before the first bullet".into());
                }
                let astray = |no: &&usize| {
                    **no > 0 && want.contains_key(no) && keyed.get(no) != want.get(no)
                };
                match did.touched.iter().find(astray) {
                    Some(no) => Err(format!("the key of {no} went elsewhere")),
                    None => Ok(()),
                }
            });
        // Both made the same page.
        let right = right.or_else(|why| match joined.text == write(&self.mine.doc(self.org)) {
            true if rows(&joined.page) == rows(&self.file.doc(self.org)) => Ok(()),
            _ => Err(why),
        });
        match (right, cannot_tell(&self.was, &self.file, &did.near)) {
            (Ok(()), _) => Ok(Outcome::Right),
            (Err(_), Some(why)) => Ok(Outcome::Exempt(why)),
            (Err(why), _) if why == "removed, and changed there" && self.child_of_none() => Ok(
                Outcome::Exempt("a child for a page whose every block the user replaced"),
            ),
            (Err(why), None) => Err(fail(&why)),
        }
    }

    /// The user replaced every block, and the program only added some.
    fn child_of_none(&self) -> bool {
        let mut old = self.was.order().into_iter().skip(1);
        old.all(|at| {
            let line = &self.was.0[at];
            self.mine.find(line.no).is_none() && self.file.text_of(line.no) == Some(&line.text)
        })
    }

    /// No number stands twice, on the page and on the one it asks from, and none
    /// is missing that a side has. A block of the program's own is known by its
    /// text, where that stands once.
    fn answers(
        &self,
        joined: &Joined,
        page: &HashMap<usize, String>,
        did: &Did,
    ) -> Result<(), String> {
        let asks = joined.asks.as_ref().unwrap();
        keyed(&asks.page).ok_or("a key stands twice in what it asks from")?;
        let (was, mine, file) = (&self.was, &self.mine, &self.file);
        for at in mine.order().into_iter().skip(1) {
            let no = mine.0[at].no;
            if !page.contains_key(&no) && did.touched.contains(&no) {
                return Err(format!("{no} is lost on the page"));
            }
        }
        // What the program did to a block the user left alone is there, or is undone.
        let shown: HashSet<_> = rows(&joined.page).iter().map(|row| plain(&row.1)).collect();
        for at in mine.order().into_iter().skip(1) {
            let no = mine.0[at].no;
            let one = [was, mine, file].map(|page| page.text_of(no).map(plain));
            let gone = !one.iter().flatten().any(|text| shown.contains(text));
            let theirs = one[2].is_some() && !did.touched.contains(&no);
            let taken = || cannot_tell(was, file, did.near.iter().chain([&no]));
            if theirs && gone && taken().is_none() {
                return Err(format!("{no} is on neither side of what it asks"));
            }
        }
        for at in file.order().into_iter().skip(1) {
            let (no, text) = (file.0[at].no, &*file.0[at].text);
            let once = |text: &str| {
                let all = [was, mine, file].map(|page| page.times(text));
                !text.is_empty() && all.into_iter().max() == Some(1)
            };
            let same = was.text_of(no).is_none_or(|old| old == text);
            let one = [was, mine]
                .iter()
                .all(|page| page.text_of(no).is_none_or(|other| other == text));
            let twin = [was, mine].iter().any(|page| {
                page.order()
                    .into_iter()
                    .any(|at| page.0[at].text == text && page.0[at].no != no)
            });
            if !once(text) || !same || !one || twin {
                continue;
            }
            let times = |page: &Document| {
                rows(page)
                    .iter()
                    .filter(|(_, other)| plain(other) == plain(text))
                    .count()
            };
            if times(&joined.page) > 1 || times(&asks.page) > 1 {
                return Err(format!("{no} stands twice"));
            }
            if was.find(no).is_some() && times(&asks.page) == 0 {
                return Err(format!("{no} is missing in what it asks from"));
            }
            let own = was.find(no).is_some() && mine.find(no).is_none();
            if !own && no < PROGRAM && no != BOTH && times(&joined.page) == 0 {
                return Err(format!("{no} is missing on the page"));
            }
        }
        Ok(())
    }
}

/// Whether two blocks have one `id::`, on the page or in what it asks from.
fn one_id_twice(joined: &Joined) -> bool {
    let from = joined.asks.as_ref().map(|asks| &asks.text);
    let mut all = from.into_iter().chain([&joined.text]);
    all.any(|text| {
        let ids: Vec<_> = text.lines().filter(|line| line.contains(ID)).collect();
        ids.iter().map(|id| id.trim()).collect::<HashSet<_>>().len() < ids.len()
    })
}

/// Both add one block: as it is, or one changed it, or put it elsewhere, or into
/// a block that was there.
fn add_both(r: &mut Rng, pages: [&mut Page; 2], org: bool) {
    let up = pages[0].0[some(r, pages[0], |_| true).unwrap_or(0)].no;
    let (text, place) = (line(r, false), r.below(3));
    for (page, below) in pages.into_iter().zip([USER + 800, PROGRAM + 800]) {
        let text = match r.below(3) {
            0 => other_word(r, &text),
            _ => text.clone(),
        };
        let up = page.find(up).filter(|_| r.below(4) > 0).unwrap_or(0);
        let text = text + &id(BOTH, org);
        let plain = |block: &Block| block.no < USER && !block.text.contains(ID);
        let over = some(r, page, plain).filter(|at| plain(&page.0[*at]) && r.below(6) == 0);
        let new = match over {
            Some(at) => {
                page.0[at].text = text;
                at
            }
            None => page.add(up, place, BOTH, &text),
        };
        if r.below(4) == 0 {
            page.add(new, 0, below, &format!("new{below}"));
        }
    }
}

fn page_keys(page: &Document) -> Vec<usize> {
    fn walk(blocks: &[DocBlock], out: &mut Vec<usize>) {
        for block in blocks {
            out.push(number(&block.uuid));
            walk(&block.children, out);
        }
    }
    let mut out = vec![];
    walk(&page.roots, &mut out);
    out
}

/// Each block by its key, as its text after those it stands under.
fn keyed(page: &Document) -> Option<HashMap<usize, String>> {
    let (keys, rows) = (page_keys(page), rows(page));
    let (mut open, mut out) = (Vec::<String>::new(), HashMap::new());
    for (key, (depth, text)) in keys.into_iter().zip(rows) {
        open.truncate(depth - 1);
        open.push(plain(&text));
        if out.insert(key, open.join(" / ")).is_some() {
            return None;
        }
    }
    Some(out)
}

pub fn made(seed: u64) -> Case {
    let mut r = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let org = seed % 5 == 0;
    let blocks = 2 + r.below(8);
    let mut was = page(&mut r, blocks, false, seed % 2 == 0, org);
    let equal = match seed % 3 {
        1 => make_equal(&mut r, &mut was),
        _ => vec![],
    };
    let (mut mine, mut file) = (was.clone(), was.clone());
    let (mut a, mut b) = (USER, PROGRAM);
    for _ in 0..1 + r.below(2) {
        let what = *r.one(USER_DOES);
        user(&mut r, &mut mine, what, &mut a);
    }
    for _ in 0..1 + r.below(3) {
        let what = *r.one(PROGRAM_DOES);
        program(&mut r, &mut file, what, &mut b, false);
    }
    if !equal.is_empty() {
        let what = r.below(3);
        for (page, times) in [(&mut mine, 1), (&mut file, 1 + r.below(2))] {
            for one in (0..times).map(|_| *r.one(&equal)).collect::<Vec<_>>() {
                let text = &mut page.0[one].text;
                *text = match what {
                    0 => tick(text),
                    1 => format!("{text} soon").trim().to_owned(),
                    _ => String::new(),
                };
            }
        }
        let one = *r.one(&equal);
        if file.find(one).is_some() && r.below(2) == 0 {
            move_one(&mut r, &mut file, one);
        }
    }
    if seed % 7 == 3 {
        add_both(&mut r, [&mut mine, &mut file], org);
    }
    Case {
        org,
        was,
        mine,
        file,
    }
}

/// Some blocks that say the same, most of them next to each other and with a
/// block of their own below: each side then changes some of them, and both in
/// the same way.
fn make_equal(r: &mut Rng, page: &mut Page) -> Vec<usize> {
    let text = ["TODO buy", "note", "TODO call Ann today", ""][r.below(4)];
    let up = r.below(page.0.len());
    let mut equal = vec![1 + r.below(page.0.len() - 1)];
    page.0[equal[0]].text = text.into();
    for _ in 0..1 + r.below(2) {
        let one = page.add(up, r.below(4), page.0.len(), text);
        if r.below(3) > 0 {
            page.add(one, 0, page.0.len(), &line(r, false));
        }
        equal.push(one);
    }
    equal
}

/// `- [number] text` a line; a line without a number goes on with the block above.
fn numbered(text: &str) -> Page {
    let (mut page, mut open) = (Page::new(), vec![0]);
    for line in text.lines() {
        let depth = line.len() - line.trim_start_matches('\t').len();
        match line.trim_start_matches('\t').split_once('|') {
            Some((no, text)) => {
                open.truncate(depth + 1);
                let at = page.add(open[depth], usize::MAX, no.parse().unwrap(), text);
                open.push(at);
            }
            None => {
                let raw = &mut page.0[*open.last().unwrap()].text;
                raw.push_str(if raw.is_empty() { "" } else { "\n" });
                raw.push_str(line);
            }
        }
    }
    page
}

/// Three tasks that went to the wrong one without a question, and more where a
/// join by words does or could.
fn named() -> Vec<(&'static str, Case)> {
    const ANN: &str = "1|call Ann about the lease\nid:: 11111111-1111-4111-8111-111111111111";
    const BOB: &str = "2|call Bob about the lease\nid:: 22222222-2222-4222-8222-222222222222";
    let [ann, bob] = [ANN, BOB].map(|text| text.replace("lease", "lease today"));
    let done = ANN.replace("|", "|DONE ");
    let cases = [
        (
            "one of two calls removed, and ticked there",
            "1|TODO call\n\t2|Ann\n3|TODO call\n\t4|Bob",
            "3|TODO call\n\t4|Bob",
            "1|DONE call\n\t2|Ann\n3|TODO call\n\t4|Bob",
        ),
        (
            "one of two shops removed, and ticked there",
            "1|TODO buy\n\t2|milk\n3|TODO buy\n\t4|bread",
            "3|TODO buy\n\t4|bread",
            "1|DONE buy\n\t2|milk\n3|TODO buy\n\t4|bread",
        ),
        (
            "a child for Ann, and the two change places",
            &format!("{ANN}\n{BOB}"),
            &format!("{ANN}\n\t1001|ask about her deposit\n{BOB}"),
            &format!("{bob}\n{ann}"),
        ),
        (
            "a blank filled by both, and another one added",
            "1|Ann\n\t2|\n3|Bob",
            "1|Ann\n\t2|ring her\n3|Bob",
            "1|Ann\n\t2|met on Monday\n3|Bob\n\t2001|",
        ),
        (
            "equal parents change places",
            "9|Shops\n1|TODO buy\n\t2|milk\n3|TODO buy\n\t4|bread",
            "9|Shops\n1|DONE buy\n\t2|milk\n3|TODO buy\n\t4|bread",
            "9|Shops\n3|TODO buy\n\t4|bread\n1|TODO buy\n\t2|milk",
        ),
        (
            "another id in its place",
            ANN,
            &done,
            &BOB.replace("2|", "2001|"),
        ),
        (
            "its text went to another block",
            "1|TODO buy\n\t2|milk\n3|TODO get\n\t4|bread",
            "1|DONE buy\n\t2|milk\n3|TODO get\n\t4|bread",
            "3|TODO buy\n\t4|bread",
        ),
        (
            "a block moved out of the place in question",
            "1|Plan\n\t2|call Ann today\n\t3|pay the rent\n4|Later",
            "1|Plan\n\t2|call Eve today\n\t3|pay the rent\n4|Later",
            "1|Plan\n\t2|call Bob today\n4|Later\n\t3|pay the rent",
        ),
        (
            "a block moved into the place in question",
            "1|Plan\n\t2|call Ann today\n4|Later\n\t3|pay the rent",
            "1|Plan\n\t2|call Eve today\n4|Later\n\t3|pay the rent",
            "1|Plan\n\t2|call Bob today\n\t3|pay the rent\n4|Later",
        ),
        (
            "a parent both changed, and a block added below",
            "1|Plan for May\n\t2|one",
            "1|Plan for June\n\t2|one",
            "1|Plan for July\n\t2|one\n\t2001|result",
        ),
        (
            "two lines made one, and the second changed",
            "8|Top\n1|call Ann\n2|about rent\n9|End",
            "8|Top\n1|call Ann about rent\n9|End",
            "8|Top\n1|call Ann\n2|about rent today\n9|End",
        ),
        (
            "a line split, and its second half changed",
            "8|Top\n1|call Ann about rent\n9|End",
            "8|Top\n1|call Ann\n1001|about rent\n9|End",
            "8|Top\n1|call Ann about lease\n9|End",
        ),
        (
            "one of three equal tasks ticked, and others there",
            "1|TODO buy\n2|note\n3|TODO buy\n\t4|\n5|fix Joe\n6|note\n7|TODO buy\n\t8|send Kim",
            "1|DONE buy\n2|note\n3|TODO buy\n\t4|\n5|fix Joe\n6|note\n7|TODO buy\n\t8|send Kim",
            "1|TODO buy\n2|note\n6|note\n3|DONE buy\n5|fix Joe\n7|DONE buy\n\t8|send Kim\n\t\t4|",
        ),
        (
            "a block emptied, and a blank one added below it there",
            "8|Top\n1|call Ann\n9|End",
            "8|Top\n1|\n9|End",
            "8|Top\n1|call Ann about the lease today\n2001|\n9|End",
        ),
        (
            "properties of the page changed by both",
            "status:: open\n1|Plan",
            "status:: closed\n1|Plan",
            "status:: waiting\n1|Plan",
        ),
    ];
    let case = |(name, was, mine, file): (_, &str, &str, &str)| {
        let [was, mine, file] = [was, mine, file].map(numbered);
        (
            name,
            Case {
                org: false,
                was,
                mine,
                file,
            },
        )
    };
    cases.into_iter().map(case).collect()
}

#[test]
fn a_change_goes_to_the_block_that_was_meant() {
    for (name, case) in named() {
        assert!(case.reads_back(), "{name}");
        match case.check() {
            // "Assumed", the third row.
            Ok(Outcome::Exempt(why)) => assert_eq!(name, "its text went to another block", "{why}"),
            Err(shown) => panic!("{name}: {shown}"),
            Ok(_) => println!("{name}: {}", case.shown(&case.join(&mut case.sides()))),
        }
    }
}

/// A block said once, in which both sides wrote the same other text.
#[test]
fn the_same_words_from_both_are_no_question() {
    let own = "8|Top\n1|ring the bank\n9|End";
    let [was, mine, file] =
        ["8|Top\n1|Ann\n9|End", own, &format!("{own}\n2001|more")].map(numbered);
    let case = Case {
        org: false,
        was,
        mine,
        file,
    };
    assert!(matches!(case.check(), Ok(Outcome::Right)));
}

#[test]
fn a_change_stands_in_its_own_block_or_asks() {
    let cases = std::env::var("TINE_JOIN_CASES").map_or(6_000, |n| n.parse().unwrap());
    let from = std::env::var("TINE_JOIN_FROM").map_or(1, |n| n.parse().unwrap());
    let mut counts = BTreeMap::<&str, usize>::new();
    let mut kinds = BTreeMap::<String, (usize, String)>::new();
    for seed in from..from + cases {
        let case = made(seed);
        let what = match case.reads_back() {
            false => "no page of a file",
            true => match case.check() {
                Ok(Outcome::Asks(true)) => "asks, and must",
                Ok(Outcome::Asks(false)) => "asks",
                Ok(Outcome::Right) => "right",
                Ok(Outcome::Exempt(why)) => why,
                Err(shown) => {
                    let kind = shown.lines().next().unwrap();
                    let kind = kind.replace(|c: char| c.is_ascii_digit(), "");
                    let kind = kinds.entry(kind).or_default();
                    kind.0 += 1;
                    if kind.1.is_empty() || shown.len() < kind.1.len() {
                        kind.1 = format!("seed {seed}: {shown}");
                    }
                    "wrong"
                }
            },
        };
        *counts.entry(what).or_default() += 1;
    }
    println!("{cases} page pairs: {counts:?}");
    for (kind, (times, shown)) in &kinds {
        println!("==== {times} times {kind}\n{shown}");
    }
    assert!(kinds.is_empty());
}

/// The page asks, and the program writes again, once or more: what is in
/// question stays so until the file has there what one of the two had, and no
/// change lands in another block meanwhile.
#[test]
fn a_question_outlives_what_a_program_writes_next() {
    let cases = std::env::var("TINE_JOIN_CASES").map_or(4_000, |n| n.parse().unwrap());
    let from = std::env::var("TINE_JOIN_FROM").map_or(1, |n| n.parse().unwrap());
    let (mut asked, mut settled, mut exempt) = (0, 0, 0);
    for seed in from..from + cases {
        let mut case = made(seed);
        if !case.reads_back() {
            continue;
        }
        let mut r = Rng(seed.wrapping_mul(0x2545_f491_4f6c_dd1d) | 1);
        let (mut sides, mut next) = (case.sides(), PROGRAM + 500);
        // The file had them as the user wrote them: what a program does to
        // them later is its own.
        let mut agreed = HashSet::new();
        for again in 0..3 {
            // The file is the page on the screen: nothing is left to choose.
            if again > 0 && sides.mine.0 == write(&case.file.doc(case.org)) {
                settled += 1;
                assert!(case.join(&mut sides).asks.is_none(), "seed {seed}");
                break;
            }
            let joined = case.join(&mut sides);
            let Some(asks) = joined.asks else {
                if again == 0 {
                    break;
                }
                settled += 1;
                let did = did(&case.was, &case.mine);
                let there = |page: &Page| page.0[0].text == case.file.0[0].text;
                // The answer is in the file, or it was never in question.
                let answered = did.touched.iter().all(|no| {
                    let same = |page: &Page| page.text_of(*no) == case.file.text_of(*no);
                    same(&case.was) || same(&case.mine)
                });
                let right = truth(&case.was, &case.mine, &case.file, case.org).is_ok_and(|want| {
                    let got = keyed(&joined.page).unwrap();
                    did.touched
                        .iter()
                        .all(|no| *no == 0 || got.get(no) == want.get(no))
                });
                if !right && !(answered && (there(&case.was) || there(&case.mine))) {
                    assert!(
                        cannot_tell(&case.was, &case.file, &did.near).is_some(),
                        "seed {seed}: it answered itself\n{}",
                        case.shown(&case.join(&mut case.sides()))
                    );
                    exempt += 1;
                }
                break;
            };
            asked += u32::from(again == 0);
            keyed(&asks.page).expect("a key stands twice");
            // The page is what the window has now, and what it was typed on is
            // the page as it was, but for what the program did.
            let mine = keyed(&joined.page).expect("a key stands twice");
            (sides.was, sides.asked) = ((asks.text, asks.page), asks.blocks);
            sides.mine = (joined.text, joined.page);
            let did = did(&case.was, &case.mine);
            let both = |no: &usize| {
                let text = case.mine.text_of(*no);
                // A block with an `id::` is that one, whatever its number.
                let there = |text| *no == BOTH && case.file.times(text) > 0;
                *no == 0
                    || text.is_some() && text == case.file.text_of(*no)
                    || text.is_some_and(there)
            };
            agreed.extend(did.touched.iter().copied().filter(both));
            for no in did.touched.iter().filter(|no| !agreed.contains(*no)) {
                let there = case.mine.find(*no).is_some();
                assert!(
                    mine.contains_key(no) == there,
                    "seed {seed}: {no} on the page after {again} more\n{}now\n{}asks from\n{}",
                    case.shown(&case.join(&mut case.sides())),
                    sides.mine.0,
                    sides.was.0
                );
            }
            let what = *r.one(PROGRAM_DOES);
            program(&mut r, &mut case.file, what, &mut next, false);
            if !case.reads_back() {
                break;
            }
        }
    }
    println!("{asked} questions, {settled} ended by another write, {exempt} exempt");
}

/// After a crash nobody has the keys: a new block of the user's that was saved
/// just before, and that a program changed, asks. Whatever programs write next,
/// it does not come to stand there twice without a question.
#[test]
fn a_question_about_a_block_from_before_a_crash_lasts() {
    let cases = std::env::var("TINE_JOIN_CASES").map_or(4_000, |n| n.parse().unwrap());
    let from = std::env::var("TINE_JOIN_FROM").map_or(1, |n| n.parse().unwrap());
    let (mut asked, mut ended) = (0, 0);
    for seed in from..from + cases {
        let mut case = made(seed);
        let mut r = Rng(seed.wrapping_mul(0x2545_f491_4f6c_dd1d) | 1);
        let (mut a, mut next) = (USER + 100, PROGRAM + 500);
        for what in ["adds at the end", "adds a child"] {
            user(&mut r, &mut case.mine, what, &mut a);
        }
        case.file = case.mine.clone();
        let format = [Format::Md, Format::Org][usize::from(case.org)];
        let was = write(&case.was.doc(case.org));
        let mut sides = [(was, None), (write(&case.mine.doc(case.org)), None)];
        let (mut asks, mut keys, mut shown) = (vec![], 90_000_000, String::new());
        for again in 0..4 {
            for _ in 0..1 + r.below(2) {
                let what = *r.one(PROGRAM_DOES);
                program(&mut r, &mut case.file, what, &mut next, false);
            }
            if !case.reads_back() {
                break;
            }
            let theirs = write(&case.file.doc(case.org));
            let [was, mine] = [0, 1].map(|at: usize| {
                let (text, page): &(String, Option<Document>) = &sides[at];
                let page = page.as_ref();
                Keyed { text, page }
            });
            let mut new_key = || {
                keys += 1;
                key(keys)
            };
            let file = Keyed {
                text: &theirs,
                page: None,
            };
            let joined = join_files(format, was, mine, file, was, &asks, &mut new_key);
            shown += &format!("file\n{theirs}joined\n{}", joined.text);
            let twice = (USER..=a).find(|no| joined.text.matches(&format!("mine{no}")).count() > 1);
            // One that lost half its words before anything asked is another block.
            if again == 0 && twice.is_some() {
                break;
            }
            let Some(question) = joined.asks else {
                ended += u32::from(again > 0);
                assert!(
                    twice.is_none(),
                    "seed {seed}: {twice:?} stands twice\n{shown}"
                );
                break;
            };
            asked += u32::from(again == 0);
            shown += &format!("asks from\n{}", question.text);
            asks = question.blocks;
            sides = [
                (question.text, Some(question.page)),
                (joined.text, Some(joined.page)),
            ];
        }
    }
    println!("{asked} questions, {ended} ended by another write");
    assert!(asked > cases as u32 / 20);
}

/// One thing each side does to a page of thirty blocks, most of them said once.
fn ordinary(user_does: &str, program_does: &str, seed: u64) -> Case {
    let mut r = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let org = false;
    let was = page(&mut r, 30, true, false, org);
    let (mut mine, mut file) = (was.clone(), was.clone());
    user(&mut r, &mut mine, user_does, &mut USER.clone());
    program(&mut r, &mut file, program_does, &mut PROGRAM.clone(), true);
    Case {
        org,
        was,
        mine,
        file,
    }
}

impl Case {
    /// Whether the program left alone what the user worked in, and no text of
    /// it is blank or stands twice.
    fn left_alone(&self) -> bool {
        let did = did(&self.was, &self.mine);
        did.near.iter().filter(|no| **no < USER).all(|no| {
            let text = self.was.text_of(*no).unwrap();
            let gone = self.mine.find(*no).is_none();
            let same = !gone || self.was.whole(*no) == self.file.whole(*no);
            let told = *no == 0 || !text.is_empty() && self.was.times(text) == 1;
            let there =
                self.file.text_of(*no) == Some(text) && self.file.over(*no) == self.was.over(*no);
            // The text said once is not made anew by the program.
            told && there && same && (*no == 0 || self.file.times(text) == 1)
        })
    }
}

/// The table of what asks: questions of so many cases, and how many of them no
/// join can settle.
#[test]
fn a_program_that_leaves_your_block_alone_asks_nothing() {
    let each = std::env::var("TINE_ORDINARY_CASES").map_or(6, |n| n.parse().unwrap());
    let only = std::env::var("TINE_ORDINARY_PROGRAM").ok();
    let mut alone = 0;
    for (at, does) in PROGRAM_DOES.iter().enumerate().take(12) {
        if only.as_ref().is_some_and(|only| only != does) {
            continue;
        }
        let mut row = String::new();
        for (user_at, user_does) in USER_DOES.iter().enumerate().take(10) {
            let (mut asks, mut must) = (0, 0);
            for seed in 0..each {
                let case = ordinary(
                    user_does,
                    does,
                    7 + seed + 1_000 * (100 * at + user_at) as u64,
                );
                match case.check().unwrap() {
                    Outcome::Asks(needed) => {
                        assert!(
                            !case.left_alone(),
                            "{}",
                            case.shown(&case.join(&mut case.sides()))
                        );
                        (asks, must) = (asks + 1, must + usize::from(needed));
                    }
                    _ => alone += usize::from(case.left_alone()),
                }
            }
            row += &format!(", {user_does} {asks} ({must})");
        }
        println!("| {does}{row}");
    }
    println!("{alone} left alone, none of them asks");
}

/// Both sides replace, or turn round, all of a page of 3,000 blocks. A join
/// that looks at each pair of blocks takes minutes for it.
#[test]
fn a_page_of_three_thousand_blocks_joins_at_once() {
    let page = |text: &dyn Fn(usize) -> String| -> Page {
        let mut page = Page::new();
        for no in 1..=3_000 {
            page.add(0, usize::MAX, no, &text(no));
        }
        page
    };
    let was = page(&|no| format!("task {no} of the page"));
    let [same, mine, other] =
        ["new", "mine", "other"].map(|side| page(&|no| format!("{side}{no} said{no}")));
    let turned = page(&|no| format!("task {} of the page", 3_001 - no));
    let blank = page(&|_| String::new());
    let one = page(&|no| match no {
        1_500 => "task 1500 of the page typed".into(),
        _ => format!("task {no} of the page"),
    });
    for (what, mine, file) in [
        ("both the same", &same, &same),
        ("each another", &mine, &other),
        ("turned round", &one, &turned),
        ("blanks", &blank, &other),
        ("one block", &one, &other),
    ] {
        let case = Case {
            org: false,
            was: was.clone(),
            mine: mine.clone(),
            file: file.clone(),
        };
        let mut sides = case.sides();
        let start = std::time::Instant::now();
        case.join(&mut sides);
        let took = start.elapsed();
        println!("{what}: {took:?}");
        assert!(took.as_secs() < 20, "{what}: {took:?}");
    }
}
