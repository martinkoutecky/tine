//! Acts that change names: where these are used (T4), pages that go to another file (D5), and the names in the settings.
use crate::authority::{Authority, Writer};
use crate::beside::{Job, Work};
use crate::errands::knows_what_went;
use crate::prepare::Waiting;
use crate::settings::Before;
use crate::sheet::Sheet;
use acts::{Reason, RenamePage, Retitle, Seek, Told, Uses, What, goes_without};
use page::{Answer, Kept, Look, ReadOnly, Setting, name_key, own_name};
use rules::{Edit, Page, PageId, Pages};
use std::collections::HashSet;
use std::sync::Arc;
use store::FilePath;

/// Where the names are used that an act asks about.
#[derive(Default)]
pub(crate) enum Sought {
    #[default]
    NotYet,
    UnderWay,
    /// On these pages, when they were so.
    Found(Uses, Pages),
    /// Tine breaks down over that.
    Broke,
}

/// A page that has another file, or another name without having one, by an act which is not decided yet.
pub(crate) struct Gone {
    page: PageId,
    left: Left,
    /// An empty page that had the new file before, or was the last to have one there.
    before: Option<PageId>,
}

impl Gone {
    /// Those whose sheets have changed hands.
    fn pages(&self) -> impl Iterator<Item = PageId> + use<> {
        let left = match self.left {
            Left::Page(left) => Some(left),
            Left::Nothing(_) => None,
        };
        [Some(self.page), left, self.before].into_iter().flatten()
    }
}

/// What stays under the old name.
enum Left {
    /// This page. It has the old file until that is in the trash.
    Page(PageId),
    /// Nothing: there never was a file.
    Nothing(Box<Sheet>),
}

/// What an act has changed here that is taken back if the log can't take it.
#[derive(Default)]
pub(crate) struct Tried {
    gone: Vec<Gone>,
    moved: Vec<(FilePath, FilePath)>,
    pub(crate) settings: Option<Before>,
    /// How the files of these pages are written.
    pub(crate) looks: Vec<(PageId, Arc<Look>)>,
}

impl<W: Writer> Authority<W> {
    /// The act waits until that is known, and is done anew then.
    pub(crate) fn seeks(&mut self, mut waiting: Waiting, seek: Seek) {
        self.names_its_step(waiting.sender, &mut waiting.wish, None);
        let (asked, pages) = (waiting.asked, self.pages.clone());
        self.out.work.push(Work(Job::Seek { asked, seek, pages }));
        waiting.sought = Sought::UnderWay;
        self.puts_back(waiting);
    }

    pub(crate) fn hear_uses(&mut self, asked: u64, found: Option<(Uses, Pages)>) {
        let is_it = |w: &&mut Waiting| w.asked == asked && matches!(w.sought, Sought::UnderWay);
        if let Some(waiting) = self.waiting.iter_mut().find(is_it) {
            waiting.sought = found.map_or(Sought::Broke, |(uses, pages)| Sought::Found(uses, pages));
        }
    }

    /// What was found, as the pages are by now, without those that are left out: their files can't be read, or are not
    /// settled. Answers with these as well.
    pub(crate) fn uses_now(&self, waiting: &mut Waiting) -> Option<(Uses, Vec<PageId>)> {
        let Sought::Found(uses, then) = &mut waiting.sought else { return None };
        uses.on(then, &self.pages);
        *then = self.pages.clone();
        let mut uses = uses.clone();
        let mut left_out: Vec<PageId> = self.not_read.keys().copied().collect();
        let left = uses.pages.extract_if(.., |page| self.is_left_out(waiting, *page));
        left_out.extend(left);
        left_out.sort_unstable();
        left_out.dedup();
        Some((uses, left_out))
    }

    /// A page that the act has found by itself is left out if its file can't be read or has merge markers; one that can be
    /// read and not written stops all (T17), but for an act that can go without it.
    pub(crate) fn is_left_out(&self, waiting: &Waiting, page: PageId) -> bool {
        self.why_left_out(waiting, page).is_some()
    }

    fn why_left_out(&self, waiting: &Waiting, page: PageId) -> Option<Reason> {
        let goes_without = goes_without(&waiting.wish.what);
        let finds = goes_without || matches!(waiting.sought, Sought::Found(..));
        if !finds || waiting.takes_file_of(page) || self.pages_of(waiting).contains(&page) {
            return None;
        }
        let sheet = self.sheets.get(&page)?;
        let is_unsettled = |why: &ReadOnly| matches!(why, ReadOnly::MergeMarkers | ReadOnly::NoText);
        let read_only = if goes_without { self.read_only(page) } else { sheet.read_only.clone().filter(is_unsettled) };
        if let Some(why) = read_only {
            return Some(Reason::ReadOnly(page, why));
        }
        if goes_without && (sheet.unwritable.is_some() || waiting.cannot_write(page)) {
            return Some(self.cannot_write(page));
        }
        let cannot_be_read = self.not_read.contains_key(&page) || waiting.cannot_be_read(page, self.now());
        cannot_be_read.then_some(Reason::NoAnswer(page))
    }

