use crate::utf16::OnScreen;
use acts::{Clip, Reason, Step, Told, WaitsFor, What, Wish};
use page::{BlockLook, GivenId, GridRow, Kind, Opens, Print, QueryText, ReadOnly, Web, Worked};
use rules::{BlockId, Letters, PageId, Spot, Stamp};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A line-group of a column. Positions in `text` are those of JavaScript (UTF-16); hidden lines are not in it (W3).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Row {
    /// Whose row it is: that of the column, or of an embed in it (W14).
    pub section: u32,
    pub block: BlockId,
    pub depth: u16,
    pub text: String,
    pub look: BlockLook,
    /// It has blocks under it, and they are not shown.
    pub folded: bool,
    pub has_children: bool,
    /// So many blocks are folded away under it, all levels together; what it embeds counts, too. 0: it is open.
    pub hidden: u32,
    pub state: RowState,
    /// In an embed's first row: whose bullet it has. What is done to the whole block is done to that one (W14).
    pub holder: Option<Holding>,
    /// Why an embed that its text names isn't shown.
    pub ends: Option<Ends>,
    /// `2.`, `b.` or `ii.`, if it is a point of a numbered list: what stands there instead of the bullet.
    pub number: Option<String>,
    /// The spans in which the task was worked on, as its hidden time record says: how long it took stands behind its first line.
    pub worked: Vec<Worked>,
    /// Its `id::`: how many places refer to it stands there, too.
    pub id: Option<GivenId>,
    /// Somebody else's words (chapter 11).
    pub author: Option<Author>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub struct Author {
    pub name: String,
    /// The row above is not by the same.
    pub begins: bool,
    /// The row below is, too.
    pub continues: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub enum Ends {
    /// Its page is on its way.
    Waiting,
    /// No block has that `id::`.
    Gone,
    /// It stands in that block already.
    InItself,
    TooDeep,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub enum RowState {
    Block,
    /// What stands before the first bullet.
    Head,
    /// The one row of a page without a bullet: its first letter makes the block (W7).
    Empty,
    /// Shown only because the cursor is in it: the block was removed (W5).
    Removed,
}

/// A change of the rows of one section that a column was given, with those of the embeds in it: `gone` rows go at `at`, and these come in their place.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Rows {
    pub section: u32,
    pub at: usize,
    pub gone: usize,
    pub rows: Vec<Row>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Caret {
    pub section: u32,
    pub block: BlockId,
    /// In the row's text.
    pub at: usize,
}

impl Caret {
    pub(crate) fn place(self) -> OnScreen {
        OnScreen::of(self.at)
    }
    pub(crate) fn moved(self, to: OnScreen) -> Self {
        Caret { at: to.units(), ..self }
    }
}

/// Some letters of a row, for a wish.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Part {
    /// In front of them.
    pub at: Spot,
    pub letters: Letters,
}

/// A place in a row, or the letters that are selected there, as the user had it before him: whatever waits, or is done later, keeps
/// this and no number, for a number counts only until something else comes (W2, W6). Only `near` makes one (`stamped`), and only
/// `go_to` says where it is by then.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(
    type = "{ readonly \"only near makes one\": never, readonly section: number, readonly block: BlockId, readonly spot: Spot, readonly letters: Letters | null }"
)]
pub struct Stamped {
    pub section: u32,
    /// Whose row it was.
    pub block: BlockId,
    /// The cursor: at one end of the letters.
    pub spot: Spot,
    pub letters: Option<Letters>,
    /// The cursor stands before the letters, not behind them.
    pub(crate) is_before: bool,
    /// The first letter that this window had not written yet. If the place itself waits for its turn, what comes from there on had waited
    /// before it. `None`: letters are selected, or it is the start of a row with words, and stays that.
    pub(crate) waited: Option<Stamp>,
}

/// The code block at a place of a row. `first`: the line with which it begins: what is asked and done later goes by its letters.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct CodeHere {
    pub first: Part,
    /// As it is written; empty: none is.
    pub language: String,
    pub takes_language: bool,
    /// The place is in the code itself, and not in its first or last line.
    pub is_within: bool,
}

/// An arrow or a dash in plain signs, which becomes the real one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Arrow {
    pub part: Part,
    /// Where it begins in the row.
    pub from: Caret,
    pub sign: char,
}

