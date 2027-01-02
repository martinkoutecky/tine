//! The two things across pages that a walk would find too slowly (F2). They belong to one revision and follow to the next
//! by the pages that differ; thrown away, they are made anew.
use crate::heads::Heads;
use crate::names::tags_of;
use crate::used::Properties;
use crate::walk::{Stop, walk};
use crate::web::Web;
use page::{Answer, Day, Directory, Settings, Snapshot, has_words, icon_of, is_favorites, links_in, name_key};
use rules::{Block, BlockId, Page, PageId, Pages, Stamp, counts};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};

/// Another one whenever something is otherwise in what it stands for: so an answer knows whether it still stands (F4).
#[derive(Clone, Debug, Default)]
pub(crate) struct Turn(Arc<()>);

impl PartialEq for Turn {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Turn {
    pub(crate) fn turns(&mut self) {
        *self = Turn::default();
    }
}

/// Comes again and again while many pages are walked through.
pub type Meanwhile<'a> = &'a mut dyn FnMut(&Lists);

#[derive(Debug, Default)]
pub struct Lists {
    /// `None`: nothing is known yet.
    of: Option<Of>,
    /// Where names and ids lead, what the pages are called and their order, which could be read, and the settings.
    pub(crate) leads: Turn,
    /// Which names are linked to, how often and in which spelling, and of the pages which are empty, their icons and their tags.
    pub(crate) links: Turn,
    linked: Linked,
    order: Order,
    /// Of `leads` and `links`; made when a query asks for it.
    web: OnceLock<Web>,
    pub(crate) properties: Properties,
    pub(crate) heads: Heads,
    pub(crate) drawn: Drawn,
}

/// What was chosen by chance, by the number of the draw: it stays while one looks at it. Forgotten, it is drawn again.
#[derive(Debug, Default)]
pub(crate) struct Drawn(Mutex<VecDeque<(u32, HashSet<u64>)>>);

impl Drawn {
    /// More queries than anybody has on the screen.
    const MOST: usize = 200;

    pub(crate) fn of(&self, draw: u32) -> HashSet<u64> {
        let all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.iter().find(|(d, _)| *d == draw).map(|(_, chosen)| chosen.clone()).unwrap_or_default()
    }
    pub(crate) fn keep(&self, draw: u32, chosen: HashSet<u64>) {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.retain(|(d, _)| *d != draw);
        all.push_back((draw, chosen));
        if all.len() > Self::MOST {
            all.pop_front();
        }
    }
}

/// The snapshot they belong to.
#[derive(Debug)]
struct Of {
    revision: u64,
    pages: Pages,
    settings: Arc<Settings>,
    /// To know it again; the authority writes into its own as long as nobody holds it, and moves it if somebody remembers it.
    directory: Weak<Directory>,
    reading: bool,
    not_read: Vec<(PageId, String)>,
}

impl Of {
    fn new(graph: &Snapshot) -> Self {
        Of {
            revision: graph.revision,
            pages: graph.pages.clone(),
            settings: graph.settings.clone(),
            directory: Arc::downgrade(&graph.directory),
            reading: graph.reading,
            not_read: graph.not_read.clone(),
        }
    }
    /// Do names lead as they did, as far as the pages were read?
    fn leads_as(&self, graph: &Snapshot) -> bool {
        std::ptr::eq(self.directory.as_ptr(), Arc::as_ptr(&graph.directory))
            && (self.reading, &self.not_read) == (graph.reading, &graph.not_read)
    }
}

impl Lists {
    /// Only for queries. `false`: stopped, and they belong to the pages of before still.
    pub(crate) fn follow_heads(&mut self, graph: &Snapshot, stop: &Stop, meanwhile: Meanwhile) -> bool {
        let read = self.heads.read(graph, stop, &mut || meanwhile(self));
        read.map(|read| self.heads.follow(graph, read)).is_some()
    }

    pub(crate) fn is_known(&self) -> bool {
        self.of.is_some()
    }

    /// The same for questions about properties.
    pub(crate) fn follow_properties(&mut self, graph: &Snapshot, stop: &Stop, meanwhile: Meanwhile) -> bool {
        let read = self.properties.read(graph, stop, &mut || meanwhile(self));
        read.map(|read| self.properties.follow(graph, read)).is_some()
    }

    pub(crate) fn web(&self, graph: &Snapshot) -> &Web {
        self.web.get_or_init(|| Web::new(graph, self))
    }

