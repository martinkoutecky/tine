//! What is published (chapter 15), decided in this one place, and the graph as its readers have it: a snapshot in which the other
//! pages do not exist. Whatever goes into a site is drawn from that and from nothing else, so a private name leads nowhere,
//! just as one under which nobody has written.
use crate::brought::Remark;
use page::{
    Answer, Day, Directory, GivenId, Kept, Public, Publishing, QueryText, Settings, Snapshot, card_of,
    has_public_unmarked, is_public, is_remark, meaning, name_key, names_said, own_name, text_without_remarks,
    without_remarks,
};
use rules::{Block, FileOf, Page, PageId, Pages};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// The pages that somebody wants to publish. One that is marked as private is never among them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Selected {
    /// As the settings of the graph say: those marked as public, or all.
    AsMarked,
    All,
    /// A query has found them, or they were named.
    These(BTreeSet<PageId>),
}

/// Why nothing is published.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotPublished {
    StillReading,
    /// Nobody knows whether these are private: their names.
    NotRead(Vec<String>),
    /// The files of these are no text.
    NoText(Vec<String>),
    /// Nobody knows what the settings hide, and which pages are public.
    SettingsBroken,
    /// The same, by this entry.
    SettingUnclear(String),
    /// A sync service has laid these beside the pages of which they are copies, and nobody has joined them yet: what has been
    /// made private since may stand in them.
    Copies(Vec<String>),
    /// No page is left. `private`: so many were meant and are marked as private.
    Nothing {
        private: usize,
    },
}

/// The graph for the one place where all of it is seen, this file. `no_text`: pages whose files are none.
#[derive(Clone, Copy)]
pub struct AllOfIt<'a> {
    pub graph: &'a Snapshot,
    pub no_text: &'a BTreeSet<PageId>,
}

/// Only what is published, or may be. Nobody but this file makes one, and whoever draws a site, or names it, is given this and
/// not the graph.
#[derive(Clone, Debug)]
pub struct View(pub(crate) Snapshot);

#[derive(Clone, Debug)]
pub struct Publication {
    pub view: View,
    /// Each with its name among those that are published, days first and the newest before the others, then by name.
    pub pages: Vec<(PageId, String)>,
    /// Meant, but marked as private: for him who publishes, not for his readers.
    pub private: Vec<String>,
    /// Published, not marked, and with the word "public" in their first lines: who wrote that may have meant a mark.
    pub doubtful: Vec<String>,
    /// In their order, those that are published.
    pub favourites: Vec<PageId>,
    pub home: Option<PageId>,
}

/// The query by which somebody publishes, where it stands in the graph.
#[derive(Clone, Debug)]
pub struct StandingQuery {
    pub query: QueryText,
    pub page: PageId,
    /// Of its page, unless that is private.
    pub name: Option<String>,
    pub is_marked: bool,
}

