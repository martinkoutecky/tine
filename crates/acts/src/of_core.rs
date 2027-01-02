//! What can be wished for and is no act: only the core has what these need (the steps, the kept texts, the settings file, old
//! texts), so no window does them before the answer, and `authority` does them itself, each in one place.
use crate::{Sender, Step};
use page::Setting;
use rules::{BlockId, PageId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum OfCore {
    Press(Press),
    PutBack(PutBack),
    Redo(UndoWhich),
    Restore(Restore),
    Set(Set),
    Undo(UndoWhich),
}

/// The user has chosen something that a plugin has added. It is done when the plugin has changed something because of it, with
/// `Wish::because_of`; until then it waits, and holds up nobody (T17).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Press {
    /// The plugin, as the sender it is.
    pub plugin: Sender,
    /// What was chosen, by the plugin's own name for it.
    pub command: String,
    /// What it was chosen for, which needn't be where the cursor is. An Undo held to this page calls it off (T9).
    pub page: Option<PageId>,
    /// `None`: for the page, or for several blocks.
    pub block: Option<BlockId>,
}

/// Undo or Redo. Without `step` the last one; with `page` the last one that touched this page (T9).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct UndoWhich {
    pub page: Option<PageId>,
    pub step: Option<Step>,
}

/// One entry of the graph's settings is changed (13, 18). It is no step of Undo (T9).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Set {
    pub setting: Setting,
}

/// A kept text goes back to the page it belongs to (C12).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PutBack {
    pub text: KeptId,
}

/// The number under which a text is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct KeptId {
    pub log: u32,
    pub count: u32,
}

/// Notes are to be again as they were (chapter 12). What stands now is backed up first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Restore {
    /// Every page, and the settings, looks and highlights. Pages made since go to the trash; what the backup doesn't hold
    /// otherwise stays.
    All(BackupId),
    Page {
        page: PageId,
        from: OldText,
    },
}

/// Where a text of a page stands that it had.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum OldText {
    /// This file of the backup, by its path there: the page may have another by now.
    Backup { backup: BackupId, file: String },
    /// Of the history of the page, which Tine keeps beside the graph.
    Version(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct BackupId {
    /// The graph it is of, as `Shelf::of` has it; `None`: of this one.
    pub of: Option<String>,
    /// As in `BackupSeen`.
    pub name: String,
}
