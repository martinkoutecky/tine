//! One order for everything: takes one wish at a time and does it. design/13-authority.md
//!
//! `Authority` is the queue's one worker: a message goes in, what is to be said to the listeners and what is to be done
//! beside comes out. It owns no thread and reads no clock, so the simulator can run it step by step. `Running` is the
//! same with a thread and a clock, for the program.

mod act;
mod added;
mod authority;
mod backups;
mod beside;
mod come_back;
mod deletion;
mod errands;
mod files;
mod first_copy;
mod history;
mod kept;
mod listeners;
mod lost;
mod prepare;
mod renaming;
mod rereading;
mod restore_cut;
mod restoring;
mod running;
mod senders;
mod settings;
mod sheet;
mod slip;
mod standing;
mod styles_file;
mod today;
mod trash;
mod undo;
mod unused;
mod wishes;

/// What occurs in the calls below, for those who may ask the authority but know neither acts nor rules.
pub use acts::{
    Accepted, Add, Answers, ArrangeToday, Attach, Attached, BackupId, BackupIs, BackupList, BackupSeen, Capture, Carry,
    Cause, Check, Clash, Clip, Compared, Complete, CreatePage, Cursor, Cut, Cycle, DayStayed, Delete, DeletePage,
    Enter, EnterInText, Erase, Expects, FirstCopy, Fold, Format, FromDays, GiveId, Given, Hello, Indent, Instead, Join,
    KeepSearch, KeptId, KeptText, Leave, MayChange, Move, Nest, NewDate, News, NoColumnName, Number, OfCore, OldText,
    OldTextSeen, Outdent, PageNews, Paste, PasteAt, Press, PutBack, PutTitleBack, Reason, Refused, RemovePicture,
    RenamePage, Restore, RestoreCut, Retitle, Rewrite, Seen, Sender, Set, SetDate, SetProperty, SetState, Shelf, Shift,
    SplitLines, Step, Switch, TakeBack, Tick, Told, Type, UndoWhich, Unsaved, Unsign, Waits, WaitsFor, WentFrom, What,
    Who, WhyKept, WhyNotInCell, WhyThere, Wish, WouldDelete, WouldRestore, Write, Written,
};
pub use page::Snapshot;
pub use rules::{Block, BlockId, Change, Edit, Letters, Page, PageId, Pages, Place, Run, Spot, Stamp};

pub use added::Touched;
pub use authority::{Authority, Changed, Message, Out, Time, Writer};
pub use beside::{Done, Work, is_trying};
pub use history::{Acted, FileAct, Files};
pub use running::{Connection, Inventory, NotOpened, Part, Running, STYLES};
pub use senders::Answered;
pub use slip::SLIP;
pub use standing::{AtTheEnd, Closed, Standing};
pub use styles_file::StylesSaved;

/// What Tine calls itself, also in `--version` and `status`. `bin/release` builds with the commit in it, and the number that the
/// user knows: `0.1.0+1a2b3c4d, build 20`.
pub const VERSION: &str = match option_env!("TINE_BUILD") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};
