//! What the authority says, as `authority` sends it and `near` hears it (design/13-authority.md, Interface). It stands
//! here because both know it, and a window has no authority in it.
use crate::{BackupId, Cause, Cursor, KeptId, OldText, Press, Reason, Step, Told, Who};
use page::{GivenId, ReadOnly, Settings};
use rules::{BlockId, Edit, Page, PageId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;
use ts_rs::TS;

/// Whoever wishes: the number of the log file he began under and a count, so that no two are ever called alike (T2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
pub struct Sender {
    pub log: u32,
    pub count: u32,
}

/// What a new sender is told first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Hello {
    pub sender: Sender,
    /// Of the stamps he makes.
    pub writer: u32,
    pub settings: Settings,
    /// So many times names have changed in this run (`News::Renamed`).
    pub renames: u64,
}

/// Every answer and every change comes in this stream, in one order, and by no second way.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum News {
    /// The page a name leads to (P6), asked for by `page_of`; or the name of a page, asked for by `name_of`.
    Named {
        #[ts(as = "page::PageName")]
        name: String,
        page: PageId,
    },
    /// Where the block with this `id::` stands, asked for by `page_of_block`; `None`: there is none.
    BlockIs {
        id: GivenId,
        at: Option<(PageId, BlockId)>,
    },
    /// A page this listener has asked for, whole; it takes the place of what he held of it. From here on he gets its edits.
    Page(PageNews),
    Accepted(Accepted),
    Refused(Refused),
    /// It is not done yet and will be answered later: what follows it goes on without it (T17).
    Waits(Waits),
    /// For a plugin: this was chosen, and all that was done before it in that window is in the notes. If it is called off, the
    /// plugin hears the same `Refused` as the window.
    Pressed {
        cause: Cause,
        press: Press,
    },
    /// The files hold what was accepted with this ticket, or not within ten seconds (N8).
    InFiles {
        ticket: u64,
        all: bool,
        /// The pages it changed, before and after.
        pages: Vec<(Arc<Page>, Arc<Page>)>,
    },
    /// Another number came than the next one: send again from this one on (T2).
    Next {
        number: u64,
    },
    /// Say your last number, and this one of the request, when everything the user has done there by now has been sent (T3).
    YourLast {
        request: u64,
    },
    /// Whether a page may be written in has changed (T14).
    Stands {
        page: PageId,
        read_only: Option<ReadOnly>,
    },
    Settings(Box<Settings>),
    /// These pages were called so, and have the second name now; for every window, whatever it shows.
    Renamed {
        /// The how-manieth of this run: all hear the same ones, and who keeps names for several follows each once.
        number: u64,
        #[ts(as = "Vec<(page::PageName, page::PageName)>")]
        pages: Vec<(String, String)>,
    },
    /// Steps of which something was told, and that no notice can take back any more: they were undone, wherever that was asked
    /// for, or dropped, or forgotten (T9). For every window.
    StepsGone(Vec<Step>),
    /// What has not reached its file for over a minute; the whole list, whenever it changes.
    Unsaved(Vec<Unsaved>),
    /// All texts that found no place on a page, the oldest first, for whoever has asked: then, and whenever it changes.
    Kept(Vec<KeptText>),
    /// What stands in the box for captures as the name of a page, and where a capture goes if that is empty; for who has asked.
    Slip {
        to: String,
        #[ts(as = "page::PageName")]
        goes_to: String,
    },
    /// For whoever has asked.
    Backups(BackupList),
    /// The backups of all other graphs, also of those that have moved or are gone, or why nobody can say; without a reason:
    /// that graph is open. For who has asked.
    Shelves(Result<Vec<Shelf>, String>),
    /// What restoring this backup would do to the pages as they are now, or why it can't be read; for who has asked.
    WouldRestore {
        backup: BackupId,
        would: Result<WouldRestore, String>,
    },
    /// What deleting this page would take away, for the question before it; nothing: there is no such page any more. For who
    /// has asked.
    WouldDelete {
        page: PageId,
        would: Option<WouldDelete>,
    },
    /// A restore that ended in the middle, or none any more; for every window, whenever that changes.
    RestoreCut(Option<RestoreCut>),
    /// How it stands with the copy of the whole folder that is made before Tine writes there for the first time, or nothing to
    /// say any more; for every window, whenever that changes.
    FirstCopy(Option<FirstCopy>),
    /// The texts this page had, the latest first, and why some can't be seen; for who has asked.
    OldTexts {
        page: PageId,
        texts: Vec<OldTextSeen>,
        failed: Option<String>,
    },
    /// One of them, whole, beside what the file of the page would say now; or why it can't be read. Again whenever the page
    /// changes, until `looks no more`.
    OldText {
        page: PageId,
        from: OldText,
        beside: Result<Vec<Compared>, String>,
    },
    /// The history and the kept texts have gone, all or those of this page; or why not all of them have. For who asked.
    Emptied {
        page: Option<PageId>,
        failed: Option<String>,
    },
    /// Another program wrote these pages back as they were before words typed here, and those went, without a notice: all such
    /// pages, whenever they change. For every window; one that comes later hears it, too.
    WordsWent(Vec<WentFrom>),
    /// What lies in the trash of the graph, what this device deleted last first, then by the time of the files, or why nobody can say; for who has asked.
    Trash(Result<Vec<InTrash>, String>),
    /// What became of the wish to have this file back.
    FromTrash {
        /// As `InTrash::name`.
        name: String,
        /// Where it stands now, or why it is in the trash still.
        back: Result<String, String>,
        /// What the page is called that it is there.
        #[ts(as = "Option<page::PageName>")]
        page: Option<String>,
        /// Something else has its old place by now, so it got another name.
        is_beside: bool,
    },
    /// A picture was removed with its file, or a file that had come was called off, and it is not as was wished; for who wished it.
    FileStays {
        file: String,
        why: WhyThere,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum WhyThere {
    /// It stays, as this page or other file uses it.
    NamedIn(String),
    /// It stays, as it lies in a folder outside of the graph, which others may use too.
    Outside,
    /// It stays, for this reason.
    Failed(String),
    /// The place it was put into had gone when it came, and so had the window that brought it: nothing links to it.
    PlaceIsGone,
    /// An Undo wanted it back, and there is another one in its place: it has this name now.
    BackAs(String),
    /// An Undo wanted it back, and it is in the trash still, for this reason.
    NotBack(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum BackupList {
    /// All there are, the latest first.
    Listed(Vec<BackupSeen>),
    /// They can't be listed, for this reason.
    Failed(String),
}

/// A page as it is now: what is asked about, and what goes with `DeletePage` if the answer is yes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct WouldDelete {
    /// With its file, if several have the name.
    #[ts(as = "page::PageName")]
    pub called: String,
    pub print: page::Print,
    /// Its file does not hold all of it yet.
    pub is_unsaved: bool,
}

/// How many pages get another text, are there again, and go to the trash, as the backup doesn't have them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct WouldRestore {
    pub change: usize,
    pub come_back: usize,
    pub go: usize,
}

/// The other files may be those of the backup already; the pages and the settings are not.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct RestoreCut {
    pub backup: BackupId,
    /// The one that was made just before it.
    pub before: Option<BackupId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum FirstCopy {
    /// It lies there, without what is `missing`, as it can't be copied, and without what lies behind `links` out of the folder.
    Whole { folder: String, missing: Vec<String>, links: Vec<String> },
    /// It can't be made, and is tried again. `has_notes`: they are copied already, and this is only about the other files; else
    /// nothing is saved until then, or until he goes on without it.
    Stuck { why: String, has_notes: bool },
}

/// The backups of another graph.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Shelf {
    /// By this they are asked for: `BackupId::of`.
    pub of: String,
    /// Where it lay when it was last opened here, if anybody knows.
    pub graph: Option<String>,
    /// It lies there still.
    pub is_there: bool,
    pub backups: BackupList,
}