    /// They belong to this snapshot from now on. `false`: stopped, and nothing is known.
    pub(crate) fn follow(&mut self, graph: &Snapshot, stop: &Stop) -> bool {
        let turns = (self.leads.clone(), self.links.clone());
        match self.of.take() {
            Some(before) if before.settings == graph.settings => {
                let mut leads_as_before = before.leads_as(graph);
                // a page of which only the file is known may be renamed without a new revision
                if before.revision != graph.revision || !same(&before.pages, &graph.pages) {
                    if self.linked.follow(&before.pages, graph) {
                        self.links.turns();
                    }
                    leads_as_before &= !self.order.follow(&before.pages, graph);
                }
                if !leads_as_before {
                    self.leads.turns();
                }
            }
            _ => {
                self.leads.turns();
                self.links.turns();
                self.linked = Linked::default();
                self.order = Order::default();
                if !self.linked.read(graph, stop) {
                    return false;
                }
                graph.pages.iter().for_each(|p| _ = self.order.put(p.id, graph));
            }
        }
        if turns != (self.leads.clone(), self.links.clone()) {
            self.web = OnceLock::new();
        }
        self.of = Some(Of::new(graph));
        true
    }

    /// The names that some block links to, each once, whatever the spelling, by its key.
    pub(crate) fn linked(&self) -> impl Iterator<Item = (&str, &Used)> {
        self.linked.names.iter().inspect(|_| counts(|l| l.pages += 1)).map(|(key, used)| (key.as_str(), used))
    }

    /// Those that begin so.
    pub(crate) fn linked_under(&self, above: &str) -> impl Iterator<Item = (&str, &Used)> {
        let from = self.linked.names.range(above.to_owned()..).take_while(move |(key, _)| key.starts_with(above));
        from.inspect(|_| counts(|l| l.pages += 1)).map(|(key, used)| (key.as_str(), used))
    }

    /// The pages whose name begins so. A day is none of them, unless days are written with a slash.
    pub(crate) fn pages_under(&self, graph: &Snapshot, above: &str) -> Vec<PageId> {
        let first = (Reverse(None), above.to_owned(), None, PageId(Stamp::new(0, 0)));
        let days = graph.settings.day_title.contains('/').then(|| self.order.all.range(..&first));
        let days = days.into_iter().flatten().take_while(|(day, ..)| day.0.is_some());
        let begins = |rank: &&Rank| rank.1.starts_with(above);
        let others = self.order.all.range(&first..).take_while(begins);
        let looked = |_: &&Rank| counts(|l| l.pages += 1);
        days.inspect(looked).filter(begins).chain(others.inspect(looked)).map(|(.., page)| *page).collect()
    }

    /// How many blocks link to this name, whatever leads to the same page counted together, that page's own left out: as many
    /// as its linked references are (Q32).
    pub(crate) fn links_to(&self, name: &str, graph: &Snapshot) -> usize {
        let used = self.used(name, graph);
        let is_once = used.len() == 1;
        let own = own_page(name, graph);
        if is_once {
            return used.iter().map(|used| used.blocks.len() - own.map_or(0, |own| used.on(own).len())).sum();
        }
        let blocks = used.into_iter().flat_map(|used| &used.blocks).filter(|(page, _)| Some(*page) != own);
        blocks.collect::<HashSet<_>>().len()
    }

    /// Is it the page that is called so?
    pub(crate) fn is_own(&self, page: PageId, name: &str, graph: &Snapshot) -> bool {
        own_page(name, graph) == Some(page)
    }

    /// Those on this page.
    pub(crate) fn linking_on(&self, page: PageId, name: &str, graph: &Snapshot) -> Vec<BlockId> {
        self.used(name, graph).iter().flat_map(|used| used.on(page)).map(|(_, block)| *block).collect()
    }

    /// Is there such a block on this page?
    pub(crate) fn is_linked_on(&self, page: PageId, name: &str, graph: &Snapshot) -> bool {
        self.used(name, graph).iter().any(|used| !used.on(page).is_empty())
    }

    /// The pages with such a block, and it may be that page itself.
    pub(crate) fn pages_that_link_to(&self, name: &str, graph: &Snapshot) -> HashSet<PageId> {
        self.used(name, graph).into_iter().flat_map(Used::pages).collect()
    }

