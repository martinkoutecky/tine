use crate::{GivenId, Kind, link_to, visible};
use rules::Block;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// One of the favorites, as the page that arranges them says it in a bullet (chapter 07).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Kept {
    /// The bullet is a link and nothing else.
    Page(#[ts(as = "crate::PageName")] String),
    /// Or a reference, by the block's `id::`.
    Block(GivenId),
    /// Anything else: its first line.
    Heading(String),
}

impl Kept {
    pub fn of(block: &Block, kind: Kind) -> Kept {
        let words = visible(block, kind);
        let words = words.trim();
        let within = |from: &str, to: &str| words.strip_prefix(from)?.strip_suffix(to);
        let name = within("[[", "]]").filter(|n| !n.trim().is_empty() && !n.contains("[[") && !n.contains("]]"));
        match (name, within("((", "))").map(GivenId::of).filter(GivenId::is_usual)) {
            (Some(name), _) => Kept::Page(name.to_owned()),
            (_, Some(id)) => Kept::Block(id),
            _ => Kept::Heading(words.lines().next().unwrap_or_default().to_owned()),
        }
    }

    /// As the settings of the graph list them: the name of a page, or the id of a block.
    pub(crate) fn listed(said: &str) -> Kept {
        Some(GivenId::of(said)).filter(GivenId::is_usual).map_or_else(|| Kept::Page(said.to_owned()), Kept::Block)
    }

    /// `None`: it is a heading, and that list has none.
    pub(crate) fn in_list(&self) -> Option<&str> {
        match self {
            Kept::Page(name) => Some(name),
            Kept::Block(id) => Some(id.as_written()),
            Kept::Heading(_) => None,
        }
    }

    pub fn written(&self) -> String {
        match self {
            Kept::Page(name) => link_to(name),
            Kept::Block(id) => id.reference(false),
            Kept::Heading(words) => words.lines().collect::<Vec<_>>().join(" "),
        }
    }
}
