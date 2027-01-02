use super::Act;
use crate::draft::{Done, Draft, Stop};
use crate::{Cursor, Erase};
use page::{Kind, without_blank};
use rules::{Change, Letters, PageId, Spot, Stand};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Letters typed at a spot, perhaps in place of others: a selection, or the word as the keyboard had it before.
/// They get the given stamps from the first on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Type {
    pub spot: Spot,
    pub text: String,
    pub instead_of: Option<Letters>,
}

impl Act for Type {
    fn pages(&self) -> Vec<PageId> {
        vec![self.spot.page]
    }
    fn has_own_text(&self) -> bool {
        true
    }
    fn is_of_words(&self) -> bool {
        true
    }
    fn act(&self, draft: &mut Draft) -> Done {
        if matches!(draft.stand(self.spot), Stand::NotHeld(_)) {
            return Err(Stop::NotHere);
        }
        let is_value = self.is_first_of_a_value(draft)?;
        if !self.text.is_empty() {
            let run = draft.stamps.take(self.text.len());
            draft.make(Change::Type { spot: self.spot, first: run.first, text: self.text.clone() });
            draft.cursor = Some(Cursor::At(Spot { behind: Some(run.last()), ..self.spot }));
            if is_value {
                let first = draft.stamps.one();
                draft.make(Change::Type { spot: self.spot, first, text: " ".to_owned() });
            }
        }
        match &self.instead_of {
            Some(letters) => Erase { letters: letters.clone() }.act(draft),
            None => Ok(()),
        }
    }
}

impl Type {
    /// What is typed right behind `mood::` is its value, and needs a blank before it, as in what a template gives. Whoever has
    /// just typed the two colons himself writes `std::vector`; in the lines of an Org drawer there are no words.
    fn is_first_of_a_value(&self, draft: &mut Draft) -> Done<bool> {
        let Stand::At { page, position, at } = draft.stand(self.spot) else { return Ok(false) };
        if self.text.starts_with(char::is_whitespace) || self.instead_of.is_some() {
            return Ok(false);
        }
        let found = draft.at(page, position)?;
        if !found.block().text()[..at].ends_with(':') {
            return Ok(false); // nearly always
        }
        let writer = draft.wish.given.stamps.first.writer();
        let is_own = found.kind() == Kind::Markdown && self.spot.behind.is_some_and(|sign| sign.writer() == writer);
        Ok(!is_own && without_blank(found.block(), found.kind()).contains(&at))
    }
}
