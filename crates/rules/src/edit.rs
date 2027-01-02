use crate::{BlockId, PageId, Run, Stamp};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A position: behind a letter, or at the start of a block. `page` and `block` say where the letter stood when the spot
/// was taken; the spot goes with the letter, wherever that goes (R2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub struct Spot {
    pub page: PageId,
    pub block: BlockId,
    pub behind: Option<Stamp>,
}

/// A stretch of text as the set of its letters, not as two ends (R4). `page` and `block` say where they stood when they
/// were seen; they are found wherever they went.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Letters {
    pub page: PageId,
    pub block: BlockId,
    pub runs: Vec<Run>,
}

/// Where a block stands: under a block or at the top, behind a sister and all that is under her, or as the first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Place {
    pub page: PageId,
    pub under: Option<BlockId>,
    pub after: Option<BlockId>,
}

/// A block to be put. The depth counts from the place: the first has 0. Its letters are one run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Fresh {
    pub id: BlockId,
    pub depth: u16,
    pub text: String,
    pub first: Stamp,
}

impl Fresh {
    pub fn empty(id: BlockId) -> Self {
        Fresh { id, depth: 0, text: String::new(), first: id.0 }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Change {
    /// New letters. In a block that is not there they wake or make it (R5).
    Type { spot: Spot, first: Stamp, text: String },
    /// Takes these letters away and no others (R4).
    Erase { letters: Letters },
    /// The letters go to another spot, in the order given, and stay the same letters.
    Take { letters: Letters, to: Spot },
    /// New blocks; one that was there and is removed comes back as it was, at this place.
    Put { place: Place, blocks: Vec<Fresh> },
    /// The blocks go to another place, one behind the other, each with everything under it.
    Move { page: PageId, roots: Vec<BlockId>, place: Place },
    /// Takes away these blocks and no others.
    Remove { page: PageId, blocks: Vec<BlockId> },
    /// Brings back what `Remove` and `Erase` took, where it stood (R3).
    Wake { page: PageId, blocks: Vec<BlockId>, letters: Vec<Letters> },
    /// These whole lines are the block's own and nobody sees them: no act on words reaches them (`Fate::Hidden`).
    Hide { letters: Letters },
    /// They are words again, where they stand.
    Show { letters: Letters },
    /// Whoever names one of these stamps on this page means the other spot (C4): what an act was given and did not use
    /// leads to where it left the cursor, and what it made on another page than the one it was wished for leads there.
    Lead { page: PageId, stamps: Run, to: Spot },
    /// The page has this file from now on, or none any more (R5).
    File { page: PageId, file: Option<String> },
    /// The page is called so from now on, unless a title in its head says otherwise.
    Name { page: PageId, name: String },
}

/// What came of a wish. Its changes are made one after the other, each on what the last has left.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Edit(pub Vec<Change>);

impl Edit {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}
