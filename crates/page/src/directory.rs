use crate::card::{Said, names_said, said_by};
use crate::names::{day_of_file, is_journal, name_key, name_of_stem, path_for, stem, stem_for};
use crate::{Card, Day, GivenId, Settings, is_something};
use rules::{Block, BlockId, Page, PageId, Pages};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::Hash;
use std::ops::Bound::{self, Excluded, Included, Unbounded};
use std::sync::Arc;

/// Which page a name leads to, who has an `id::`, who refers to it (P6). One for the graph, held by the authority.
#[derive(Clone, Debug, Default)]
pub struct Directory {
    settings: Settings,
    pages: HashMap<PageId, Entry>,
    /// Of whose card nothing is known yet.
    unread: usize,
    own: Names,
    aliases: Names,
    /// By the path, as one name for a disk that ignores letter case.
    files: HashMap<String, PageId>,
    ids: Blocks<GivenId>,
    refers: Blocks<GivenId>,
    templates: Blocks<String>,
    /// Those that a page has as its own name.
    days: BTreeSet<Day>,
    /// By what they are called, those whose own name leads to another file.
    beside: HashMap<String, PageId>,
    /// What pages were called before that are called otherwise now, and whether they themselves have changed.
    were: HashMap<PageId, Was>,
}

#[derive(Clone, Debug)]
struct Was {
    called: String,
    by_itself: bool,
}

type Names = HashMap<String, Vec<PageId>>;
/// The blocks that say it.
type Blocks<K> = HashMap<K, Vec<(PageId, BlockId)>>;

fn enter_all<K: Eq + Hash>(all: &mut Blocks<K>, page: PageId, said: Vec<(K, BlockId)>) {
    for (what, block) in said {
        all.entry(what).or_default().push((page, block));
    }
}
fn leave_all<K>(all: &mut Blocks<K>, page: PageId) {
    all.retain(|_, who| {
        who.retain(|(p, _)| *p != page);
        !who.is_empty()
    });
}
fn count_in<K: Eq + Hash + Clone>(
    all: &mut Blocks<K>,
    said: impl IntoIterator<Item = K>,
    by: (PageId, BlockId),
    is_there: bool,
) {
    for what in said {
        let who = all.entry(what.clone()).or_default();
        match who.iter().position(|w| *w == by) {
            None if is_there => who.push(by),
            Some(i) if !is_there => drop(who.remove(i)),
            _ => {}
        }
        if who.is_empty() {
            all.remove(&what);
        }
    }
}

#[derive(Clone, Debug)]
struct Entry {
    name: String,
    /// If its name leads to another file: name and file, which leads here.
    beside: Option<String>,
    file: Option<String>,
    aliases: Vec<String>,
    is_read: bool,
}

/// What a change of a page means for the directory: mostly nothing.
#[derive(Clone, Debug, Default)]
pub struct Changes {
    gone: Vec<(BlockId, Said)>,
    come: Vec<(BlockId, Said)>,
    /// Title and aliases, if the page may be called otherwise now.
    names: Option<(Option<String>, Vec<String>)>,
}

impl Entry {
    fn called(&self) -> &str {
        self.beside.as_ref().unwrap_or(&self.name)
    }
}

impl Changes {
    pub fn is_nothing(&self) -> bool {
        self.gone.is_empty() && self.come.is_empty() && self.names.is_none()
    }
}

/// The references that lead nowhere by a change, and to which ids.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LinksLost {
    pub ids: Vec<GivenId>,
    /// The blocks they stand in, one for each of the ids in it.
    pub from: Vec<(PageId, BlockId)>,
}

/// What blocks say.
type BlocksSay = Vec<(BlockId, Said)>;