/// Lines of an old text and of today's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Compared {
    /// They stand in both.
    Same(Vec<String>),
    /// These went, and those came in their place.
    Other { then: Vec<Vec<LinePart>>, now: Vec<Vec<LinePart>> },
}

/// Of a line. `other`: the line stands on the other side, too, but for these words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct LinePart {
    pub text: String,
    pub other: bool,
}

/// Words typed here went from this page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct WentFrom {
    #[ts(as = "page::PageName")]
    pub page: String,
    /// Each with how often it has to stand there for all of them to be back.
    #[serde(default)]
    pub words: BTreeMap<String, u32>,
}

/// A text that a page had.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct OldTextSeen {
    pub from: OldText,
    /// When it stood in the file, or was written there; in milliseconds since 1970.
    #[ts(type = "number")]
    pub at: u64,
    #[ts(type = "number")]
    pub bytes: u64,
    /// Tine wrote it. `false`: another program did, or nobody knows.
    pub ours: bool,
    /// So many lines came with it and went, beside the one before in the history; `None`: nobody knows.
    #[ts(type = "[number, number] | null")]
    pub changed: Option<(u64, u64)>,
    /// So many of the words that went from the page without a notice does it have (`News::WordsWent`).
    pub had: u32,
}

/// A backup as it stands in the list (chapter 12).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct BackupSeen {
    pub name: String,
    /// Milliseconds since 1970; 0 if that cannot be read any more.
    #[ts(type = "number")]
    pub made: u64,
    pub is: BackupIs,
    /// Made because another one was to be restored: it is never let go by itself.
    pub before_restoring: bool,
    pub files: usize,
    /// Files and folders that could not be read then, and are not in it.
    pub missing: Vec<String>,
}

