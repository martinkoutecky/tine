use super::Act;
use crate::draft::{Done, Draft, Stop};
use crate::uses::Seek;
use crate::{Reason, Told, What};
use page::{Answer, Directory, FileFor, name_key, set_title};
use queries::Rename;
use rules::{By, Change, PageId, Pages};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The page gets another name, and with it every page under it, their files, and all that carries the name: links, tags,
/// aliases, properties (chapter 04).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct RenamePage {
    pub page: PageId,
    #[ts(as = "page::PageName")]
    pub name: String,
    /// He has been told what else would lead there (`Reason::NameIsLinked`).
    pub is_sure: bool,
    /// The page and those under it may become one with these, which have the name (`Reason::WouldMerge`).
    pub into: Vec<PageId>,
    /// The page takes the name from the one that has it as an alias (`Reason::NameIsAlias`).
    pub takes_alias: bool,
    /// It is called so by its title already, as another page is (`Reason::TitleIsTaken`), and had this name before; its
    /// links and its file have it still.
    #[ts(as = "Option<page::PageName>")]
    pub had: Option<String>,
}

/// Of whatever makes a page be called otherwise.
const OF_A_NAME: &[(By, &str)] = &[
    (By::Page, "its title is looked for, and what is named by it"),
    (By::Graph, "every place that uses the name is written anew"),
];

impl Act for RenamePage {
    on_its_page!();
    no_own_text!();

    fn costs_more(&self) -> &'static [(By, &'static str)] {
        OF_A_NAME
    }
    fn act(&self, draft: &mut Draft) -> Done {
        let directory = draft.directory.ok_or(Stop::NotHere)?;
        draft.page(self.page)?;
        let refused = |reason| Err(Stop::Refused(reason));
        let new = self.name.trim();
        let called = directory.name_of(self.page).ok_or(Stop::NotHere)?;
        let old = self.had.as_deref().unwrap_or(called);
        if new.trim_matches('/').is_empty() {
            return refused(Reason::NoName);
        }
        let has_old = self.had.as_ref().and_then(|had| directory.whose_own(had));
        if let Some(other) = has_old.filter(|p| *p != self.page && !says_nothing(&draft.pages, *p)) {
            return refused(Reason::NameIsTaken(other)); // whose the links with that name are now
        }
        // two files of one day may become one, as those of any other name
        let is_same = directory.own_name_of(self.page).is_some_and(|own| name_key(own) == name_key(new));
        let is_day = directory.day_of(self.page).is_some() || directory.is_a_day(new);
        if is_day && (!is_same || self.into.is_empty()) {
            return refused(Reason::DaysKeepTheirNames);
        }
        if new == old && self.into.is_empty() {
            return Ok(());
        }
        draft.follow(self, old).map(drop)
    }
}

/// The page is called by its title, so it had the new name as soon as that was typed; now the user has left the title, and
/// what carried the old name follows: its file, the pages under it, the links (chapter 04).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Retitle {
    pub page: PageId,
    /// Its name before the title was changed.
    #[ts(as = "page::PageName")]
    pub old: String,
}

impl Act for Retitle {
    on_its_page!();
    no_own_text!();

    fn costs_more(&self) -> &'static [(By, &'static str)] {
        OF_A_NAME
    }
    fn act(&self, draft: &mut Draft) -> Done {
        let directory = draft.directory.ok_or(Stop::NotHere)?;
        draft.page(self.page)?;
        let new = directory.own_name_of(self.page).ok_or(Stop::NotHere)?;
        // a day is called by its date
        if new == self.old || directory.day_of(self.page).is_some() || directory.is_a_day(&self.old) {
            return Ok(());
        }
        let taken = || {
            let (name, old) = (new.to_owned(), self.old.clone());
            Stop::Refused(Reason::TitleIsTaken { page: self.page, name, old })
        };
        if !directory.others_of_name(self.page).is_empty() {
            return Err(taken());
        }
        // a name that is another page's now is not followed
        let Answer::Is(has_old) = directory.page_named(&self.old) else { return Err(Stop::NotHere) };
        if has_old.is_some_and(|p| p != self.page && !says_nothing(&draft.pages, p)) {
            return Ok(());
        }
        // whoever links to the new name is led here already: there is nothing to ask, but he is told if that is new
        let rename = RenamePage {
            page: self.page,
            name: new.to_owned(),
            is_sure: true,
            into: vec![],
            takes_alias: false,
            had: None,
        };
        let links = draft.follow(&rename, &self.old).map_err(|stop| match stop {
            Stop::Refused(Reason::WouldMerge { .. } | Reason::NameIsTaken(_) | Reason::NameIsAlias { .. }) => taken(),
            stop => stop,
        })?;
        let had_it = directory.whose_alias(new).filter(|other| *other != self.page);
        if let Some(from) = had_it.and_then(|other| directory.name_of(other)).filter(|_| links > 0) {
            draft.told.push(Told::LinksTurn { name: new.to_owned(), from: from.to_owned(), links });
        }
        Ok(())
    }
}

