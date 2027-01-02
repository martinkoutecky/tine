//! What he has allowed a plugin. It is held here, by what a line of the plugin needs and by what it is handed; and in the
//! authority, which holds each change to the limits that are given along from here (13, T11). Nowhere else.
use super::lines::{FromPlugin, On, Says, Whole, WhyNot};
use authority::{Block, BlockId, Page, PageId};
use authority::{MayChange, Press, Seen, Snapshot};
use page::print_of;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) enum Reach {
    Nothing,
    /// The one it is run on.
    Block,
    /// The one it is run on.
    Page,
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Allowed {
    pub(crate) reads: Reach,
    pub(crate) changes: Reach,
}

pub(crate) enum Needs {
    Nothing,
    /// To change the notes.
    Changes,
}

pub(crate) fn needs(line: &FromPlugin) -> Needs {
    match line {
        FromPlugin::Adds(_) => Needs::Nothing,
        FromPlugin::Change { .. } => Needs::Changes,
    }
}

/// Where a press was.
/// What the press is for, as it stands now.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Place {
    page: Option<PageId>,
    block: Option<BlockId>,
}

impl Place {
    pub(crate) fn of(graph: &Snapshot, press: &Press) -> Self {
        let Some((page, block)) = press.page.zip(press.block) else { return Place { page: press.page, block: None } };
        // it may have been moved to another page since
        match graph.pages.block(page, block) {
            Some((page, _)) => Place { page: Some(page.id), block: Some(block) },
            None => Place { page: Some(page), block: None },
        }
    }
}

impl Allowed {
    /// The limits of a change because of a press for this.
    pub(crate) fn limits(self, Place { page, block }: Place) -> Result<MayChange, WhyNot> {
        match self.changes {
            Reach::Nothing => Err(WhyNot::NotAllowed),
            Reach::Block => {
                page.zip(block).map(|(page, block)| MayChange::Block { page, block }).ok_or(WhyNot::Nowhere)
            }
            Reach::Page => page.map(MayChange::Page).ok_or(WhyNot::Nowhere),
            Reach::All => Ok(MayChange::Everything),
        }
    }

    pub(crate) fn handed(self, graph: &Snapshot, Place { page, block }: Place) -> On {
        let there = page.and_then(|page| graph.pages.get(page));
        let says = |page: &Page, block: &Block| Says {
            seen: Seen { block: block.id, print: print_of(block, page.kind()) },
            depth: block.depth,
            text: block.text().to_owned(),
        };
        let one = there.zip(block).filter(|_| self.reads >= Reach::Block);
        let one = one.and_then(|(page, block)| Some(says(page, &page.row()[page.position(block)?])));
        let whole = there.filter(|_| self.reads >= Reach::Page).map(|page| Whole {
            name: graph.directory.name_of(page.id).unwrap_or(&page.name).to_owned(),
            head: page.head().text().to_owned(),
            blocks: page.blocks().map(|block| says(page, block)).collect(),
        });
        On { page, block, says: one, whole }
    }
}
