//! Everything a user can do to notes, each act a file. design/12-acts.md
//!
//! `act` is the one way in: from what the graph holds and a wish to an edit, a refusal, or "not here".
//! A new thing one can do: a file in `each`, whose `mod.rs` says what else.

mod arrange;
mod away;
mod back;
mod cursor;
mod draft;
mod each;
mod found;
mod heard;
mod links;
mod news;
mod of_core;
mod overtaken;
mod own_lines;
mod task;
mod uses;
mod wish;

pub use back::Back;
pub use cursor::Cursor;
pub use each::*;
pub use heard::{DayStayed, Hears, Reason, Told, WhyKept};
pub use links::{lead_nowhere, links_left, links_lost};
pub use news::{
    Accepted, Answers, BackupIs, BackupList, BackupSeen, Compared, FirstCopy, Hello, InTrash, KeptText, LinePart, News,
    OldTextSeen, PageNews, Refused, RestoreCut, Sender, Shelf, Unsaved, Waits, WaitsFor, WentFrom, WhyThere,
    WouldDelete, WouldRestore,
};
pub use of_core::*;
pub use overtaken::behind_links;
pub use queries::Rename;
pub use uses::{Seek, Uses};
pub use wish::{Cause, Expects, Given, MayChange, Seen, Step, Who, Wish};

use draft::Draft;
use page::{Directory, Settings};
use rules::{BlockId, By, Change, Edit, Fresh, Page, PageId, Pages, Stamps, Stand, apply};
use std::collections::HashSet;

/// The blocks that acts have taken away.
pub type GoneBlocks = HashSet<BlockId>;

/// The file that a page gets, which has none, with the first that comes to it.
pub type HomeOf<'a> = &'a dyn Fn(&Page) -> Option<String>;

/// What an act may look at: in the core the whole graph, in a window what it holds (C3).
#[derive(Clone, Copy)]
pub struct World<'a> {
    pub pages: &'a Pages,
    /// Only the core has it.
    pub directory: Option<&'a Directory>,
    pub settings: &'a Settings,
    /// With which an act goes on that needs more than its wish was given; only the core has them.
    pub stamps: Option<&'a Stamps>,
    /// What the core has found after the act said `Seeks`.
    pub uses: Option<&'a Uses>,
    /// Only the core remembers it, for what comes too late (C11).
    pub gone: Option<&'a GoneBlocks>,
    /// Pages that can't be changed now, and why. An act that finds its pages by itself may go without these.
    pub shut: &'a [(PageId, Reason)],
    /// The file that a page without one gets when something comes to it; `None` of it: no file is to be had. Only the core
    /// knows, as a page that was deleted gets its old one again.
    pub home: Option<HomeOf<'a>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Edited(Edited),
    /// C11: it was sent before its sender heard of a cut, and would make a part of what was cut stand again without the
    /// rest. Nothing is done with it; this is what it would have done.
    TooLate(Edit),
    /// Everything stays as it was (C4).
    Refused(Reason),
    /// Something that is needed is not in this world; the core has it (C3).
    NotHere,
    /// It has to be known first where these names are used; the core finds that out.
    Seeks(Seek),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edited {
    pub edit: Edit,
    pub cursor: Cursor,
    pub told: Vec<Told>,
}

/// Does the wish (C2: from the world, the wish and nothing else). An act over several files, or one that takes a file
/// away or gives one, only the core does (C3): `NotHere` in a window. So is all of `OfCore`.
///
/// In the empty row under a page (W7) every act does what it does in an empty block, if that puts something in: this is the
/// one place that says so, and no act has to think of that row.
pub fn act(world: World, wish: &Wish) -> Outcome {
    act_counted(world, wish).0
}

/// For a window, which gives all the stamps it has: also how many were taken. With as many given the act is the same again.
pub fn act_and_count(world: World, wish: &Wish) -> (Outcome, u32) {
    let (mut outcome, taken) = act_counted(world, wish);
    let end = wish.given.stamps.first.plus(taken);
    if let Outcome::Edited(done) = &mut outcome {
        done.edit.0.retain_mut(|change| match change {
            Change::Lead { stamps, .. } if stamps.first >= end => !wish.given.stamps.holds(stamps.first),
            Change::Lead { stamps, .. } if stamps.holds(end) => {
                stamps.len = end.since(stamps.first);
                true
            }
            _ => true,
        });
    }
    (outcome, taken)
}

