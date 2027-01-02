//! What the user hears of an act, by the alphabet. The sentences are in the window and on the command line.
use crate::{Clash, FieldRow, NoColumnName, NotInCell, RenamePage, What};
use page::{GivenId, PropertyName, Setting};
use rules::{BlockId, PageId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Why a wish is not done; each has a sentence for the user in the window and on the command line.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Reason {
    /// This version of Tine breaks down over the wish, by a fault of ours; nothing was done (T16).
    BreaksTine(String),
    /// It waited, and was called off: by an Undo, or as Tine was closed (T9, T12).
    CalledOff,
    CannotGoThere,
    /// Links lead to both blocks, or both carry a value of which one can have only one.
    CannotJoin(Clash),
    /// The log cannot take an act over several files (D10).
    CannotLog,
    /// The file of this page, at this path, can be read and not written; nothing of the act was done (T17).
    CannotWrite(PageId, String),
    /// The step cannot be taken back: others have changed the text since (T8).
    ChangedByOthers,
    /// The block has other words by now, or is gone (C5).
    ChangedSince(BlockId),
    /// A day is called by its date, and no other page is.
    DaysKeepTheirNames,
    /// Its file would not say the same: a code block is not closed (P3). Only a command is refused; elsewhere it is closed.
    DoesNotReadBack,
    /// Only what stands under this template is inserted, and nothing does.
    EmptyTemplate(String),
    /// On a page of the other format this block, by its first words, would be other blocks or say something else.
    SaysOtherwiseThere {
        words: String,
    },
    /// Links lead to this block by the id that it would lose.
    IsReferredTo(BlockId),
    /// No block has the id that the reference names.
    LeadsNowhere,
    /// Another page has this name as an alias. What is to be wished then: that the page goes into
    /// that one, or that it takes the name from it.
    NameIsAlias {
        #[ts(as = "page::PageName")]
        of: String,
        merge: Box<RenamePage>,
        take: Box<RenamePage>,
    },
    /// So many links, on the pages of these names, use the name already that the page was to get, and would lead there
    /// then. `again`: the wish of one who is sure.
    NameIsLinked {
        again: Box<What>,
        #[ts(as = "page::PageName")]
        name: String,
        links: u32,
        #[ts(as = "Vec<page::PageName>")]
        on: Vec<String>,
    },
    /// It is the name of this page, or of its file.
    NameIsTaken(PageId),
    /// A file of that name is no page (`page::FileFor::LeftOut`).
    NameLeftOut,
    /// A title was typed that another page has too: it stands there, but links, file and the pages under it keep the old name
    /// (`Retitle`).
    TitleIsTaken {
        page: PageId,
        #[ts(as = "page::PageName")]
        name: String,
        #[ts(as = "page::PageName")]
        old: String,
    },
    /// First another step of yours must go, one that touched this page (T8, T9).
    NewerStep {
        page: PageId,
        #[ts(as = "page::PageName")]
        name: String,
    },
    /// The same for Redo: another one has to be done again first.
    UndoneLater {
        page: PageId,
        #[ts(as = "page::PageName")]
        name: String,
    },
    /// The file of the page did not answer in time (T3).
    NoAnswer(PageId),
    /// The backup can't be read; why. Nothing was done.
    CannotReadBackup(String),
    /// The act changes so many files that a backup comes first, and none could be made; why (D11).
    NoBackup(String),
    /// What was typed names no date.
    NoDate,
    /// The page is no day of the journal.
    NoDay,
    /// This cell of a table could not be written; nothing was (09).
    NotInCell(Box<NotInCell>),
    /// A column of a table can't be called so; nothing was renamed (09).
    NoColumnName(NoColumnName),
    /// These blocks begin with code, a table or a quote, which the signs of a heading would make mere words.
    NoHeading,
    /// An empty name.
    NoName,
    /// The date of this task repeats, and the next one would lie behind the year 9999: closed, it would never come again.
    NoNextTime(BlockId),
    /// What links to these files were to be put into has gone meanwhile. They lie beside the notes, by these ways from the
    /// graph's folder, and nothing links to them.
    PlaceIsGone {
        files: Vec<String>,
    },
    /// The text of a query was to go into a block, and one of its quotes or brackets is not closed.
    NotWhole,
    /// The page has no file, or none any more.
    NoFile(PageId),
    /// No block is a template of this name, or none any more.
    NoTemplate(String),
    /// This can't be the id of a block, or another has it.
    NoFreeId,
    /// The backup has no text of this page, or none that could be written into its file as it was.
    NoOldText,
    /// The text is not among the kept ones any more: it was put back or forgotten (C12).
    NotKept,
    /// The number was answered so long ago that nobody knows how (T2).
    NotKnown,
    /// The page has another name than in the question that was answered with yes, or a second file has it, too.
    NotAsAsked,
    /// A plugin would change more than it may (`MayChange`).
    NotAllowed,
    /// Not built yet; nothing was done.
    NotYet,
    NothingAbove,
    NothingToUndo,
    NothingToRedo,
    /// Not on this page, to which Undo is held; perhaps on another.
    NothingToUndoHere,
    NothingToRedoHere,
    /// The one step that this Undo was to take back has gone otherwise.
    StepIsGone,
    /// Not yet: some drives take both writings for one file, so it needs an errand of its own (M6).
    OnlyCapitalsDiffer,
    /// A page in Markdown and one in Org are not merged: into this one.
    OtherSyntax(PageId),
    /// An empty line above the properties of the page.
    OverProperties,
    PageChangedSince(PageId),
    ReadOnly(PageId, page::ReadOnly),
    /// The page would have another name by it, and the links would not follow: that is renaming (04).
    RenamesPage,
    /// The page, or one under it, would become one with these, which are called so. `again`: the wish of one who wants it.
    WouldMerge {
        again: Box<RenamePage>,
        #[ts(as = "Vec<page::PageName>")]
        names: Vec<String>,
    },
    /// The settings file of the graph is half written, broken or gone just now, so the setting is not saved (12).
    SettingsBroken,
    /// Another block or page is a template of this name: there.
    TemplateIsTaken {
        name: String,
        #[ts(as = "page::PageName")]
        page: String,
        block: BlockId,
    },
    /// What a plugin does because of a press that was called off or taken back (T11).
    TakenBack,
    /// A pasted text is larger, or nested deeper, than can be taken; nothing of it was.
    TooLarge,
    /// The first block would become the properties of the page.
    WouldBeOfPage,
}

/// A day that keeps its tasks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct DayStayed {
    #[ts(as = "page::PageName")]
    pub name: String,
    pub why: Reason,
}

