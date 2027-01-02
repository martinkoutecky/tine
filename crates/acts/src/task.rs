//! What the acts on the state of a task share.
use crate::Reason;
use crate::draft::{Done, Draft, Stop};
use page::{State, finish_repeat, set_state};
use rules::{BlockId, PageId};

/// The state in which a task begins, by the user's habit.
pub(crate) fn open(draft: &Draft) -> State {
    if draft.settings.later_now { State::Later } else { State::Todo }
}

pub(crate) fn set(
    draft: &mut Draft,
    page: PageId,
    blocks: &[BlockId],
    to: impl Fn(Option<State>) -> Option<State>,
) -> Done {
    blocks.iter().try_for_each(|block| set_one(draft, page, *block, &to))
}

fn set_one(draft: &mut Draft, page: PageId, block: BlockId, to: &impl Fn(Option<State>) -> Option<State>) -> Done {
    let Some(found) = draft.find(page, block)?.filter(|f| !f.is_head()) else { return Ok(()) };
    let before = found.meaning().state.map(|s| s.0);
    let to = to(before);
    // finishing a task whose date repeats does not close it, by whatever way (06)
    let again = if to == Some(State::Done) && before != to {
        finish_repeat(found.block(), found.kind(), open(draft), draft.wish.given.time)
            .map_err(|_| Stop::Refused(Reason::NoNextTime(block)))?
    } else {
        None
    };
    match again {
        Some(patches) => draft.patch(&found, patches),
        None => {
            let patch = set_state(found.block(), found.kind(), to);
            draft.patch(&found, patch);
        }
    }
    draft.stays_before_words(&found)?;
    draft.clocked(page, block, before)
}
