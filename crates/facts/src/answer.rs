//! What can be asked, and what comes back.
use crate::print::{PrintPage, Printable};
use crate::take::{Take, TakeFrom, Taken};
use page::{
    AnswerLook, Asks, Day, Field, Filters, GivenId, Icon, InCell, Kept, Language, Looks, Print, PropertyName, Quoted,
    SortBy, TotalOf, View,
};
use queries::{Half, LeftOut, NotRun};
use rules::{BlockId, Letters, PageId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// What is asked of the conditions of a query.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Building {
    /// As rows, to be shown.
    Rows,
    /// Also how many each finds alone, and how many would be found without it.
    Explain,
    /// What is to be written for this change, in the block on this page (`Found::Proposed`).
    Change(PageId, queries::EditCondition),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Question {
    /// Pages whose name or alias has this in it: first the name itself, then those that begin with it, then the others.
    /// Nothing typed: all, by name.
    Names {
        typed: String,
    },
    /// Each of these names, in this order: the page it leads to by whatever spelling, alias or date, or none (which may be
    /// for want of reading as long as the answer is not whole).
    Named {
        #[ts(as = "Vec<page::PageName>")]
        names: Vec<String>,
    },
    /// How little of the end of each of these names tells it from all others (`Found::Endings`).
    Endings {
        #[ts(as = "Vec<page::PageName>")]
        names: Vec<String>,
    },
    /// The blocks that `((id))` leads to, once each (`Hit.id`); an id that nobody has is not among them.
    BlocksOf {
        ids: Vec<GivenId>,
    },
    /// The block that is the template of this name (`Directory::template_named`), if there is one.
    TemplateNamed {
        name: String,
    },
    /// What a reference to each of these shows, and how many places refer to it (`Found::Quotes`): each id once, in this order.
    Quotes {
        ids: Vec<GivenId>,
    },
    /// All blocks of a page, in their order (`Found::Outline`).
    Outline(OutlineOf),
    /// All pages, days first; or those under this name (`Shed` has `Shed/Tools`).
    Pages {
        #[ts(as = "Option<page::PageName>")]
        under: Option<String>,
    },
    /// What stands round this page (`Found::Around`): its other names, the pages above and below it, those tagged with it.
    Around {
        #[ts(as = "page::PageName")]
        page: String,
    },
    /// The journal: `today`, whether or not anything is there, and every day before it that has something or is linked to,
    /// the newest first. `ahead`: those after today, the nearest first.
    Days {
        today: Day,
        ahead: bool,
    },
    /// Blocks with all these words in them, in any order, also as parts of words; `"a phrase"`, `-without`, `this OR that`.
    /// Not yet: `/an expression/`, which is sought as it stands.
    /// `on`: on this page only.
    Words {
        typed: String,
        on: Option<PageId>,
    },
    /// Blocks with these words, sought as in `Words`, to which a link can lead: not the head of a page, and not this one, in
    /// which the link is being written.
    ToLink {
        typed: String,
        but: BlockId,
    },
    /// Blocks on other pages that link to this one by any of its names. `words` as in `Words`; `filters`: `None`, those that
    /// the page itself says. Only blocks whose entry fits: the block with all under it and all it stands under, and the name
    /// of its page (Q32).
    LinksTo {
        #[ts(as = "page::PageName")]
        page: String,
        words: String,
        filters: Option<Filters>,
    },
    /// By what these can be narrowed further: names of pages and states of tasks in their entries, but not the page's own.
    /// Only those that have in them what was `typed`. `Name.links` says in how many entries; the most used first.
    BesideLinksTo {
        #[ts(as = "page::PageName")]
        page: String,
        words: String,
        filters: Option<Filters>,
        typed: String,
    },
    /// Blocks on other pages that say a name of this one without a link, in code and formulas too; else as `LinksTo` (chapter 04).
    Mentions {
        #[ts(as = "page::PageName")]
        page: String,
        words: String,
        filters: Option<Filters>,
    },
    /// As `BesideLinksTo`, for these.
    BesideMentions {
        #[ts(as = "page::PageName")]
        page: String,
        words: String,
        filters: Option<Filters>,
        typed: String,
    },
    /// Blocks that refer to the block with this `id::`, by `((id))` or by embedding it.
    RefersTo {
        id: GivenId,
    },
    /// Names of properties that are in use and have this in them, or all: those that fit best first, then the most used.
    Properties {
        typed: String,
    },
    /// The same for the single things that this property has as its value anywhere.
    Values {
        of: String,
        typed: String,
    },
    /// Each property that is in use, the most used first, and what kind of value it holds (`Found::Kinds`).
    Kinds,
    Query(AskedQuery),
    /// Its conditions (`Found::Conditions`).
    Building(AskedQuery, Building),
    /// All that this query finds as an outline, to be put on the clipboard (`Found::Text`): the pages with their blocks under
    /// them, in the order and the groups in which they are shown.
    QueryAsText(AskedQuery),
    /// All that this query finds in which a line says this property, also an empty one (`Found::InColumn`): each once, also what
    /// is not shown.
    InColumn(AskedQuery, PropertyName),
    /// Take a piece along (chapter 15): blocks, a page, linked references or a query's answer in the chosen shape.
    Take(Box<Take>),
    /// Print and PDF (chapter 15, row 88): one frozen snapshot of a whole page as light-theme HTML.
    Print(Box<PrintPage>),
}

impl Question {
    /// It is one about a query, so it rests on the day.
    pub fn query(&self) -> Option<&AskedQuery> {
        match self {
            Question::Query(query)
            | Question::QueryAsText(query)
            | Question::Building(query, _)
            | Question::InColumn(query, _) => Some(query),
            Question::Take(take) => match &take.from {
                TakeFrom::Query(query) => Some(query),
                _ => None,
            },
            _ => None,
        }
    }

    /// Two questions that share the same underlying match set (e.g. toggling export options on the same piece).
    pub fn same_source(&self, other: &Question) -> bool {
        match (self, other) {
            (Question::Take(a), Question::Take(b)) => a.from == b.from,
            (Question::Query(a), Question::Query(b)) => {
                *b == AskedQuery { seen: b.seen.clone(), stays: b.stays.clone(), ..a.clone() }
            }
            _ => self == other,
        }
    }
}

/// A query as it is written (chapter 08).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct AskedQuery {
    pub text: String,
    pub language: Language,
    /// What the block says of how the answer looks.
    pub looks: Looks,
    /// The page in view.
    #[ts(as = "Option<page::PageName>")]
    pub here: Option<String>,
    /// The block it is written in, which is never found, and the page on which it was seen.
    pub within: Option<(PageId, BlockId)>,
    /// Another number draws another sample.
    pub draw: u32,
    /// Only the pages that fit or only the blocks: of a query with `Looks.pages_too`, which has both answers. `None`: as it says.
    pub half: Option<Half>,
    /// The columns that whoever asks has seen: one stays, also when nothing is in it any more (09), unless they are chosen.
    pub seen: Vec<Field>,
    /// The rows in which whoever asks writes, each by the page on which it was seen (and without a block, if it is that page): they
    /// stay as long as they are there, whatever no longer fits them, the query, its filter, its sample or the number of rows.
    pub stays: Vec<(PageId, Option<BlockId>)>,
}

