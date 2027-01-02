//! Who links to a page, narrowed by what else stands in the entry of each block that does (chapter 04).
use crate::lens::Lens;
use crate::lists::{Lists, key_of};
use crate::target::Target;
use crate::words::Words;
use crate::{Name, Question, names};
use memchr::memmem::Finder;
use page::{Answer, Day, Filters, Named, Snapshot, State, links_in, meaning};
use rules::{Page, PageId};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

pub(crate) struct Linking {
    target: Target,
    words: Option<Words>,
    with: Vec<Beside>,
    without: Vec<Beside>,
    filters: Filters,
    /// Not links are asked for, but places that only say its name.
    named: Option<Naming>,
}

struct Naming {
    named: Named,
    sought: Vec<Finder<'static>>,
}

impl Naming {
    fn of(page: &str, graph: &Snapshot) -> Self {
        let named = Named::of(page, &graph.directory, &graph.settings);
        let sought = named.sought().iter().map(|name| Finder::new(name).into_owned()).collect();
        Naming { named, sought }
    }

    /// Only what holds a name is read.
    fn rows(&self, lens: &Lens) -> Vec<usize> {
        let mut rows: Vec<usize> = self.sought.iter().flat_map(|name| lens.holding(name, |_, _| true)).collect();
        rows.sort_unstable();
        rows.dedup();
        rows.retain(|&row| self.named.is_in(&lens.page.row()[row], lens.kind(), lens.settings));
        rows
    }
}

/// Something named in an entry: a page, or a state of a task.
struct Beside {
    target: Target,
    state: Option<State>,
}

impl Linking {
    /// `None`: it is another question.
    pub(crate) fn new(question: &Question, graph: &Snapshot) -> Option<Self> {
        let (page, words, filters) = asked(question)?;
        let beside = |name: &String| Beside {
            target: Target::new(name, graph),
            state: State::of_word(&name.trim().to_uppercase()),
        };
        let filters = filters_of(page, filters, graph);
        let is_named = matches!(question, Question::Mentions { .. } | Question::BesideMentions { .. });
        Some(Linking {
            named: is_named.then(|| Naming::of(page, graph)),
            target: Target::new(page, graph),
            words: Some(Words::new(words, graph.settings.accents_count)).filter(|w| !w.are_none()),
            with: filters.with.iter().map(beside).collect(),
            without: filters.without.iter().map(beside).collect(),
            filters,
        })
    }

    /// Would it be asked in the same way now?
    pub(crate) fn stands(&self, question: &Question, graph: &Snapshot) -> bool {
        let Some((page, _, filters)) = asked(question) else { return false };
        let mut beside = self.with.iter().zip(&self.filters.with).chain(self.without.iter().zip(&self.filters.without));
        self.target.stands(page, graph)
            && self.named.as_ref().is_none_or(|n| n.named == Named::of(page, &graph.directory, &graph.settings))
            && self.filters == filters_of(page, filters, graph)
            && beside.all(|(b, name)| b.target.stands(name, graph))
    }

    /// With the names the pages have.
    pub(crate) fn filters(&self, graph: &Snapshot, lists: &Lists) -> Filters {
        let called = |names: &[String]| names.iter().map(|n| own_name(graph, lists, n)).collect();
        Filters { with: called(&self.filters.with), without: called(&self.filters.without) }
    }

    /// Only on these is a block that links to it. `None`: no list knows who says its name.
    pub(crate) fn pages(&self, graph: &Snapshot, lists: &Lists) -> Option<HashSet<PageId>> {
        self.named.is_none().then(|| lists.pages_that_link_to(self.target.name(), graph))
    }

    pub(crate) fn names(&self) -> Option<&Named> {
        self.named.as_ref().map(|naming| &naming.named)
    }

    pub(crate) fn may_be_on(&self, page: PageId, graph: &Snapshot, lists: &Lists) -> bool {
        self.named.is_some() || lists.is_linked_on(page, self.target.name(), graph)
    }

    /// Do these filters say names of pages, which may come to be written otherwise?
    pub(crate) fn has_filters(&self) -> bool {
        !self.filters.are_none()
    }

    pub(crate) fn on_page(&self, lens: &mut Lens) -> Vec<usize> {
        let mut rows = match &self.named {
            Some(_) if self.target.is_left_out(lens.page) => vec![],
            Some(naming) => naming.rows(lens),
            None => self.target.linking(lens),
        };
        if self.words.is_some() || !self.with.is_empty() || !self.without.is_empty() {
            rows.retain(|&row| self.fits(&entry(lens.page, row), lens));
        }
        rows
    }