/// The page gets its old title back after one that another page has: links and file have kept the old name (`TitleIsTaken`),
/// and those with the other name are the other page's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PutTitleBack {
    pub page: PageId,
    #[ts(as = "page::PageName")]
    pub title: String,
}

impl Act for PutTitleBack {
    on_its_page!();
    fn has_own_text(&self) -> bool {
        false // the notice has it, and the page is called so elsewhere
    }
    fn act(&self, draft: &mut Draft) -> Done {
        let directory = draft.directory.ok_or(Stop::NotHere)?;
        if let Some(other) = directory.whose_files(&self.title).into_iter().find(|p| *p != self.page) {
            return Err(Stop::Refused(Reason::NameIsTaken(other)));
        }
        let head = draft.at(self.page, 0)?;
        let patches = set_title(&head.page, &self.title);
        draft.patch(&head, patches);
        Ok(())
    }
}

impl Draft<'_> {
    /// The page was called `old` until now. Answers with how many links had the new name before.
    fn follow(&mut self, wish: &RenamePage, old: &str) -> Done<u32> {
        let draft = self;
        let (page, new) = (wish.page, wish.name.trim());
        let directory = draft.directory.ok_or(Stop::NotHere)?;
        let refused = |reason| Err(Stop::Refused(reason));
        let has_alias = has_as_alias(directory, &draft.pages, page, new);
        if let Some(of) = has_alias.filter(|of| !wish.takes_alias && !wish.into.contains(of)) {
            let merge = Box::new(RenamePage { into: vec![of], ..wish.clone() });
            let take = Box::new(RenamePage { takes_alias: true, ..wish.clone() });
            let of = directory.name_of(of).unwrap_or_default().to_owned();
            return refused(Reason::NameIsAlias { of, merge, take });
        }
        // links that change say the name by which that page is called
        let is_agreed = |of: &PageId| wish.into.contains(of);
        let into = wish.whose(directory, &draft.pages, page, new).filter(is_agreed);
        let new = into.and_then(|of| directory.own_name_of(of)).unwrap_or(new);
        let rename = Rename::new(old, new, &draft.settings.properties);
        let Answer::Is(mut renamed) = directory.renamed(|name| rename.name(name)) else { return Err(Stop::NotHere) };
        renamed.retain(|(p, _)| *p != page); // perhaps it is called so already
        // where links lead while no page is there: nothing that could go into another, or needs the name beside it
        let is_new = |name: &str| name_key(name) == name_key(new) || directory.whose_own(name).is_some();
        renamed.retain(|(page, name)| !(says_nothing(&draft.pages, *page) && is_new(name)));
        renamed.insert(0, (page, new.to_owned()));
        if name_key(new) == name_key(old) {
            renamed.retain(|(page, _)| !wish.into.contains(page)); // of two files of one name the one that stays
        }
        let (mut merged, mut goes_on) = (vec![], vec![]);
        for (page, name) in renamed {
            match wish.whose(directory, &draft.pages, page, &name) {
                Some(into) => merged.push((page, into)),
                None => goes_on.push((page, name)),
            }
        }
        for (page, into) in &merged {
            // it would have to go away and stay
            if goes_on.iter().any(|(p, _)| p == into) || merged.iter().any(|(p, _)| p == into) {
                return refused(Reason::NameIsTaken(*into));
            }
            let kind = |page: PageId| draft.pages.get(page).filter(|p| p.file.is_some()).map(|p| p.kind());
            if kind(*page).zip(kind(*into)).is_some_and(|(one, other)| one != other) {
                return refused(Reason::OtherSyntax(*into));
            }
        }
        if merged.iter().any(|(_, into)| !wish.into.contains(into)) {
            let into: Vec<PageId> = merged.iter().map(|(_, into)| *into).collect();
            let names = into.iter().filter_map(|p| directory.name_of(*p)).map(str::to_owned).collect();
            return refused(Reason::WouldMerge { again: Box::new(RenamePage { into, ..wish.clone() }), names });
        }
        let file = |(page, name): &(PageId, String)| {
            let old = draft.pages.get(*page)?.file.clone()?;
            Some((old.clone(), directory.file_beside(&old, name)?)).filter(|(old, new)| old != new)
        };
        let to_file = |(page, into): &(PageId, PageId)| {
            draft.pages.get(*page)?.file.clone().zip(draft.pages.get(*into)?.file.clone())
        };
        let files = goes_on.iter().filter_map(file).chain(merged.iter().filter_map(to_file)).collect();
        let rename = rename.with_files(files);
        for (page, name) in &goes_on {
            if let Some(reason) = is_in_use(directory, &draft.pages, *page, name) {
                return refused(reason);
            }
        }
        // links to a page that stays lead there as before
        let uses = draft.uses(&Seek::new(rename, goes_on.iter().map(|(_, name)| name.as_str())))?;
        if uses.leads > 0 && !wish.is_sure && !wish.takes_alias {
            let on = uses.leads_on.iter().filter_map(|p| directory.name_of(*p)).map(str::to_owned).collect();
            let again = Box::new(What::RenamePage(RenamePage { is_sure: true, ..wish.clone() }));
            return refused(Reason::NameIsLinked { again, name: new.to_owned(), links: uses.leads, on });
        }
        if let Some(of) = has_alias.filter(|_| wish.takes_alias) {
            draft.alias_is(of, new, None)?;
        }
        for (page, name) in goes_on {
            goes(draft, directory, page, name)?;
        }
        let leads = uses.leads;
        draft.relinks(uses)?;
        merged.into_iter().try_for_each(|(page, into)| draft.merges(page, into))?;
        Ok(leads)
    }
}

