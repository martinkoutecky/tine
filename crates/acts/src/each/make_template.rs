use super::{Act, SetProperty};
use crate::Reason;
use crate::draft::{Done, Draft, Stop};
use page::PropertyName;
use rules::{BlockId, By, PageId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The block is a template of this name from now on, and stays where it is (05).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct MakeTemplate {
    pub page: PageId,
    pub block: BlockId,
    /// `None`: it is none any more.
    pub name: Option<String>,
    /// Else only what stands under it is inserted.
    pub with_parent: bool,
}

impl MakeTemplate {
    fn sets(&self, name: PropertyName, value: Option<String>) -> SetProperty {
        SetProperty { page: self.page, block: Some(self.block), name, value, sent: None }
    }
    fn both(&self) -> [SetProperty; 2] {
        let without = (self.name.is_some() && !self.with_parent).then(|| "false".to_owned());
        [self.sets(PropertyName::TEMPLATE, self.name.clone()), self.sets(PropertyName::TEMPLATE_WITH_PARENT, without)]
    }
}

impl Act for MakeTemplate {
    on_its_page!();
    fn has_own_text(&self) -> bool {
        true
    }
    fn costs_more(&self) -> &'static [(By, &'static str)] {
        super::READS_BELOW
    }
    fn act(&self, draft: &mut Draft) -> Done {
        if self.name.as_ref().is_some_and(|name| name.trim().is_empty()) {
            return Err(Stop::Refused(Reason::NoName));
        }
        self.both().iter().try_for_each(|one| one.act(draft))
    }
}