/// What is said no longer and what is new, and the number of rows at the top that are the same. Looks only at blocks that differ.
fn said_otherwise(before: &Page, page: &Page) -> (BlocksSay, BlocksSay, usize) {
    let (old, new) = (before.row(), page.row());
    let same = |a: &Arc<Block>, b: &Arc<Block>| Arc::ptr_eq(a, b);
    let first = old.iter().zip(new).take_while(|(a, b)| same(a, b)).count();
    let last = old[first..].iter().rev().zip(new[first..].iter().rev()).take_while(|(a, b)| same(a, b)).count();
    let said = |row: &[Arc<Block>], page: &Page| -> BlocksSay {
        let kind = page.kind();
        let says = row[first..row.len() - last].iter().filter(|b| !b.text().is_empty() && b.is_here());
        let all = says.map(|b| (b.id, said_by(b, kind)));
        all.filter(|(_, said)| *said != Said::default()).collect()
    };
    let (mut gone, mut come) = (said(old, before), said(new, page));
    let there = gone.clone();
    gone.retain(|g| !come.contains(g));
    come.retain(|c| !there.contains(c));
    (gone, come, first)
}

pub fn changes(before: &Page, page: &Page) -> Changes {
    let (gone, come, first) = said_otherwise(before, page);
    let names = (first == 0 || before.file != page.file || before.name != page.name).then(|| names_said(page));
    let is_new = before.file != page.file || before.name != page.name || names.as_ref() != Some(&names_said(before));
    Changes { gone, come, names: names.filter(|_| is_new) }
}

/// After a start some pages are still unread, and one of them could change the answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer<T> {
    Is(T),
    NotYet,
}

/// The file a page of some name would have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileFor {
    Free(String),
    Taken(PageId),
    /// Whoever reads the graph would leave it out: the settings hide it, or it is called like a sync program's copy.
    LeftOut,
}

/// It looks like a slash: a true one would put the page under another.
const SLASH: &str = "\u{2215}";

fn with_file(name: &str, file: &str) -> String {
    format!("{name} ({})", file.replace('/', SLASH))
}

impl Directory {
    pub fn new(settings: &Settings) -> Self {
        Directory { settings: settings.clone(), ..Directory::default() }
    }

    /// The name of a page by its file alone, before anything is known of what stands in it.
    pub fn name_of_file(&self, path: &str) -> String {
        match day_of_file(path, &self.settings) {
            Some(day) => self.name_of_day(day),
            None => name_of_stem(stem(path), self.settings.triple_lowbar),
        }
    }

    /// A page of which only the file is known yet.
    pub fn expect(&mut self, page: &Page) {
        self.enter(page, None);
    }

    /// The page as it was read; its card was made beside.
    pub fn read(&mut self, page: &Page, card: Card) {
        self.enter(page, Some((card.title, card.aliases)));
        enter_all(&mut self.ids, page.id, card.ids);
        enter_all(&mut self.refers, page.id, card.refers);
        enter_all(&mut self.templates, page.id, card.templates);
    }

    /// The page is now this.
    pub fn change(&mut self, before: &Page, page: &Page) {
        self.take(page, changes(before, page));
    }

    /// What `changes` found out about this page.
    pub fn take(&mut self, page: &Page, changes: Changes) {
        for (block, said) in changes.gone {
            self.count(page.id, block, said, false);
        }
        for (block, said) in changes.come {
            self.count(page.id, block, said, true);
        }
        if changes.names.is_some() {
            self.enter(page, changes.names);
        }
    }

