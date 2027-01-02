//! A question with its last answer: asked again, only the pages that differ are looked at, where that is enough (F4).
use crate::answer::{
    Above, Answer, Cell, Found, Hit, Mentioned, NotRead, Outline, OutlineOf, OutlineRow, Question, Quotable, Quote,
    Section, Whole,
};
use crate::arranged::Row;
use crate::endings::endings;
use crate::fields::in_pieces;
use crate::lens::Lens;
use crate::lists::{Lists, Meanwhile, Turn};
use crate::names;
use crate::narrowed::Linking;
use crate::print::build_print;
use crate::query::{Asking, Clock, Device};
use crate::take::{TakeDeps, TakeFrom, TakeMatches, take as build_take};
use crate::used::fitting;
use crate::walk::{Stop, walk};
use crate::words::Words;
use page::{
    Day, Filters, GivenId, Kept, Language, Named, Quotation, Reading, Settings, SlotKind, Snapshot, as_read,
    asks_alone, icon_of, meaning, print_of, quoted, slots,
};
use queries::NotRun;
use rules::{Block, BlockId, Letters, Page, PageId, Pages, counts};
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// So many letters of a block go with an answer.
const WORDS: usize = 200;
/// So many of them before what was sought.
const BEFORE: usize = 40;
/// And so many of what a block stands under.
const ABOVE: usize = 80;

/// So many changed pages are kept folded for the other questions asked at once.
const LENSES: usize = 8;

/// How this user looks for names.
#[derive(Clone, Debug, Default)]
pub struct Liking {
    /// Among names that fit what was typed equally well, these come first, in this order.
    pub habits: Vec<String>,
    /// Chinese names are found by their Pinyin, too.
    pub by_sound: bool,
}

pub struct Asked {
    question: Question,
    /// So many rows are wanted at first.
    pub most: usize,
    pub liking: Liking,
    /// To be set when nobody waits for the answer any more (F4).
    pub gone: Arc<AtomicBool>,
    found: Option<Last>,
    /// The answer that stands: another one is told only if it says something else.
    told: Option<Answer>,
    /// `None`: it has to be worked out anew.
    rests: Option<Rests>,
    /// The pages, as they were, of which it shows blocks that were not sought page by page.
    texts: Vec<Arc<Page>>,
    /// Extra dependencies noticed while expanding `Question::Take` (e.g. an embedded query or namespace tree).
    take_deps: (bool, bool),
}

/// What an answer rests on: as long as that is the same, it is the same too.
#[derive(PartialEq)]
struct Rests {
    /// Of the lists, those that this kind of question looks at. The rows found page by page are not among this: when one of
    /// their pages is another, `again` says so.
    turns: Vec<Turn>,
    day: Day,
    most: usize,
}

/// The blocks that fit in one revision.
struct Last {
    sought: Arc<Sought>,
    pages: Pages,
    settings: Arc<Settings>,
    /// Pages without any left out.
    rows: HashMap<PageId, Vec<At>>,
    /// Of a page: how many values were of another kind than what they are compared with.
    mismatched: HashMap<PageId, usize>,
}

/// Where a block stands that fits.
#[derive(Clone, Debug)]
pub(crate) struct At {
    pub(crate) block: BlockId,
    pub(crate) position: usize,
    /// Only for queries: what was found directly under it, and by what it is sorted, grouped and counted.
    pub(crate) inside: Vec<BlockId>,
    pub(crate) row: Option<Box<Row>>,
}

/// A question about blocks, made ready to look at many pages.
enum Sought {
    /// On all pages or on one.
    Words(Words, Option<PageId>),
    /// To which a link can lead, but for this one.
    ToLink(Words, BlockId),
    LinksTo(Box<Linking>),
    Query(Box<Result<Asking, NotRun>>),
}

impl Sought {
    /// Is this one of `on`?
    fn may_be_on(&self, page: PageId, graph: &Snapshot, lists: &Lists) -> bool {
        match self {
            Sought::Words(_, on) => on.is_none_or(|on| on == page),
            Sought::ToLink(..) => true,
            Sought::LinksTo(linking) => linking.may_be_on(page, graph, lists),
            Sought::Query(_) => self.on(graph, lists).has(page),
        }
    }
    /// The pages worth looking at in this revision, to which the lists must belong.
    fn on(&self, graph: &Snapshot, lists: &Lists) -> On {
        match self {
            Sought::Words(_, None) | Sought::ToLink(..) => On::All,
            Sought::Words(_, Some(page)) => On::These(HashSet::from([*page])),
            Sought::LinksTo(linking) => linking.pages(graph, lists).map_or(On::All, On::These),
            Sought::Query(asking) => match &**asking {
                Ok(asking) if asking.query.is_under() => On::These(asking.page_of_it(graph).into_iter().collect()),
                Ok(asking) if asking.query.of_blocks && asking.query.what.is_some() => On::All,
                _ => On::These(HashSet::new()),
            },
        }
    }
    fn on_page(&self, lens: &mut Lens, skipped: &std::cell::Cell<usize>) -> Vec<At> {
        let positions = match self {
            Sought::Words(words, _) => words.on_page(lens),
            Sought::ToLink(words, but) => {
                let row = lens.page.row();
                words.on_page(lens).into_iter().filter(|at| *at > 0 && row[*at].id != *but).collect()
            }
            Sought::LinksTo(linking) => linking.on_page(lens),
            Sought::Query(asking) => return (**asking).as_ref().map_or(vec![], |a| a.on_page(lens, skipped)),
        };
        rows_of(lens.page, &positions)
    }
    /// The pages on which other rows stay than before, of a question that is the same otherwise.
    fn stays_otherwise(&self, new: &Sought) -> Vec<PageId> {
        match (self, new) {
            (Sought::Query(before), Sought::Query(now)) => match (&**before, &**now) {
                (Ok(before), Ok(now)) => before.stays_otherwise(now).collect(),
                _ => vec![],
            },
            _ => vec![],
        }
    }
    /// Are the first rows of the answer those of the first pages?
    fn has_early(&self) -> bool {
        !matches!(self, Sought::Query(asking) if !(**asking).as_ref().is_ok_and(Asking::is_plain))
    }
    /// `rows`: of the first pages alone, if it `has_early`.
    fn answer(
        &self,
        graph: &Snapshot,
        lists: &Lists,
        run: crate::computed::Run,
        rows: &HashMap<PageId, Vec<At>>,
        most: usize,
    ) -> Answer {
        match self {
            Sought::Query(asking) if let Ok(asking) = &**asking => {
                asking.answer(graph, lists, run, in_order(graph, lists, rows).collect(), most)
            }
            _ => first(graph, lists, rows, most, self.marks()),
        }
    }
    fn marks(&self) -> Marks<'_> {
        match self {
            Sought::Words(words, _) | Sought::ToLink(words, _) => Marks::Words(words),
            Sought::LinksTo(linking) => linking.names().map_or(Marks::Nothing, Marks::Named),
            Sought::Query(_) => Marks::Nothing,
        }
    }
}