    /// All these, each with the reason.
    pub(crate) fn left_out(&self, waiting: &Waiting) -> Vec<(PageId, Reason)> {
        self.sheets.keys().filter_map(|page| Some((*page, self.why_left_out(waiting, *page)?))).collect()
    }

    /// Another page than this one has the file it is to get.
    pub(crate) fn has_its_file(&self, page: PageId, after: &Pages) -> Option<PageId> {
        let path = FilePath::new(after.get(page)?.file.as_ref()?)?;
        let has = *self.paths.get(&path).filter(|has| **has != page)?;
        let is_empty = after.get(has).is_none_or(|p| p.file.is_none() && p.says_nothing());
        (!is_empty).then_some(has)
    }

    /// Before the act is handed in, whose edit has made `after`: what the log and the store have to know of files goes with
    /// the pages, and names in the settings go with their pages.
    pub(crate) fn tries(&mut self, after: &mut Pages, changed: &[PageId], what: &What) -> Tried {
        let mut tried = Tried::default();
        for page in changed {
            let (Some(old), Some(new)) = (self.pages.get(*page).cloned(), after.get(*page).cloned()) else { continue };
            let (from, to) = match (&old.file, &new.file) {
                (Some(from), Some(to)) if from != to => (FilePath::new(from), FilePath::new(to)),
                (None, None) if old.name != new.name => (self.last_file(*page), self.last_file_of_name(&new)),
                // back from the trash by Undo, under a name that it did not have meanwhile
                (None, Some(to)) if self.last_file(*page).is_none_or(|had| had.as_str() != to) => {
                    (self.last_file(*page), FilePath::new(to))
                }
                _ => continue,
            };
            tried.moved.extend(from.clone().zip(to.clone()));
            tried.gone.push(self.goes(&old, after, from, to));
        }
        self.line.moved.extend(tried.moved.iter().cloned());
        tried.settings = self.settings_follow(after, changed, what);
        tried
    }

    /// The file a page has, or had before it was deleted: that may still be owed.
    fn last_file(&self, page: PageId) -> Option<FilePath> {
        self.sheets.get(&page)?.path.clone()
    }

    /// The same of the empty page that had this one's name until now.
    fn last_file_of_name(&self, page: &Page) -> Option<FilePath> {
        let had = self.directory.whose_own(&page.name).filter(|other| *other != page.id)?;
        // another program may have written there since
        let is_empty = |page: &Arc<Page>| page.file.is_none() && page.says_nothing();
        self.pages.get(had).filter(|had| is_empty(had)).and_then(|_| self.last_file(had))
    }

    /// The old file, all that is known of it and what it is owed stay with what is left under the old name.
    fn goes(&mut self, page: &Page, after: &mut Pages, from: Option<FilePath>, to: Option<FilePath>) -> Gone {
        let before = to.as_ref().and_then(|to| self.paths.get(to)).copied();
        let mut sheet = match before.and_then(|p| self.sheets.insert(p, Sheet::new(None, self.young))) {
            Some(sheet) => sheet,
            // there is no file to be read first
            None => Sheet { is_read: true, ..Sheet::new(to.clone(), self.young) },
        };
        let mut old = self.sheets.remove(&page.id).expect("each page has one");
        if page.file.is_some() {
            (sheet.is_read, sheet.read_only, sheet.look) = (true, None, old.look.clone());
        }
        self.sheets.insert(page.id, sheet);
        self.paths.extend(to.map(|to| (to, page.id)));
        let left = match from {
            Some(from) => {
                let left = PageId(self.stamps.one());
                after.put(Arc::new(page.left_behind(left, page.name.clone())));
                // the page does not come back under a name that it has no more (D10)
                old.deletion.iter_mut().for_each(|d| d.is_alone = false);
                self.sheets.insert(left, old);
                self.paths.insert(from, left);
                self.not_read.remove(&page.id).into_iter().for_each(|why| drop(self.not_read.insert(left, why)));
                Left::Page(left)
            }
            None => Left::Nothing(Box::new(old)),
        };
        before.into_iter().for_each(|before| knows_what_went(after, page.id, before));
        let gone = Gone { page: page.id, left, before };
        gone.pages().for_each(|page| self.count(page));
        gone
    }

