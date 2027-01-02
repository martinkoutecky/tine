use crate::authority::as_file;
use crate::lost::are_back;
use acts::{Compared, Seek, Told, Uses};
use foreign::{Arrived, Seen, Taken, Version, take_in};
use page::{
    Card, Changes, Kind, Look, Quiet, Read, ReadOnly, Written, card_of, changes, in_file, look_of, on_page, read, write,
};
use rules::{Block, BlockId, Change, Edit, Page, Pages, Stamps, apply};
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, LazyLock};
use std::time::Duration;
use store::{FilePath, Found, Held, Number, Sighting, Words};

/// Something slow that is computed beside the queue, on what it was given (T1).
#[derive(Debug)]
pub struct Work(pub(crate) Job);

/// What came of it.
#[derive(Debug)]
pub struct Done(pub(crate) Came);

#[derive(Debug)]
pub(crate) enum Job {
    /// The first reading of a file.
    Read {
        page: Arc<Page>,
        holds: Arc<[u8]>,
        past: Vec<Earlier>,
        now: Duration,
        young: Duration,
        stamps: Stamps,
        /// For what was typed before the start.
        typed: Stamps,
        quiet: Quiet,
    },
    Write {
        pages: Vec<(Arc<Page>, Arc<Look>)>,
        stamps: Stamps,
    },
    TakeIn(Box<TakeIn>),
    /// Where the names are used that this wish asks about.
    Seek {
        asked: u64,
        seek: Seek,
        pages: Pages,
    },
    /// These pages get texts they had before.
    Bring {
        asked: u64,
        pages: Vec<Bring>,
        stamps: Stamps,
        quiet: Quiet,
    },
    /// Whether these words, which went, stand on the page again.
    AreBack {
        asked: u64,
        page: Arc<Page>,
        words: Words,
    },
    /// An old text beside the page as it is.
    Compare(Box<Compare>),
}

#[derive(Debug)]
pub(crate) struct Compare {
    pub(crate) asked: u64,
    pub(crate) then: Arc<str>,
    pub(crate) page: Option<(Arc<Page>, Arc<Look>)>,
    /// The file, in case nothing is written there.
    pub(crate) held: Option<Arc<[u8]>>,
    /// What stood there when it was last told: if that is so still, there is nothing to tell.
    pub(crate) was: Option<Arc<str>>,
}

/// An old text for a page.
#[derive(Debug)]
pub(crate) struct Bring {
    pub(crate) page: Arc<Page>,
    pub(crate) path: FilePath,
    pub(crate) holds: Arc<[u8]>,
}

#[derive(Debug)]
pub(crate) struct Brought {
    /// The page it was made for.
    pub(crate) page: Arc<Page>,
    /// What makes the text of it, and how its file is written. `None`: it could not be written back as it was.
    pub(crate) comes: Option<(Edit, Look)>,
}

#[derive(Debug)]
pub(crate) enum Came {
    Read(Box<FirstRead>),
    Written(Vec<(Arc<Page>, Result<Written, BlockId>)>),
    TakenIn(Box<TakenIn>),
    /// `None`: Tine breaks down over it.
    Sought(u64, Option<(Uses, Pages)>),
    Brought(u64, Vec<(FilePath, Brought)>),
    AreBack(u64, bool),
    /// The text of the page, and the two beside each other. `None`: there is nothing new to tell.
    Compared(u64, Option<(Arc<str>, Vec<Compared>)>),
    /// Tine has broken down over what another program wrote.
    Broke(Sighting),
}

/// A version from the log, of the time before the start.
#[derive(Debug)]
pub(crate) struct Earlier {
    pub(crate) holds: Held,
    pub(crate) ours: bool,
    pub(crate) age: Duration,
    /// The errand that brings it, and whether that is still to be done.
    pub(crate) number: Option<Number>,
    pub(crate) is_owed: bool,
}