/// Something is begun before the cursor for which a menu may offer what one can choose (W12).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Begun {
    pub what: Opens,
    /// The first of its signs: it is the same opening as long as this is the same.
    pub sign: Stamp,
    /// Where it begins in the row, and where what a choice exchanges ends.
    pub from: Caret,
    pub to: usize,
    /// The words up to the cursor.
    pub typed: String,
    /// All of them.
    pub words: String,
    /// The property whose value it is.
    pub of: Option<String>,
}

/// What is to be drawn after something was wished or heard.
///
/// A held row (W4) is never among the changes with another text than it has on the screen, but may come with another
/// depth or place. After typing, the row typed in is among them only if it is to read otherwise than it does on the screen.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Shown {
    /// To be made one after the other, each on what the last has left.
    pub rows: Vec<Rows>,
    /// `embeds` would answer otherwise than before.
    pub embeds: bool,
    /// Where the cursor is now, in the text as drawn; `None`: this window has none.
    pub caret: Option<Caret>,
    /// Where the letters end at which it stands, if some are selected.
    pub anchor: Option<usize>,
    /// The block in which the act that was wished leaves the cursor, also if it is no row here.
    pub made: Option<BlockId>,
    /// The same place, or letters, by their stamps: for when this window's `near` is no more.
    pub place: Option<Stamped>,
    /// Where an answer leaves the cursor, also if his stays where he is by now: for what he typed behind that wish, before he went on.
    pub behind: Option<Stamped>,
    /// The blocks that an act left selected instead of a cursor, in the one place where they are so (C14).
    pub selected: Option<Selected>,
    /// The row in which an Undo or a Redo changed something: it is to be seen (C14).
    pub undone: Option<Undone>,
    /// Pages on which an act of this window left something, or an Undo changed something, that it doesn't show (C14).
    pub elsewhere: Vec<PageId>,
    /// What was changed on those pages; `None`: the page itself. A table that is drawn by others may show it all the same.
    pub changed_there: Vec<(PageId, Option<BlockId>)>,
    /// What an Undo has brought back is not shown, but the answers that are drawn here may show it, which come after the text: when
    /// all of them know of it, `Near::answers_stand` is to be called.
    pub asks_answers: bool,
    pub told: Vec<Told>,
    pub refused: Vec<Reason>,
    /// The core has refused it: the number of the wish.
    pub refused_by: Option<u64>,
    /// The step of Undo that `told` is about, if it was done here, or in the box for captures.
    pub step: Option<Step>,
    /// Pages whose title was another page's (`Reason::TitleIsTaken`), and is not any more.
    pub settled: Vec<PageId>,
    /// The wishes among them that the user has called off, by number.
    pub called_off: Vec<u64>,
    /// Something wished here can only be done by the core, and has no answer yet: keys wait until a `Shown` says `false`
    /// (W6).
    pub waits: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Selected {
    pub section: u32,
    pub blocks: Vec<BlockId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Undone {
    pub section: u32,
    pub block: BlockId,
    /// It comes late, and the user has gone on: his cursor and what he sees stay where they are.
    pub is_late: bool,
    /// All rows that it has changed and that stand, the nearest to the user first; none if the cursor is in one: then that is seen.
    pub rows: Vec<(u32, BlockId)>,
    /// Those that stand no more, as they stood until now.
    pub gone: Vec<(u32, BlockId)>,
    /// The pages shown here of which it has changed something, also if that has gone.
    pub pages: Vec<PageId>,
}

/// An act of this window that the core holds back for now (T17).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Waiting {
    /// That of the wish, by which it is called off.
    pub number: u64,
    /// The pages it is about, by name.
    #[ts(as = "Vec<page::PageName>")]
    pub pages: Vec<String>,
    pub on: WaitsFor,
    /// The one whose file does not answer.
    #[ts(as = "Option<page::PageName>")]
    pub stopped_by: Option<String>,
}

/// A block by which another is reached, or that one itself: its name, and how it is found again when it has another stamp
/// (17, H5).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Waypoint {
    pub block: BlockId,
    /// `page::beginning`
    pub words: String,
    /// The how-manieth of the page's blocks it is, and what it says.
    pub nth: usize,
    pub print: Print,
    /// The one it has in the file: that decides, before place and words.
    pub id: Option<GivenId>,
}