/// What the user must be told.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Told {
    /// What stood in the box for captures stands on this page now.
    Captured {
        page: PageId,
        #[ts(as = "page::PageName")]
        name: String,
    },
    /// So many unfinished tasks came to this day; or there was none to carry, on that day if one was asked for.
    Carried {
        tasks: u32,
        #[ts(as = "page::PageName")]
        to: String,
        #[ts(as = "Option<page::PageName>")]
        none_on: Option<String>,
    },
    /// Another program deleted the file of the page; what stood there went to the kept texts, and the page is empty (T14).
    DeletedElsewhere { page: PageId },
    /// A column of a table has another name now, in these rows: whoever writes in one of its cells goes on in the new one.
    FieldRenamed { old: PropertyName, new: PropertyName, rows: Vec<FieldRow> },
    /// The page that was deleted said something else by then than when the user was asked; it went as it was (S159).
    HadChanged { page: PageId },
    /// This page was deleted, by its user's wish.
    PageDeleted {
        #[ts(as = "page::PageName")]
        name: String,
    },
    /// The words were exchanged in so many places at once, more than one.
    Replaced { places: u32 },
    /// Blocks went that the window did not show, folded away: so many under the one that was cut or deleted, or under several.
    Went { cut: bool, under: u32, several: bool },
    /// `id::` with a text that is no id, or one that another block has: one colon was taken away (P4).
    IdTakenApart { block: BlockId },
    /// Words of ours that another program's file had taken away, or of its own that count as old here, went to the kept
    /// texts (D8).
    Kept { page: PageId },
    /// The act has left out these pages: their files can't be read, or two versions in them are not settled (T17).
    LeftOut {
        #[ts(as = "Vec<page::PageName>")]
        pages: Vec<String>,
    },
    /// These lines of a template would have given the page on which it begins another name, and were left out (chapter 05).
    KeepsItsName { left_out: Vec<String> },
    /// What was pasted is a new block; so many links lead to the one it was copied from, or to none.
    LinksDoNotFollow { links: u32 },
    /// So many links lead nowhere now.
    LinksLeadNowhere {
        links: u32,
        /// The ids they name: when all of them lead somewhere again, this is no longer true.
        ids: Vec<GivenId>,
    },
    /// Links from elsewhere may lead nowhere now: not all pages are read yet.
    LinksMayLeadNowhere,
    /// So many links wait until the blocks that were cut are pasted. Can that not be any more, `LinksLeadNowhere` follows.
    LinksWait { links: u32 },
    /// So many links led to a block that was joined; they lead to this one now.
    LinksLeadTo { block: BlockId, links: u32 },
    /// The page has a title now that was only an alias before: so many links opened that other page until now, and open this one.
    LinksTurn {
        #[ts(as = "page::PageName")]
        name: String,
        #[ts(as = "page::PageName")]
        from: String,
        links: u32,
    },
    /// The backup of the day, or of this opening, could not be made. It is tried again, and told once.
    /// `of_act`: it was for an act over many files, which has been done.
    NoBackup { why: String, of_act: bool },
    /// What stood in the files before can't be put into the history. It stays where it is; it is tried again, and told once.
    NoHistory { why: String },
    /// Something that Tine wrote down before the files had it can't be read any more: a text may be missing. What is left of it
    /// lies in this folder of Tine's own.
    LogDamaged { folder: String },
    /// The log can't take what is typed, or not all of it. It goes into the files all the same, but is nowhere safe before.
    NoLog { why: String },
    /// In the head of the page a line was written among the properties, or right under them, that is none; `all`: with it none
    /// of them counts any more (05).
    NoProperty { all: bool },
    /// The day has no template: there is none of the name that the settings say.
    NoTemplate {
        name: String,
        #[ts(as = "page::PageName")]
        day: String,
    },
    /// The file of the page could not be deleted for so long that the page is back; it never happens later (D10).
    NotDeleted { page: PageId, why: String },
    /// At so many places other words were to stand, and what stood there has changed since it was seen: it was left alone.
    NotReplaced { places: u32 },
    /// This was set here and does not stand: another program has changed the same entry, or broken the file (D6, 12).
    NotSet { setting: Setting },
    /// In so many places the old name still stands, as it can't be written otherwise there.
    OldNameStays {
        places: u32,
        #[ts(as = "Vec<page::PageName>")]
        pages: Vec<String>,
    },
    /// What an agent's run wrote here was not taken back with the rest, and why (chapter 16).
    NotTakenBack { page: PageId, text: String, why: WhyKept },
    /// As he wished, every file has been read again, but for these: pages by their names.
    ReadAgain { unread: Vec<String> },
    /// Words that another program's file lacked were put back (D6).
    PutBack { page: PageId },
    /// A backup was restored: so many files are as they were then, and these are not.
    /// `before`: the backup made just before it, if more than pages has come back.
    Restored { files: usize, left_out: Vec<String>, before: Option<String> },
    /// The Undo of that: the settings, looks and highlights are those of the backup still. This one brings them back.
    OnlyPagesBack { backup: String },
    /// What was set could not be written into the settings file for over a minute; it is tried on.
    SettingsLate { why: String },
    /// What a page said of itself that the one it was merged into says otherwise stands in this block (chapter 04).
    StandsApart { page: PageId, block: BlockId },
    /// These blocks were not removed, as they have changed since they were seen, or something was written under them (C6).
    Stayed { page: PageId, blocks: Vec<BlockId> },
    /// The unfinished tasks of these days were not carried, each for its reason (06).
    TasksStayed { days: Vec<DayStayed> },
    /// Two changed the same words; the other wording stands in this block (D6).
    TwoWordings { page: PageId, mine: Option<BlockId>, other: BlockId },
}

