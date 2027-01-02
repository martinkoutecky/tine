use super::rename_field::other_column;
use super::{Act, NewDate, SetDate, SetProperty};
use crate::Reason;
use crate::draft::{Done, Draft, Stop};
use crate::found::Found;
use crate::task;
use page::{
    DateKind, Field, InCell, Print, Priority, PropertyName, State, When, are_same_names, has_property, set_priority,
    set_tags, set_words, written, written_of_page,
};
use rules::{BlockId, By, PageId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Cells of a table say something else (09): one that was written in, or several that were pasted into, filled or cleared.
/// All of it or nothing: if one can't take what it is to say, or says something else than when it was seen, no block changes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SetCells {
    pub cells: Vec<NewCell>,
    /// A whole column goes with them.
    pub off: Option<ColumnOff>,
}

/// What the block that shows the table says of this column goes too. A formula that uses it stays, and says what it lacks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ColumnOff {
    pub page: PageId,
    pub block: BlockId,
    pub name: PropertyName,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct NewCell {
    pub page: PageId,
    /// `None`: it is the page's.
    pub block: Option<BlockId>,
    pub field: Field,
    /// What stood there when it was opened (`page::written`).
    pub was: Print,
    /// Or what the same hand has written there since: the answer that says so may still be on its way.
    pub or: Option<String>,
    /// As one writes it there. Nothing: it goes.
    pub to: String,
}

/// Which cell could not be written, and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct NotInCell {
    pub page: PageId,
    pub block: Option<BlockId>,
    pub field: Field,
    pub why: WhyNotInCell,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum WhyNotInCell {
    /// It says something else by now.
    Changed,
    /// Its block is gone.
    Gone,
    /// It is worked out or kept by a program.
    OnlyShown,
    /// Two of the cells are the same, and were to say different things.
    TwoValues,
    /// The file would say something else.
    ReadsOtherwise,
    /// A tag that was to go is a word of the sentence (S154).
    InSentence,
    NoDate,
    NoState,
    NoPriority,
}

/// First the words, for a tag may come behind them, and last the state: a task that is done may take its date on.
fn turn(field: &Field) -> u8 {
    match field {
        Field::Title => 0,
        Field::Property(_) => 1,
        Field::Tags => 2,
        Field::Scheduled | Field::Deadline => 3,
        Field::Priority => 4,
        _ => 5,
    }
}

impl Act for SetCells {
    fn pages(&self) -> Vec<PageId> {
        let mut pages: Vec<_> =
            self.cells.iter().map(|cell| cell.page).chain(self.off.iter().map(|o| o.page)).collect();
        pages.sort();
        pages.dedup();
        pages
    }
    /// Of one block it is always one file. Several may have to wait for theirs; what was pasted is still where it was copied.
    fn has_own_text(&self) -> bool {
        self.off.is_none()
            && self.cells.windows(2).all(|two| (two[0].page, two[0].block) == (two[1].page, two[1].block))
    }
    fn costs_more(&self) -> &'static [(By, &'static str)] {
        super::READS_BELOW
    }
    fn act(&self, draft: &mut Draft) -> Done {
        let mut cells: Vec<&NewCell> = Vec::with_capacity(self.cells.len());
        let mut known = std::collections::HashMap::new();
        for cell in &self.cells {
            match known.insert((cell.page, cell.block, &cell.field), &cell.to) {
                None => cells.push(cell),
                Some(to) if *to == cell.to => {}
                Some(_) => return Err(cell.refused(WhyNotInCell::TwoValues)),
            }
            let now = cell.now(draft)?;
            if now.was != cell.was && cell.or.as_ref() != Some(&now.text) {
                return Err(cell.refused(WhyNotInCell::Changed));
            }
        }
        cells.sort_by_key(|cell| turn(&cell.field));
        cells.into_iter().try_for_each(|cell| cell.set(draft))?;
        match &self.off {
            Some(ColumnOff { page, block, name }) => other_column(draft, *page, *block, name, None),
            None => Ok(()),
        }
    }
}

impl NewCell {
    fn refused(&self, why: WhyNotInCell) -> Stop {
        let NewCell { page, block, field, .. } = self.clone();
        Stop::Refused(Reason::NotInCell(Box::new(NotInCell { page, block, field, why })))
    }