/// What stands directly under a block, in the order of the page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Children {
    pub page: PageId,
    pub under: BlockId,
    pub children: Vec<Child>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Child {
    pub block: BlockId,
    /// `page::name_in_list`
    pub name: String,
}

/// What a block says of when it is to be done, and how much it matters.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
pub struct Planned {
    pub priority: Option<page::Priority>,
    pub scheduled: Option<page::When>,
    pub deadline: Option<page::When>,
}

/// What a section shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SectionPage {
    pub page: PageId,
    #[ts(as = "page::PageName")]
    pub name: String,
    /// By its path in the graph.
    pub file: Option<String>,
    /// Which signs its text is formatted with.
    pub kind: page::Kind,
    /// The day that it is the page of.
    pub day: Option<page::Day>,
    /// It is a day with tasks that are neither done nor cancelled.
    pub has_open_tasks: bool,
    /// Why there is no cursor in it (T14).
    pub read_only: Option<ReadOnly>,
    /// The page has not come yet, or its file has not been read: its rows are not all there.
    pub waiting: bool,
    /// It was to show one block, and that was removed, or never stood on the page.
    pub root_is_gone: bool,
}

/// A section that stands in another: what a block embeds, or what was put under a row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Embed {
    pub section: u32,
    /// The one that the column was given.
    pub within: u32,
    /// The one that was put under a row (`put_under`), if it is that or stands in it.
    pub told: Option<u32>,
    /// The row under which it stands.
    pub holder: Holding,
    /// What that row's text embeds: the first, or a later one. `None`: it was put there.
    pub nth: Option<usize>,
    pub page: SectionPage,
}

/// How a block shows what is under it (09).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Shape {
    Outline,
    Table,
    Grid,
    /// It has a query, whose answer looks as it is wanted; what is under the block is an outline.
    Answer,
}

/// A row that shows what is under it as a grid.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Grid {
    pub section: u32,
    pub block: BlockId,
    pub folded: bool,
    pub rows: Vec<GridRow>,
}
/// A row whose text holds a query.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct QueryRow {
    pub section: u32,
    pub block: BlockId,
    /// The first in the text; its place is one of the row.
    pub query: QueryText,
    /// The text says nothing else.
    pub is_all: bool,
    pub folded: bool,
}

/// The block that says what is embedded, and the section in which it stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub struct Holding {
    pub section: u32,
    pub block: BlockId,
}

/// Where something that was sought stands in a row; the row may be folded away.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Match {
    pub section: u32,
    pub block: BlockId,
    /// In the row's text.
    pub at: usize,
    pub to: usize,
    /// Only letters that one sees lie in it, so that other words can stand in their place.
    pub whole: bool,
}

/// What `find` has found, and where it could not look.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Matches {
    pub places: Vec<Match>,
    /// Rows that embed something that isn't shown yet: their folds are shut, or its page is on its way.
    pub embeds: Vec<Holding>,
    /// Rows with a query whose answer isn't shown yet.
    pub answers: Vec<Holding>,
    /// The first match from the place on that was asked for; as many as there are, if none is behind it.
    pub first: usize,
}

/// For the clipboard: the text, and which blocks it was made of (C11).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Copied {
    pub text: String,
    pub clip: Clip,
}

/// What the clipboard has.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Brought {
    pub text: String,
    /// The same as a web page has put it there.
    pub web: Option<Vec<Web>>,
    pub clip: Option<Clip>,
    pub how: PasteAs,
}

/// How it was asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum PasteAs {
    Usual,
    /// Exactly these letters, whatever they look like.
    Plain,
    /// It is to be a link, also to a block.
    Link,
}

impl Brought {
    pub(crate) fn formed(&self, kind: Kind) -> String {
        let from_web = self.web.as_ref().and_then(|web| page::from_web(web, kind));
        from_web.unwrap_or_else(|| self.text.clone())
    }
}

/// What a pasted text comes to in a row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Pastes {
    /// These letters, as if typed at once.
    Letters(String),
    Wish(What),
}

/// To be sent to the core as it is, in the order of the numbers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Submission {
    pub number: u64,
    pub wish: Wish,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Done {
    pub submit: Vec<Submission>,
    pub shown: Shown,
}
