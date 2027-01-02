//! A page asked about, under all its names, and who links to it (chapter 04).
use crate::lens::Lens;
use memchr::memmem::Finder;
use page::{Answer, Day, Priority, Snapshot, State, fold, is_favorites, may_be_link, name_key};
use rules::{Page, PageId};
use std::collections::BTreeSet;
use std::ops::Range;

pub(crate) struct Target {
    /// As it was asked for.
    name: String,
    sense: Sense,
    day_title: String,
    /// Its names, a day in all spellings, folded; none that begins with another one.
    sought: Vec<Finder<'static>>,
    /// What names of several words begin with: between them a property's name may have other signs (chapter 05).
    joined: Vec<Finder<'static>>,
}

/// What a question about a page rests on besides the pages that are looked at (F4): where the name leads, and the names of
/// that page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Sense {
    page: Option<PageId>,
    keys: BTreeSet<String>,
    days: BTreeSet<Day>,
}

impl Sense {
    fn of(name: &str, graph: &Snapshot) -> (Self, Vec<String>) {
        // while pages are unread, a name may lead elsewhere in the end; the answer says that it isn't whole
        let page = match graph.directory.page_named(name) {
            Answer::Is(page) => page,
            Answer::NotYet => None,
        };
        let names = graph.directory.names_of(name);
        let days = names.iter().filter_map(|n| Day::named(n, &graph.settings.day_title)).collect();
        (Sense { page, keys: names.iter().map(|n| name_key(n)).collect(), days }, names)
    }
}

/// Do two questions about them ask the same?
impl PartialEq for Target {
    fn eq(&self, other: &Self) -> bool {
        self.sense == other.sense
    }
}

impl Target {
    pub(crate) fn new(name: &str, graph: &Snapshot) -> Self {
        let (sense, mut names) = Sense::of(name, graph);
        let day_title = graph.settings.day_title.clone();
        names.extend(sense.days.iter().flat_map(|day| day.spellings(&day_title)));
        let all: BTreeSet<Vec<u8>> =
            names.iter().map(|n| fold(n.trim(), graph.settings.accents_count)).filter(|n| !n.is_empty()).collect();
        let is_covered = |n: &&Vec<u8>| all.iter().any(|o| o != *n && n.starts_with(o));
        let sought = all.iter().filter(|n| !is_covered(n)).map(|n| Finder::new(n).into_owned()).collect();
        let first = |n: &Vec<u8>| {
            n.iter().position(|b| *b == b'-').filter(|end| *end > 0).map(|end| Finder::new(&n[..end]).into_owned())
        };
        let joined = if graph.settings.properties.by_name { all.iter().filter_map(first).collect() } else { vec![] };
        Target { name: name.to_owned(), sense, day_title, sought, joined }
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    /// Would it be asked in the same way now?
    pub(crate) fn stands(&self, name: &str, graph: &Snapshot) -> bool {
        self.day_title == graph.settings.day_title && self.sense == Sense::of(name, graph).0
    }

    pub(crate) fn is_meant(&self, link: &str) -> bool {
        let day = || Day::named(link, &self.day_title);
        self.sense.keys.contains(&name_key(link))
            || !self.sense.days.is_empty() && day().is_some_and(|d| self.sense.days.contains(&d))
    }

    pub(crate) fn is_page(&self, page: PageId) -> bool {
        self.sense.page == Some(page)
    }

    /// Nobody asks what stands on the page itself, or on that of the favorites.
    pub(crate) fn is_left_out(&self, page: &Page) -> bool {
        self.is_page(page.id) || is_favorites(page)
    }

    /// Positions of the blocks that link to it; its own page is left out, and that of the favorites.
    pub(crate) fn linking(&self, lens: &mut Lens) -> Vec<usize> {
        if self.is_left_out(lens.page) {
            return vec![];
        }
        let mut rows = self.may_link(lens);
        rows.retain(|&row| lens.links(row).iter().any(|(_, link)| self.is_meant(link)));
        rows
    }

    /// Positions of the blocks that a query for it finds by what they say (chapter 08): a link to a page under it counts, and as in
    /// Logseq a task counts as a link to its state and its priority.
    pub(crate) fn mentioned(&self, lens: &mut Lens, state: Option<State>, priority: Option<Priority>) -> Vec<usize> {
        let mut rows = self.may_link(lens);
        let is_under = |link: &str| link.match_indices('/').any(|(at, _)| self.is_meant(&link[..at]));
        rows.retain(|&row| lens.links(row).iter().any(|(_, link)| self.is_meant(link) || is_under(link)));
        if state.is_some() || priority.is_some() {
            let mut all = lens.all();
            all.retain(|row| {
                state.is_some() && lens.state(*row) == state || priority.is_some() && lens.priority(*row) == priority
            });
            rows.extend(all);
            rows.sort_unstable();
            rows.dedup();
        }
        rows
    }

    /// Only the text says so: some of them may link to something else.
    fn may_link(&self, lens: &Lens) -> Vec<usize> {
        let is_joined = |text: &[u8], place: Range<usize>| {
            matches!(text.get(place.end), Some(b'-' | b'_' | b' ')) && may_be_link(text, place)
        };
        let whole = self.sought.iter().flat_map(|name| lens.holding(name, may_be_link));
        let joined = self.joined.iter().flat_map(|word| lens.holding(word, is_joined));
        let mut rows: Vec<usize> = whole.chain(joined).collect();
        rows.sort_unstable();
        rows.dedup();
        rows
    }
}