#[derive(Debug)]
pub(crate) struct FirstRead {
    pub(crate) holds: Arc<[u8]>,
    /// What the file holds, and the page that it is.
    pub(crate) row: Vec<Arc<Block>>,
    pub(crate) in_file: Arc<Page>,
    /// The page: the same, but for what its last writer had not seen (T7).
    pub(crate) page: Arc<Page>,
    pub(crate) card: Card,
    pub(crate) look: Look,
    pub(crate) read_only: Option<ReadOnly>,
    pub(crate) past: Past,
    pub(crate) kept: Vec<Arc<[u8]>>,
    /// What joining it with what the log knew has to say.
    pub(crate) told: Vec<Told>,
    /// As in `TakenIn`.
    pub(crate) lost: Words,
    pub(crate) went: Words,
    pub(crate) quiet: Quiet,
}

/// Another program's version, and the page it meets.
#[derive(Debug)]
pub(crate) struct TakeIn {
    pub(crate) page: Arc<Page>,
    pub(crate) sighting: Sighting,
    pub(crate) look: Arc<Look>,
    pub(crate) past: Past,
    /// The page was deleted, and he has written into the file that is still to go, or has just gone (D3).
    pub(crate) is_in_what_goes: bool,
    pub(crate) now: Duration,
    pub(crate) stamps: Stamps,
    /// It has gone to and fro often enough: his text is taken as it is (D13).
    pub(crate) comes_to_rest: bool,
    pub(crate) quiet: Quiet,
}

#[derive(Debug)]
pub(crate) struct TakenIn {
    /// The page as it was when the work began, and what was hidden then.
    pub(crate) page: Arc<Page>,
    pub(crate) quiet: Quiet,
    pub(crate) sighting: Sighting,
    pub(crate) taken: Taken,
    pub(crate) look: Look,
    pub(crate) read_only: Option<ReadOnly>,
    /// His text lacks a word that is on the page.
    pub(crate) loses: bool,
    /// The page as it is now, unless that is as his text has it (D7).
    pub(crate) left: Option<Arc<Page>>,
    /// The same text had come before, and was taken as it is.
    pub(crate) is_meant: bool,
    pub(crate) comes_to_rest: bool,
    /// Words typed here went that he has not shown to know, and they stand in no list (chapter 12).
    pub(crate) lost: Words,
    /// All words that went.
    pub(crate) went: Words,
}

impl Work {
    pub fn run(self) -> Done {
        tried(|| self.done()).unwrap_or_else(|| self.if_tine_breaks_down())
    }

    pub(crate) fn is_to_write(&self) -> bool {
        matches!(self.0, Job::Write { .. })
    }

    fn done(&self) -> Done {
        Done(match &self.0 {
            Job::Read { page, holds, past, now, young, stamps, typed, quiet } => Came::Read(Box::new(first_read(
                page,
                holds.clone(),
                past,
                (*now, *young),
                (stamps.clone(), typed.clone()),
                quiet,
            ))),
            Job::Write { pages, stamps } => Came::Written(written(pages.clone(), &mut stamps.clone())),
            Job::TakeIn(work) => Came::TakenIn(Box::new(work.run())),
            Job::Bring { asked, pages, stamps, quiet } => {
                let mut stamps = stamps.clone();
                Came::Brought(
                    *asked,
                    pages.iter().map(|one| (one.path.clone(), bring(one, quiet, &mut stamps))).collect(),
                )
            }
            Job::Seek { asked, seek, pages } => {
                Came::Sought(*asked, Some((seek.clone().everywhere(pages), pages.clone())))
            }
            Job::AreBack { asked, page, words } => Came::AreBack(*asked, are_back(page, words)),
            Job::Compare(work) => Came::Compared(work.asked, work.run()),
        })
    }

    /// A fault of ours in reading a file or taking it in costs this page and not the graph (T16); `written` looks after
    /// itself.
    pub fn if_tine_breaks_down(self) -> Done {
        Done(match self.0 {
            Job::Write { .. } => return self.done(),
            Job::Read { page, holds, past, young, stamps, quiet, .. } => {
                Came::Read(Box::new(only_shown(&page, holds, &past, young, stamps, quiet)))
            }
            Job::Bring { asked, .. } => Came::Brought(asked, vec![]), // each looks after itself
            Job::Seek { asked, .. } => Came::Sought(asked, None),
            Job::TakeIn(work) => Came::Broke(work.sighting),
            Job::AreBack { asked, .. } => Came::AreBack(asked, false),
            Job::Compare(work) => Came::Compared(work.asked, None),
        })
    }
}

