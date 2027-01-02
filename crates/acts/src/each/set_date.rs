use super::Act;
use crate::Reason;
use crate::draft::{Done, Draft, Stop};
use crate::found::Found;
use page::{DateKind, Day, When, set_date};
use rules::{BlockId, PageId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The blocks are scheduled for a day or get a deadline, or lose it (06). It is chosen in a calendar that stood open for a
/// while: the date goes to those of them that are still there, with whatever words they have by now, or nowhere, and that is
/// said (S158).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SetDate {
    pub page: PageId,
    pub blocks: Vec<BlockId>,
    pub which: DateKind,
    pub to: NewDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum NewDate {
    Off,
    /// Another day; each block keeps the time of day and the repetition it has.
    Day(Day),
    When(When),
}

impl Act for SetDate {
    on_its_page!();
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        for found in there(draft, self.page, &self.blocks)? {
            let when = match &self.to {
                NewDate::Off => None,
                NewDate::When(when) => Some(*when),
                NewDate::Day(day) => {
                    let said = found.meaning();
                    let mut dates = said.dates.iter().filter_map(|d| d.as_date());
                    let old = dates.find(|(which, _)| *which == self.which).map(|(_, when)| when);
                    Some(old.map_or(When { day: *day, time: None, repeat: None }, |old| When { day: *day, ..old }))
                }
            };
            draft.patch(&found, set_date(found.block(), found.kind(), self.which, when.as_ref()));
        }
        Ok(())
    }
}

/// Those of the blocks that are still there; refused if there is none.
pub(super) fn there(draft: &mut Draft, page: PageId, blocks: &[BlockId]) -> Done<Vec<Found>> {
    let mut there = vec![];
    for block in blocks {
        there.extend(draft.find(page, *block)?.filter(|f| !f.is_head()));
    }
    match (there.is_empty(), blocks.first()) {
        (true, Some(first)) => Err(Stop::Refused(Reason::ChangedSince(*first))),
        _ => Ok(there),
    }
}