    /// By all names that lead where this one does.
    fn used(&self, name: &str, graph: &Snapshot) -> Vec<&Used> {
        let names = graph.directory.names_of(name);
        let keys: BTreeSet<String> = names.iter().map(|name| key_of(name, &graph.settings)).collect();
        keys.iter().filter_map(|key| self.linked.names.get(key)).collect()
    }

    /// The one that is used most of its spellings.
    pub(crate) fn spelling(&self, key: &str) -> Option<String> {
        self.linked.names.get(key).map(|used| used.spelling().to_owned())
    }

    /// The days, the newest first, then the others by name (F7).
    pub(crate) fn in_order<'a>(&'a self, graph: &'a Snapshot) -> impl Iterator<Item = &'a Arc<Page>> {
        let looked = |_: &&Rank| counts(|l| l.pages += 1);
        self.order.all.iter().inspect(looked).filter_map(|(.., page)| graph.pages.get(*page))
    }

    /// The same of these alone.
    pub(crate) fn these_in_order<'a>(
        &'a self,
        graph: &'a Snapshot,
        these: impl Iterator<Item = PageId>,
    ) -> Vec<&'a Arc<Page>> {
        let mut ranks: Vec<&Rank> = these.filter_map(|page| self.order.of.get(&page)).collect();
        ranks.sort_unstable();
        ranks.into_iter().filter_map(|(.., page)| graph.pages.get(*page)).collect()
    }
}

fn own_page(name: &str, graph: &Snapshot) -> Option<PageId> {
    match graph.directory.page_named(name) {
        Answer::Is(page) => page,
        Answer::NotYet => None,
    }
}

fn same(a: &Pages, b: &Pages) -> bool {
    a.differing(b).is_empty() && b.differing(a).is_empty()
}

/// What two spellings of one name have in common; the spellings of a day too.
pub(crate) fn key_of(name: &str, settings: &Settings) -> String {
    key_with(Day::named(name, &settings.day_title), name, &settings.day_title)
}

/// The same when the day it is, if one, is known already.
pub(crate) fn key_with(day: Option<Day>, name: &str, day_title: &str) -> String {
    day.map_or_else(|| name_key(name), |day| name_key(&day.as_said(day_title)))
}

/// How a name that is linked to is used.
#[derive(Debug, Default)]
pub(crate) struct Used {
    /// In each block that links to it one of them, and in how many that is.
    spellings: Vec<(String, u32)>,
    /// In the order of their numbers.
    blocks: Vec<(PageId, BlockId)>,
}

impl Used {
    /// The spelling used most, of equal ones the first.
    pub(crate) fn spelling(&self) -> &str {
        let most = self.spellings.iter().max_by_key(|(name, n)| (*n, Reverse(name)));
        most.map_or("", |(name, _)| name)
    }

    /// Those with a block that links to it, each as often as there are such blocks.
    pub(crate) fn pages(&self) -> impl Iterator<Item = PageId> {
        self.blocks.iter().map(|(page, _)| *page)
    }

    fn on(&self, page: PageId) -> &[(PageId, BlockId)] {
        let from = self.blocks.partition_point(|(other, _)| *other < page);
        &self.blocks[from..from + self.blocks[from..].partition_point(|(other, _)| *other == page)]
    }

    fn put(&mut self, name: String, place: (PageId, BlockId)) {
        self.add(name, 1);
        let at = self.blocks.partition_point(|there| *there < place);
        self.blocks.insert(at, place);
    }

    fn add(&mut self, name: String, n: u32) {
        match self.spellings.iter_mut().find(|(s, _)| *s == name) {
            Some((_, there)) => *there += n,
            None => self.spellings.push((name, n)),
        }
    }

    fn take(&mut self, name: &str, place: (PageId, BlockId)) {
        if let Some((_, there)) = self.spellings.iter_mut().find(|(s, _)| s == name) {
            *there -= 1;
        }
        self.spellings.retain(|(_, n)| *n > 0);
        if let Ok(at) = self.blocks.binary_search(&place) {
            self.blocks.remove(at);
        }
    }
}

#[derive(Debug, Default)]
struct Linked {
    names: BTreeMap<String, Used>,
}

