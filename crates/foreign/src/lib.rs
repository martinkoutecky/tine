//! What another program wrote: which version it had read, and what the page is now. design/19-foreign.md
#![warn(clippy::iter_over_hash_type)] // the same question has one answer

mod adopt;
mod beside;
mod join;
mod kept;
mod line;
mod matching;
mod names;
mod others;
mod read;
mod runs;
mod steps;
#[cfg(test)]
mod tests;
mod unseen;
mod words;

pub use adopt::adopt;
pub use beside::{beside, changed, lines};
pub use unseen::{Arrived, how_often, went};

use crate::join::join;
use crate::kept::{kept, old};
use crate::read::{Past, Since, reading};
use crate::steps::steps;
use acts::Told;
use page::{Quiet, closing, opened, opening_hidden};
use rules::{Block, BlockId, Change, Edit, Page, Pages, Stamps, apply};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

/// A text the file has held, with the stamps its letters had. The first of the row is the head.
#[derive(Clone, Debug)]
pub struct Version {
    /// Without even a head: there was no file.
    pub row: Vec<Arc<Block>>,
    /// It came through this Tine's wishes; else another program wrote it. In a version of ours, letters count as typed
    /// here whose maker is not that of the page's id: he makes the letters that come from files.
    pub ours: bool,
    pub age: Duration,
}

#[derive(Clone, Copy)]
pub struct Seen<'a> {
    pub page: &'a Page,
    /// Oldest first; the last is what the file last held. If it never was, there is none. Whoever has written the same twice
    /// had read all before (D7): then the oldest is what he wrote.
    pub versions: &'a [Version],
    /// The blocks of the new text, as read from the file.
    pub new: &'a [Arc<Block>],
    /// The number of the version the writer had read, where somebody knows it (Git, and what was swapped out, D3).
    pub read: Option<usize>,
    /// The page as it was when exactly this text had come for the first time and was taken in, if it was not that text then
    /// (D7).
    pub before: Option<&'a Page>,
    /// What stood in the file longer ago than this everybody has read (D8).
    pub young: Duration,
    /// What is hidden on the page.
    pub quiet: &'a Quiet,
}

/// What the page is now.
#[derive(Clone, Debug)]
pub struct Taken {
    pub edit: Edit,
    /// The new text with the stamps its letters have on the page: the next version.
    pub base: Vec<Arc<Block>>,
    /// Words of ours from the last ten minutes that went off the page, one text for each block (D8).
    pub kept: Vec<String>,
    /// Lines of his that are not on the page as he has them, whole: each stands in a version from before a change of ours that
    /// was in the file (D8).
    pub old: Vec<String>,
    pub told: Vec<Told>,
}

/// Joins what another program wrote with the page as it is (T6, T7). A file has all lines of a block, so here they are words as
/// any other; on the page those that nobody sees are hidden again.
pub fn take_in(seen: &Seen, stamps: &mut Stamps) -> Taken {
    let kind = seen.page.kind();
    let mut all = |row: &[Arc<Block>]| row.iter().map(|b| opened(b, kind, stamps)).collect::<Vec<_>>();
    let versions: Vec<_> = seen.versions.iter().map(|v| Version { row: all(&v.row), ..v.clone() }).collect();
    let new = all(seen.new);
    let before = seen.before.map(|page| shown(page, stamps).0);
    let (edit, taken) = with_all_lines(seen.page, seen.quiet, stamps, |page, stamps| {
        let seen = Seen { page, versions: &versions, new: &new, before: before.as_ref(), ..*seen };
        let taken = take_in_lines(&seen, stamps);
        (taken.edit.clone(), taken)
    });
    Taken { edit, ..taken }
}

/// An edit of a page whose blocks have all their lines in their texts, as one of the page as it is.
fn with_all_lines<T>(
    page: &Page,
    quiet: &Quiet,
    stamps: &mut Stamps,
    make: impl FnOnce(&Page, &mut Stamps) -> (Edit, T),
) -> (Edit, T) {
    let (open, shows) = shown(page, stamps);
    let (edit, more) = make(&open, stamps);
    let after = done(&open, &edit);
    let stood: HashMap<BlockId, &Arc<Block>> = open.row().iter().map(|b| (b.id, b)).collect();
    let is_changed = |b: &&Arc<Block>| stood.get(&b.id).is_none_or(|was| was.stretches() != b.stretches());
    let changed: Vec<&Arc<Block>> = after.row().iter().filter(is_changed).collect();
    let here = changed.iter().filter(|b| b.is_here());
    let hides = here.filter_map(|b| closing(page.id, b, page.kind(), quiet, None));
    let ids: HashSet<BlockId> = changed.iter().map(|b| b.id).collect();
    let shows = shows.into_iter().filter(|(block, _)| ids.contains(block)).flat_map(|(_, edit)| edit.0);
    (Edit(shows.chain(edit.0).chain(hides).collect()), more)
}

