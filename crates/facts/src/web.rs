//! The pages by their links, for the conditions of a query that lead from page to page (chapter 08).
use crate::Name;
use crate::heads::Heads;
use crate::lens::Lens;
use crate::lists::{Lists, Meanwhile, key_of};
use crate::names::{Typed, all_pages};
use crate::query::{Asking, Clock, Device};
use crate::sieve::{Rest, Sieve};
use crate::walk::{Stop, walk};
use page::Snapshot;
use queries::{Around, Condition, NotRun, Way};
use rules::{BlockId, Page, PageId, Pages, counts};
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

/// Names of pages, by `key_of`.
pub(crate) type Names = HashSet<String>;

/// What a query is made ready with.
pub(crate) struct Ground<'a> {
    pub(crate) graph: &'a Snapshot,
    pub(crate) lists: &'a Lists,
    pub(crate) clock: Clock,
    by_sound: bool,
    /// The block it is written in: what it says is not what is sought.
    pub(crate) within: Option<BlockId>,
    stop: &'a Stop,
    /// The same query as it was made ready last.
    before: Option<&'a Asking>,
    /// What the new one has found out about the blocks of all pages.
    pub(crate) held: RefCell<Vec<Held>>,
    meanwhile: RefCell<Meanwhile<'a>>,
}

/// The pages with a block for which this is true. After a change only the pages that differ are looked at.
pub(crate) struct Held {
    what: Condition,
    sieve: Arc<Sieve>,
    pages: Pages,
    found: HashSet<PageId>,
}

impl Held {
    /// `true`: they are others now. Stopped, nobody sees the answer.
    pub(crate) fn follow(&mut self, graph: &Snapshot, lists: &Lists, stop: &Stop, meanwhile: Meanwhile) -> bool {
        let mut touched: BTreeSet<PageId> = graph.pages.differing(&self.pages).into_iter().collect();
        touched.extend(self.pages.differing(&graph.pages));
        let mut are_others = false;
        for id in touched {
            let fits = graph.pages.get(id).is_some_and(|page| has_one(&self.sieve, page, graph, &lists.heads, stop));
            are_others |= if fits { self.found.insert(id) } else { self.found.remove(&id) };
            counts(|l| l.pages += 1);
            meanwhile(lists);
        }
        self.pages = graph.pages.clone();
        are_others
    }
}

/// Is there a block on this page that fits?
fn has_one(sieve: &Sieve, page: &Page, graph: &Snapshot, heads: &Heads, stop: &Stop) -> bool {
    Lens::new(page, graph, heads, stop).is_some_and(|mut lens| {
        let rows = lens.rows();
        !sieve.fitting(&mut lens, rows, &Default::default()).is_empty()
    })
}

/// Every page and every name that is only linked to has a number.
#[derive(Debug)]
pub(crate) struct Web {
    all: Vec<Name>,
    of_page: HashMap<PageId, usize>,
    /// Links to others, as the linked references of those have them.
    from: Vec<Vec<usize>>,
    to: Vec<Vec<usize>>,
}

impl<'a> Ground<'a> {
    pub(crate) fn new(
        graph: &'a Snapshot,
        lists: &'a Lists,
        Device { clock, by_sound }: Device,
        within: Option<BlockId>,
        stop: &'a Stop,
        before: Option<&'a Asking>,
        meanwhile: Meanwhile<'a>,
    ) -> Self {
        Ground {
            graph,
            lists,
            clock,
            by_sound,
            within,
            stop,
            before,
            held: RefCell::default(),
            meanwhile: RefCell::new(meanwhile),
        }
    }

    /// The pages of which it is true that one there fits.
    pub(crate) fn pages(&self, around: &Around, what: &Condition) -> Result<Names, NotRun> {
        let sieve = Sieve::new(what, self)?;
        let web = self.lists.web(self.graph);
        let fitting = || (0..web.all.len()).filter(|i| self.fits(&sieve, &web.all[*i]));
        let found: HashSet<usize> = match around {
            Around::LinksTo => web.step(fitting(), &web.to),
            Around::LinkedFrom => web.step(fitting(), &web.from),
            Around::Within(steps, way) => {
                let begin: HashSet<usize> = fitting().collect();
                let mut found = begin.clone();
                for (goes, links) in [(Way::Out, &web.from), (Way::In, &web.to)] {
                    if *way == goes || *way == Way::Both {
                        found.extend(web.within(&begin, *steps, links));
                    }
                }
                found
            }
            Around::Blocks => {
                self.with_blocks(what, sieve).iter().filter_map(|page| web.of_page.get(page)).copied().collect()
            }
            _ => fitting().collect(),
        };
        let with_aliases = *around == Around::PagesItLinksTo;
        Ok(found.into_iter().flat_map(|i| self.keys(&web.all[i], with_aliases)).collect())
    }

