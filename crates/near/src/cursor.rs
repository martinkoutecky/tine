use page::State;
use rules::{BlockId, PageId, Run, Spot};

/// The one cursor of a window.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Cursor {
    pub(crate) section: u32,
    pub(crate) spot: Spot,
    /// The block of its row: where the letter stands behind which it is.
    pub(crate) row: BlockId,
    pub(crate) came: Came,
    /// The user put it there or writes there: so it stays also in the text of an embed (W9).
    pub(crate) is_chosen: bool,
}

/// The block as the cursor found it, for the wish `leave` (C7).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Came {
    pub(crate) page: PageId,
    pub(crate) block: BlockId,
    pub(crate) state: Option<State>,
    /// As `Leave` has it.
    pub(crate) astray: u32,
    /// An act of this window was done since with the cursor in it, or has put the cursor there (W3).
    pub(crate) wrote: bool,
}

/// The letters that are selected, with the cursor at one end. What comes to stand between them is not among them (R4).
#[derive(Clone, Debug)]
pub(crate) struct Picked {
    pub(crate) runs: Vec<Run>,
    /// The cursor stands before them, not behind them.
    pub(crate) is_before: bool,
}

impl Picked {
    pub(crate) fn of(&self, letters: &[Run]) -> Vec<Run> {
        let both = |a: &Run, b: &Run| {
            let (first, end) = (a.first.max(b.first), a.first.plus(a.len).min(b.first.plus(b.len)));
            (first < end).then(|| Run::new(first, end.since(first)))
        };
        letters.iter().flat_map(|a| self.runs.iter().filter_map(move |b| both(a, b))).collect()
    }
}