/// Rests on one revision alone (F1), and stands for all later ones until another comes (F4).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Answer {
    #[ts(type = "number")]
    pub revision: u64,
    pub rows: Found,
    /// So many rows more there are than were asked for.
    pub more: usize,
    pub whole: Whole,
    /// Pages whose file could not be read, by name: what they say is missing here (F5). Mostly there is none.
    pub not_read: Vec<NotRead>,
    /// By what `LinksTo` was narrowed, with the names the pages have.
    pub filters: Filters,
    /// Conditions of a query that were not run, while the others were.
    pub left_out: Vec<LeftOut>,
    /// So many values were of another kind than what they were compared with, so they did not fit.
    pub mismatched: usize,
    /// Other questions, offered where this one is not run as it is written.
    pub alternatives: Vec<(queries::Alternative, page::SearchFor)>,
    /// The day for which a query was answered (F1).
    pub as_of: Option<Day>,
    /// Of a query that was run: how its rows are to be shown.
    pub arranged: Option<Box<Arranged>>,
}

/// How the results of a query stand, and what is said of them beside themselves.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Arranged {
    /// All fields that what was found has, also those that are not shown or only left-out rows have.
    pub available: Vec<Field>,
    /// The filter is wrong in some row, so it keeps all.
    pub filter_off: Option<crate::formula::Wrong>,
    /// So many fit before a filter; nothing: there is none that works.
    pub unfiltered: Option<usize>,
    pub view: View,
    /// Above a result stands what it is under.
    pub ways: bool,
    /// The results of a page stand under its name.
    pub by_page: bool,
    pub order: Vec<SortBy>,
    pub group: Option<Field>,
    /// The groups with most results come first.
    pub largest_first: bool,
    pub sample: Option<usize>,
    /// So many there are, each counted once, also if it stands in several groups; as `more` it says nothing while it is
    /// `StillLooking`.
    pub results: usize,
    /// So many fit, before a sample was taken.
    pub matches: usize,
    /// How it would look if the block had none of our own properties.
    pub plain: AnswerLook,
    /// Of a table, those that it has.
    pub columns: Vec<Field>,
    /// Those that somebody has chosen.
    pub chosen: Option<Vec<Field>>,
    pub totals: Vec<Totalled>,
    /// All of them; none if nobody groups. The rows stand in their order, `Group.shown` of each.
    pub groups: Vec<Group>,
    /// Of a table, for each row that is shown a cell for each column.
    pub cells: Vec<Vec<Cell>>,
    /// The same as one writes it there. `None`: nobody can write in this cell.
    pub written: Vec<Vec<Option<InCell>>>,
    /// Of a table of blocks, for each row that is shown: is its box ticked? `None`: it is no task. A cancelled one counts as
    /// ticked, as the act that ticks opens it again.
    pub ticked: Vec<Option<bool>>,
    /// For each page that is shown: what stands on it before the blocks, if something of it can be seen.
    pub heads: Vec<Option<BlockId>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Group {
    /// The same for the same group in the next answer, and no other has it; not to be shown.
    pub key: String,
    /// What its results have in common. Nothing: they have nothing there.
    pub of: Cell,
    pub results: usize,
    pub shown: usize,
    pub totals: Vec<Totalled>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Totalled {
    pub of: TotalOf,
    /// Nothing: there was nothing to count.
    pub value: String,
    /// So many values can't be counted.
    pub left_out: usize,
}

pub type Cell = Vec<Piece>;

/// Words, or a link to a page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Piece {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub wrong: Option<crate::formula::Wrong>,
    pub words: String,
    #[ts(as = "Option<page::PageName>")]
    pub page: Option<String>,
    /// Of a cloze: to be seen only by who asks for it.
    pub covered: bool,
}