impl Compare {
    fn run(&self) -> Option<(Arc<str>, Vec<Compared>)> {
        let written = self.page.as_ref().and_then(|(page, look)| as_file(page, look));
        let held = || self.held.as_ref().map(|text| String::from_utf8_lossy(text).into_owned());
        let now: Arc<str> = written.or_else(held).unwrap_or_default().into();
        (self.was.as_ref() != Some(&now)).then(|| (now.clone(), foreign::beside(&self.then, &now)))
    }
}

thread_local! {
    static IS_TRYING: Cell<bool> = const { Cell::new(false) };
}

/// Does what may break down by a fault of ours and changes nothing before it is done: `None`, if it did (T16).
pub(crate) fn tried<T>(work: impl FnOnce() -> T) -> Option<T> {
    let before = IS_TRYING.replace(true);
    let done = catch_unwind(AssertUnwindSafe(work));
    IS_TRYING.set(before);
    done.ok()
}

/// Whether a panic in this thread now costs one page only: for a program that ends itself at every other.
pub fn is_trying() -> bool {
    IS_TRYING.get()
}

pub(crate) fn breaks_tine() -> ReadOnly {
    ReadOnly::BreaksTine(crate::VERSION.into())
}

fn card(page: &Page) -> Card {
    breaks_down_for_a_test(page);
    card_of(page)
}

/// What the page says to the others. `None`: Tine breaks down over it.
pub(crate) fn says(page: &Page) -> Option<Card> {
    tried(|| card(page))
}

pub(crate) fn says_now(before: &Page, page: &Page) -> Option<Changes> {
    tried(|| {
        breaks_down_for_a_test(page);
        changes(before, page)
    })
}

/// `TINE_TEST_FAULT_OVER=word`: Tine breaks down over each page with this word. Not in a program that is given to users.
fn breaks_down_for_a_test(page: &Page) {
    static FAULT: LazyLock<Option<String>> = LazyLock::new(|| std::env::var("TINE_TEST_FAULT_OVER").ok());
    if let (true, Some(word)) = (cfg!(debug_assertions), &*FAULT) {
        assert!(!page.row().iter().any(|b| b.text().contains(word.as_str())), "TINE_TEST_FAULT_OVER");
    }
}

/// The file as it is, or nothing of it if it cannot even be read. What was still to go into it goes to the kept texts, or what
/// it held when it was last known.
fn only_shown(
    bare: &Page,
    holds: Arc<[u8]>,
    versions: &[Earlier],
    young: Duration,
    mut stamps: Stamps,
    quiet: Quiet,
) -> FirstRead {
    let kind = bare.kind();
    let shown = || {
        let Read { row, look, .. } = read(&holds, kind, &mut stamps);
        (bare.with_row(on_page(&row, kind, &quiet)), row, look)
    };
    let (page, row, look) = tried(shown).unwrap_or_else(|| (bare.clone(), bare.row().to_vec(), Look::new(kind)));
    let card = says(&page).unwrap_or_default();
    let owed = versions.iter().rfind(|v| v.is_owed).and_then(|v| v.holds.as_ref());
    let last = versions.last().and_then(|v| v.holds.as_ref()).filter(|last| **last != holds);
    let kept = owed.or(last).into_iter().cloned().collect();
    let page = Arc::new(page);
    let (read_only, past) = (Some(breaks_tine()), Past::new(young));
    FirstRead {
        holds,
        row,
        in_file: page.clone(),
        page,
        card,
        look,
        read_only,
        past,
        kept,
        told: vec![],
        lost: BTreeMap::new(),
        went: BTreeMap::new(),
        quiet,
    }
}

/// `Err`: the block that would not be read again as it is (P3); the head, if Tine breaks down over the page.
pub(crate) fn written(
    pages: Vec<(Arc<Page>, Arc<Look>)>,
    stamps: &mut Stamps,
) -> Vec<(Arc<Page>, Result<Written, BlockId>)> {
    let write = |(page, look): (Arc<Page>, Arc<Look>)| {
        let written = tried(|| write(&page, &look, stamps)).unwrap_or(Err(page.head().id));
        (page, written)
    };
    pages.into_iter().map(write).collect()
}