fn act_counted(world: World, wish: &Wish) -> (Outcome, u32) {
    let ((done, taken), is_beyond) = rules::watched(|| act_here(world, wish));
    (if is_beyond { Outcome::NotHere } else { done }, taken)
}

fn act_here(world: World, wish: &Wish) -> (Outcome, u32) {
    let wish = &*overtaken::as_meant(world.pages, wish);
    let (done, row, taken) = act_on(world, wish);
    let is_over = match &done {
        Outcome::Edited(done) => puts_in(&done.edit),
        Outcome::Refused(_) => false,
        _ => true,
    };
    match row.filter(|_| !is_over).and_then(|(page, block)| in_empty_row(world, wish, page, block)) {
        Some((done, taken_there)) => (Outcome::Edited(done), taken.max(taken_there)),
        None => (done, taken),
    }
}

/// The same on pages where this row is a block already; `None`: nothing was put in.
fn in_empty_row(world: World, wish: &Wish, page: PageId, block: BlockId) -> Option<(Edited, u32)> {
    let begins = if world.pages.find(page, block) == Stand::Never {
        Change::Put { place: Draft::new(world, wish).last_place(page), blocks: vec![Fresh::empty(block)] }
    } else {
        Change::Wake { page, blocks: vec![block], letters: vec![] }
    };
    let mut edit = Edit(vec![begins]);
    let pages = apply(world.pages, &edit);
    let (Outcome::Edited(done), _, taken) = act_on(World { pages: &pages, ..world }, wish) else { return None };
    puts_in(&done.edit).then(|| {
        edit.0.extend(done.edit.0);
        (Edited { edit, ..done }, taken)
    })
}
fn puts_in(edit: &Edit) -> bool {
    edit.0.iter().any(|change| match change {
        Change::Type { .. } | Change::Take { .. } => true,
        Change::Put { blocks, .. } => !blocks.is_empty(),
        _ => false,
    })
}

/// Also the empty row, if it looked for that, and how many stamps it took.
fn act_on(world: World, wish: &Wish) -> (Outcome, Option<(PageId, BlockId)>, u32) {
    let mut draft = Draft::new(world, wish);
    let act = wish.what.as_act();
    let done = draft.expects().and_then(|()| act.act(&mut draft)).and_then(|()| {
        let is_command = wish.from == Who::Agent && act.has_own_text();
        draft.properties_stay(is_command, act.drops())?;
        own_lines::stay(&mut draft)?;
        arrange::number_what_came(&mut draft, act.drops())?;
        own_lines::cursor_stays_out(&mut draft)?;
        draft.closes();
        if is_command { draft.is_said_well(world.pages) } else { Ok(()) }
    });
    let (row, taken) = (draft.empty_row.get(), draft.stamps.taken_since(wish.given.stamps.first));
    let outcome = if draft.stamps.are_out() || done.is_ok() && world.directory.is_none() && draft.is_over_files() {
        Outcome::NotHere
    } else if done.is_ok() && draft.comes_too_late() {
        Outcome::TooLate(draft.edit)
    } else {
        draft.outcome(done)
    };
    (outcome, row, taken)
}

/// The reverse of a rename (C1): what `edit` has taken back so far, and besides the links written since.
pub fn relink(world: World, wish: &Wish, edit: Edit, rename: &Rename) -> Outcome {
    let mut draft = Draft::new(world, wish);
    draft.make_all(edit);
    let done = match draft.uses(&Seek::new(rename.clone(), std::iter::empty())) {
        Ok(uses) => draft.relinks(uses),
        Err(stop) => Err(stop),
    };
    draft.outcome(done)
}

/// Does it carry a text that stands nowhere else yet?
pub fn has_own_text(what: &What) -> bool {
    what.as_act().has_own_text()
}

/// Does it leave out a page it has found by itself and that can't be changed now?
pub fn goes_without(what: &What) -> bool {
    what.as_act().goes_without()
}

impl What {
    /// The pages it is about, before it is done: whose files are looked at first (T3).
    pub fn pages(&self) -> Vec<PageId> {
        self.as_act().pages()
    }

    /// What makes it dearer than what it changes, and why (C18).
    pub fn costs_more(&self) -> &'static [(By, &'static str)] {
        self.as_act().costs_more()
    }
}