/// What is shown where it stands in a hit.
#[derive(Clone, Copy)]
pub(crate) enum Marks<'a> {
    Nothing,
    Words(&'a Words),
    Named(&'a Named),
}

/// Where to look.
enum On {
    All,
    These(HashSet<PageId>),
}

impl On {
    fn has(&self, page: PageId) -> bool {
        match self {
            On::All => true,
            On::These(pages) => pages.contains(&page),
        }
    }
}

impl Asked {
    pub fn new(question: Question, most: usize) -> Self {
        Asked {
            question,
            most,
            liking: Liking::default(),
            gone: Arc::default(),
            found: None,
            told: None,
            rests: None,
            texts: vec![],
            take_deps: (false, false),
        }
    }
    pub fn question(&self) -> &Question {
        &self.question
    }
    pub fn into_question(self) -> Question {
        self.question
    }
    /// Keeps already-found matches when only export options changed on the same source.
    pub fn retarget(&mut self, question: Question) -> bool {
        if !self.question.same_source(&question) {
            return false;
        }
        self.question = question;
        self.told = None;
        self.rests = None;
        true
    }
    /// Whoever has asked does not have the last answer, or wants it once more: the next is told, whatever it says.
    pub fn is_told_anew(&mut self) {
        self.told = None;
    }

    fn tells(&mut self, i: usize, answer: Answer, tell: &mut impl FnMut(usize, Answer)) {
        if self.told.as_ref().is_some_and(|told| answer.adds_nothing_to(told)) {
            return;
        }
        self.told = Some(answer.clone());
        self.rests = None; // it may be the first rows alone
        tell(i, answer);
    }

    /// For what `answer_and` hands out meanwhile, with the same graph. `false`: it takes more than these lists to answer this.
    pub fn answers_from(
        &mut self,
        lists: &Lists,
        graph: &Snapshot,
        clock: Clock,
        mut tell: impl FnMut(Answer),
    ) -> bool {
        let is_enough = lists.is_known()
            && (Reads::of(&self.question) == Reads::Lists
                || self.found.is_none() && is_plain_links_to(&self.question, graph));
        if is_enough {
            self.answers(0, graph, clock, lists, &mut |_, answer| tell(answer));
        }
        is_enough
    }

    /// Works the answer out, unless the last one stands (F4).
    fn answers(
        &mut self,
        i: usize,
        graph: &Snapshot,
        clock: Clock,
        lists: &Lists,
        tell: &mut impl FnMut(usize, Answer),
    ) {
        let mut rests = self.rests_on(clock, lists);
        let is_same = |then: &Arc<Page>| graph.pages.get(then.id).is_some_and(|now| Arc::ptr_eq(now, then));
        if self.told.is_some() && self.rests.as_ref() == Some(&rests) && self.texts.iter().all(is_same) {
            return;
        }
        let (answer, extra_pages, take_deps) = self.said(graph, clock, lists);
        if self.take_deps != take_deps {
            self.take_deps = take_deps;
            rests = self.rests_on(clock, lists);
        }
        let mut texts = match &answer.rows {
            _ if !extra_pages.is_empty() => {
                extra_pages.into_iter().filter_map(|p| graph.pages.get(p)).cloned().collect()
            }
            // whether something stands before the blocks of a page (`Arranged::heads`) no list says
            Found::Names(names) if answer.arranged.is_some() => {
                names.iter().filter_map(|name| graph.pages.get(name.page?)).cloned().collect()
            }
            _ if self.found.is_some() => vec![],
            Found::Blocks(sections) => sections.iter().filter_map(|s| graph.pages.get(s.page)).cloned().collect(),
            Found::Outline(outline) => {
                outline.page.and_then(|page| graph.pages.get(page)).cloned().into_iter().collect()
            }
            Found::Quotes(quotes) => {
                quotes.iter().filter_map(|q| graph.pages.get(q.of.as_ref()?.page)).cloned().collect()
            }
            Found::Names(_)
            | Found::Kinds(_)
            | Found::Conditions(_)
            | Found::Proposed(_)
            | Found::Endings(_)
            | Found::Around(_)
            | Found::Used(_)
            | Found::Text(_)
            | Found::InColumn(_)
            | Found::Taken(_)
            | Found::Printed(_)
            | Found::NotRun(_) => vec![],
        };
        if let Found::Blocks(sections) = &answer.rows {
            texts.extend(quoted_in(graph, sections));
        }
        self.texts = texts;
        self.tells(i, answer, tell);
        self.rests = Some(rests);
    }

    fn rests_on(&self, clock: Clock, lists: &Lists) -> Rests {
        let Lists { leads, links, properties, heads, .. } = lists;
        let turns = match &self.question {
            Question::Names { .. }
            | Question::Named { .. }
            | Question::Endings { .. }
            | Question::Pages { .. }
            | Question::Days { .. } => vec![leads, links],
            Question::BlocksOf { .. } | Question::Quotes { .. } | Question::RefersTo { .. } | Question::Outline(_) => {
                vec![leads]
            }
            Question::Words { .. } | Question::ToLink { .. } => vec![leads],
            Question::LinksTo { .. } | Question::Mentions { .. } => {
                let has_filters = |found: &Last| matches!(&*found.sought, Sought::LinksTo(l) if l.has_filters());
                if self.found.as_ref().is_none_or(has_filters) { vec![leads, links] } else { vec![leads] }
            }
            Question::BesideLinksTo { .. } | Question::BesideMentions { .. } | Question::Around { .. } => {
                vec![leads, links]
            }
            Question::Properties { .. } | Question::Values { .. } | Question::TemplateNamed { .. } => {
                vec![leads, &properties.turn]
            }
            Question::Kinds => vec![leads, &properties.turn, &heads.turn],
            // of pages, or refused
            Question::Query(_) | Question::QueryAsText(_) | Question::InColumn(..) | Question::Building(..) => {
                match self.found.as_ref().map(|found| &*found.sought) {
                    Some(Sought::Query(asking)) if (**asking).as_ref().is_ok_and(|a| a.query.of_blocks) => vec![leads],
                    _ => vec![leads, links, &heads.turn],
                }
            }
            Question::Take(take) if matches!(take.from, TakeFrom::Query(_)) => {
                match self.found.as_ref().map(|found| &*found.sought) {
                    Some(Sought::Query(asking)) if (**asking).as_ref().is_ok_and(|a| a.query.of_blocks) => vec![leads],
                    _ => vec![leads, links, &heads.turn],
                }
            }
            Question::Take(take) if matches!(take.from, TakeFrom::LinksTo { .. }) => vec![leads, links],
            Question::Take(_) | Question::Print(_) => match self.take_deps {
                (_, true) => vec![leads, links, &heads.turn],
                (true, false) => vec![leads, links],
                (false, false) => vec![leads],
            },
        };
        Rests { turns: turns.into_iter().cloned().collect(), day: clock.now.day, most: self.most }
    }
}

/// What a question has to read, the least first: in this order they are answered, and none waits for one that reads more.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reads {
    /// Nothing but the lists and the directory.
    Lists,
    /// Pages that are known beforehand.
    SomePages,
    /// The list of the properties, which is made at the first of these questions.
    Properties,
    AllPages,
}