/// The versions the log knows, read one after the other: letters that were there before keep their stamps (R1), and those
/// that came with a version of ours were typed here. If another program was the last to write, while Tine was closed or
/// in the moment it was killed, its text is taken in like any other.
fn first_read(
    bare: &Page,
    holds: Arc<[u8]>,
    versions: &[Earlier],
    (now, young): (Duration, Duration),
    (mut stamps, mut typed): (Stamps, Stamps),
    quiet: &Quiet,
) -> FirstRead {
    let kind = bare.kind();
    let page_of = |row: &[Arc<Block>]| Arc::new(bare.with_row(on_page(row, kind, quiet)));
    let mut past = Past::new(young);
    let mut last: Option<Vec<Arc<Block>>> = None;
    for version in versions {
        let at = Err(version.age);
        let (number, is_in_file) = (version.number, !version.is_owed);
        let Some(bytes) = &version.holds else {
            if version.ours {
                past.add(Stood { row: vec![], ours: true, at, number, is_in_file, is_meant: false }, now);
                last = None;
            } else if past.is_empty() {
                past.there_was_no_file(now);
            }
            continue;
        };
        let row = read(bytes, kind, if version.ours { &mut typed } else { &mut stamps }).row;
        let row = last.map_or(row.clone(), |last| foreign::adopt(&last, &row));
        past.add(Stood { row: row.clone(), ours: version.ours, at, number, is_in_file, is_meant: false }, now);
        last = Some(row);
    }
    let Read { row, read_only, .. } = read(&holds, kind, &mut stamps);
    let is_known = versions.iter().rev().find_map(|v| v.holds.as_ref()) == Some(&holds);
    let (mut kept, mut told, mut lost, mut went) = (vec![], vec![], BTreeMap::new(), BTreeMap::new());
    let (in_file, row, page) = match last {
        Some(last) if !is_known && read_only.is_none() => {
            let before = page_of(&last);
            let candidates = those_in_file(&past.stood, now, past.young);
            let seen = Seen { page: &before, versions: &candidates, new: &row, read: None, before: None, young, quiet };
            let taken = take_in(&seen, &mut stamps);
            let mut pages = Pages::default();
            pages.put(before);
            let after = apply(&pages, &taken.edit);
            let page = after.get(bare.id).expect("just put").clone();
            told = taken.told;
            let texts = [taken.kept, taken.old].concat();
            let was = pages.get(bare.id).expect("just put");
            lost = past.arrived.lost_unseen(was, &page, &taken.base, &texts);
            went = foreign::went(was, &page, &texts);
            kept = texts.into_iter().map(|text| text.into_bytes().into()).collect();
            past.add(
                Stood {
                    row: taken.base.clone(),
                    ours: false,
                    at: Ok(now),
                    number: None,
                    is_in_file: true,
                    is_meant: false,
                },
                now,
            );
            (page_of(&taken.base), taken.base, page)
        }
        None if !past.is_empty() => {
            // it was deleted here, and another program has made it anew
            let (at, new) = (Ok(now), row.clone());
            past.add(Stood { row: new, ours: false, at, number: None, is_in_file: true, is_meant: false }, now);
            let page = page_of(&row);
            (page.clone(), row, page)
        }
        last => {
            // It cannot be joined with what stood there before (T14): that is kept whole, unless it all stands here.
            let before = versions.last().and_then(|v| v.holds.as_ref()).filter(|_| read_only.is_some() && !is_known);
            let loses = last.as_ref().is_some_and(|last| !fallen_off(last, &row).is_empty());
            kept.extend(before.filter(|_| loses).cloned());
            let row = last.map_or(row.clone(), |last| foreign::adopt(&last, &row));
            let page = page_of(&row);
            (page.clone(), row, page)
        }
    };
    let look = look_of(&holds, &row, &Look::new(kind));
    FirstRead {
        holds,
        card: card(&page),
        row,
        in_file,
        page,
        look,
        read_only,
        past,
        kept,
        told,
        lost,
        went,
        quiet: quiet.clone(),
    }
}

/// How often each word stands in the blocks of this file, as the history asks (`Store::took_back`).
pub(crate) fn words_in(path: &FilePath, bytes: &[u8]) -> Words {
    let row = || Some(read(bytes, Kind::of(path.as_str())?, &mut Stamps::of(0)).row);
    let row = tried(row).flatten().unwrap_or_default();
    let words = foreign::how_often(row.iter().filter(|b| b.is_here()).map(|b| b.text()));
    words.into_iter().map(|(word, n)| (word.to_owned(), n)).collect()
}