/// Who is told it, beside the one whose wish it came of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hears {
    Windows,
    /// Every window, if it came of nobody's wish.
    WindowsIfUnasked,
    /// If it came of nobody's wish, who shows this page. It need not have changed: what came for it may not have got onto it.
    Page(PageId),
    /// Nobody by this, but who shows a page that changed, if it came of nobody's wish.
    WhoDidIt,
}

impl Told {
    pub fn hears(&self) -> Hears {
        match self {
            Told::DeletedElsewhere { page }
            | Told::Kept { page }
            | Told::PutBack { page }
            | Told::Stayed { page, .. }
            | Told::TwoWordings { page, .. } => Hears::Page(*page),
            Told::Captured { .. } | Told::FieldRenamed { .. } => Hears::Windows,
            Told::LinksLeadNowhere { .. }
            | Told::LinksMayLeadNowhere
            | Told::LogDamaged { .. }
            | Told::NoBackup { .. }
            | Told::NoHistory { .. }
            | Told::NoLog { .. }
            | Told::NoTemplate { .. }
            | Told::NotDeleted { .. }
            | Told::NotSet { .. }
            | Told::SettingsLate { .. } => Hears::WindowsIfUnasked,
            Told::Carried { .. }
            | Told::HadChanged { .. }
            | Told::IdTakenApart { .. }
            | Told::KeepsItsName { .. }
            | Told::LeftOut { .. }
            | Told::LinksDoNotFollow { .. }
            | Told::LinksLeadTo { .. }
            | Told::LinksTurn { .. }
            | Told::LinksWait { .. }
            | Told::NoProperty { .. }
            | Told::NotReplaced { .. }
            | Told::NotTakenBack { .. }
            | Told::OldNameStays { .. }
            | Told::OnlyPagesBack { .. }
            | Told::PageDeleted { .. }
            | Told::ReadAgain { .. }
            | Told::Replaced { .. }
            | Told::Restored { .. }
            | Told::StandsApart { .. }
            | Told::TasksStayed { .. }
            | Told::Went { .. } => Hears::WhoDidIt,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum WhyKept {
    /// It says something else since.
    Changed,
    /// Something that is not the run's stands under it.
    HasOthersUnder,
    /// Nobody can tell whether it should come back, or where: what stood there has changed since.
    NotKnown,
}