impl Reads {
    const ALL: [Reads; 4] = [Reads::Lists, Reads::SomePages, Reads::Properties, Reads::AllPages];

    fn of(question: &Question) -> Self {
        match question {
            Question::Names { .. }
            | Question::Named { .. }
            | Question::Endings { .. }
            | Question::Pages { .. }
            | Question::Around { .. }
            | Question::Days { .. }
            | Question::BlocksOf { .. }
            | Question::Quotes { .. }
            | Question::RefersTo { .. }
            | Question::Outline(_) => Reads::Lists,
            Question::LinksTo { .. } | Question::BesideLinksTo { .. } | Question::Words { on: Some(_), .. } => {
                Reads::SomePages
            }
            Question::Print(_) => Reads::SomePages,
            Question::Query(asked) | Question::QueryAsText(asked) | Question::InColumn(asked, _)
                if asked.language == Language::Under =>
            {
                Reads::SomePages
            }
            Question::Take(take) => match &take.from {
                TakeFrom::Query(_) => Reads::AllPages,
                TakeFrom::LinksTo { .. } | TakeFrom::Page { .. } | TakeFrom::Blocks(_) => Reads::SomePages,
            },
            Question::Mentions { .. } | Question::BesideMentions { .. } => Reads::AllPages,
            Question::Properties { .. }
            | Question::Values { .. }
            | Question::TemplateNamed { .. }
            | Question::Kinds => Reads::Properties,
            Question::Words { on: None, .. }
            | Question::ToLink { .. }
            | Question::Query(_)
            | Question::QueryAsText(_)
            | Question::InColumn(..)
            | Question::Building(..) => Reads::AllPages,
        }
    }
}

/// `tell` gets the number of a question and its answer as soon as it is known, so that a name waits for no text; those that
/// read equally much share one walk. The first screenful of a walk comes before, as `StillLooking`. A question for which
/// nobody waits any more may stay without an answer, and one whose last answer stands gets no other (F4).
pub fn answer(
    graph: &Snapshot,
    clock: Clock,
    lists: &mut Lists,
    asked: &mut [&mut Asked],
    tell: impl FnMut(usize, Answer),
) {
    answer_and(graph, clock, lists, asked, tell, &mut |_| {});
}

/// `meanwhile` comes after every few pages of a walk, so that a name that is typed just then need not wait for its end:
/// `Asked::answers_from`.
pub fn answer_and(
    graph: &Snapshot,
    clock: Clock,
    lists: &mut Lists,
    asked: &mut [&mut Asked],
    mut tell: impl FnMut(usize, Answer),
    meanwhile: Meanwhile,
) {
    if !lists.is_known() {
        // the app opens with the days: those with a file are there long before all links are read
        for (i, one) in asked.iter_mut().enumerate().filter(|(_, one)| matches!(one.question, Question::Days { .. })) {
            let answer = Answer { whole: Whole::StillLooking, ..one.said(graph, clock, lists).0 };
            one.tells(i, answer, &mut tell);
        }
    }
    if !lists.follow(graph, &Stop::when_all(asked.iter().map(|one| one.gone.clone()))) {
        return;
    }
    for reads in Reads::ALL {
        let these: Vec<usize> = (0..asked.len()).filter(|i| Reads::of(&asked[*i].question) == reads).collect();
        if these.is_empty() {
            continue;
        }
        let stop = &Stop::when_all(these.iter().map(|i| asked[*i].gone.clone()));
        let looks_everywhere = |asked: &crate::AskedQuery| asked.language != Language::Under;
        let has_query = these.iter().any(|i| {
            let q = &asked[*i].question;
            q.query().is_some_and(looks_everywhere)
                || matches!(q, Question::Kinds | Question::Take(_) | Question::Print(_)) // a query may stand in it
        });
        if reads == Reads::Properties && !lists.follow_properties(graph, stop, meanwhile)
            || has_query && !lists.follow_heads(graph, stop, meanwhile)
        {
            continue;
        }
        answer_these(graph, clock, lists, asked, (&these, stop), &mut tell, meanwhile);
    }
}