/// Nothing is joined here: the page says afterwards what the old text says. Blocks and letters that are in both stay the
/// same ones, so links, places and what is folded stay with them.
pub(crate) fn bring(one: &Bring, quiet: &Quiet, stamps: &mut Stamps) -> Brought {
    let (page, path) = (one.page.clone(), one.path.as_str());
    let comes = tried(|| {
        let (kind, mut edit) = (Kind::of(path)?, Edit::default());
        if page.file.as_deref() != Some(path) {
            edit.0.push(Change::File { page: page.id, file: Some(path.to_owned()) });
        }
        let new = read(&one.holds, kind, stamps);
        if new.read_only.is_some() {
            return None;
        }
        let mut pages = Pages::default();
        pages.put(page.clone());
        let mut after = apply(&pages, &edit);
        let mut begun = after.get(page.id)?.clone();
        let comes = |page: &Arc<Page>, stamps: &mut Stamps| {
            let row = in_file(page);
            let versions = [Version { row, ours: false, age: Duration::ZERO }];
            take_in(
                &Seen {
                    page,
                    versions: &versions,
                    new: &new.row,
                    read: Some(0),
                    before: Some(page),
                    young: Duration::ZERO,
                    quiet,
                },
                stamps,
            )
        };
        let mut taken = comes(&begun, stamps);
        if !is_the_same(apply(&after, &taken.edit).get(page.id)?, &new.row) {
            let all = acts::all_goes(&begun).into_iter().filter(|c| !matches!(c, Change::File { .. }));
            let all = Edit(all.collect());
            after = apply(&after, &all);
            edit.0.extend(all.0);
            begun = after.get(page.id)?.clone();
            taken = comes(&begun, stamps);
            if !is_the_same(apply(&after, &taken.edit).get(page.id)?, &new.row) {
                return None;
            }
        }
        edit.0.extend(taken.edit.0);
        Some((edit, look_of(&one.holds, &taken.base, &Look::new(kind))))
    });
    Brought { page, comes: comes.flatten() }
}

impl TakeIn {
    pub(crate) fn run(&self) -> TakenIn {
        let mut stamps = self.stamps.clone();
        // the page of a deleted file has none that could tell
        let kind = Kind::of(self.sighting.path.as_str()).unwrap_or_else(|| self.page.kind());
        let bytes = self.sighting.holds.clone().unwrap_or_default();
        let new = read(&bytes, kind, &mut stamps);
        let (mut versions, known) = self.past.may_have_been_read(&self.sighting, &new.row, self.now);
        let stood = match self.sighting.found {
            _ if !self.is_in_what_goes => None,
            Found::InPlace => self.past.is_to_go().cloned(),
            Found::SwappedOut(_) => versions.last().map(|v| v.row.clone()),
        };
        if self.page.file.is_none() && self.sighting.found == Found::InPlace && !self.is_in_what_goes {
            // the file was gone, so he had not read what stood in it before (S099)
            versions.clear();
        }
        let before = self.past.came_before(&self.sighting, self.now);
        let is_meant = before.is_some();
        let before = if self.comes_to_rest { Some(&*self.page) } else { before };
        let (page, young, quiet) = (&*self.page, self.past.young, &self.quiet);
        let seen = Seen { page, versions: &versions, new: &new.row, read: known, before, young, quiet };
        let mut taken = take_in(&seen, &mut stamps);
        if self.comes_to_rest {
            taken.kept = fallen_off(&in_file(&self.page), &taken.base);
            taken.told = taken.kept.first().map(|_| Told::Kept { page: self.page.id }).into_iter().collect();
        }
        if let Some(stood) = stood {
            // the trash gets the file as he has left it
            let overwritten = fallen_off(&stood, &new.row);
            if !overwritten.is_empty() && !taken.told.iter().any(|t| matches!(t, Told::Kept { .. })) {
                taken.told.push(Told::Kept { page: self.page.id });
            }
            taken.old.extend(overwritten);
        }
        let mut pages = Pages::default();
        pages.put(self.page.clone());
        let after = apply(&pages, &taken.edit);
        let texts = [&taken.kept[..], &taken.old].concat();
        let lost =
            after.get(self.page.id).map(|now| self.past.arrived.lost_unseen(&self.page, now, &taken.base, &texts));
        let went = after.get(self.page.id).map(|now| foreign::went(&self.page, now, &texts));
        let left = after.get(self.page.id).filter(|page| !is_the_same(page, &taken.base)).cloned();
        TakenIn {
            page: self.page.clone(),
            quiet: self.quiet.clone(),
            sighting: self.sighting.clone(),
            look: look_of(&bytes, &taken.base, &self.look),
            taken,
            loses: new.read_only.is_some() && !fallen_off(&in_file(&self.page), &new.row).is_empty(),
            read_only: new.read_only,
            left,
            is_meant,
            comes_to_rest: self.comes_to_rest,
            lost: lost.unwrap_or_default(),
            went: went.unwrap_or_default(),
        }
    }
}