impl RenamePage {
    /// The page that this one becomes one with if it gets the name. Of two that have it already, the one that is meant.
    fn whose(&self, directory: &Directory, pages: &Pages, page: PageId, name: &str) -> Option<PageId> {
        let is_other = |p: &PageId| *p != page && !says_nothing(pages, *p);
        let files = directory.whose_files(name);
        let mut others = files.iter().copied().filter(is_other);
        let meant = files.iter().copied().find(|p| is_other(p) && self.into.contains(p));
        // called so already by its title, it may be the first of the two itself
        let is_called_so = page == self.page && self.had.is_some();
        let own = || if is_called_so { others.next() } else { directory.whose_own(name).filter(is_other) };
        let by_alias = || has_as_alias(directory, pages, page, name).filter(|_| page != self.page || !self.takes_alias);
        meant.or_else(own).or_else(by_alias)
    }
}

fn says_nothing(pages: &Pages, page: PageId) -> bool {
    pages.get(page).is_none_or(|p| p.file.is_none() && p.says_nothing())
}

/// Another page that has the name as an alias, and none has it as its own. One on which nothing stands, looked at once or
/// left by an Undo, doesn't count.
fn has_as_alias(directory: &Directory, pages: &Pages, page: PageId, name: &str) -> Option<PageId> {
    let Answer::Is(Some(alias)) = directory.page_named(name) else { return None };
    let is_own = directory.whose_own(name).is_some_and(|own| own != page && !says_nothing(pages, own));
    (alias != page && !is_own && !says_nothing(pages, alias)).then_some(alias)
}

/// Why the page can't have this name.
fn is_in_use(directory: &Directory, pages: &Pages, page: PageId, name: &str) -> Option<Reason> {
    let Some(file) = pages.get(page)?.file.as_ref() else {
        return (directory.file_for(name) == FileFor::LeftOut).then_some(Reason::NameLeftOut);
    };
    let Some(new) = directory.file_beside(file, name) else { return Some(Reason::NameLeftOut) };
    match directory.file_at(&new) {
        Some(taken) if taken != page => Some(Reason::NameIsTaken(taken)),
        // another writing of the same name: not every drive tells the two apart (M6)
        Some(_) if new != *file => Some(Reason::OnlyCapitalsDiffer),
        _ => None,
    }
}

/// Its name, its file, which stays in its folder, and its title.
fn goes(draft: &mut Draft, directory: &Directory, id: PageId, name: String) -> Done {
    let page = draft.page(id)?.clone();
    if let Some(file) =
        page.file.as_ref().and_then(|file| directory.file_beside(file, &name)).filter(|f| page.file.as_ref() != Some(f))
    {
        draft.make(Change::File { page: id, file: Some(file) });
    }
    let head = draft.at(id, 0)?;
    let patches = set_title(&head.page, &name);
    draft.patch(&head, patches);
    draft.make(Change::Name { page: id, name });
    Ok(())
}

impl Draft<'_> {
    /// Every place that uses the old name gets the new one; those where it can't be written are told of.
    pub(crate) fn relinks(&mut self, uses: &crate::Uses) -> Done {
        let (mut stay, mut pages) = (0, vec![]);
        for id in &uses.pages {
            let page = self.page(*id)?.clone();
            let (kind, before) = (page.kind(), stay);
            for block in uses.seek.blocks(&page) {
                let Some(found) = self.find(*id, block.id)? else { continue };
                let renamed = uses.seek.rename.text(found.block(), kind);
                stay += renamed.stay;
                self.patch(&found, renamed.patches);
            }
            if stay > before {
                pages.push(page::own_name(&page));
            }
        }
        if stay > 0 {
            self.told.push(Told::OldNameStays { places: stay, pages });
        }
        Ok(())
    }
}