/// Those that `stop` stops.
fn answer_these(
    graph: &Snapshot,
    clock: Clock,
    lists: &Lists,
    asked: &mut [&mut Asked],
    (these, stop): (&[usize], &Stop),
    tell: &mut impl FnMut(usize, Answer),
    meanwhile: Meanwhile,
) {
    let mut anew: Vec<Anew> = Vec::new();
    let mut lenses = HashMap::new();
    for &i in these {
        let one = &mut *asked[i];
        if let Question::Building(query, what) = &one.question {
            let device = Device { clock, by_sound: one.liking.by_sound };
            let rows = crate::query::building(query, what, graph, lists, device, stop, meanwhile);
            if stop.is_set() {
                return;
            }
            let whole = Answer { as_of: Some(clock.now.day), ..whole(graph, rows, 0) };
            let answer = if graph.reading { Answer { whole: Whole::StillReading, ..whole } } else { whole };
            one.tells(i, answer, tell);
            continue;
        }
        if let Some(sought) = one.sought(graph, lists, clock, stop, meanwhile) {
            if stop.is_set() {
                return; // what was sought may be known in part only
            }
            if !one.stands(&sought, graph) {
                anew.push(Anew { i, on: sought.on(graph, lists), sought });
                continue;
            }
            // it says the same, and knows on what it rests now
            let otherwise = one.found.as_mut().map_or(vec![], |found| {
                let before = std::mem::replace(&mut found.sought, sought.clone());
                before.stays_otherwise(&sought)
            });
            if one.again(graph, lists, stop, otherwise, &mut lenses).is_none() {
                return;
            }
        } else if one.found.take().is_some() {
            one.rests = None;
        }
        one.answers(i, graph, clock, lists, tell);
    }
    if anew.is_empty() {
        return;
    }
    drop(lenses);
    let mut wanted: HashSet<PageId> = HashSet::new();
    let is_all = anew.iter().any(|one| match &one.on {
        On::All => true,
        On::These(these) => {
            wanted.extend(these);
            false
        }
    });
    let pages: Vec<&Arc<Page>> =
        if is_all { lists.in_order(graph).collect() } else { lists.these_in_order(graph, wanted.into_iter()) };
    let mut rows: Vec<HashMap<PageId, Vec<At>>> = anew.iter().map(|_| HashMap::new()).collect();
    let mut mismatched = vec![HashMap::new(); anew.len()];
    // `None`: there is no first screenful to be sent, or it was
    let has_early = |one: &Anew| {
        !matches!(
            asked[one.i].question,
            Question::BesideLinksTo { .. }
                | Question::BesideMentions { .. }
                | Question::QueryAsText(_)
                | Question::InColumn(..)
                | Question::Take(_)
        ) && one.sought.has_early()
    };
    let mut counts: Vec<Option<usize>> = anew.iter().map(|one| has_early(one).then_some(0)).collect();
    let on_page = |page: &Arc<Page>, found: &mut Vec<(usize, PageId, Vec<At>, usize)>| {
        let Some(mut lens) = Lens::new(page, graph, &lists.heads, stop) else { return };
        for (n, one) in anew.iter().enumerate().filter(|(_, one)| one.on.has(page.id)) {
            let skipped = std::cell::Cell::new(0);
            let rows = one.sought.on_page(&mut lens, &skipped);
            if !rows.is_empty() || skipped.get() > 0 {
                found.push((n, page.id, rows, skipped.get()));
            }
        }
    };
    let take = |found: Vec<(usize, PageId, Vec<At>, usize)>| {
        for (n, page, there, skipped) in found {
            if skipped > 0 {
                mismatched[n].insert(page, skipped);
            }
            if there.is_empty() {
                continue;
            }
            let count = counts[n].as_mut().map(|c| {
                *c += there.len();
                *c
            });
            rows[n].insert(page, there);
            let Anew { i, sought, .. } = &anew[n];
            if count.is_some_and(|c| c >= asked[*i].most) {
                counts[n] = None;
                let answer = sought.answer(graph, lists, (clock.now, &asked[*i].gone), &rows[n], asked[*i].most);
                asked[*i].tells(*i, Answer { whole: Whole::StillLooking, ..answer }, tell);
            }
        }
    };
    if !walk(&pages, stop, &mut || meanwhile(lists), on_page, take) {
        return;
    }
    for ((Anew { i, sought, .. }, rows), mismatched) in anew.into_iter().zip(rows).zip(mismatched) {
        let (pages, settings) = (graph.pages.clone(), graph.settings.clone());
        asked[i].found = Some(Last { sought, pages, settings, rows, mismatched });
        asked[i].rests = None;
        asked[i].answers(i, graph, clock, lists, tell);
    }
}

/// A question about blocks that a walk has to answer.
struct Anew {
    i: usize,
    sought: Arc<Sought>,
    on: On,
}

impl Asked {
    /// Is it enough to look at the pages that differ? `now`: as it would be asked anew.
    fn stands(&self, now: &Arc<Sought>, graph: &Snapshot) -> bool {
        let is_same = |found: &Last| match (&*found.sought, &**now) {
            _ if Arc::ptr_eq(&found.sought, now) => true,
            (Sought::LinksTo(linking), _) => linking.stands(&self.question, graph),
            (Sought::Query(before), Sought::Query(now)) => match (&**before, &**now) {
                (Ok(before), Ok(now)) => before.is_as(now),
                (Err(before), Err(now)) => before == now,
                _ => false,
            },
            _ => true,
        };
        self.found.as_ref().is_some_and(|f| f.settings == graph.settings && is_same(f))
    }