impl Answer {
    /// Whoever was told the other one knows this already.
    pub(crate) fn adds_nothing_to(&self, told: &Answer) -> bool {
        // the first rows are none of news to one who has them, and perhaps more
        let is_early = self.whole == Whole::StillLooking && self.rows == told.rows;
        is_early || Answer { revision: told.revision, ..self.clone() } == *told
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct NotRead {
    pub page: PageId,
    #[ts(as = "page::PageName")]
    pub name: String,
    pub why: String,
}

/// A change of a query, to be handed in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Proposal {
    pub letters: rules::Letters,
    /// To stand there instead.
    pub text: String,
    /// What the block says now.
    pub print: Print,
    /// Logseq has no word for it, so all of the query is in Tine's language then.
    pub leaves_logseq: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Found {
    Kinds(Vec<crate::PropertyKind>),
    Conditions(Box<queries::Builder>),
    /// `Err`: the change can't be made, for this part of the query if one is named.
    Proposed(Result<Proposal, String>),
    Names(Vec<Name>),
    /// Of each name that was asked for, in that order: its shortest unmistakable ending, or the whole.
    Endings(Vec<String>),
    /// By page, days first and the newest first, then by name (F7). If a query says how they are sorted: in that order, and
    /// those of a page that stand together are a section.
    Blocks(Vec<Section>),
    Used(Vec<Used>),
    Outline(Outline),
    Around(Around),
    Text(String),
    InColumn(Vec<InColumn>),
    Taken(Taken),
    Printed(Printable),
    Quotes(Vec<Quote>),
    /// The query is not run, and this is why.
    NotRun(NotRun),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct InColumn {
    pub page: PageId,
    /// `None`: it is the page that says it.
    pub block: Option<BlockId>,
    /// `InCell::was`.
    pub was: Print,
    /// It is found too, but stands within another result and is no row (`Hit.inside`).
    pub inside: bool,
}

/// What stands round a page (chapter 04). Of `below` and `tagged` at most as many as were asked for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Around {
    /// Its other names that are no page of their own.
    #[ts(as = "Vec<page::PageName>")]
    pub aliases: Vec<String>,
    /// The other pages of its group: they share a name, but are never blended.
    pub others: Vec<Name>,
    /// The other files that claim its own name, as they are called (Q-second-file).
    #[ts(as = "Vec<page::PageName>")]
    pub same_name: Vec<String>,
    /// `Shed` and `Shed/Tools` for `Shed/Tools/Saw`, the topmost first, whether or not they are there.
    pub above: Vec<Name>,
    pub below: Vec<Name>,
    /// Those that have it in their `tags`, by any of its names.
    pub tagged: Vec<Name>,
}

/// What an `id::` leads to. As long as not all pages are read, or if one can't be, the block may be missing here and the count
/// too small.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Quote {
    pub id: GivenId,
    /// `None`: no block has it.
    pub of: Option<Quotable>,
    /// So many blocks refer to it or embed it, as `RefersTo` lists them.
    pub refers: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Quotable {
    pub page: PageId,
    pub block: BlockId,
    /// The words it has now, for an act on it.
    pub print: Print,
    /// The places in it are counted as JavaScript counts.
    pub says: Quoted,
}

/// Something written in so many blocks, in the spelling used most.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Used {
    pub words: String,
    pub blocks: usize,
    /// As in `Name`.
    pub begins: bool,
}

/// Which page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum OutlineOf {
    /// The one that this name leads to at the time.
    Named(#[ts(as = "page::PageName")] String),
    /// This one, however it is called.
    Page(PageId),
}

/// A page as an outline, to draw something else from it than the page: the favorites. Who writes in it is shown the page.
/// Always all of it, however few rows are asked for: what is made from it would be wrong with less.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Outline {
    /// `None`: there is no such page.
    pub page: Option<PageId>,
    pub rows: Vec<OutlineRow>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct OutlineRow {
    /// With the words it has now, for an act that takes it away.
    pub block: BlockId,
    pub print: Print,
    pub depth: u16,
    pub folded: bool,
    pub is: Kept,
    /// It says nothing else.
    pub asks: Option<Asks>,
}

/// A name that leads to a page, or would if there were one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Name {
    #[ts(as = "page::PageName")]
    pub name: String,
    /// It is another name of the page with this one, or in `Named` another spelling of the day.
    #[ts(as = "Option<page::PageName>")]
    pub alias_of: Option<String>,
    /// `None`: it exists only because something links to it.
    pub page: Option<PageId>,
    /// Its page has been read, and nothing stands on it.
    pub is_empty: bool,
    pub is_day: bool,
    /// Only where these names are an answer of their own.
    pub icon: Option<Icon>,
    /// It has not in it what was typed, but sounds like it (`Asked::by_sound`); mostly `None`.
    pub by_sound: Option<BySound>,
    /// It begins as was meant by what was typed, also by its sound: Enter may take it (Q68). Only where `typed` was asked for.
    pub begins: bool,
    /// So many blocks are its linked references, by whichever of its names (Q32); in `BesideLinksTo`: in so many entries.
    pub links: usize,
}