/// The page with all lines of its blocks in their texts, and what shows them in each.
fn shown(page: &Page, stamps: &mut Stamps) -> (Page, Vec<(BlockId, Edit)>) {
    // also of those that were removed: they may come back with his text
    let hiding = page.row().iter().filter(|b| b.hides_any());
    let shows = hiding.map(|b| {
        let mut shows = opening_hidden(page.id, b, page.kind(), stamps).0;
        if !b.is_here() && shows.0.iter().any(|c| matches!(c, Change::Type { .. })) {
            shows.0.push(Change::Remove { page: page.id, blocks: vec![b.id] }); // a letter typed there wakes it
        }
        (b.id, shows)
    });
    let shows: Vec<_> = shows.collect();
    (done(page, &Edit(shows.iter().flat_map(|(_, edit)| edit.0.clone()).collect())), shows)
}

fn done(page: &Page, edit: &Edit) -> Page {
    let mut pages = Pages::default();
    pages.put(Arc::new(page.clone()));
    Page::clone(apply(&pages, edit).get(page.id).expect("it is never taken away"))
}

fn take_in_lines(seen: &Seen, stamps: &mut Stamps) -> Taken {
    let files = seen.page.id.0.writer();
    let nothing = [Version { row: vec![nothing(seen.page)], ours: false, age: Duration::MAX }];
    let never_was = seen.versions.first().is_none_or(|v| v.row.is_empty());
    let there = |versions: &[Version]| {
        versions.iter().filter(|v| !v.row.is_empty()).map(|v| of_page(v, seen.page)).collect::<Vec<_>>()
    };
    let read = seen.read.filter(|read| !seen.versions[*read].row.is_empty());
    let read = read.map(|read| usize::from(never_was) + there(&seen.versions[..read]).len());
    let versions: Vec<Version> = nothing.into_iter().filter(|_| never_was).chain(there(seen.versions)).collect();
    let meant = if read.is_some() { 0 } else { meant(&versions) };
    let all = &Seen { versions: &versions, ..*seen };
    let older = read::older(all, meant);
    let numbers: Vec<usize> = older.into_iter().chain(meant..versions.len()).collect();
    let candidates: Vec<Version> = numbers.iter().map(|i| versions[*i].clone()).collect();
    let seen = &Seen { versions: &candidates, read, ..*seen };
    let past = Past::of(seen.versions, never_was && meant == 0);
    let reading = reading(seen, &Since { all, steps: others::Steps::of(all), numbers }, &past);
    let mut joined = join(seen, &reading, stamps);
    names::give_back_names(&mut joined, seen, &reading.version);
    let mut told = joined.put_other_wordings(seen.page, stamps);
    let kept = kept(all, &reading, &joined.goals, files);
    let old = old(all, &joined.base, &joined.goals);
    let page = seen.page.id;
    if !joined.stayed.is_empty() {
        told.push(Told::Stayed { page, blocks: joined.stayed });
    }
    if joined.put_back {
        told.push(Told::PutBack { page });
    }
    if !kept.is_empty() || !old.is_empty() {
        told.push(Told::Kept { page });
    }
    let base = joined.base.iter().map(|l| l.block()).collect();
    Taken { edit: steps(seen.page, &joined.goals), base, kept, old, told }
}

/// The last version that another program had written before word for word, and put in the place of one of ours: it had read
/// all that stood before (D7).
fn meant(versions: &[Version]) -> usize {
    let mut known = HashSet::new();
    let mut last = 0;
    for (i, version) in versions.iter().enumerate().filter(|(_, v)| !v.ours) {
        let text: Vec<_> = version.row.iter().map(|b| (b.depth, b.text().to_owned())).collect();
        if !known.insert(text) && i.checked_sub(1).is_some_and(|before| versions[before].ours) {
            last = i;
        }
    }
    last
}

/// The file may have been another page's before, which has gone since; its head is the head of this one then.
fn of_page(version: &Version, page: &Page) -> Version {
    let mut version = version.clone();
    let (head, is) = (version.row[0].clone(), page.head().id);
    if head.id != is {
        let runs = head.stretches().iter().map(|s| s.run).collect();
        version.row[0] = Arc::new(Block::of(is, 0, head.text().to_owned(), runs));
    }
    version
}

/// The page of a file that never was: a head without a word.
fn nothing(page: &Page) -> Arc<Block> {
    Arc::new(Block::new(page.head().id, 0, String::new(), page.head().id.0))
}