impl AllOfIt<'_> {
    pub fn publication(&self, selected: &Selected, comments: bool) -> Result<Publication, NotPublished> {
        let Self { graph, no_text } = *self;
        let all_of_them = self.is_certain()? || *selected == Selected::All;
        let (mut private, mut unread, mut copies) = <(Vec<String>, Vec<String>, Vec<String>)>::default();
        let mut chosen = vec![];
        for page in graph.pages.iter().filter(|page| is_shown(graph, page)) {
            let public = is_public(page);
            let is_meant = match selected {
                Selected::These(these) => these.contains(&page.id),
                _ => public == Public::Yes || all_of_them && !is_arrangement(&graph.settings, page),
            };
            let name = || graph.directory.name_of(page.id).unwrap_or_default().to_owned();
            match public {
                _ if !is_meant => {}
                Public::No => private.push(name()),
                _ if no_text.contains(&page.id) => unread.push(name()),
                _ if is_copy(graph, page) => copies.push(name()),
                Public::Yes | Public::Unsaid => chosen.push(page),
            }
        }
        for names in [&mut private, &mut unread, &mut copies] {
            names.sort_unstable_by_key(|name: &String| name_key(name));
        }
        match () {
            _ if !unread.is_empty() => return Err(NotPublished::NoText(unread)),
            _ if !copies.is_empty() => return Err(NotPublished::Copies(copies)),
            _ if chosen.is_empty() => return Err(NotPublished::Nothing { private: private.len() }),
            _ => {}
        }
        let view = view(graph, &chosen, comments);
        // what the settings name is looked up as the readers would: nothing that is private stands in its way
        let favourites = favourites(&graph.settings, &view);
        let home = graph.settings.home.as_ref().and_then(|name| view.page_named(name));
        let called = |page: PageId| view.0.directory.name_of(page).unwrap_or_default().to_owned();
        let mut pages: Vec<_> = chosen.iter().map(|page| (page.id, called(page.id))).collect();
        pages.sort_by_cached_key(|(page, name)| {
            (std::cmp::Reverse(view.0.directory.day_of(*page)), name_key(name), *page)
        });
        let is_doubtful = |page: &PageId| graph.pages.get(*page).is_some_and(|page| has_public_unmarked(page));
        let doubtful = pages.iter().filter(|(page, _)| is_doubtful(page)).map(|(_, name)| name.clone()).collect();
        Ok(Publication { view, pages, private, doubtful, favourites, home })
    }

    /// The page of this name. Of several that is one which isn't private: nobody is to learn by it that there is another.
    pub fn page_named(&self, name: &str) -> Result<Option<PageId>, NotPublished> {
        let may = self.may_be_published()?;
        Ok(may.page_named(name).or_else(|| leads_to(&self.graph.directory, name)))
    }

    /// The first query of the block with this `id::`, looked for in the same way. `None`: there is no such block.
    pub fn query_at(&self, id: &GivenId) -> Result<Option<Option<StandingQuery>>, NotPublished> {
        let may = self.may_be_published()?;
        let standing = |graph: &Snapshot, is_private: bool| {
            let Answer::Is(Some((id, block))) = graph.directory.who_has(id, &graph.pages) else { return None };
            let page = graph.pages.get(id)?;
            let query = page::queries(page.block(block)?, page.kind()).into_iter().next();
            let name = graph.directory.name_of(id).filter(|_| !is_private).map(str::to_owned);
            let is_marked = !is_private && is_public(page) == Public::Yes;
            Some(query.map(|query| StandingQuery { query, page: id, name, is_marked }))
        };
        Ok(standing(&may.0, false).or_else(|| standing(self.graph, true)))
    }

    /// All that nobody has marked as private.
    fn may_be_published(&self) -> Result<View, NotPublished> {
        self.is_certain()?;
        let may = |page: &&Arc<Page>| is_shown(self.graph, page) && is_public(page) != Public::No;
        Ok(view(self.graph, &self.graph.pages.iter().filter(may).collect::<Vec<_>>(), true))
    }

    /// Is it known of every page whether it is private? Answers whether the settings publish all that are not.
    fn is_certain(&self) -> Result<bool, NotPublished> {
        let graph = self.graph;
        if graph.reading {
            return Err(NotPublished::StillReading);
        }
        if graph.settings_broken {
            return Err(NotPublished::SettingsBroken);
        }
        let is_shown = |page: PageId| graph.pages.get(page).is_none_or(|page| is_shown(graph, page));
        let not_read = graph.not_read.iter().filter(|(page, _)| is_shown(*page));
        let names: Vec<_> =
            not_read.map(|(page, _)| graph.directory.name_of(*page).unwrap_or_default().to_owned()).collect();
        if !names.is_empty() {
            return Err(NotPublished::NotRead(names));
        }
        match &graph.settings.publishing {
            Publishing::Marked => Ok(false),
            Publishing::All => Ok(true),
            Publishing::Unclear(entry) => Err(NotPublished::SettingUnclear(entry.clone())),
        }
    }
}

impl View {
    pub(crate) fn page_named(&self, name: &str) -> Option<PageId> {
        leads_to(&self.0.directory, name)
    }
}

/// Whoever hides a folder while Tine is open still has its pages until the next start.
fn is_shown(graph: &Snapshot, page: &Page) -> bool {
    match &page.file {
        Some(file) => graph.settings.is_page(file),
        None => !page.says_nothing(),
    }
}

/// One that only says how Tine is arranged names what its owner would not think of: it goes only if he marked it.
fn is_arrangement(settings: &Settings, page: &Page) -> bool {
    let is_called =
        |name: &String| names_said(page).1.iter().chain([&own_name(page)]).any(|own| name_key(own) == name_key(name));
    page::is_arrangement(page) || settings.favorites_page.as_ref().is_some_and(is_called)
}

/// `Name.Conflict.md`, also with a number: so Resilio calls them, without a date. If there is a `Name`, it is one; if there is
/// none, or a hidden one that nobody knows here, it is a page like any other only if he has marked it (chapter 12).
fn is_copy(graph: &Snapshot, page: &Page) -> bool {
    const MARK: &str = ".conflict";
    let Some((stem, ending)) = page.file.as_deref().and_then(|file| file.rsplit_once('.')) else { return false };
    let stem = stem.trim_end_matches(|c: char| c.is_ascii_digit());
    let at = stem.len().saturating_sub(MARK.len());
    if !stem.get(at..).is_some_and(|mark| mark.eq_ignore_ascii_case(MARK)) {
        return false;
    }
    let first = format!("{}.{ending}", &stem[..at]);
    let is_first = |page: &Arc<Page>| page.file.as_deref().is_some_and(|file| name_key(file) == name_key(&first));
    is_public(page) == Public::Unsaid || graph.pages.iter().any(is_first)
}

fn leads_to(directory: &Directory, name: &str) -> Option<PageId> {
    match directory.page_named(name) {
        Answer::Is(page) => page,
        Answer::NotYet => None,
    }
}