/// The blocks of which his text lacks a word, each whole.
fn fallen_off(row: &[Arc<Block>], his: &[Arc<Block>]) -> Vec<String> {
    let words = |text: &str| -> Vec<String> { page::words(text).into_iter().map(|w| text[w].to_owned()).collect() };
    let mut there: HashMap<String, usize> = HashMap::new();
    his.iter().flat_map(|b| words(b.text())).for_each(|w| *there.entry(w).or_default() += 1);
    let mut is_there = |word: &String| there.get_mut(word).filter(|n| **n > 0).map(|n| *n -= 1).is_some();
    let here = row.iter().filter(|b| b.is_here());
    let lacks = here.filter(|b| words(b.text()).iter().filter(|w| !w.trim().is_empty() && !is_there(w)).count() > 0);
    lacks.map(|b| b.text().to_owned()).collect()
}

pub(crate) fn is_the_same(page: &Page, text: &[Arc<Block>]) -> bool {
    lines(&in_file(page)) == lines(text)
}

fn lines(row: &[Arc<Block>]) -> Vec<(u16, &str)> {
    row.iter().filter(|b| b.is_here()).map(|b| (b.depth, b.text())).collect()
}

/// The versions of a file (T6), oldest first.
#[derive(Clone, Debug)]
pub(crate) struct Past {
    /// So long words are young, and versions are remembered (T6, D8).
    young: Duration,
    stood: Vec<Stood>,
    /// The foreign texts of the last ten minutes that Tine did not leave as they came, and what the page was then (D7).
    came: Vec<(Held, Duration, Arc<Page>)>,
    /// What was taken in last of a file that was swapped out (D3).
    swapped: Vec<(Number, Vec<Arc<Block>>)>,
    /// The order in which words came into the file, however long ago.
    arrived: Arrived,
}

#[derive(Clone, Debug)]
pub(crate) struct Stood {
    pub(crate) row: Vec<Arc<Block>>,
    pub(crate) ours: bool,
    /// When; `Err`: so long before the start.
    pub(crate) at: Result<Duration, Duration>,
    /// The errand that brought it.
    pub(crate) number: Option<Number>,
    /// Else it was handed in, and nobody knows yet whether it will ever stand there: a later one may overtake it.
    pub(crate) is_in_file: bool,
    /// It came twice, and was taken as it is (D7).
    pub(crate) is_meant: bool,
}

/// The file went by a deletion of ours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Gone {
    AsItWas,
    /// Another program had written into it, and that was taken in.
    WithHisText,
}

impl Stood {
    fn age(&self, now: Duration) -> Duration {
        self.at.map_or_else(|before| before + now, |at| now.saturating_sub(at))
    }

    fn is_his(&self, row: &[Arc<Block>]) -> bool {
        !self.ours && lines(&self.row) == lines(row)
    }

    /// Not a text but its end: the page was deleted here.
    fn is_deletion(&self) -> bool {
        self.ours && self.row.is_empty()
    }
}

impl Past {
    pub(crate) fn new(young: Duration) -> Past {
        Past { young, stood: vec![], came: vec![], swapped: vec![], arrived: Arrived::default() }
    }

    /// Whoever writes one now has not read ours (T6).
    pub(crate) fn there_was_no_file(&mut self, now: Duration) {
        self.stood.push(Stood {
            row: vec![],
            ours: false,
            at: Ok(now),
            number: None,
            is_in_file: true,
            is_meant: false,
        });
    }

