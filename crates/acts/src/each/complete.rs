use super::Act;
use crate::draft::{Done, Draft};
use crate::{Cursor, Erase};
use page::{Chosen, Kind, PropertyName, Signs, chosen, drawer_line, place_of, set_property};
use rules::{Change, Letters, PageId, Spot, Stand};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// What was begun is exchanged for what was chosen from the menu under it (16, W12): a step of its own, together with the
/// `id::` that a block may need for the link to it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Complete {
    /// In front of the signs with which it was begun.
    pub at: Spot,
    /// These signs, the words, and what closed them; none, if it was not begun but chosen elsewhere.
    pub letters: Letters,
    pub into: Chosen,
    /// A blank comes behind a link, if there is none (02).
    pub with_blank: bool,
}

impl Act for Complete {
    fn pages(&self) -> Vec<PageId> {
        let mut pages = vec![self.at.page];
        if let Chosen::Block { without: Some((page, _)), .. } = &self.into {
            pages.push(*page);
        }
        pages
    }
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        let Some(into) = self.found(draft)? else { return Ok(()) };
        let Some(found) = draft.find(self.at.page, self.at.block)? else { return Ok(()) };
        let part = if self.letters.runs.is_empty() {
            let Stand::At { at, .. } = draft.stand(self.at) else { return Ok(()) };
            at..at
        } else {
            let Some(part) = place_of(found.block(), &self.letters.runs) else { return Ok(()) };
            part
        };
        let is_property = into == Chosen::Signs(Signs::Property) && found.kind() == Kind::Org;
        if is_property && (!found.is_head() || found.meaning().has_drawer(found.block().text())) {
            Erase { letters: self.letters.clone() }.act(draft)?;
            let Some(found) = draft.find(self.at.page, self.at.block)? else { return Ok(()) };
            let (patch, to) = drawer_line(found.block());
            draft.patch(&found, [patch]);
            let Some(now) = draft.find(self.at.page, self.at.block)? else { return Ok(()) };
            draft.cursor = Some(Cursor::At(now.spot(to)));
            return Ok(());
        }
        let (mut before, behind) = chosen(found.block(), found.kind(), &part, &into);
        let is_link = matches!(into, Chosen::Page(_) | Chosen::Tag(_) | Chosen::Block { .. });
        // at the end of a line comes what is written next, whatever stands in the lines below
        let is_blank = |c: char| c.is_whitespace() && c != '\n';
        if self.with_blank && is_link && !found.block().text()[part.end..].starts_with(is_blank) {
            before.push(' ');
        }
        let run = draft.stamps.take(before.len() + behind.len());
        let last = run.first.plus(before.len() as u32 - 1);
        draft.make(Change::Type { spot: self.at, first: run.first, text: before + &behind });
        // the language of code that is empty yet: one writes on in its first line
        let below = &found.block().text()[part.end..];
        let line = below.strip_prefix('\n').and_then(|b| b.split_once('\n')).map(|(line, _)| line.trim().is_empty());
        let goes_in = matches!(into, Chosen::Language(_)) && behind.is_empty() && line == Some(true);
        let last = if goes_in { found.block().behind(part.end + 1) } else { Some(last) };
        draft.cursor = Some(Cursor::At(Spot { behind: last, ..self.at }));
        Erase { letters: self.letters.clone() }.act(draft)
    }
}

impl Complete {
    /// The block that is linked to has its id now; `None`: it is gone, and what was typed stays as it is.
    fn found(&self, draft: &mut Draft) -> Done<Option<Chosen>> {
        let Chosen::Block { id, without: Some((page, block)) } = &self.into else { return Ok(Some(self.into.clone())) };
        let Some(found) = draft.find(*page, *block)?.filter(|f| !f.is_head()) else { return Ok(None) };
        let has = found.meaning().id();
        if has.is_none() {
            let patch = set_property(found.block(), found.kind(), &PropertyName::ID, Some(id.as_written()));
            draft.patch(&found, patch);
        }
        Ok(Some(Chosen::Block { id: has.unwrap_or_else(|| id.clone()), without: None }))
    }
}