    /// `None`: it is no question about blocks.
    fn sought(
        &self,
        graph: &Snapshot,
        lists: &Lists,
        clock: Clock,
        stop: &Stop,
        meanwhile: Meanwhile,
    ) -> Option<Arc<Sought>> {
        let sought = match &self.question {
            Question::Query(query) | Question::QueryAsText(query) | Question::InColumn(query, _) => {
                let last = self.found.as_ref().filter(|found| found.settings == graph.settings);
                let before = last.and_then(|found| match &*found.sought {
                    Sought::Query(asking) => (**asking).as_ref().ok(),
                    _ => None,
                });
                let device = Device { clock, by_sound: self.liking.by_sound };
                match Asking::new(query, graph, lists, device, stop, before, meanwhile) {
                    Some(asking) => Sought::Query(Box::new(asking)),
                    None => return last.map(|found| found.sought.clone()),
                }
            }
            Question::Print(_) => return None,
            Question::Take(take) => match &take.from {
                TakeFrom::Query(query) => {
                    let last = self.found.as_ref().filter(|found| found.settings == graph.settings);
                    let before = last.and_then(|found| match &*found.sought {
                        Sought::Query(asking) => (**asking).as_ref().ok(),
                        _ => None,
                    });
                    let device = Device { clock, by_sound: self.liking.by_sound };
                    match Asking::new(query, graph, lists, device, stop, before, meanwhile) {
                        Some(asking) => Sought::Query(Box::new(asking)),
                        None => return last.map(|found| found.sought.clone()),
                    }
                }
                TakeFrom::LinksTo { .. } => Sought::LinksTo(Box::new(Linking::new(&self.question, graph)?)),
                TakeFrom::Page { .. } | TakeFrom::Blocks(_) => return None,
            },
            Question::Words { typed, on } => Sought::Words(Words::new(typed, graph.settings.accents_count), *on),
            Question::ToLink { typed, but } => Sought::ToLink(Words::new(typed, graph.settings.accents_count), *but),
            question if is_plain_links_to(question, graph) => return None,
            question => Sought::LinksTo(Box::new(Linking::new(question, graph)?)),
        };
        Some(Arc::new(sought))
    }