/// How what was typed fits a Chinese name by its Pinyin (chapter 07).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
pub enum BySound {
    /// The name, or one of its parts after a slash, begins so.
    Begins,
    Holds,
}

/// Blocks of one page, in its order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Section {
    pub page: PageId,
    #[ts(as = "page::PageName")]
    pub name: String,
    pub is_day: bool,
    pub blocks: Vec<Hit>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Hit {
    /// The page's head, if its properties fit.
    pub block: BlockId,
    /// Its `id::`.
    pub id: Option<GivenId>,
    /// 200 letters of what a user reads of it, without signs of the markup, to choose by; where it can be written in, the
    /// page itself is shown. They are the first ones, or, if what was sought stands only further down, those around it.
    pub words: String,
    /// Where in `words` the sought ones stand: from, to, counted as JavaScript counts.
    pub marks: Vec<(usize, usize)>,
    /// Only for `Mentions`: where the name stands. The first of them are those of `marks`, the others stand further down.
    pub mentions: Vec<Mentioned>,
    /// What it stands under, the topmost first.
    pub above: Vec<Above>,
    /// What a query found directly under it, and under that: shown within it, and no hits of their own.
    pub inside: Vec<BlockId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Mentioned {
    pub letters: Letters,
    /// Brackets round it would make a link there and change nothing else.
    pub can_link: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Above {
    pub block: BlockId,
    /// The beginning of its first line, as it reads.
    pub words: String,
}

/// Was everything looked at (F5)?
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Whole {
    Yes,
    /// These are the first rows; the answer with all of them, and how many they are, comes next.
    StillLooking,
    /// After the start some pages are still unread.
    StillReading,
}
