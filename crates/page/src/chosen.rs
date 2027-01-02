//! How what was chosen from a menu is written (chapters 03, 04, 05).
use crate::{GivenId, Kind, link_to, meaning, tag_to};
use rules::{Block, BlockId, PageId};
use serde::{Deserialize, Serialize};
use std::ops::Range;
use ts_rs::TS;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Chosen {
    /// A link to the page of this name.
    Page(#[ts(as = "crate::PageName")] String),
    Tag(#[ts(as = "crate::PageName")] String),
    /// A link to the block with this `id::`. If it has none yet, it stands on this page and gets this one.
    Block {
        id: GivenId,
        without: Option<(PageId, BlockId)>,
    },
    /// Of a code block; may be empty.
    Language(String),
    Box(Boxed),
    Placeholder(Placeholder),
    /// The name of a property; its value comes next.
    Property(String),
    /// One thing in the value of a property.
    Value(String),
    Signs(Signs),
}

/// Signs that are written with the cursor in them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Signs {
    /// `((`
    BlockLink,
    /// Of a code block, with the cursor where its language is written.
    Code,
    EmbedBlock,
    EmbedPage,
    /// In the sentence.
    Formula,
    /// On lines of its own.
    FormulaBlock,
    /// `[[`
    PageLink,
    /// `::`, on a line of its own; in Org `#+` there, or a line in the drawer (`drawer_line`).
    Property,
    Query,
    /// Two columns, a head and a row.
    Table,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Boxed {
    Caution,
    Center,
    Example,
    Important,
    Note,
    Pinned,
    Quote,
    Tip,
    Verse,
    Warning,
}

/// What a template fills in where it is used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Placeholder {
    CurrentPage,
    Time,
    Today,
    Tomorrow,
    Yesterday,
}

/// The text in front of the cursor, and the one behind it, which come in place of this part of the block.
pub fn chosen(block: &Block, kind: Kind, part: &Range<usize>, what: &Chosen) -> (String, String) {
    let all = |text: String| (text, String::new());
    let line = block.text()[..part.start].rsplit('\n').next().unwrap_or_default();
    let indent = &line[..line.len() - line.trim_start().len()];
    // it has its lines for itself: what stands beside it in the line goes above and below
    let apart = |before: String, behind: String| {
        let rest = block.text()[part.end..].split('\n').next().unwrap_or_default();
        let above = if line.trim().is_empty() { String::new() } else { format!("\n{indent}") };
        let below = if rest.trim().is_empty() { String::new() } else { format!("\n{indent}") };
        (above + &before, behind + &below)
    };
    let lines = |first: String, last: &str| apart(format!("{first}\n{indent}"), format!("\n{indent}{last}"));
    let round = |before: &str, behind: &str| (before.to_owned(), behind.to_owned());
    match what {
        Chosen::Page(name) => all(link_to(name)),
        Chosen::Tag(name) => all(tag_to(name)),
        Chosen::Block { id, .. } => all(id.reference(false)),
        Chosen::Language(name) => {
            let begun = &block.text()[part.start..];
            let mut code = meaning(block, kind).code.into_iter();
            let own = code.find(|c| c.lines.start <= part.start && part.start < c.lines.end);
            let is_closed =
                own.is_some_and(|c| !block.text()[c.body.end.min(c.lines.end)..c.lines.end].trim().is_empty());
            let is_fence = begun.starts_with("```") || begun.starts_with("~~~");
            let (first, signs) = if kind == Kind::Org && !(is_fence && is_closed) {
                (format!("#+BEGIN_SRC {name}").trim_end().to_owned(), "#+END_SRC")
            } else {
                let signs = if begun.starts_with('~') { "~~~" } else { "```" };
                (format!("{signs}{name}"), signs)
            };
            if is_closed { all(first) } else { lines(first, signs) }
        }
        Chosen::Box(name) => {
            let name = format!("{name:?}").to_uppercase();
            lines(format!("#+BEGIN_{name}"), &format!("#+END_{name}"))
        }
        Chosen::Property(name) if kind == Kind::Org => {
            let sign = if block.text()[part.start..].starts_with("#+") { "#+" } else { ":" };
            all(format!("{sign}{name}: "))
        }
        Chosen::Property(name) => {
            let mut new = block.text().to_owned();
            let one = format!("{name}: ");
            new.replace_range(part.clone(), &one);
            let is_in_front =
                meaning(&block.saying(new.clone()), kind).front_matter(&new).is_some_and(|f| f.contains(&part.start));
            all(if is_in_front { one } else { format!("{name}:: ") })
        }
        Chosen::Value(said) => {
            let sign = block.text()[part.start..].chars().next().unwrap_or(':');
            all(format!("{sign} {said}"))
        }
        Chosen::Placeholder(what) => all(format!("<% {} %>", what.name())),
        Chosen::Signs(Signs::BlockLink) => round("((", "))"),
        Chosen::Signs(Signs::Code) => {
            let (first, last) = if kind == Kind::Org { ("#+BEGIN_SRC ", "#+END_SRC") } else { ("```", "```") };
            apart(first.to_owned(), format!("\n{indent}\n{indent}{last}"))
        }
        Chosen::Signs(Signs::EmbedBlock) => round("{{embed ((", "))}}"),
        Chosen::Signs(Signs::EmbedPage) => round("{{embed [[", "]]}}"),
        Chosen::Signs(Signs::Formula) => round("$", "$"),
        Chosen::Signs(Signs::FormulaBlock) => lines("$$".to_owned(), "$$"),
        Chosen::Signs(Signs::PageLink) => round("[[", "]]"),
        Chosen::Signs(Signs::Property) => apart(if kind == Kind::Org { "#+" } else { "::" }.to_owned(), String::new()),
        Chosen::Signs(Signs::Query) => round("{{query ", "}}"),
        Chosen::Signs(Signs::Table) => {
            let rule = if kind == Kind::Org { "|--+--|" } else { "| --- | --- |" };
            apart("| ".to_owned(), format!(" |  |\n{indent}{rule}\n{indent}|  |  |"))
        }
    }
}

impl Placeholder {
    fn name(self) -> &'static str {
        match self {
            Placeholder::CurrentPage => "current page",
            Placeholder::Time => "time",
            Placeholder::Today => "today",
            Placeholder::Tomorrow => "tomorrow",
            Placeholder::Yesterday => "yesterday",
        }
    }
}