    /// Looks only at the pages that are otherwise now, or are gone, and at these. `lenses`: for all questions asked at once.
    fn again<'a>(
        &mut self,
        graph: &'a Snapshot,
        lists: &'a Lists,
        stop: &Stop,
        these: Vec<PageId>,
        lenses: &mut HashMap<PageId, Lens<'a>>,
    ) -> Option<()> {
        let found = self.found.as_mut().expect("it was answered before");
        let mut touched: BTreeSet<PageId> = graph.pages.differing(&found.pages).into_iter().collect();
        touched.extend(found.pages.differing(&graph.pages));
        touched.extend(these);
        for id in touched {
            let mut rows = Vec::new();
            let skipped = std::cell::Cell::new(0);
            if let Some(page) = graph.pages.get(id).filter(|_| found.sought.may_be_on(id, graph, lists)) {
                if lenses.len() >= LENSES {
                    lenses.clear();
                }
                let lens = match lenses.entry(id) {
                    Entry::Occupied(there) => there.into_mut(),
                    Entry::Vacant(place) => {
                        let Some(lens) = Lens::new(page, graph, &lists.heads, stop) else {
                            self.found = None;
                            return None;
                        };
                        counts(|l| l.pages += 1);
                        place.insert(lens)
                    }
                };
                rows = found.sought.on_page(lens, &skipped);
            }
            let skipped = Some(skipped.get()).filter(|n| *n > 0);
            if found.mismatched.get(&id).copied() != skipped {
                self.rests = None;
                match skipped {
                    Some(n) => found.mismatched.insert(id, n),
                    None => found.mismatched.remove(&id),
                };
            }
            let there = if rows.is_empty() { found.rows.remove(&id) } else { found.rows.insert(id, rows) };
            if there.is_some() || found.rows.contains_key(&id) {
                self.rests = None;
            }
        }
        found.pages = graph.pages.clone();
        Some(())
    }

    fn said(&self, graph: &Snapshot, clock: Clock, lists: &Lists) -> (Answer, Vec<PageId>, (bool, bool)) {
        counts(|l| l.answers += 1);
        let these = |rows: &HashMap<_, _>| first(graph, lists, rows, self.most, Marks::Nothing);
        let mut extra_pages = Vec::new();
        let mut take_deps = (false, false);
        let mut answer = match (&self.question, &self.found) {
            (Question::Print(req), _) => {
                let (printable, TakeDeps { pages, uses_links, uses_query, still_reading }) =
                    build_print(req, graph, clock, lists);
                extra_pages = pages.into_iter().collect();
                take_deps = (uses_links, uses_query);
                let mut ans = whole(graph, Found::Printed(printable), 0);
                if uses_query {
                    ans.as_of = Some(clock.now.day);
                }
                if still_reading {
                    ans.whole = Whole::StillReading;
                }
                ans
            }
            (Question::Take(take), found) => {
                let matches = match (&take.from, found) {
                    (TakeFrom::Query(_), Some(Last { sought, rows, .. })) => {
                        let Sought::Query(asking) = &**sought else { unreachable!("it is a query") };
                        let rows = in_order(graph, lists, rows).collect();
                        Some(TakeMatches::Query(
                            (**asking)
                                .as_ref()
                                .map(|a| Box::new(a.answer(graph, lists, (clock.now, &self.gone), rows, usize::MAX))),
                        ))
                    }
                    (TakeFrom::LinksTo { .. }, Some(Last { rows, .. })) => {
                        Some(TakeMatches::Links(in_order(graph, lists, rows).collect()))
                    }
                    _ => None,
                };
                let (taken, TakeDeps { pages, uses_links, uses_query, still_reading }) =
                    build_take(take, graph, clock, lists, matches);
                // any page may come to fit a query in the piece
                let has_query = uses_query && found.is_none();
                extra_pages =
                    if has_query { graph.pages.iter().map(|p| p.id).collect() } else { pages.into_iter().collect() };
                take_deps = (uses_links, uses_query);
                let mut ans = whole(graph, Found::Taken(taken), 0);
                if uses_query {
                    ans.as_of = Some(clock.now.day);
                }
                if still_reading {
                    ans.whole = Whole::StillReading;
                }
                ans
            }
            (Question::Names { typed }, _) => {
                let names = names::fitting(graph, lists, typed, &self.liking, clock.now.day, self.most);
                counted(graph, lists, names, self.most)
            }
            (Question::BlocksOf { ids }, _) => these(&at(graph, with_ids(graph, ids))),
            (Question::TemplateNamed { name }, _) => match graph.directory.template_named(name, &graph.pages) {
                page::Answer::Is(found) => these(&at(graph, found.into_iter().collect())),
                page::Answer::NotYet => these(&HashMap::new()),
            },
            (Question::Quotes { ids }, _) => quotes(graph, ids),
            (Question::Outline(of), _) => outline(graph, of),
            (Question::RefersTo { id }, _) => these(&at(graph, who_refers(graph, id))),
            (Question::Named { names }, _) => names_cut(graph, names::named(graph, lists, names), self.most),
            (Question::Endings { names }, _) => {
                let mut all = endings(graph, lists, names);
                let more = all.len().saturating_sub(self.most);
                all.truncate(self.most);
                whole(graph, Found::Endings(all), more)
            }
            (Question::Pages { under }, _) => {
                counted(graph, lists, names::all_pages(graph, lists, under.as_deref()), self.most)
            }
            (Question::Around { page }, _) => around(graph, lists, page, self.most),
            (Question::Days { today, ahead }, _) => {
                counted(graph, lists, names::days(graph, lists, *today, *ahead), self.most)
            }
            (
                Question::BesideLinksTo { typed, .. } | Question::BesideMentions { typed, .. },
                Some(Last { sought, rows, .. }),
            ) => {
                let Sought::LinksTo(linking) = &**sought else { unreachable!("it is about links") };
                let rows = rows.iter().map(|(page, there)| (*page, there.iter().map(|at| at.position).collect()));
                let beside = linking.beside(graph, lists, rows);
                names_cut(graph, names::holding(graph, beside, typed, &self.liking), self.most)
            }
            (Question::Properties { typed }, _) => {
                used_cut(graph, fitting(lists.properties.names(), typed, graph.settings.accents_count), self.most)
            }
            (Question::Kinds, _) => whole(graph, Found::Kinds(lists.properties.kinds(graph, &lists.heads)), 0),
            (Question::Values { of, typed }, _) => {
                used_cut(graph, fitting(lists.properties.values(of), typed, graph.settings.accents_count), self.most)
            }
            (
                Question::Query(_) | Question::QueryAsText(_) | Question::InColumn(..),
                Some(Last { sought, rows, .. }),
            ) => {
                let Sought::Query(asking) = &**sought else { unreachable!("it is a query") };
                let rows = || in_order(graph, lists, rows).collect();
                let answer = match (&**asking, &self.question) {
                    (Err(refused), _) => whole(graph, Found::NotRun(refused.clone()), 0),
                    (Ok(asking), Question::QueryAsText(_)) => {
                        whole(graph, Found::Text(asking.as_text(graph, lists, (clock.now, &self.gone), rows())), 0)
                    }
                    (Ok(asking), Question::InColumn(_, name)) => {
                        whole(graph, Found::InColumn(asking.in_column(graph, lists, rows(), name)), 0)
                    }
                    (Ok(asking), _) => asking.answer(graph, lists, (clock.now, &self.gone), rows(), self.most),
                };
                let mut answer = answer;
                if let Some(last) = &self.found {
                    answer.mismatched += last.mismatched.values().sum::<usize>();
                }
                if let Question::Query(q) = &self.question
                    && q.language == page::Language::Logseq
                    && (!answer.left_out.is_empty() || matches!(answer.rows, Found::NotRun(_)))
                {
                    answer.alternatives = queries::alternatives(&q.text, matches!(answer.rows, Found::NotRun(_)));
                }
                Answer { as_of: Some(clock.now.day), ..answer }
            }
            (Question::LinksTo { page, .. }, None) => plain_links_to(graph, lists, page, self.most),
            (_, Some(found)) => first(graph, lists, &found.rows, self.most, found.sought.marks()),
            (_, None) => unreachable!("every question about blocks was just answered"),
        };
        if let Some(Last { sought, .. }) = &self.found
            && let Sought::LinksTo(linking) = &**sought
        {
            answer.filters = linking.filters(graph, lists);
        }
        if graph.reading {
            answer.whole = Whole::StillReading;
        }
        (answer, extra_pages, take_deps)
    }
}

/// References that nothing narrows: the list of links knows them all, and only pages that are shown are read.
fn is_plain_links_to(question: &Question, graph: &Snapshot) -> bool {
    let Question::LinksTo { page, words, filters } = question else { return false };
    Words::new(words, graph.settings.accents_count).are_none()
        && crate::narrowed::filters_of(page, filters.as_ref(), graph).are_none()
}

fn plain_links_to(graph: &Snapshot, lists: &Lists, name: &str, most: usize) -> Answer {
    let all = lists.links_to(name, graph);
    let mut rows: Vec<(&Arc<Page>, At)> = Vec::new();
    let pages = if most == 0 { HashSet::new() } else { lists.pages_that_link_to(name, graph) };
    for page in lists.these_in_order(graph, pages.into_iter().filter(|page| !lists.is_own(*page, name, graph))) {
        if rows.len() >= most {
            break;
        }
        let blocks = lists.linking_on(page.id, name, graph);
        let mut positions: Vec<usize> = page.positions(&blocks).into_iter().flatten().collect();
        positions.sort_unstable();
        positions.dedup();
        rows.extend(rows_of(page, &positions).into_iter().map(|at| (page, at)));
    }
    rows.truncate(most);
    let seats: Vec<Seat> = rows.iter().map(|(page, at)| (*page, at)).collect();
    in_sections(graph, &seats, &[], all.saturating_sub(seats.len()), Marks::Nothing)
}