    fn fits(&self, entry: &[usize], lens: &mut Lens) -> bool {
        if self.words.as_ref().is_some_and(|w| !w.fit(&entry.iter().map(|&row| lens.seen(row)).collect::<Vec<_>>())) {
            return false;
        }
        let mut is_there = |beside: &Beside| {
            beside.target.is_meant(lens.name)
                || entry.iter().any(|&row| {
                    lens.links(row).iter().any(|(_, link)| beside.target.is_meant(link))
                        || beside.state.is_some() && beside.state == state(lens.page, row)
                })
        };
        self.with.iter().all(&mut is_there) && !self.without.iter().any(is_there)
    }

    /// What is named in the entries of these blocks, given by page and position, and in how many.
    pub(crate) fn beside(
        &self,
        graph: &Snapshot,
        lists: &Lists,
        rows: impl IntoIterator<Item = (PageId, Vec<usize>)>,
    ) -> Vec<Name> {
        let mut found: BTreeMap<String, (String, usize)> = BTreeMap::new();
        for (page, rows) in rows {
            let Some(page) = graph.pages.get(page) else { continue };
            let mut read: HashMap<usize, BTreeMap<String, String>> = HashMap::new();
            for row in rows {
                let mut in_entry: BTreeSet<String> = BTreeSet::new();
                for row in entry(page, row) {
                    let names = read.entry(row).or_insert_with(|| self.named(graph, lists, page, row));
                    for (key, name) in names {
                        if in_entry.insert(key.clone()) {
                            found.entry(key.clone()).or_insert_with(|| (name.clone(), 0)).1 += 1;
                        }
                    }
                }
            }
        }
        let mut found: Vec<_> = found.into_iter().map(|(key, (name, entries))| (Reverse(entries), key, name)).collect();
        found.sort();
        let spellings: Vec<String> = found.iter().map(|(.., name)| name.clone()).collect();
        let named = names::named(graph, lists, &spellings).into_iter();
        named.zip(found).map(|(name, (Reverse(links), ..))| Name { links, alias_of: None, ..name }).collect()
    }

    /// The names of the pages this block links to, as they are called, and its state; by what all their spellings share.
    fn named(&self, graph: &Snapshot, lists: &Lists, page: &Page, row: usize) -> BTreeMap<String, String> {
        let links = links_in(&page.row()[row], page.kind(), &graph.settings.properties).into_iter();
        let links = links.filter(|link| link.how.is_link() && !self.target.is_meant(&link.name));
        let names =
            links.map(|link| own_name(graph, lists, &link.name)).chain(state(page, row).map(|s| s.word().to_owned()));
        names.map(|name| (key_of(&name, &graph.settings), name)).collect()
    }
}

fn asked(question: &Question) -> Option<(&str, &str, Option<&Filters>)> {
    match question {
        Question::LinksTo { page, words, filters }
        | Question::BesideLinksTo { page, words, filters, .. }
        | Question::Mentions { page, words, filters }
        | Question::BesideMentions { page, words, filters, .. } => Some((page, words, filters.as_ref())),
        Question::Take(take) => match &take.from {
            crate::TakeFrom::LinksTo { page, words, filters } => Some((page, words, filters.as_ref())),
            _ => None,
        },
        _ => None,
    }
}

pub(crate) fn filters_of(page: &str, given: Option<&Filters>, graph: &Snapshot) -> Filters {
    let own = || match graph.directory.page_named(page) {
        Answer::Is(page) => page.and_then(|page| graph.pages.get(page)).map(|page| Filters::of(page)),
        Answer::NotYet => None,
    };
    given.cloned().or_else(own).unwrap_or_default()
}

/// What the page is called to which this leads, or how the name is mostly written if there is none.
fn own_name(graph: &Snapshot, lists: &Lists, name: &str) -> String {
    if let Answer::Is(Some(page)) = graph.directory.page_named(name) {
        return graph.directory.name_of(page).unwrap_or(name).to_owned();
    }
    match (State::of_word(&name.to_uppercase()), Day::named(name, &graph.settings.day_title)) {
        (Some(state), _) => state.word().to_owned(),
        (_, Some(day)) => day.as_said(&graph.settings.day_title),
        _ => lists.spelling(&key_of(name, &graph.settings)).unwrap_or(name.to_owned()),
    }
}

fn state(page: &Page, row: usize) -> Option<State> {
    meaning(&page.row()[row], page.kind()).state.map(|(state, _)| state)
}

/// Positions of what belongs to the entry of this block: all it stands under, itself, and all under it.
fn entry(page: &Page, row: usize) -> Vec<usize> {
    if row == 0 {
        return vec![0]; // nothing stands under the head
    }
    let mut entry = Vec::new();
    let mut up = row;
    while let Some(parent) = page.parent(up) {
        entry.insert(0, parent);
        up = parent;
    }
    let depth = page.row()[row].depth;
    let behind = page.row()[row + 1..].iter().enumerate().filter(|(_, b)| b.is_here());
    entry.push(row);
    entry.extend(behind.take_while(|(_, b)| b.depth > depth).map(|(i, _)| row + 1 + i));
    entry
}