    /// Pages before and after; this was known before, and nothing of what comes after is taken in yet.
    pub fn links_lost<'a>(&self, pages: impl IntoIterator<Item = (&'a Page, &'a Page)>) -> Answer<LinksLost> {
        let all: Vec<_> = pages.into_iter().map(|(before, after)| (after.id, said_otherwise(before, after))).collect();
        let gone: HashMap<BlockId, &Said> = all.iter().flat_map(|(_, c)| &c.0).map(|(b, said)| (*b, said)).collect();
        let come = || all.iter().flat_map(|(page, c)| c.1.iter().map(|(block, said)| ((*page, *block), said)));
        let there: HashSet<&GivenId> = come().filter_map(|(_, said)| said.id.as_ref()).collect();
        let has_lost = |id: &GivenId, block: &BlockId| gone.get(block).is_some_and(|said| said.id.as_ref() == Some(id));
        // of two with one id the other is left
        let is_left = |id: &GivenId| self.ids.get(id).into_iter().flatten().any(|(_, block)| !has_lost(id, block));
        let without = gone.values().filter_map(|said| said.id.as_ref());
        let without = without.filter(|id| !there.contains(id) && !is_left(id)).cloned().collect();
        let refers_no_more =
            |id: &GivenId, block: &BlockId| gone.get(block).is_some_and(|said| said.refers.contains(id));
        self.lost(without, |id, who| {
            who.retain(|(_, block)| !refers_no_more(id, block));
            who.extend(come().filter(|(_, said)| said.refers.contains(id)).map(|(by, _)| by));
        })
    }

    /// The references to these ids that lead nowhere, as no block has one of them.
    pub fn leads_nowhere(&self, ids: impl IntoIterator<Item = GivenId>) -> Answer<LinksLost> {
        self.lost(ids.into_iter().filter(|id| !self.ids.contains_key(id)).collect(), |_, _| ())
    }

    /// No block has one of these ids any more. `now`: makes those who referred to one of them those who do after a change.
    fn lost(&self, ids: BTreeSet<GivenId>, now: impl Fn(&GivenId, &mut Vec<(PageId, BlockId)>)) -> Answer<LinksLost> {
        if ids.is_empty() {
            return Answer::Is(LinksLost::default());
        }
        if self.unread > 0 {
            return Answer::NotYet;
        }
        let mut lost = LinksLost::default();
        for id in ids {
            let mut who = self.refers.get(&id).cloned().unwrap_or_default();
            now(&id, &mut who);
            who.sort_unstable();
            if !who.is_empty() {
                lost.from.extend(who);
                lost.ids.push(id);
            }
        }
        Answer::Is(lost)
    }

    /// No name leads to the page, and nothing is known of what it says. Goes through all that is said in the graph.
    pub fn forget(&mut self, page: PageId) {
        leave_all(&mut self.ids, page);
        leave_all(&mut self.refers, page);
        leave_all(&mut self.templates, page);
        self.take_out(page);
    }

    fn count(&mut self, page: PageId, block: BlockId, said: Said, is_there: bool) {
        count_in(&mut self.ids, said.id, (page, block), is_there);
        count_in(&mut self.refers, said.refers, (page, block), is_there);
        count_in(&mut self.templates, said.template, (page, block), is_there);
    }

    fn enter(&mut self, page: &Page, said: Option<(Option<String>, Vec<String>)>) {
        self.take_out(page.id);
        let is_read = said.is_some();
        let (title, aliases) = said.unwrap_or_default();
        let day = page.file.as_deref().and_then(|f| day_of_file(f, &self.settings));
        let day = day.or_else(|| Day::named(&page.name, &self.settings.day_title));
        let day = day.or_else(|| Day::named(title.as_ref()?, &self.settings.day_title)); // in any spelling, as links are
        let name = match (day, &title) {
            (Some(day), _) => self.name_of_day(day),
            (None, Some(title)) => title.clone(),
            (None, None) => page.name.clone(),
        };
        if let Some(file) = &page.file {
            self.files.insert(name_key(file), page.id);
        }
        self.own.entry(name_key(&name)).or_default().push(page.id);
        self.days.extend(day);
        for alias in &aliases {
            self.aliases.entry(name_key(alias)).or_default().push(page.id);
        }
        self.unread += usize::from(!is_read);
        let key = name_key(&name);
        self.pages.insert(page.id, Entry { name, beside: None, file: page.file.clone(), aliases, is_read });
        self.settle(&key, Some(page.id));
    }

    /// Two files claim one name: it leads to the first of them, and to each of the others leads its name with its file (chapter
    /// 04). A slash in there would put it under another page. `new`: it was not called anything until now.
    fn settle(&mut self, key: &str, new: Option<PageId>) {
        let is_shared = |who: &&Vec<PageId>| who.len() > 1 || self.pages[&who[0]].beside.is_some();
        let Some(who) = self.own.get(key).filter(is_shared).cloned() else { return };
        let first = self.first_of(&who);
        for page in who {
            let entry = &self.pages[&page];
            let file = entry.file.as_ref().filter(|_| first != Some(page));
            let beside = file.map(|file| with_file(&entry.name, file));
            if beside == entry.beside {
                continue;
            }
            if entry.is_read && new != Some(page) {
                let called = entry.called().to_owned();
                self.were.entry(page).or_insert(Was { called, by_itself: false });
            }
            if let Some(old) = &entry.beside {
                self.beside.remove(&name_key(old));
            }
            if let Some(new) = &beside {
                self.beside.insert(name_key(new), page);
            }
            self.pages.get_mut(&page).expect("it has this name").beside = beside;
        }
    }

    /// Which pages are called otherwise than when this was asked last, how they were called, and whether they themselves have
    /// changed; else another file has taken or left the name.
    pub fn called_anew(&mut self) -> Vec<(PageId, String, bool)> {
        let is_other = |page: &PageId, was: &Was| self.pages.get(page).is_some_and(|e| e.called() != was.called);
        let mut anew: Vec<_> = std::mem::take(&mut self.were)
            .into_iter()
            .filter(|(page, was)| is_other(page, was))
            .map(|(page, was)| (page, was.called, was.by_itself))
            .collect();
        anew.sort_unstable();
        anew
    }
    pub fn is_any_called_anew(&self) -> bool {
        !self.were.is_empty()
    }

    fn take_out(&mut self, page: PageId) {
        let Some(entry) = self.pages.remove(&page) else { return };
        self.unread -= usize::from(!entry.is_read);
        if entry.is_read {
            let was = self.were.entry(page);
            was.or_insert_with(|| Was { called: entry.called().to_owned(), by_itself: true }).by_itself = true;
        }
        if let Some(beside) = &entry.beside {
            self.beside.remove(&name_key(beside));
        }
        let drop_from = |names: &mut Names, name: &str| {
            let key = name_key(name);
            let who = names.entry(key.clone()).or_default();
            who.retain(|p| *p != page);
            if who.is_empty() {
                names.remove(&key);
            }
        };
        drop_from(&mut self.own, &entry.name);
        if let Some(day) = Day::named(&entry.name, &self.settings.day_title)
            && !self.own.contains_key(&name_key(&entry.name))
        {
            self.days.remove(&day);
        }
        entry.aliases.iter().for_each(|a| drop_from(&mut self.aliases, a));
        if let Some(file) = entry.file {
            self.files.remove(&name_key(&file));
        }
        self.settle(&name_key(&entry.name), None);
    }

    /// The page a name leads to: the day it is, the page whose own name it is, or the one that has it as an alias.
    pub fn page_named(&self, name: &str) -> Answer<Option<PageId>> {
        if let Some(day) = Day::named(name, &self.settings.day_title) {
            return Answer::Is(self.first(&self.own, &self.name_of_day(day)));
        }
        if self.unread > 0 {
            return Answer::NotYet;
        }
        let beside = || self.beside.get(&name_key(name)).copied();
        // a page without a file, looked at once or its file deleted, doesn't take the name from the page that declares it
        let own = self.first(&self.own, name);
        let with_file = own.filter(|page| self.pages[page].file.is_some());
        let by_file = || self.named_with_file(name).filter(|page| !self.others_of_name(*page).is_empty());
        Answer::Is(with_file.or_else(|| self.first(&self.aliases, name)).or(own).or_else(beside).or_else(by_file))
    }

    /// The same, if the page is there (`is_something`).
    pub fn page_there(&self, name: &str, pages: &Pages) -> Answer<Option<PageId>> {
        match self.page_named(name) {
            Answer::Is(page) => Answer::Is(page.filter(|p| pages.get(*p).is_some_and(|p| is_something(p)))),
            Answer::NotYet => Answer::NotYet,
        }
    }

    /// `Pine (pages/Pine.md)`: nobody can type the slash that `with_file` writes.
    fn named_with_file(&self, name: &str) -> Option<PageId> {
        let name = name.trim().strip_suffix(')')?;
        name.match_indices(" (").find_map(|(at, sign)| {
            let page = self.file_at(&name[at + sign.len()..].replace(SLASH, "/"))?;
            (name_key(&self.pages[&page].name) == name_key(&name[..at])).then_some(page)
        })
    }

    /// The file whose path this is, or its name with its path. A page that is called so goes before.
    pub fn file_meant(&self, name: &str) -> Option<PageId> {
        let own = self.whose_files(name).first().copied();
        own.map_or_else(|| self.file_at(name.trim()).or_else(|| self.named_with_file(name)), |_| None)
    }

    /// The name by which a command tells this page from every other: with its file, if several claim the name, and the slash
    /// that can be typed.
    pub fn unmistakable(&self, page: PageId) -> Option<String> {
        let entry = self.pages.get(&page)?;
        let file = entry.file.as_ref().filter(|_| !self.others_of_name(page).is_empty());
        Some(file.map_or_else(|| entry.called().to_owned(), |file| format!("{} ({file})", entry.name)))
    }

    /// Of several the same on every device: those with a file first, journals before others, then by the path.
    fn first(&self, names: &Names, name: &str) -> Option<PageId> {
        self.first_of(names.get(&name_key(name))?)
    }

    fn first_of(&self, who: &[PageId]) -> Option<PageId> {
        let order = |page: &&PageId| {
            let file = self.pages[*page].file.as_deref();
            (file.is_none(), !file.is_some_and(|f| is_journal(f, &self.settings)), file.map(str::to_owned), **page)
        };
        who.iter().min_by_key(order).copied()
    }

    /// What a page is called now, which leads to it: its title goes before the name of its file; with the file, if another has
    /// the name.
    pub fn name_of(&self, page: PageId) -> Option<&str> {
        self.pages.get(&page).map(Entry::called)
    }

    /// The name it claims, also if that leads to another file: what questions about names and days are asked of.
    pub fn own_name_of(&self, page: PageId) -> Option<&str> {
        self.pages.get(&page).map(|e| e.name.as_str())
    }

    /// All names that count as the same page as this one, itself first, whether or not there is such a page: names joined
    /// through any page are one group (chapter 04). So if two pages claim one name, each has all names of the other, too.
    pub fn names_of(&self, name: &str) -> Vec<String> {
        let (mut names, mut seen, mut looked_at) = (vec![name.trim().to_owned()], HashSet::new(), 0);
        while let Some(name) = names.get(looked_at) {
            looked_at += 1;
            let keys = match Day::named(name, &self.settings.day_title) {
                Some(day) => day.spellings(&self.settings.day_title).iter().map(|s| name_key(s)).collect(),
                None => vec![name_key(name)],
            };
            let who = keys.iter().flat_map(|key| self.own.get(key).into_iter().chain(self.aliases.get(key))).flatten();
            let who = who.chain(keys.iter().filter_map(|key| self.beside.get(key)));
            let new: Vec<PageId> = who.copied().filter(|page| seen.insert(*page)).collect();
            for entry in new.iter().filter_map(|page| self.pages.get(page)) {
                for name in std::iter::once(&entry.name).chain(&entry.beside).chain(&entry.aliases) {
                    if !names.contains(name) {
                        names.push(name.clone());
                    }
                }
            }
        }
        names
    }

    /// As the page says them; another page may have such a name, too.
    pub fn aliases_of(&self, page: PageId) -> &[String] {
        self.pages.get(&page).map_or(&[], |e| &e.aliases)
    }

    pub fn file_for(&self, name: &str) -> FileFor {
        let path = path_for(name, &self.settings);
        match self.files.get(&name_key(&path)) {
            Some(page) => FileFor::Taken(*page),
            None if self.settings.is_page(&path) => FileFor::Free(path),
            None => FileFor::LeftOut,
        }
    }

    /// The pages that get another name by this rule, and that name.
    pub fn renamed(&self, rule: impl Fn(&str) -> Option<String>) -> Answer<Vec<(PageId, String)>> {
        if self.unread > 0 {
            return Answer::NotYet;
        }
        let new = |(page, entry): (&PageId, &Entry)| Some((*page, rule(entry.called())?));
        let mut renamed: Vec<_> = self.pages.iter().filter_map(new).collect();
        renamed.sort_unstable();
        Answer::Is(renamed)
    }

    /// The page whose own name this is.
    pub fn whose_own(&self, name: &str) -> Option<PageId> {
        self.first(&self.own, name)
    }

    /// The page that has this as another name, whether or not one has it as its own.
    pub fn whose_alias(&self, name: &str) -> Option<PageId> {
        self.first(&self.aliases, name)
    }

    /// The other files that claim the name of this one, by the path.
    pub fn others_of_name(&self, page: PageId) -> Vec<PageId> {
        let who = self.pages.get(&page).map_or(vec![], |entry| self.whose_files(&entry.name));
        who.into_iter().filter(|other| *other != page).collect()
    }

    /// The pages with a file whose own name this is, by the path: more than one is for the user to settle.
    pub fn whose_files(&self, name: &str) -> Vec<PageId> {
        self.with_files(self.own.get(&name_key(name)).map_or(&[], Vec::as_slice))
    }

    /// Each name that several pages with a file have, and these pages.
    pub fn doubled_names(&self) -> Vec<(&str, Vec<PageId>)> {
        let several = self.own.values().filter(|who| who.len() > 1).map(|who| self.with_files(who));
        let mut doubled: Vec<_> =
            several.filter(|who| who.len() > 1).map(|who| (self.pages[&who[0]].name.as_str(), who)).collect();
        doubled.sort_unstable();
        doubled
    }

    fn with_files(&self, pages: &[PageId]) -> Vec<PageId> {
        let mut pages: Vec<_> = pages.iter().filter_map(|p| Some((self.pages[p].file.as_ref()?, *p))).collect();
        pages.sort_unstable();
        pages.into_iter().map(|(_, page)| page).collect()
    }

    pub fn file_at(&self, path: &str) -> Option<PageId> {
        self.files.get(&name_key(path)).copied()
    }

    /// The path of a page's file if the page were called so: in the same folder, with the same ending. `None`: a file of this
    /// path is no page (`FileFor::LeftOut`).
    pub fn file_beside(&self, file: &str, name: &str) -> Option<String> {
        let folder = file.rfind('/').map_or("", |i| &file[..=i]);
        let end = file.rfind('.').map_or("", |i| &file[i..]);
        let path = format!("{folder}{}{end}", stem_for(name, self.settings.triple_lowbar));
        (path == file || self.settings.is_page(&path)).then_some(path)
    }

    /// The name a day has as a page, by the graph's settings.
    pub fn name_of_day(&self, day: Day) -> String {
        day.name(&self.settings)
    }

    pub fn is_a_day(&self, name: &str) -> bool {
        Day::named(name, &self.settings.day_title).is_some()
    }

    /// The day this page is.
    pub fn day_of(&self, page: PageId) -> Option<Day> {
        Day::named(&self.pages.get(&page)?.name, &self.settings.day_title)
    }

    /// The day that stands above this one in the journal, or below it: the next one with a file, up to today, which stands
    /// there without one, too.
    pub fn day_beside(&self, page: PageId, below: bool, today: Day) -> Option<PageId> {
        let day = self.day_of(page)?;
        let is_shown = |(d, page): &(Day, PageId)| *d == today || self.pages[page].file.is_some();
        let next = if below {
            self.days_in((Unbounded, Included(day.min(today)))).rev().filter(|(d, _)| *d < day).find(is_shown)
        } else if day < today {
            self.days_in((Excluded(day), Included(today))).find(is_shown)
        } else {
            None
        };
        next.map(|(_, page)| page)
    }
    /// The days that have a page, in their order.
    fn days_in(&self, which: (Bound<Day>, Bound<Day>)) -> impl DoubleEndedIterator<Item = (Day, PageId)> {
        self.days.range(which).filter_map(|day| Some((*day, self.first(&self.own, &self.name_of_day(*day))?)))
    }

    /// The pages of so many days before this one, or of all, the nearest first; as long as pages are unread, one of them may be a
    /// day.
    pub fn days_before(&self, day: Day, count: Option<u32>) -> Answer<impl Iterator<Item = PageId>> {
        if self.unread > 0 {
            return Answer::NotYet;
        }
        let from = count.and_then(|count| day.later(-i64::from(count))).map_or(Unbounded, Included);
        // a range from a day to the same one without it would be none
        let days = self.days_in((from, Included(day))).rev();
        Answer::Is(days.filter(move |(d, _)| *d < day).map(|(_, page)| page))
    }

    /// The block with this `id::`; if two claim it, always the same one.
    pub fn who_has(&self, id: &GivenId, pages: &Pages) -> Answer<Option<(PageId, BlockId)>> {
        match self.who_claims(id, pages) {
            Answer::Is(who) => Answer::Is(who.first().copied()),
            Answer::NotYet => Answer::NotYet,
        }
    }

    /// All blocks with this `id::`; the first is the one that links lead to.
    pub fn who_claims(&self, id: &GivenId, pages: &Pages) -> Answer<Vec<(PageId, BlockId)>> {
        if self.unread > 0 {
            return Answer::NotYet;
        }
        Answer::Is(self.by_place(self.ids.get(id), pages))
    }

    /// The template of this name; of several always the same one.
    pub fn template_named(&self, name: &str, pages: &Pages) -> Answer<Option<(PageId, BlockId)>> {
        if self.unread > 0 {
            return Answer::NotYet;
        }
        Answer::Is(self.by_place(self.templates.get(&name_key(name)), pages).first().copied())
    }

    /// By the path, and on one page from above: so it is the same after a restart, whatever was done before.
    fn by_place(&self, who: Option<&Vec<(PageId, BlockId)>>, pages: &Pages) -> Vec<(PageId, BlockId)> {
        let mut who = who.cloned().unwrap_or_default();
        if who.len() > 1 {
            let path = |page: &PageId| self.pages.get(page).and_then(|e| e.file.clone());
            let place =
                |(page, block): &(PageId, BlockId)| pages.get(*page).and_then(|p| p.remembered_position(*block));
            who.sort_by_cached_key(|w| (path(&w.0).is_none(), path(&w.0), place(w), w.1));
        }
        who
    }

    /// Another block has this `id::`, as far as is known; this one may stand on another page since.
    pub fn is_taken(&self, id: &GivenId, by: BlockId) -> bool {
        self.ids.get(id).is_some_and(|who| who.iter().any(|(_, block)| *block != by))
    }

    pub fn who_refers(&self, id: &GivenId) -> Answer<Vec<(PageId, BlockId)>> {
        if self.unread > 0 {
            return Answer::NotYet;
        }
        let who: HashSet<_> = self.refers.get(id).into_iter().flatten().copied().collect();
        let mut who: Vec<_> = who.into_iter().collect();
        who.sort_unstable();
        Answer::Is(who)
    }
}