/// As far as the pages could be read.
fn whole(graph: &Snapshot, rows: Found, more: usize) -> Answer {
    let not_read = |(page, why): &(PageId, String)| {
        let name = graph.directory.name_of(*page).unwrap_or_default().to_owned();
        NotRead { page: *page, name, why: why.clone() }
    };
    let mut not_read: Vec<NotRead> = graph.not_read.iter().map(not_read).collect();
    not_read.sort_by(|a, b| a.name.cmp(&b.name));
    let (revision, filters) = (graph.revision, Filters::default());
    Answer {
        revision,
        rows,
        more,
        whole: Whole::Yes,
        not_read,
        filters,
        left_out: vec![],
        mismatched: 0,
        alternatives: vec![],
        as_of: None,
        arranged: None,
    }
}

fn with_ids(graph: &Snapshot, ids: &[GivenId]) -> Vec<(PageId, BlockId)> {
    let first = |id: &GivenId| match graph.directory.who_has(id, &graph.pages) {
        page::Answer::Is(who) => who,
        page::Answer::NotYet => None,
    };
    ids.iter().filter_map(first).collect()
}

fn quotes(graph: &Snapshot, ids: &[GivenId]) -> Answer {
    let of = |id: &GivenId| {
        let (page, row) = leads_to(graph, id)?;
        let says = quoted(row, page.kind(), &graph.settings.macros).in_units();
        Some(Quotable { page: page.id, block: row.id, print: print_of(row, page.kind()), says })
    };
    let quote = |id: &GivenId| Quote { id: id.clone(), of: of(id), refers: who_refers(graph, id).len() };
    whole(graph, Found::Quotes(ids.iter().map(quote).collect()), 0)
}

/// The pages whose words stand at the references in these rows.
fn quoted_in(graph: &Snapshot, sections: &[Section]) -> Vec<Arc<Page>> {
    let mut found = Vec::new();
    for section in sections {
        let Some(page) = graph.pages.get(section.page) else { continue };
        let ids = section.blocks.iter().flat_map(|hit| hit.above.iter().map(|a| a.block).chain([hit.block]));
        for block in ids.filter_map(|id| page.block(id)) {
            for slot in slots(block, page.kind()) {
                if let SlotKind::Reference(id) = &slot.what {
                    found.extend(leads_to(graph, id).map(|(page, _)| page.clone()));
                }
            }
        }
    }
    found
}

pub(crate) fn quotable(graph: &Snapshot, id: &GivenId) -> Option<Quotation> {
    let (page, row) = leads_to(graph, id)?;
    Some(quoted(row, page.kind(), &graph.settings.macros))
}

/// The block at which a reference to this id ends.
fn leads_to<'a>(graph: &'a Snapshot, id: &GivenId) -> Option<(&'a Arc<Page>, &'a Arc<Block>)> {
    let (page, block) = with_ids(graph, std::slice::from_ref(id)).pop()?;
    let page = graph.pages.get(page)?;
    Some((page, page.block(block)?))
}

fn who_refers(graph: &Snapshot, id: &GivenId) -> Vec<(PageId, BlockId)> {
    match graph.directory.who_refers(id) {
        page::Answer::Is(who) => who,
        page::Answer::NotYet => vec![],
    }
}

/// These blocks, each once.
fn at(graph: &Snapshot, blocks: Vec<(PageId, BlockId)>) -> HashMap<PageId, Vec<At>> {
    let mut on: BTreeMap<PageId, Vec<BlockId>> = BTreeMap::new();
    blocks.into_iter().for_each(|(page, block)| on.entry(page).or_default().push(block));
    let rows = |(id, blocks): (PageId, Vec<BlockId>)| {
        let page = graph.pages.get(id)?;
        let positions: BTreeSet<usize> = page.positions(&blocks).into_iter().flatten().collect();
        let positions: Vec<usize> = positions.into_iter().collect();
        (!positions.is_empty()).then(|| (id, rows_of(page, &positions)))
    };
    on.into_iter().filter_map(rows).collect()
}

fn outline(graph: &Snapshot, of: &OutlineOf) -> Answer {
    let id = match of {
        OutlineOf::Page(page) => Some(*page),
        OutlineOf::Named(name) => names::page_of(graph, name),
    };
    let page = id.and_then(|id| graph.pages.get(id));
    let line = |block: &Block, kind| OutlineRow {
        block: block.id,
        print: print_of(block, kind),
        depth: block.depth,
        folded: meaning(block, kind).folded(),
        is: Kept::of(block, kind),
        asks: asks_alone(block, kind),
    };
    let rows = page.iter().flat_map(|p| p.blocks().map(|b| line(b, p.kind()))).collect();
    whole(graph, Found::Outline(Outline { page: page.map(|p| p.id), rows }), 0)
}

fn names_cut(graph: &Snapshot, mut names: Vec<crate::Name>, most: usize) -> Answer {
    let more = names.len().saturating_sub(most);
    names.truncate(most);
    say_of_pages(graph, &mut names);
    whole(graph, Found::Names(names), more)
}

/// What is read on the pages themselves is asked only of those that are shown.
fn say_of_pages(graph: &Snapshot, names: &mut [crate::Name]) {
    let is_empty = names::is_empty(graph);
    for name in names {
        name.is_empty = name.page.is_some_and(&is_empty);
        name.icon = name.page.and_then(|page| icon_of(graph.pages.get(page)?));
    }
}

fn around(graph: &Snapshot, lists: &Lists, page: &str, most: usize) -> Answer {
    let mut around = names::around(graph, lists, page);
    let mut more = 0;
    for names in [&mut around.others, &mut around.above, &mut around.below, &mut around.tagged] {
        more += names.len().saturating_sub(most);
        names.truncate(most);
        say_of_pages(graph, names);
    }
    whole(graph, Found::Around(around), more)
}

/// Counts the links only of those that are shown.
pub(crate) fn counted(graph: &Snapshot, lists: &Lists, mut names: Vec<crate::Name>, most: usize) -> Answer {
    names.iter_mut().take(most).for_each(|name| name.links = lists.links_to(&name.name, graph));
    names_cut(graph, names, most)
}

