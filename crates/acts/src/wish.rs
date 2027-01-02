use crate::{Cursor, Sender, What};
use page::{Moment, Print};
use rules::{BlockId, PageId, Run};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// What somebody did, never what came of it, with its targets as he saw them (C2, W2).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Wish {
    pub what: What,
    pub given: Given,
    pub from: Who,
    /// The press this answers: it becomes part of its step (T11).
    pub because_of: Option<Cause>,
    pub expects: Expects,
    pub may_change: MayChange,
}

/// A press of something that a plugin has added (`OfCore::Press`), by the sender and the number of its wish. What the plugin
/// does because of it is one step.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub struct Cause {
    pub sender: Sender,
    pub number: u64,
}

/// What a wish may change at most; else it is refused, whatever act it is (T11). Only whoever isn't a window is held to less
/// than everything.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum MayChange {
    Nothing,
    /// The words of this one, and new blocks under it, as long as the same press goes on. Where it stands stays, and so does
    /// what stood under it.
    Block {
        page: PageId,
        block: BlockId,
    },
    /// What stands on it; its name and its file stay.
    Page(PageId),
    Everything,
}

/// Found out once, by whoever wishes, so that the act gives the same wherever it is done.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Given {
    pub time: Moment,
    /// Those a window has given the new blocks and letters, for the core to call them the same. If it needs more, because the
    /// window has done nothing or not seen all, it goes on with its own.
    pub stamps: Run,
    /// Where the cursor of the window is at that moment; `Stays`: that is unknown, or there is none.
    pub cursor: Cursor,
    /// The root of the section in which the user acted, if it shows one block and not a page (C15).
    pub within: Option<BlockId>,
    /// The composition the letters belong to, or the paste, cut or drop, by a number of the window (T10).
    pub composition: Option<u32>,
    /// When the key was pressed that wrote or erased these letters, in milliseconds by the clock of the window (T10).
    pub pressed: Option<u32>,
    /// The stamps of links to files that were on their way to where he acted, as far as the window knew: he means the place
    /// behind them, wherever they have come (T17).
    pub links: Vec<Run>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Who {
    Me,
    Agent,
    Plugin(String),
    /// Another program, through a file.
    Program,
    Tine,
}

/// A step of Undo, called by the revision it made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
pub struct Step(pub u64);

/// What must still be so for the wish to make sense (C5).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Expects {
    #[default]
    Nothing,
    /// These blocks have the words with which they were seen.
    Words { page: PageId, blocks: Vec<Seen> },
    /// The page says what it said (`page::print_of_page`), hidden lines too.
    Page { page: PageId, print: Print },
}

/// A block and the words it had when it was seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Seen {
    pub block: BlockId,
    pub print: Print,
}
