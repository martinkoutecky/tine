use super::Act;
use crate::draft::{Done, Draft, Stop};
use crate::{Cursor, Indent, Outdent};
use page::{code_nested, nested};
use rules::{BlockId, Letters, PageId, Spot, Stand};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Tab, or Shift+Tab (`out`), with the cursor in a block: a line of a list in its text goes below the one above it, or out
/// again; in code each line with selected letters stands further in, or out; anywhere else it is `Indent` or `Outdent` of `block`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Nest {
    pub spot: Spot,
    /// Selected letters of the block, from the spot on.
    pub over: Option<Letters>,
    /// The block whose bullet he sees, which is moved else: in an embed's first row the one that holds the embed.
    pub page: PageId,
    pub block: BlockId,
    pub out: bool,
}

impl Act for Nest {
    fn pages(&self) -> Vec<PageId> {
        vec![self.spot.page, self.page]
    }
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        match draft.stand(self.spot) {
            Stand::NotHeld(_) => return Err(Stop::NotHere),
            Stand::Never => {}
            Stand::At { page, position, at } => {
                let found = draft.at(page, position)?;
                let part = self.over.as_ref().and_then(|l| found.part(&l.runs)).unwrap_or(at..at);
                if let Some(patches) = code_nested(found.block(), found.kind(), part, self.out) {
                    let begins = patches.iter().find(|p| p.part == (at..at)).map(|p| p.text.len());
                    draft.patch(&found, patches);
                    if let (Some(step), None) = (begins, &self.over) {
                        // he writes on behind them
                        let now = draft.at(page, position)?;
                        draft.cursor = Some(Cursor::At(now.spot(at + step)));
                    }
                    return Ok(());
                }
                if let Some(patches) = nested(found.block(), found.kind(), at, self.out) {
                    draft.patch(&found, patches);
                    return Ok(());
                }
            }
        }
        let (page, blocks) = (self.page, vec![self.block]);
        if self.out { Outdent { page, blocks }.act(draft) } else { Indent { page, blocks }.act(draft) }
    }
}
