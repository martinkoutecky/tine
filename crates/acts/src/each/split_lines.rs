use super::Act;
use crate::Cursor;
use crate::draft::{Done, Draft, without};
use page::Piece;
use rules::{BlockId, By, Change, Letters, PageId, Place, Run, Spot, Stand};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Each line of the block becomes a block, side by side; the first stays the block it was (C13).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SplitLines {
    pub page: PageId,
    pub block: BlockId,
}

impl Act for SplitLines {
    on_its_page!();
    no_own_text!();

    fn costs_more(&self) -> &'static [(By, &'static str)] {
        super::READS_BELOW
    }
    /// A new block is called by the line end in front of its line, so that window and core call it the same also if they
    /// don't see the same lines, and it takes that along: a cursor at the start of a line stays with the line.
    fn act(&self, draft: &mut Draft) -> Done {
        let Some(found) = draft.find(self.page, self.block)? else { return Ok(()) };
        let (block, text, said) = (found.block().clone(), found.block().text(), found.meaning());
        let (pieces, own) = page::pieces(&block, found.kind());
        // the first one stays; in the head none does, as that is what stands before the blocks
        let stay = usize::from(!found.is_head());
        if pieces.len() <= stay {
            return Ok(());
        }
        let runs = |part| block.letters(part);
        let kept: Vec<Run> = own.iter().cloned().flat_map(runs).collect();
        let words: Vec<Run> = pieces.iter().flat_map(|p| runs(p.text.clone())).collect();
        // what stands before the first line parts it from lines of the block's own, if there are any
        let is_parted = !found.is_head() && own.iter().any(|o| o.start < pieces[0].from);
        let from = if is_parted { pieces[0].from } else { 0 };
        let gone = without(&without(&runs(from..text.len()), &words), &kept);
        let place = if draft.is_root(&found) {
            Place { page: found.page.id, under: Some(block.id), after: None } // where they stay in view (C15)
        } else {
            Place { page: found.page.id, under: found.parent(), after: (stay == 1).then_some(block.id) }
        };

        let mut new = Vec::new();
        for Piece { from, .. } in pieces[stay..].iter().rev() {
            let line_end = block.behind(*from);
            let id = line_end.map_or_else(|| draft.stamps.block(), BlockId);
            draft.puts(self.page, place, id);
            let Some(now) = draft.find(place.page, block.id)? else { return Ok(()) };
            let tail: Vec<Run> =
                line_end.map(|l| Run::new(l, 1)).into_iter().chain(now.block().all_behind(line_end)).collect();
            let to = Spot { page: place.page, block: id, behind: None };
            draft.make(Change::Take { letters: found.these(without(&tail, &kept)), to });
            new.push(id);
        }
        if !gone.is_empty() {
            draft.make(Change::Erase { letters: Letters { runs: gone, ..found.these(vec![]) } });
        }

        // no cursor will leave them all, so all get now what is due then
        draft.formed(place.page, block.id)?;
        if !found.is_head() {
            draft.clocked(place.page, block.id, said.state.as_ref().map(|s| s.0))?;
        }
        for id in new.into_iter().rev() {
            draft.formed(place.page, id)?;
            draft.written_by(place.page, id, said.author())?;
            draft.clocked(place.page, id, None)?;
        }
        if let Cursor::At(spot) = draft.wish.given.cursor
            && let Stand::At { page, position, at } = draft.stand(spot)
        {
            let block = &draft.page(page)?.row()[position];
            draft.cursor = Some(Cursor::At(Spot { page, block: block.id, behind: block.behind(at) }));
        }
        Ok(())
    }
}