/// The pages that the user has among his favourites; a block counts as its page.
fn favourites(settings: &Settings, view: &View) -> Vec<PageId> {
    let graph = &view.0;
    let arranges = settings.favorites_page.as_ref().and_then(|name| view.page_named(name));
    let arranging = arranges.and_then(|page| graph.pages.get(page));
    let kept: Vec<Kept> = match arranging {
        Some(page) => page.blocks().filter(|b| b.is_here()).map(|b| Kept::of(b, page.kind())).collect(),
        None => settings.favorites.clone(),
    };
    let of_block = |id: &GivenId| match graph.directory.who_has(id, &graph.pages) {
        Answer::Is(Some((page, _))) => Some(page),
        _ => None,
    };
    let mut seen = BTreeSet::new();
    let pages = kept.iter().filter_map(|kept| match kept {
        Kept::Page(name) => view.page_named(name),
        Kept::Block(id) => of_block(id),
        Kept::Heading(_) => None,
    });
    pages.filter(|page| seen.insert(*page)).collect()
}

/// Made from these pages alone: what the others say, are called or have as an alias has no way into it.
fn view(graph: &Snapshot, chosen: &[&Arc<Page>], comments: bool) -> View {
    let settings = Settings {
        hidden: vec![],
        favorites: vec![],
        favorites_page: None,
        home: None,
        day_template: None,
        captures: Box::default(),
        queries_with_today: vec![],
        shortcuts: None,
        macros: graph.settings.macros.iter().map(|(name, text)| (name.clone(), text_without_remarks(text))).collect(),
        ..Settings::clone(&graph.settings)
    };
    let (mut directory, mut pages) = (Directory::new(&settings), Pages::default());
    for (page, name, file) in with_their_names(graph, chosen) {
        let rows = rows(page, comments, &settings.quiet);
        let page = Page::of(page.id, name, file, rows);
        directory.read(&page, card_of(&page));
        pages.put(Arc::new(page));
    }
    View(Snapshot {
        revision: graph.revision,
        pages,
        directory: Arc::new(directory),
        settings: Arc::new(settings),
        settings_broken: false,
        reading: false,
        not_read: vec![],
    })
}

/// Each with its name and its file. Where several are called the same, all but the first are told apart by their files (chapter
/// 04), and in which folder they lie is not the readers' business: there each file is a number.
fn with_their_names<'a>(graph: &Snapshot, chosen: &[&'a Arc<Page>]) -> Vec<(&'a Page, String, FileOf)> {
    // a title that is all remark is none: then it is called by its file, and so are others perhaps
    let called = |page: &Page| {
        let names = [graph.directory.own_name_of(page.id).unwrap_or(&page.name), &page.name];
        let plain = names.iter().map(|name| text_without_remarks(name).trim().to_owned());
        let name = plain.into_iter().find(|name| !name.is_empty()).unwrap_or_default();
        // each spelling of a day is the same page
        Day::named(&name, &graph.settings.day_title).map_or(name, |day| graph.directory.name_of_day(day))
    };
    let mut by_name: BTreeMap<String, Vec<&Page>> = BTreeMap::new();
    for page in chosen {
        by_name.entry(name_key(&called(page))).or_default().push(page);
    }
    let journals = format!("{}/", graph.settings.journals_folder);
    let named = |mut same: Vec<&'a Page>| -> Vec<(&'a Page, String, FileOf)> {
        if let [one] = same[..] {
            let file = one.file.as_deref().map_or_else(|| one.will_be.into(), FileOf::from);
            return vec![(one, text_without_remarks(&one.name).trim().to_owned(), file)];
        }
        // as the directory orders them
        same.sort_by_cached_key(|p| {
            (!p.file.as_deref().is_some_and(|f| f.starts_with(&journals)), p.file.clone(), p.id)
        });
        let digits = same.len().to_string().len();
        let numbered = (1..)
            .zip(same)
            .map(|(n, page)| (page, called(page), format!("{n:0digits$}.{}", page.kind().name()).as_str().into()));
        numbered.collect()
    };
    by_name.into_values().flat_map(named).collect()
}

/// Nothing of what was there once, and nothing that somebody wrote for himself. `comments`: those at the margin go along; else
/// each goes with all that stands under it.
fn rows(page: &Page, comments: bool, quiet: &page::Quiet) -> Vec<Arc<Block>> {
    let kind = page.kind();
    let mut under: Option<u16> = None;
    let mut rows: Vec<_> = page.with_head().filter(|block| block.is_here()).cloned().collect();
    rows.retain(|block| {
        if block.is_head() || under.is_some_and(|depth| block.depth <= depth) {
            under = None;
        }
        let stays = || is_remark(block, kind) || !comments && Remark::is_one(&meaning(block, kind));
        if under.is_none() && !block.is_head() && stays() {
            under = Some(block.depth);
        }
        under.is_none()
    });
    for block in &mut rows {
        if let Some(without) = without_remarks(block, kind, quiet) {
            *block = Arc::new(without);
        }
    }
    rows
}
