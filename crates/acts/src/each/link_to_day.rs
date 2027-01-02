use super::Act;
use crate::draft::{Done, Draft, Stop};
use crate::{Reason, Type};
use page::Day;
use rules::{PageId, Spot};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A link to a day at the spot, called as this graph calls its days. Without a day: the one whose page this is (06).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct LinkToDay {
    pub spot: Spot,
    pub day: Option<Day>,
}

impl Act for LinkToDay {
    fn pages(&self) -> Vec<PageId> {
        vec![self.spot.page]
    }
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        let day = match (self.day, draft.directory) {
            (Some(day), _) => day,
            (None, Some(directory)) => directory.day_of(self.spot.page).ok_or(Stop::Refused(Reason::NoDay))?,
            (None, None) => return Err(Stop::NotHere),
        };
        let text = format!("[[{}]]", day.name(draft.settings));
        Type { spot: self.spot, text, instead_of: None }.act(draft)
    }
}