impl Linked {
    fn read(&mut self, graph: &Snapshot, stop: &Stop) -> bool {
        let pages: Vec<_> = graph.pages.iter().collect();
        let settings = &graph.settings;
        let on_page = |page: &Arc<Page>, found: &mut Linked| {
            for (key, name, place) in linked_in(page, page.row(), settings) {
                let used = found.names.entry(key).or_default();
                used.blocks.push(place);
                used.add(name, 1);
            }
        };
        let is_whole = walk(&pages, stop, &mut || {}, on_page, |found| {
            for (key, used) in found.names {
                let all = self.names.entry(key).or_default();
                all.blocks.extend(used.blocks);
                used.spellings.into_iter().for_each(|(spelling, n)| all.add(spelling, n));
            }
        });
        self.names.values_mut().for_each(|used| used.blocks.sort_unstable());
        is_whole
    }

    /// Reads only blocks that differ. Answers whether anything is otherwise now, or what a name says of its page (see `links`).
    fn follow(&mut self, before: &Pages, graph: &Snapshot) -> bool {
        let mut is_otherwise = false;
        let says = |page| (has_words(page), icon_of(page), tags_of(page, &graph.settings));
        let (mut come, mut gone) = (BTreeSet::new(), BTreeSet::new());
        for (pages, other, is_there) in [(&graph.pages, before, true), (before, &graph.pages, false)] {
            for page in pages.differing(other).iter().filter_map(|p| pages.get(*p)) {
                let same: HashSet<*const Block> =
                    other.get(page.id).iter().flat_map(|p| p.row()).filter(|b| b.is_here()).map(Arc::as_ptr).collect();
                let how = |page: &Page| (page.kind(), is_favorites(page));
                is_otherwise = is_otherwise || other.get(page.id).is_none_or(|other| says(other) != says(page));
                let is_read_otherwise = other.get(page.id).is_some_and(|other| how(other) != how(page));
                let differ = page.row().iter().filter(|b| is_read_otherwise || !same.contains(&Arc::as_ptr(b)));
                let these = linked_in(page, differ, &graph.settings);
                if is_there { come.extend(these) } else { gone.extend(these) }
            }
        }
        for (key, name, place) in gone.difference(&come) {
            let Some(used) = self.names.get_mut(key) else { continue };
            used.take(name, *place);
            if used.blocks.is_empty() {
                self.names.remove(key);
            }
        }
        for (key, name, place) in come.difference(&gone) {
            self.names.entry(key.clone()).or_default().put(name.clone(), *place);
        }
        is_otherwise || come != gone
    }
}

/// What these blocks of the page link to: the key of the name, the name as it is written there, and where. A block counts once
/// for a name, however often it links to it.
fn linked_in<'a>(
    page: &Page,
    blocks: impl IntoIterator<Item = &'a Arc<Block>>,
    settings: &Settings,
) -> Vec<(String, String, (PageId, BlockId))> {
    let kind = page.kind();
    let mut found = Vec::new();
    for block in blocks.into_iter().filter(|b| b.is_here() && !is_favorites(page)) {
        let links = links_in(block, kind, &settings.properties).into_iter().filter(|l| l.how.is_link());
        let names: BTreeMap<String, String> = links.map(|l| (key_of(&l.name, settings), l.name)).collect();
        found.extend(names.into_iter().map(|(key, name)| (key, name, (page.id, block.id))));
    }
    found
}

/// By day, name, file, and only then by the number that a page gets anew at each start.
type Rank = (Reverse<Option<Day>>, String, Option<String>, PageId);

#[derive(Debug, Default)]
struct Order {
    all: BTreeSet<Rank>,
    of: HashMap<PageId, Rank>,
}

impl Order {
    /// Answers whether it is another one now.
    fn follow(&mut self, before: &Pages, graph: &Snapshot) -> bool {
        let gone = before.differing(&graph.pages).into_iter();
        let changed: BTreeSet<_> = gone.chain(graph.pages.differing(before)).collect();
        let mut is_another = false;
        for page in changed {
            is_another |= self.put(page, graph);
        }
        is_another
    }

    fn put(&mut self, page: PageId, graph: &Snapshot) -> bool {
        let there = graph.pages.get(page).and_then(|p| Some((graph.directory.own_name_of(page)?, p)));
        let now = there.map(|(name, p)| {
            let day = Day::named(name, &graph.settings.day_title);
            (Reverse(day), name_key(name), p.file.clone(), page)
        });
        if self.of.get(&page) == now.as_ref() {
            return false;
        }
        if let Some(rank) = self.of.remove(&page) {
            self.all.remove(&rank);
        }
        if let Some(rank) = now {
            self.of.insert(page, rank.clone());
            self.all.insert(rank);
        }
        true
    }
}