    /// The act was not done.
    pub(crate) fn takes_back(&mut self, tried: Tried) {
        self.line.moved.retain(|moved| !tried.moved.contains(moved));
        for (page, look) in tried.looks {
            self.sheets.get_mut(&page).into_iter().for_each(|s| s.look = look.clone());
        }
        for gone in tried.gone.into_iter().rev() {
            let pages = gone.pages();
            let old = match gone.left {
                Left::Page(left) => {
                    self.not_read.remove(&left).into_iter().for_each(|why| drop(self.not_read.insert(gone.page, why)));
                    self.sheets.remove(&left).expect("just put")
                }
                Left::Nothing(old) => *old,
            };
            self.paths.extend(old.path.clone().map(|from| (from, gone.page)));
            let sheet = self.sheets.insert(gone.page, old).expect("just put");
            match (sheet.path.clone(), gone.before) {
                (Some(to), Some(before)) => {
                    self.sheets.insert(before, sheet);
                    self.paths.insert(to, before);
                }
                (Some(to), None) => drop(self.paths.remove(&to)),
                (None, _) => {}
            }
            pages.for_each(|page| self.count(page));
        }
        if let Some(settings) = tried.settings {
            self.settings_file.is_again(settings);
        }
    }

    /// What the page was called before this act; one that got another title before it, by that.
    fn name_before(&self, page: PageId, what: &What) -> String {
        match what {
            What::Retitle(Retitle { page: retitled, old }) if *retitled == page => old.clone(),
            What::RenamePage(RenamePage { page: renamed, had: Some(old), .. }) if *renamed == page => old.clone(),
            _ => self.name(page),
        }
    }

    /// Favourites and the home page are called by names. Answers with what the file was to say before.
    fn settings_follow(&mut self, after: &Pages, changed: &[PageId], what: &What) -> Option<Before> {
        let new_name = |name: &String| {
            let is_it = |p: &&PageId| name_key(&self.name_before(**p, what)) == name_key(name);
            let page = changed.iter().find(is_it).and_then(|p| after.get(*p))?;
            Some(own_name(page)).filter(|new| new != name)
        };
        let of_page = |kept: &Kept| match kept {
            Kept::Page(name) => new_name(name).map(Kept::Page),
            _ => None,
        };
        let listed = self.listed_favorites();
        let favorites: Vec<Option<Kept>> = listed.iter().map(of_page).collect();
        let home = self.settings.home.as_ref().and_then(new_name);
        let page = self.settings.favorites_page.as_ref().and_then(new_name);
        let page = page.map(|name| Setting::FavoritesPage(Some(name)));
        let mut settings: Vec<Setting> = home.map(|name| Setting::Home(Some(name))).into_iter().chain(page).collect();
        if favorites.iter().any(Option::is_some) {
            let all = favorites.into_iter().zip(listed);
            let mut seen = HashSet::new(); // the new name may have been one of them already
            let is_first = |kept: &Kept| match kept {
                Kept::Page(name) => seen.insert(name_key(name)),
                _ => true,
            };
            let once = all.map(|(new, old)| new.unwrap_or_else(|| old.clone())).filter(is_first);
            settings.push(Setting::Favorites(once.collect()));
        }
        if settings.is_empty() || self.has_no_settings { None } else { self.settings_file.puts(&settings) }
    }

    /// The list in the settings while it decides; none while a page arranges them: then the list is Logseq's alone (07).
    fn listed_favorites(&self) -> &[Kept] {
        let page = self.settings.favorites_page.as_ref().map(|name| self.directory.page_there(name, &self.pages));
        if matches!(page, None | Some(Answer::Is(None))) { &self.settings.favorites } else { &[] }
    }

    /// The names that stay in the settings, as their file is broken.
    pub(crate) fn told_of_settings(&self, edit: &Edit, what: &What) -> Option<Told> {
        let names = edit.0.iter().filter_map(|c| match c {
            rules::Change::Name { page, .. } => Some(name_key(&self.name_before(*page, what))),
            _ => None,
        });
        let names: Vec<String> = names.collect();
        let is_used = |name: &String| names.contains(&name_key(name));
        let home = self.settings.home.as_ref().filter(|h| is_used(h)).map(|h| Setting::Home(Some(h.clone())));
        let favorites = || {
            let listed = self.listed_favorites();
            let has = listed.iter().any(|kept| matches!(kept, Kept::Page(name) if is_used(name)));
            has.then(|| Setting::Favorites(listed.to_vec()))
        };
        let page = || {
            let page = self.settings.favorites_page.as_ref().filter(|page| is_used(page))?;
            Some(Setting::FavoritesPage(Some(page.clone())))
        };
        let setting =
            Some(()).filter(|()| self.settings_file.is_broken).and_then(|()| home.or_else(favorites).or_else(page))?;
        Some(Told::NotSet { setting })
    }
}