    /// The pages whose names, taken together, have what was typed; or one of them sounds like it, as in the search box.
    pub(crate) fn called(&self, typed: &str) -> Names {
        let query = Typed::new(typed, self.graph, self.by_sound);
        let has = |name: &&Name| query.among(self.names(name, true));
        self.lists.web(self.graph).all.iter().filter(has).flat_map(|name| self.keys(name, false)).collect()
    }

    fn fits(&self, sieve: &Sieve, name: &Name) -> bool {
        let said = name.page.map_or(&[][..], |page| self.lists.heads.of(page));
        sieve.fits_page(&name.name, said, &self.graph.settings, &Default::default())
    }

    fn keys(&self, name: &Name, with_aliases: bool) -> Vec<String> {
        self.names(name, with_aliases).map(|name| key_of(name, &self.graph.settings)).collect()
    }

    fn names<'n>(&'n self, name: &'n Name, with_aliases: bool) -> impl Iterator<Item = &'n String> {
        let aliases = name.page.filter(|_| with_aliases).map_or(&[][..], |page| self.graph.directory.aliases_of(page));
        std::iter::once(&name.name).chain(aliases)
    }

    /// The pages with a block that fits.
    fn with_blocks(&self, what: &Condition, sieve: Sieve) -> HashSet<PageId> {
        let (graph, stop, heads) = (self.graph, self.stop, &self.lists.heads);
        let sieve = Arc::new(sieve);
        let meanwhile = &mut **self.meanwhile.borrow_mut();
        let known = self.before.and_then(|before| before.held_as(what, &sieve)).map(|mut held| {
            held.follow(graph, self.lists, stop, meanwhile);
            held
        });
        let held = known.unwrap_or_else(|| {
            let pages: Vec<&Arc<Page>> = graph.pages.iter().collect();
            let on_page = |page: &Arc<Page>, found: &mut Vec<PageId>| {
                found.extend(has_one(&sieve, page, graph, heads, stop).then_some(page.id));
            };
            let mut found = HashSet::new();
            // stopped, nobody sees the answer
            walk(&pages, stop, on_page, |some| {
                found.extend(some);
                meanwhile(self.lists);
            });
            Held { what: what.clone(), sieve, pages: graph.pages.clone(), found }
        });
        let found = held.found.clone();
        self.held.borrow_mut().push(held);
        found
    }
}

impl Asking {
    /// This was found out before, and rests on nothing that is otherwise now.
    fn held_as(&self, what: &Condition, sieve: &Sieve) -> Option<Held> {
        let mut held = self.held();
        let is_it = |held: &Held| held.what == *what && rests(&held.sieve) == rests(sieve);
        held.iter().position(is_it).map(|i| held.swap_remove(i))
    }
}

/// Besides the pages that are looked at.
pub(crate) fn rests(sieve: &Sieve) -> Vec<Rest<'_>> {
    let mut all = Vec::new();
    sieve.rests_on(&mut |one| all.push(one));
    all
}

impl Web {
    pub(crate) fn new(graph: &Snapshot, lists: &Lists) -> Self {
        let all = all_pages(graph, lists, None);
        let settings = &graph.settings;
        let of_page: HashMap<PageId, usize> = all.iter().enumerate().filter_map(|(i, n)| Some((n.page?, i))).collect();
        let mut of_key: HashMap<String, usize> = HashMap::new();
        for (page, i) in &of_page {
            of_key.extend(graph.directory.aliases_of(*page).iter().map(|alias| (key_of(alias, settings), *i)));
        }
        of_key.extend(all.iter().enumerate().map(|(i, name)| (key_of(&name.name, settings), i))); // these go before aliases
        let (mut from, mut to) = (vec![vec![]; all.len()], vec![vec![]; all.len()]);
        for (key, used) in lists.linked() {
            let Some(target) = of_key.get(key) else { continue };
            let mut last = None;
            for page in used.pages().filter_map(|page| of_page.get(&page)) {
                if page != target && last.replace(page) != Some(page) {
                    from[*page].push(*target);
                    to[*target].push(*page);
                }
            }
        }
        Web { all, of_page, from, to }
    }

    fn step(&self, begin: impl Iterator<Item = usize>, links: &[Vec<usize>]) -> HashSet<usize> {
        begin.flat_map(|i| &links[i]).copied().collect()
    }

    fn within(&self, begin: &HashSet<usize>, steps: usize, links: &[Vec<usize>]) -> HashSet<usize> {
        let (mut found, mut last) = (begin.clone(), begin.clone());
        for _ in 0..steps {
            last = self.step(last.into_iter(), links);
            last.retain(|i| found.insert(*i));
            if last.is_empty() {
                break;
            }
        }
        found
    }
}
