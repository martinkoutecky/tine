//! One page looked at by the questions of a walk: first its folded text, and only a block that holds what is sought is read.
use crate::heads::Heads;
use crate::walk::Stop;
use crate::words::Words;
use memchr::memmem::Finder;
use page::{
    DateKind, How, Kind, Meaning, Priority, Said, Settings, Snapshot, State, When, fold_into, links_in, meaning,
    said_in, visible,
};
use rules::{BlockId, Page};
use std::borrow::Cow;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

/// After so many blocks of one page somebody looks whether it is still wanted.
const LONG: usize = 1000;

pub(crate) struct Lens<'a> {
    pub(crate) page: &'a Page,
    pub(crate) name: &'a str,
    pub(crate) settings: &'a Settings,
    /// Its own properties; only for queries.
    pub(crate) said_by_page: &'a [Said],
    kind: Kind,
    /// The folded texts of the blocks that are here, a zero behind each.
    text: Vec<u8>,
    /// Of each of these blocks: where it ends in `text`, and its position in the row.
    ends: Vec<(usize, usize)>,
    links: HashMap<usize, Rc<Vec<(How, String)>>>,
    said: HashMap<usize, Rc<Vec<Said>>>,
    meanings: HashMap<usize, Rc<Meaning>>,
}

impl<'a> Lens<'a> {
    /// `None`: stopped.
    pub(crate) fn new(page: &'a Page, graph: &'a Snapshot, heads: &'a Heads, stop: &Stop) -> Option<Self> {
        let accents_count = graph.settings.accents_count;
        let mut lens = Lens::without_text(page, graph, heads);
        let (mut text, mut ends) = (Vec::new(), Vec::new());
        for (i, block) in page.row().iter().enumerate().filter(|(_, b)| b.is_here()) {
            if i % LONG == LONG - 1 && stop.is_set() {
                return None;
            }
            fold_into(&block.whole_text(), accents_count, &mut text);
            ends.push((text.len(), i));
            text.push(0);
        }
        (lens.text, lens.ends) = (text, ends);
        Some(lens)
    }

    /// For what single blocks say, not for looking for something.
    pub(crate) fn without_text(page: &'a Page, graph: &'a Snapshot, heads: &'a Heads) -> Self {
        Lens {
            page,
            name: graph.directory.own_name_of(page.id).unwrap_or_default(),
            settings: &graph.settings,
            said_by_page: heads.of(page.id),
            kind: page.kind(),
            text: vec![],
            ends: vec![],
            links: HashMap::new(),
            said: HashMap::new(),
            meanings: HashMap::new(),
        }
    }
    pub(crate) fn kind(&self) -> Kind {
        self.kind
    }

    pub(crate) fn all(&self) -> Vec<usize> {
        self.ends.iter().map(|(_, position)| *position).collect()
    }

    /// Positions of the blocks that hold this; `is_good` is asked about each place in the folded text until one is.
    pub(crate) fn holding(&self, sought: &Finder, is_good: impl Fn(&[u8], Range<usize>) -> bool) -> Vec<usize> {
        let (mut rows, mut at, mut row) = (Vec::new(), 0, 0);
        while let Some(found) = sought.find(&self.text[at..]) {
            let place = at + found..at + found + sought.needle().len();
            row += self.ends[row..].partition_point(|(end, _)| *end < place.end);
            let Some((end, position)) = self.ends.get(row) else { break };
            if is_good(&self.text, place.clone()) {
                rows.push(*position);
                at = end + 1;
            } else {
                at = place.start + 1;
            }
        }
        rows
    }

    /// Do these words stand on the page, whichever of them in whichever block but this one?
    pub(crate) fn holds_together(&self, words: &Words, but: Option<BlockId>) -> bool {
        let rows = || self.all().into_iter().filter(|&row| Some(self.page.row()[row].id) != but);
        words.may_fit(&self.text) && words.fit(&rows().map(|row| self.told(row)).collect::<Vec<_>>())
    }

    /// The folded text of a block as a user sees it: without its hidden lines.
    pub(crate) fn seen(&self, position: usize) -> Cow<'_, [u8]> {
        let i = self.ends.partition_point(|(_, p)| *p < position);
        let from = if i == 0 { 0 } else { self.ends[i - 1].0 + 1 };
        let text = &self.text[from..self.ends[i].0];
        // the parser is asked only if there may be lines that are hidden
        if page::SIGNS_OF_HIDDEN.iter().any(|line| memchr::memmem::find(text, line.as_bytes()).is_some()) {
            return page::fold(&visible(&self.page.row()[position], self.kind), self.settings.accents_count).into();
        }
        text.into()
    }

    /// The same without the text of the queries in it: else each that is saved would be found by every later one for its words.
    pub(crate) fn told(&self, position: usize) -> Cow<'_, [u8]> {
        let seen = self.seen(position);
        if memchr::memmem::find(&seen, b"query").is_none() {
            return seen;
        }
        let block = &self.page.row()[position];
        page::fold(&page::visible_but_queries(block, self.kind), self.settings.accents_count).into()
    }

    /// Those that a query can find: a head without a word is nothing.
    pub(crate) fn rows(&self) -> Vec<usize> {
        let mut rows = self.all();
        rows.retain(|&i| i > 0 || !self.page.row()[i].says_nothing());
        rows
    }

    /// The names a block links to, and how; read once for all questions.
    pub(crate) fn links(&mut self, position: usize) -> Rc<Vec<(How, String)>> {
        let read = || {
            let links = links_in(&self.page.row()[position], self.kind, &self.settings.properties).into_iter();
            Rc::new(links.filter(|l| l.how.is_link()).map(|l| (l.how, l.name)).collect())
        };
        self.links.entry(position).or_insert_with(read).clone()
    }

    /// The properties of a block, each once.
    pub(crate) fn said(&mut self, position: usize) -> Rc<Vec<Said>> {
        let read = || Rc::new(said_in(&self.page.row()[position], self.kind, &self.settings.properties));
        self.said.entry(position).or_insert_with(read).clone()
    }

    // The parser is asked only about a text that has the sign of what is sought.

    pub(crate) fn state(&mut self, position: usize) -> Option<State> {
        let first = self.page.row()[position].text().trim_start_matches(['#', ' ']);
        let word = first.split_ascii_whitespace().next().unwrap_or_default();
        State::of_word(word)?;
        self.meaning(position).state.as_ref().map(|(state, _)| *state)
    }
    pub(crate) fn priority(&mut self, position: usize) -> Option<Priority> {
        let text = self.page.row()[position].text();
        let sign = text.contains("[#").then(|| self.meaning(position).priority.clone()).flatten()?;
        Priority::of(&text[sign])
    }
    pub(crate) fn date(&mut self, position: usize, kind: DateKind) -> Option<When> {
        let sign = if kind == DateKind::Scheduled { "SCHEDULED:" } else { "DEADLINE:" };
        let is_there = self.page.row()[position].text().contains(sign);
        let dates = is_there.then(|| self.meaning(position))?;
        dates.dates.iter().find_map(|date| date.as_date().filter(|(k, _)| *k == kind)).map(|(_, when)| when)
    }

    fn meaning(&mut self, position: usize) -> Rc<Meaning> {
        let read = || Rc::new(meaning(&self.page.row()[position], self.kind));
        self.meanings.entry(position).or_insert_with(read).clone()
    }
}
