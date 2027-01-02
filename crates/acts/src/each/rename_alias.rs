use super::Act;
use crate::draft::{Done, Draft, Stop};
use crate::uses::Seek;
use crate::{Reason, What};
use page::{Answer, name_key};
use queries::Rename;
use rules::PageId;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Another name of a page becomes another one: in its line of aliases, and where links use it. The page and its file keep
/// theirs (chapter 04).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct RenameAlias {
    pub page: PageId,
    #[ts(as = "page::PageName")]
    pub alias: String,
    #[ts(as = "page::PageName")]
    pub name: String,
    /// He has been told what else would lead there (`Reason::NameIsLinked`).
    pub is_sure: bool,
}

impl Act for RenameAlias {
    on_its_page!();
    no_own_text!();

    fn act(&self, draft: &mut Draft) -> Done {
        let directory = draft.directory.ok_or(Stop::NotHere)?;
        draft.page(self.page)?;
        let refused = |reason| Err(Stop::Refused(reason));
        let (old, new) = (self.alias.trim(), self.name.trim());
        if new.trim_matches('/').is_empty() {
            return refused(Reason::NoName);
        }
        if directory.is_a_day(new) {
            return refused(Reason::DaysKeepTheirNames);
        }
        let is_it = |alias: &String| name_key(alias) == name_key(old);
        if new == old || !directory.aliases_of(self.page).iter().any(is_it) {
            return Ok(());
        }
        let Answer::Is(who) = directory.page_named(new) else { return Err(Stop::NotHere) };
        let says_something = |p: &PageId| draft.pages.get(*p).is_some_and(|p| p.file.is_some() || !p.says_nothing());
        if let Some(other) = who.filter(|p| *p != self.page && says_something(p)) {
            return refused(Reason::NameIsTaken(other));
        }
        let rename = Rename::of_alias(old, new, &draft.settings.properties);
        let is_new = (who != Some(self.page)).then_some(new);
        let uses = draft.uses(&Seek::new(rename, is_new.into_iter()))?;
        if uses.leads > 0 && !self.is_sure {
            let on = uses.leads_on.iter().filter_map(|p| directory.name_of(*p)).map(str::to_owned).collect();
            let again = Box::new(What::RenameAlias(RenameAlias { is_sure: true, ..self.clone() }));
            return refused(Reason::NameIsLinked { again, name: new.to_owned(), links: uses.leads, on });
        }
        // one that it has already is not said twice
        draft.alias_is(self.page, old, is_new)?;
        draft.relinks(uses)
    }
}