    /// Another program took the file away, with all that had stood there: if he brings such a text again, he means it.
    pub(crate) fn is_deleted_elsewhere(&mut self, now: Duration) {
        self.stood.clear();
        self.came.clear();
        self.arrived = Arrived::default();
        self.there_was_no_file(now);
    }

    /// Two programs that go on changing each other's text come to rest (D13): nothing that stood there counts any more, but
    /// in which order the words came.
    pub(crate) fn rests(&mut self) {
        let arrived = std::mem::take(&mut self.arrived);
        *self = Past { arrived, ..Past::new(self.young) };
    }

    /// Known by its number once it is handed in.
    pub(crate) fn is_deleted(&mut self, now: Duration) {
        let at = Ok(now);
        self.stood.push(Stood { row: vec![], ours: true, at, number: None, is_in_file: false, is_meant: false });
    }

    pub(crate) fn add(&mut self, version: Stood, now: Duration) {
        // all that stood there before has arrived already, so a long page is not gone through for a letter
        let before: HashSet<_> = self.stood.last().into_iter().flat_map(|last| &last.row).map(Arc::as_ptr).collect();
        let new: Vec<_> = version.row.iter().filter(|block| !before.contains(&Arc::as_ptr(block))).cloned().collect();
        self.arrived.add(&new);
        self.stood.push(version);
        self.stood.drain(..old(&self.stood, now, self.young));
        self.came.retain(|c| now.saturating_sub(c.1) < self.young);
    }

    pub(crate) fn finished(&mut self, number: Number) -> Option<Gone> {
        self.stood.retain(|s| s.is_in_file || s.number.is_none_or(|n| n >= number));
        self.stood.iter_mut().filter(|s| s.number == Some(number)).for_each(|s| s.is_in_file = true);
        let i = self.stood.iter().position(|s| s.is_deletion() && s.number == Some(number))?;
        // what was taken in while it was owed had stood there before
        let mut after = self.stood.split_off(i);
        let his: Vec<Stood> = after.extract_if(1.., |s| s.is_in_file).collect();
        let gone = if his.is_empty() { Gone::AsItWas } else { Gone::WithHisText };
        self.stood.extend(his.into_iter().chain(after));
        Some(gone)
    }

    pub(crate) fn is_deletion_carried_out(&self) -> bool {
        self.stood.iter().rfind(|s| s.is_in_file).is_some_and(Stood::is_deletion)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.stood.is_empty()
    }

    /// What a deletion that is still owed is to take along: also what has come into no file yet; or his text, if one was taken in since.
    fn is_to_go(&self) -> Option<&Vec<Arc<Block>>> {
        let is_it = |s: &Stood| !s.is_in_file && s.is_deletion();
        let (before, after) = self.stood.split_at(self.stood.iter().rposition(is_it).unwrap_or(self.stood.len()));
        after.iter().rfind(|s| s.is_in_file).or(before.last()).map(|s| &s.row)
    }

    /// The errand that takes the file away.
    pub(crate) fn is_deletion(&self, number: Number) -> bool {
        self.stood.iter().any(|s| s.is_deletion() && s.number == Some(number))
    }

    /// The first version without a number goes by this errand.
    pub(crate) fn numbered(&mut self, number: Number) {
        self.stood
            .iter_mut()
            .find(|s| !s.is_in_file && s.number.is_none())
            .into_iter()
            .for_each(|s| s.number = Some(number));
    }

    /// As if it had never been handed in.
    pub(crate) fn failed(&mut self, number: Number) {
        self.stood.retain(|s| s.number != Some(number));
    }

    /// The candidates for what its writer had read, and which one, if that is known.
    fn may_have_been_read(
        &self,
        sighting: &Sighting,
        row: &[Arc<Block>],
        now: Duration,
    ) -> (Vec<Version>, Option<usize>) {
        let Found::SwappedOut(number) = sighting.found else {
            return (those_in_file(&self.stood, now, self.young), None);
        };
        // it began from what stood there before this errand, or an older one
        let is_after = |s: &Stood| s.number.is_some_and(|n| n >= number);
        let (before, after) = self.stood.split_at(self.stood.iter().position(is_after).unwrap_or(self.stood.len()));
        let mut versions = those_in_file(before, now, self.young);
        // or it was taken in already, while the errand was only owed
        let same = || after.iter().find(|s| s.is_his(row)).map(|s| &s.row);
        let last = self.swapped.iter().find(|s| s.0 == number).map(|s| &s.1).or_else(same);
        let read = last.map(|_| versions.len());
        versions.extend(last.map(|row| Version { row: row.clone(), ours: false, age: Duration::ZERO }));
        (versions, read)
    }