/// Only what is whole can be restored.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum BackupIs {
    Whole,
    Damaged,
    /// The system would not read it at this moment.
    Unreadable,
    /// Made by a newer Tine.
    Newer,
}

/// A file that was deleted (chapter 12).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct InTrash {
    /// Its own name in the trash.
    pub name: String,
    /// Where it was and goes back to, as far as that name says; `None`: only by hand.
    pub path: Option<String>,
    /// The page it is.
    #[ts(as = "Option<page::PageName>")]
    pub page: Option<String>,
    pub bytes: u64,
    /// Since it was changed last.
    pub seconds: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PageNews {
    pub revision: u64,
    pub page: Arc<Page>,
    pub read_only: Option<ReadOnly>,
    /// The file has not been read yet: once it is, the page comes whole again.
    pub unread: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Accepted {
    pub revision: u64,
    pub answers: Answers,
    pub from: Who,
    pub because_of: Option<Step>,
    pub edit: Edit,
    /// Pages the listener shows and has to take whole, after the edit: something has come to them by the name of another
    /// page, which he may not hold, or they have another name now.
    pub whole: Vec<Arc<Page>>,
    /// Where the act leaves the cursor of whoever wished for it.
    pub cursor: Cursor,
    pub told: Vec<Told>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Answers {
    Nobody,
    Wish { sender: Sender, number: u64 },
    Ticket { sender: Sender, ticket: u64 },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Refused {
    pub answers: Answers,
    pub reason: Reason,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Waits {
    pub answers: Answers,
    pub on: WaitsFor,
}

/// What an act waits for of which its sender is told (T17).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum WaitsFor {
    Backup,
    /// One that a window brings is still on its way.
    File,
    /// Its file does not answer.
    Page(PageId),
    /// What it has added was chosen, and it has changed nothing yet.
    Plugin,
    /// After a start, until every file is read.
    Reading,
    /// Another window, for what was typed there last (T3).
    Window,
}

/// `OfCore::PutBack` brings it back.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct KeptText {
    pub id: KeptId,
    /// The page it belongs to, by the name it had then; `page`: if there is one now.
    #[ts(as = "page::PageName")]
    pub name: String,
    pub page: Option<PageId>,
    pub seconds: u64,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Unsaved {
    pub page: PageId,
    #[ts(as = "page::PageName")]
    pub name: String,
    pub seconds: u32,
    pub why: String,
    /// It was deleted, its file can't go, and nobody has written there since: the user may have it back as it was (D10).
    pub may_come_back: bool,
}
