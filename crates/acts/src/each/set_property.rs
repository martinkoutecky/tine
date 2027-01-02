use super::{Act, NewDate, SetDate};
use crate::Reason;
use crate::draft::{Done, Draft, Stop};
use crate::found::Found;
use page::{
    Answer, DateKind, GivenId, Moment, Property, PropertyName, When, name_key, own_name, properties_of_page,
    set_property,
};
use rules::{BlockId, By, PageId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A property of a block or of the page gets this value, or goes (05). The value stands on one line. `scheduled` and
/// `deadline` of a block are its dates (`SetDate`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SetProperty {
    pub page: PageId,
    /// `None`: of the page.
    pub block: Option<BlockId>,
    pub name: PropertyName,
    /// `None`: it goes.
    pub value: Option<String>,
    /// As in `Add`: a block becomes a comment by its `tine.quote`.
    pub sent: Option<Moment>,
}

impl Act for SetProperty {
    on_its_page!();
    fn has_own_text(&self) -> bool {
        true
    }
    fn costs_more(&self) -> &'static [(By, &'static str)] {
        super::READS_BELOW
    }
    fn act(&self, draft: &mut Draft) -> Done {
        if self.name.is_empty() {
            return Err(Stop::Refused(Reason::NoName));
        }
        let mut dates = [DateKind::Scheduled, DateKind::Deadline].into_iter();
        if let Some((block, which)) = self.block.zip(dates.find(|date| date.as_property() == self.name)) {
            let to = match &self.value {
                None => NewDate::Off,
                Some(text) => NewDate::When(When::typed(text).ok_or(Stop::Refused(Reason::NoDate))?),
            };
            return SetDate { page: self.page, blocks: vec![block], which, to }.act(draft);
        }
        let value = self.value.as_ref().map(|value| {
            let lines = value.split(['\n', '\r']).map(str::trim).filter(|line| !line.is_empty());
            lines.collect::<Vec<_>>().join(" ")
        });
        if self.name == PropertyName::ID
            && let Some(old) = self.said(draft)?
            && value.as_deref().map(GivenId::of) != Some(GivenId::of(&old))
            && draft.links_to(&GivenId::of(&old)).ok_or(Stop::NotHere)? > 0
        {
            let block = self.block.map_or_else(|| draft.page(self.page).map(|page| page.head().id), Ok)?;
            return Err(Stop::Refused(Reason::IsReferredTo(block)));
        }
        if self.name == PropertyName::TEMPLATE
            && let Some(wanted) = value.as_deref().filter(|name| !name.is_empty())
            && self.said(draft)?.as_deref().map(name_key) != Some(name_key(wanted))
        {
            // what another program or a typing hand has put there twice stays; `template_named` says which one counts
            match draft.directory.ok_or(Stop::NotHere)?.template_named(wanted, &draft.pages) {
                Answer::NotYet => return Err(Stop::NotHere),
                Answer::Is(Some((page, block))) => {
                    let page = draft.directory.and_then(|d| d.name_of(page)).unwrap_or_default().to_owned();
                    return Err(Stop::Refused(Reason::TemplateIsTaken { name: wanted.to_owned(), page, block }));
                }
                Answer::Is(None) => {}
            }
        }
        match self.block {
            Some(block) => self.of_block(draft, block, value.as_deref())?,
            None => self.of_page(draft, value.as_deref())?,
        }
        if self.said(draft)? == value {
            return Ok(());
        }
        let is_id = self.name == PropertyName::ID;
        Err(Stop::Refused(if is_id { Reason::NoFreeId } else { Reason::DoesNotReadBack }))
    }
}

impl SetProperty {
    /// The value there is now.
    fn said(&self, draft: &mut Draft) -> Done<Option<String>> {
        let value = |p: &Property| p.value.trim().to_owned();
        Ok(match self.block {
            Some(block) => self.found(draft, block)?.meaning().property(&self.name).map(value),
            None => properties_of_page(draft.page(self.page)?).iter().find(|p| p.name == self.name).map(value),
        })
    }

    fn found(&self, draft: &mut Draft, block: BlockId) -> Done<Found> {
        let found = draft.find(self.page, block)?.filter(|f| !f.is_head());
        found.ok_or(Stop::Refused(Reason::ChangedSince(block)))
    }

    fn of_block(&self, draft: &mut Draft, block: BlockId, value: Option<&str>) -> Done {
        let found = self.found(draft, block)?;
        draft.patch(&found, set_property(found.block(), found.kind(), &self.name, value));
        if self.name == PropertyName::QUOTE && value.is_some() {
            draft.dated(self.page, block, self.sent)?;
        }
        draft.formed(self.page, block)
    }

    fn of_page(&self, draft: &mut Draft, value: Option<&str>) -> Done {
        let page = draft.page(self.page)?.clone();
        draft.say_of_page(self.page, &self.name, value)?;
        // the links would not follow (04): that is `RenamePage`
        if own_name(draft.page(self.page)?) != own_name(&page) {
            let directory = draft.directory.ok_or(Stop::NotHere)?;
            if directory.day_of(self.page).is_none() {
                return Err(Stop::Refused(Reason::RenamesPage));
            }
        }
        Ok(())
    }
}