    /// If this text comes for the second time, in the place of one that Tine wrote (D7): the page as it was after the first.
    fn came_before(&self, sighting: &Sighting, now: Duration) -> Option<&Page> {
        let is_it = |c: &&(Held, Duration, _)| c.0 == sighting.holds && now.saturating_sub(c.1) < self.young;
        let is_over_ours = self.stood.iter().rfind(|s| s.is_in_file).is_some_and(|s| s.ours);
        let is_second = sighting.found == Found::InPlace && is_over_ours;
        self.came.iter().rev().find(is_it).filter(|_| is_second).map(|c| &*c.2)
    }

    /// A foreign version was taken in: its base, and what `TakenIn` says of it.
    pub(crate) fn taken_in(
        &mut self,
        sighting: &Sighting,
        base: Vec<Arc<Block>>,
        left: Option<Arc<Page>>,
        is_meant: bool,
        now: Duration,
    ) {
        if let Found::SwappedOut(number) = sighting.found {
            self.swapped.retain(|s| s.0 != number);
            self.swapped.push((number, base));
            return;
        }
        self.came.retain(|c| !is_meant && c.0 != sighting.holds); // who writes the same twice had read all before (D7)
        self.came.extend(left.map(|page| (sighting.holds.clone(), now, page)));
        // what was owed is over (D3), but a deletion may just have been carried out, and what comes after it
        let first = self.stood.iter().position(|s| !s.is_in_file && s.is_deletion()).unwrap_or(self.stood.len());
        let mut after = self.stood.split_off(first);
        self.stood.retain(|s| s.is_in_file);
        self.stood.append(&mut after);
        self.add(Stood { row: base, ours: false, at: Ok(now), number: None, is_in_file: true, is_meant }, now);
    }
}

/// So many were overwritten long ago.
fn old(stood: &[Stood], now: Duration, young: Duration) -> usize {
    let is_old = |(_, s): &(usize, &Stood)| s.is_in_file && s.age(now) >= young;
    let old = stood.iter().enumerate().rfind(is_old).map_or(0, |(i, _)| i);
    // `foreign` sees by the first coming that a text came twice; where that is gone, so is all before the second (D7)
    let Some(second) = stood.iter().rposition(|s| s.is_meant) else { return old };
    let has_first = stood.get(old..second).is_some_and(|s| s.iter().any(|s| s.is_his(&stood[second].row)));
    if has_first { old } else { old.max(second) }
}

/// All that have stood in the file.
fn those_in_file(stood: &[Stood], now: Duration, young: Duration) -> Vec<Version> {
    let all = stood[old(stood, now, young)..].iter().filter(|s| s.is_in_file);
    all.map(|s| Version { row: s.row.clone(), ours: s.ours, age: s.age(now) }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// T6: a page that stood unchanged since yesterday may have been read until ten minutes after it was overwritten.
    #[test]
    fn a_version_grows_old_from_when_it_was_overwritten() {
        let minutes = |n: u64| Duration::from_secs(60 * n);
        let stood = |at| Stood { row: vec![], ours: true, at, number: None, is_in_file: true, is_meant: false };
        let mut past = Past::new(minutes(10));
        past.add(stood(Err(minutes(1000))), minutes(0));
        past.add(stood(Ok(minutes(50))), minutes(50));
        past.add(stood(Ok(minutes(55))), minutes(55));
        let ages =
            |past: &Past, now| those_in_file(&past.stood, now, past.young).iter().map(|v| v.age).collect::<Vec<_>>();
        assert_eq!(ages(&past, minutes(59)), [minutes(1059), minutes(9), minutes(4)]);
        assert_eq!(ages(&past, minutes(61)), [minutes(11), minutes(6)]);
        assert_eq!(ages(&past, minutes(90)), [minutes(35)]);
    }
}
