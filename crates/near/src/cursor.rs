use crate::utf16::{OnScreen, Said};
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

/// The letters that are selected, with the cursor at one end. What another puts between them is not among them (R4).
#[derive(Clone, Debug)]
pub(crate) struct Picked {
    pub(crate) runs: Vec<Run>,
    /// The cursor stands before them, not behind them.
    pub(crate) is_before: bool,
    /// They began where a line does when they were selected.
    begins_line: bool,
}

impl Picked {
    pub(crate) fn new(said: Option<&Said>, runs: Vec<Run>, is_before: bool) -> Self {
        let begins_line = said.and_then(|said| Some((said, said.place_of(&runs)?))).is_some_and(|(said, part)| {
            let before = said.words(OnScreen::of(0)..part.start);
            before.is_empty() || before.ends_with('\n')
        });
        Picked { runs, is_before, begins_line }
    }

    pub(crate) fn of(&self, letters: &[Run]) -> Vec<Run> {
        self.of_these_or(letters, |_| false)
    }
    /// In the order of `letters`; of some it is known without looking.
    fn of_these_or(&self, letters: &[Run], is_picked: impl Fn(&Run) -> bool) -> Vec<Run> {
        let mut picked = self.runs.clone();
        picked.sort_unstable_by_key(|r| r.first);
        let end = |r: &Run| r.first.plus(r.len);
        let mut found = Vec::new();
        for run in letters {
            if is_picked(run) {
                found.push(*run);
                continue;
            }
            let from = picked.partition_point(|p| end(p) <= run.first);
            found.extend(picked[from..].iter().take_while(|p| p.first < end(run)).map(|p| {
                let first = p.first.max(run.first);
                Run::new(first, end(p).min(end(run)).since(first))
            }));
        }
        found
    }

    /// What he himself has put between them since is selected with them, as the blanks when lines of code go further in; and if
    /// they began where a line does, so are the blanks he has put before that.
    pub(crate) fn takes_his_own(&mut self, said: &Said, me: u32) {
        let Some(part) = said.place_of(&self.runs) else { return };
        let before = said.words(OnScreen::of(0)..part.start);
        let line = before.rfind('\n').map_or(0, |at| at + 1);
        let only_blanks = before[line..].bytes().all(|b| matches!(b, b' ' | b'\t'));
        let from = if self.begins_line && only_blanks { OnScreen::behind(&before[..line]) } else { part.start };
        self.runs = self.of_these_or(&said.letters(from..part.end), |run| run.first.writer() == me);
    }
}