fn used_cut(graph: &Snapshot, mut used: Vec<crate::Used>, most: usize) -> Answer {
    let more = used.len().saturating_sub(most);
    used.truncate(most);
    whole(graph, Found::Used(used), more)
}

/// A row, with its page.
type Seat<'a> = (&'a Arc<Page>, &'a At);

/// In the order of the pages.
pub(crate) fn in_order<'a>(
    graph: &'a Snapshot,
    lists: &'a Lists,
    rows: &'a HashMap<PageId, Vec<At>>,
) -> impl Iterator<Item = Seat<'a>> {
    let of = |page: &'a Arc<Page>| rows.get(&page.id).into_iter().flatten().map(move |at| (page, at));
    lists.these_in_order(graph, rows.keys().copied()).into_iter().flat_map(of)
}

/// The first `most` of them.
fn first(graph: &Snapshot, lists: &Lists, rows: &HashMap<PageId, Vec<At>>, most: usize, marks: Marks) -> Answer {
    let shown: Vec<Seat> = in_order(graph, lists, rows).take(most).collect();
    let all: usize = rows.values().map(Vec::len).sum();
    in_sections(graph, &shown, &[], all - shown.len(), marks)
}

/// These, in groups of so many, and that so many more there are.
pub(crate) fn cut(graph: &Snapshot, shown: &[Seat], groups: &[usize], more: usize, marks: Marks) -> Answer {
    in_sections(graph, shown, groups, more, marks)
}

/// Those of one page that stand together are a section, but not over the end of a group.
fn in_sections(graph: &Snapshot, shown: &[Seat], groups: &[usize], more: usize, marks: Marks) -> Answer {
    let section = |rows: &[Seat]| {
        let page = rows[0].0;
        let name = graph.directory.name_of(page.id).unwrap_or_default().to_owned();
        let is_day = graph.directory.day_of(page.id).is_some();
        let blocks = rows.iter().map(|(_, at)| hit(graph, page, at, marks)).collect();
        Section { page: page.id, name, is_day, blocks }
    };
    let (mut sections, mut from) = (Vec::new(), 0);
    let ends = groups.iter().copied().chain(groups.is_empty().then_some(shown.len()));
    for count in ends {
        sections.extend(shown[from..from + count].chunk_by(|a, b| a.0.id == b.0.id).map(section));
        from += count;
    }
    whole(graph, Found::Blocks(sections), more)
}

fn hit(graph: &Snapshot, page: &Page, at: &At, shown: Marks) -> Hit {
    let properties = &graph.settings.properties;
    let quoted = &|id: &GivenId| quotable(graph, id).map(|q| q.plain());
    let (block, kind) = (&page.row()[at.position], page.kind());
    let found = match shown {
        Marks::Named(named) => named.in_block(block, kind, &graph.settings),
        _ => vec![],
    };
    let hidden = if found.is_empty() { vec![] } else { meaning(block, kind).hidden(block.text()) };
    let seen = |at: usize| at - hidden.iter().map(|h| h.end.min(at).saturating_sub(h.start)).sum::<usize>();
    let sought = |text: &str| match shown {
        Marks::Nothing => vec![],
        Marks::Words(words) => words.places(text),
        Marks::Named(_) => found.iter().map(|m| seen(m.part.start)..seen(m.part.end)).collect(),
    };
    let Reading { words: text, places, .. } = as_read(block, kind, properties, quoted, sought);
    let (words, marks) = excerpt(&text, &places);
    let line = |position: usize| {
        let id = page.row()[position].id;
        Above { block: id, words: line_of(graph, page, id).into_iter().map(|piece| piece.words).collect() }
    };
    let above = above(page, at.position).into_iter().map(line).collect();
    let id = meaning(block, kind).id();
    let letters = |part: &Range<usize>| Letters { page: page.id, block: block.id, runs: block.letters(part.clone()) };
    let mentions = found.iter().map(|m| Mentioned { letters: letters(&m.part), can_link: m.can_link }).collect();
    Hit { block: block.id, id, words, marks, mentions, above, inside: at.inside.clone() }
}

/// The beginning of the first line of a block, as it is read on the way to another one.
pub(crate) fn line_of(graph: &Snapshot, page: &Page, id: BlockId) -> Cell {
    let quoted = &|id: &GivenId| quotable(graph, id).map(|q| q.plain());
    let Some(block) = page.block(id) else { return vec![] };
    let Reading { words, covered, .. } = as_read(block, page.kind(), &graph.settings.properties, quoted, |_| vec![]);
    let line: String = words.lines().next().unwrap_or_default().chars().take(ABOVE).collect();
    in_pieces(&line, &covered)
}

fn excerpt(text: &str, places: &[Range<usize>]) -> (String, Vec<(usize, usize)>) {
    let behind = |from: usize| text[from..].char_indices().nth(WORDS).map_or(text.len(), |(at, _)| from + at);
    let mut from = 0;
    if let Some(first) = places.first().filter(|first| first.end > behind(0)) {
        let before = text[..first.start].char_indices().rev().take(BEFORE);
        from = before.last().map_or(first.start, |(at, _)| at);
    }
    let cut = if from > 0 { "… " } else { "" };
    let to = behind(from);
    let units = |at: usize| (cut.encode_utf16().count()) + text[from..at.min(to)].encode_utf16().count();
    let marks = places.iter().filter(|p| p.start < to).map(|p| (units(p.start), units(p.end))).collect();
    (format!("{cut}{}", &text[from..to]), marks)
}

pub(crate) fn rows_of(page: &Page, positions: &[usize]) -> Vec<At> {
    let at = |&position: &usize| At { block: page.row()[position].id, position, inside: vec![], row: None };
    positions.iter().map(at).collect()
}

/// The blocks that this one stands under, the topmost first. Asked only of what is shown: a letter can be found in every block.
pub(crate) fn above(page: &Page, position: usize) -> Vec<usize> {
    let mut above: Vec<usize> = std::iter::successors(page.parent(position), |at| page.parent(*at)).collect();
    above.reverse();
    above
}