    /// `None`: it is the page's.
    fn found(&self, draft: &mut Draft) -> Done<Option<Found>> {
        let Some(block) = self.block else { return Ok(None) };
        let found = draft.find(self.page, block)?.ok_or_else(|| self.refused(WhyNotInCell::Gone))?;
        Ok(Some(found).filter(|found| !found.is_head()))
    }

    fn now(&self, draft: &mut Draft) -> Done<InCell> {
        let now = match self.found(draft)? {
            Some(found) => written(found.block(), found.kind(), &self.field, &draft.settings.properties),
            None => written_of_page(draft.page(self.page)?, &self.field),
        };
        now.ok_or_else(|| self.refused(WhyNotInCell::OnlyShown))
    }

    fn set(&self, draft: &mut Draft) -> Done {
        let (page, to) = (self.page, self.to.trim());
        let found = self.found(draft)?;
        let is_so = |now: &str| match (&self.field, &found) {
            (Field::Tags, _) => are_same_names(now, to),
            // blanks around lines are no words
            (Field::Title, _) => now.lines().map(str::trim_end).eq(to.lines().map(str::trim_end)),
            _ => now == to.split(['\n', '\r']).map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" "),
        };
        // a line without a value says nothing, and goes too
        let has_line = |name| match &found {
            Some(found) => Ok(has_property(&found.page, found.position, name)),
            None => Ok(has_property(draft.page(page)?, 0, name)),
        };
        let has_empty = matches!(&self.field, Field::Property(name) if to.is_empty() && has_line(name)?);
        if !has_empty && is_so(&self.now(draft)?.text) {
            return Ok(());
        }
        let own = |name: &PropertyName, draft: &mut Draft| {
            let value = Some(to.to_owned()).filter(|to| !to.is_empty());
            let block = found.as_ref().map(Found::id);
            let done = SetProperty { page, block, name: name.clone(), value, sent: None }.act(draft);
            done.map_err(|stop| match stop {
                Stop::Refused(Reason::DoesNotReadBack) => self.refused(WhyNotInCell::ReadsOtherwise),
                Stop::Refused(Reason::NoDate) => self.refused(WhyNotInCell::NoDate),
                stop => stop,
            })
        };
        let Some(block) = &found else {
            let name = if let Field::Property(name) = &self.field { name } else { &PropertyName::TAGS };
            return own(name, draft);
        };
        match &self.field {
            Field::Title => draft.patch(block, set_words(block.block(), block.kind(), to)),
            Field::Tags => {
                let patches = set_tags(block.block(), block.kind(), to, &draft.settings.properties);
                draft.patch(block, patches.ok_or_else(|| self.refused(WhyNotInCell::InSentence))?);
            }
            Field::Property(name) => return own(name, draft),
            Field::Scheduled | Field::Deadline => {
                let which = if self.field == Field::Scheduled { DateKind::Scheduled } else { DateKind::Deadline };
                let to = match When::typed(to) {
                    _ if to.is_empty() => NewDate::Off,
                    Some(when) => NewDate::When(when),
                    None => return Err(self.refused(WhyNotInCell::NoDate)),
                };
                return SetDate { page, blocks: vec![block.id()], which, to }.act(draft);
            }
            Field::Priority => {
                let to = Some(to).filter(|to| !to.is_empty());
                let to = to.map(|to| Priority::of_word(to).ok_or_else(|| self.refused(WhyNotInCell::NoPriority)));
                draft.patch(block, set_priority(block.block(), block.kind(), to.transpose()?));
                return Ok(());
            }
            Field::State => {
                let to = Some(to).filter(|to| !to.is_empty());
                let to = to.map(|to| State::of_word(to).ok_or_else(|| self.refused(WhyNotInCell::NoState)));
                let to = to.transpose()?;
                return task::set(draft, page, &[block.id()], |_| to);
            }
            Field::Due | Field::Page | Field::Formula(_) => return Err(self.refused(WhyNotInCell::OnlyShown)),
        }
        // words may be read as signs of a block, a tag not as one, and a name can have what ends it
        if !is_so(&self.now(draft)?.text) {
            return Err(self.refused(WhyNotInCell::ReadsOtherwise));
        }
        draft.formed(page, block.id())
    }
}
