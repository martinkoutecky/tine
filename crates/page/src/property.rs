//! The names of properties (chapter 05), and which of them Logseq and this program keep for themselves (P9).
use crate::names::name_key;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use ts_rs::TS;

/// The name of a property. Two spellings are one name if they differ only by letter case, or by hyphen, underscore and blank.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(from = "String", into = "String")]
#[ts(type = "{ readonly \"the name of a property\": never }")]
pub struct PropertyName(Cow<'static, str>);

impl PropertyName {
    pub const ALIAS: Self = Self::own("alias");
    pub const ALIASES: Self = Self::own("aliases");
    pub const AUTHOR: Self = Self::own("tine.author");
    pub const BACKGROUND: Self = Self::own("background-color");
    pub const CLOSED: Self = Self::own("closed");
    pub const COLLAPSED: Self = Self::own("collapsed");
    pub const DEADLINE: Self = Self::own("deadline");
    pub const FAVORITES: Self = Self::own("tine.favorites");
    pub const FILTERS: Self = Self::own("filters");
    pub const HEADING: Self = Self::own("heading");
    pub const ICON: Self = Self::own("tine.icon");
    pub const ID: Self = Self::own("id");
    /// By it a block is a point of a numbered list.
    pub const NUMBERED: Self = Self::own("logseq.order-list-type");
    /// The words a comment is about; it makes the block a comment (11).
    pub const QUOTE: Self = Self::own("tine.quote");
    /// The page arranges what shows with today (06).
    pub const JOURNAL_SECTIONS: Self = Self::own("tine.journal-sections");
    pub const LOGSEQS_ICON: Self = Self::own("icon");
    pub const SCHEDULED: Self = Self::own("scheduled");
    /// Whether the page may be published (15).
    pub const PUBLIC: Self = Self::own("public");
    /// When a message of a comment's thread was written, in UTC (11).
    pub const SENT: Self = Self::own("tine.date");
    pub const TAGS: Self = Self::own("tags");
    /// The name of the template that the block is.
    pub const TEMPLATE: Self = Self::own("template");
    /// `false`: only what stands under it is inserted.
    pub const TEMPLATE_WITH_PARENT: Self = Self::own("template-including-parent");
    pub const TITLE: Self = Self::own("title");

    const fn own(name: &'static str) -> Self {
        PropertyName(Cow::Borrowed(name))
    }

    pub fn of(spelled: &str) -> Self {
        // Logseq reads custom_id and custom-id as id. Property.spelled keeps the file's spelling.
        let key = name_key(spelled).replace(['_', ' '], "-");
        if key == "custom-id" { Self::ID } else { PropertyName(Cow::Owned(key)) }
    }

    /// The one spelling that stands for all; also the name of the page to which it leads.
    pub fn as_page(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn whose(&self) -> Option<Whose> {
        let of_the_row = |(_, names): &&(Whose, &[&str])| names.contains(&self.as_page());
        let by_tool = || {
            let is_of = |tools: &[&str]| tools.iter().any(|tool| self.0.starts_with(tool));
            let of_a_block = is_of(&["tine."]).then_some(Whose::OfBlock);
            of_a_block.or(is_of(&["tine/", "logseq."]).then_some(Whose::Kept))
        };
        OWN.iter().find(of_the_row).map(|(whose, _)| *whose).or_else(by_tool)
    }

    /// Kept by programs for themselves: its line is not in the row, and nobody is offered it (05).
    pub fn is_bookkeeping(&self) -> bool {
        matches!(self.whose(), Some(Whose::OfBlock | Whose::Kept))
    }

    /// Logseq or this program reads something in it; it leads to no page.
    pub fn is_own(&self) -> bool {
        self.whose().is_some()
    }

    /// Says something of a block, never of the page of which it is the first.
    pub(crate) fn is_of_block(&self) -> bool {
        self.whose() == Some(Whose::OfBlock)
    }

    /// Kept by programs, but what a reader sees goes by it: how it looks, folds and is arranged, and what a comment is about.
    /// Whatever isn't named here may hold anything.
    pub fn is_drawn_by(&self) -> bool {
        let name = self.as_page();
        let of_a_view = name.strip_prefix("tine.").map(|n| n.trim_start_matches("page-").trim_start_matches("block-"));
        DRAWN_BY.contains(&name) || of_a_view.is_some_and(|name| VIEW.contains(&name))
    }

    /// Belonged to its block alone, and goes when that is joined to another (02). Every other line comes along, or the join is
    /// refused.
    pub fn goes_with_its_block(&self) -> bool {
        let name = self.as_page();
        let of_a_view = name.strip_prefix("tine.").map(|n| n.trim_start_matches("page-").trim_start_matches("block-"));
        GOES.contains(&name) || of_a_view.is_some_and(|name| VIEW.contains(&name))
    }
}

impl From<&str> for PropertyName {
    fn from(spelled: &str) -> Self {
        PropertyName::of(spelled)
    }
}

impl From<String> for PropertyName {
    fn from(spelled: String) -> Self {
        PropertyName::of(&spelled)
    }
}

impl From<PropertyName> for String {
    fn from(name: PropertyName) -> Self {
        name.0.into_owned()
    }
}

/// How the programs hold it with a property of theirs.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Whose {
    /// Kept for themselves, and only of a block; so is every other name that begins with `tine.`.
    OfBlock,
    /// Kept for themselves; so is every other name that begins with `logseq.`.
    Kept,
    /// The user writes it and sees it.
    Users,
}

/// All of them. The first two groups are Logseq's `hidden-built-in-properties`, those of its cards, and `filters` (05), and the icon of a page (04).
const OWN: [(Whose, &[&str]); 3] = [
    (
        Whose::OfBlock,
        &[
            "background-color",
            "card-ease-factor",
            "card-last-interval",
            "card-last-reviewed",
            "card-last-score",
            "card-next-schedule",
            "card-repeats",
            "collapsed",
            "doing",
            "done",
            "heading",
            "hl-color",
            "hl-page",
            "hl-stamp",
            "hl-type",
            "id",
            "later",
            "logseq.order-list-type",
            "now",
            "query-properties",
            "query-sort-by",
            "query-sort-desc",
            "query-table",
            "todo",
        ],
    ),
    (Whose::Kept, &["created-at", "filters", "last-modified-at", "ls-type", "tine.icon", "updated-at"]),
    (
        Whose::Users,
        &[
            "alias",
            "aliases",
            "background-image",
            "exclude-from-graph-view",
            "file",
            "file-path",
            "filetags",
            "icon",
            "macro",
            "public",
            "tags",
            "template",
            "template-including-parent",
            "title",
        ],
    ),
];

/// How it is shown, its fold, its place in a list, who wrote it and when, and how well it was remembered as a card. Not what
/// leads somewhere or holds words of the user's, as the passage of a comment, a highlight's place or a formula do.
const GOES: [&str; 19] = [
    "background-color",
    "card-ease-factor",
    "card-last-interval",
    "card-last-reviewed",
    "card-last-score",
    "card-next-schedule",
    "card-repeats",
    "collapsed",
    "created-at",
    "filters",
    "heading",
    "last-modified-at",
    "logseq.order-list-type",
    "query-properties",
    "query-sort-by",
    "query-sort-desc",
    "query-table",
    "tine.author",
    "updated-at",
];

const DRAWN_BY: [&str; 15] = [
    "background-color",
    "collapsed",
    "heading",
    "id",
    "logseq.order-list-type",
    "query-properties",
    "query-sort-by",
    "query-sort-desc",
    "query-table",
    "tine.author",
    "tine.date",
    "tine.direction",
    "tine.icon",
    "tine.quote",
    "tine.resolved",
];

/// The same of a table, board or grid, behind `tine.`; for one of the two parts of an answer with `page-` or `block-` (08, 09).
const VIEW: [&str; 13] = [
    "breadcrumbs",
    "col-aggregates",
    "col-widths",
    "columns",
    "group-by",
    "group-field",
    "header",
    "match-scope",
    "result-kinds",
    "sample",
    "sort",
    "table-widths",
    "view",
];
