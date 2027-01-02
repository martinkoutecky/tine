//! Which blocks and pages a query finds (chapter 08). Page by page, so that after a change only the pages that differ are looked at.
use crate::answer::{Answer, AskedQuery, Building, Cell, Found, InColumn, Proposal};
use crate::arranged::{Row, arranged, is_plain};
use crate::asked::{At, Marks, above, counted, cut, in_order, quotable, rows_of};
use crate::brought::Remark;
use crate::computed::{Plan, Run};
use crate::fields::{LONGEST, Of};
use crate::lens::Lens;
use crate::lists::{Lists, Meanwhile, Turn};
use crate::sieve::Sieve;
use crate::walk::{Stop, walk};
use crate::web::{Ground, Held, rests};
use crate::words::Words;
use crate::{Name, names};
use page::{
    Field, Moment, PropertyName, Said, Snapshot, View, copied, has_property, link_to, meaning, name_key, print_of,
    visible, written, written_of_page,
};
use queries::{Builder, Condition, EditCondition, NotRun, Query, Shown};
use rules::{BlockId, Letters, Page, PageId};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

#[cfg(test)]
mod tests;

/// The clock of the device, for questions that rest on the day.
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    pub now: Moment,
    /// Of a time as this clock shows it: the milliseconds since 1970, as `created-at::` has them.
    pub since_1970: fn(Moment) -> i64,
}

/// What a query rests on besides the graph.
#[derive(Clone, Copy)]
pub(crate) struct Device {
    pub(crate) clock: Clock,
    /// As `Liking::by_sound`, where a word is sought in names.
    pub(crate) by_sound: bool,
}

/// The rows that stay, where they stand now: one that is deleted stands nowhere.
#[derive(Default, PartialEq)]
struct Staying {
    blocks: HashMap<PageId, HashSet<BlockId>>,
    pages: HashSet<PageId>,
}

impl Staying {
    fn new(rows: &[(PageId, Option<BlockId>)], graph: &Snapshot) -> Self {
        let mut staying = Self::default();
        let mut seen: HashMap<PageId, Vec<BlockId>> = HashMap::new();
        for &(page, block) in rows {
            match block {
                Some(block) => seen.entry(page).or_default().push(block),
                None => _ = staying.pages.insert(page),
            }
        }
        for (page, blocks) in seen {
            for (stand, block) in graph.pages.find_all(page, &blocks).iter().zip(blocks) {
                if let Some(page) = graph.pages.is_here(stand) {
                    staying.blocks.entry(page).or_default().insert(block);
                }
            }
        }
        staying
    }
    fn has(&self, page: PageId, block: BlockId) -> bool {
        self.blocks.get(&page).is_some_and(|blocks| blocks.contains(&block))
    }
}

/// A query, made ready to look at many pages.
pub(crate) struct Asking {
    pub(crate) query: Query,
    plan: Plan,
    sieve: Option<Sieve>,
    /// The block it is written in is never found; seen on this page.
    within: Option<(PageId, BlockId)>,
    /// Those that were sought, to be marked in what is shown.
    words: Option<Words>,
    draw: u32,
    seen: Vec<Field>,
    stays: Staying,
    by_sound: bool,
    /// Letters in a cell.
    longest: usize,
    /// Of all that leads from page to page, when it was made ready.
    turns: [Turn; 3],
    held: Mutex<Vec<Held>>,
}

impl Asking {
    /// `Err`: it is not run. `None`: the one of `before` stands, of the same question with the same settings.
    pub(crate) fn new(
        question: &AskedQuery,
        graph: &Snapshot,
        lists: &Lists,
        device: Device,
        stop: &Stop,
        before: Option<&Asking>,
        meanwhile: Meanwhile,
    ) -> Option<Result<Self, NotRun>> {
        let AskedQuery { text, language, looks, here, within, draw, half, seen, stays } = question;
        let asked = queries::Asked { now: device.clock.now, here: here.as_deref(), settings: &graph.settings };
        let query = match Query::read(text, *language, looks, *half, asked) {
            Ok(query) => query,
            Err(refused) => return Some(Err(refused)),
        };
        let turns = [&lists.leads, &lists.links, &lists.heads.turn].map(Clone::clone);
        let stays = Staying::new(stays, graph);
        let mut stands = |before: &Asking| {
            let is_same = before.query == query
                && before.seen == *seen
                && before.stays == stays
                && before.by_sound == device.by_sound
                && before.turns == turns;
            is_same && !before.held().iter_mut().any(|held| held.follow(graph, lists, stop, meanwhile))
        };
        if before.is_some_and(&mut stands) {
            return None;
        }
        let ground = Ground::new(graph, lists, device, within.map(|(_, block)| block), stop, before, meanwhile);
        let sieve = Asking::sieve(&query, &ground);
        let words = Some(Words::new(&query.words(), graph.settings.accents_count)).filter(|words| !words.are_none());
        let held = Mutex::new(ground.held.take());
        Some(sieve.map(|sieve| Asking {
            plan: Plan::new(&query),
            query,
            sieve,
            words,
            within: *within,
            draw: *draw,
            seen: seen.clone(),
            stays,
            by_sound: device.by_sound,
            longest: LONGEST,
            turns,
            held,
        }))
    }

    pub(crate) fn held(&self) -> MutexGuard<'_, Vec<Held>> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn sieve(query: &Query, ground: &Ground) -> Result<Option<Sieve>, NotRun> {
        query.what.as_ref().map(|what| Sieve::new(what, ground)).transpose()
    }

    /// Where the block stands in which it is asked.
    pub(crate) fn page_of_it(&self, graph: &Snapshot) -> Option<PageId> {
        let (page, block) = self.within?;
        graph.pages.is_here(&graph.pages.find(page, block))
    }

    /// Of one that `is_as` this, the pages that say something else all the same, as other rows stay there.
    pub(crate) fn stays_otherwise<'a>(&'a self, new: &'a Asking) -> impl Iterator<Item = PageId> + 'a {
        let (before, now) = (&self.stays.blocks, &new.stays.blocks);
        before.keys().chain(now.keys()).copied().filter(|page| before.get(page) != now.get(page))
    }

    /// Would it be asked in the same way now, so that a page that is as it was says the same?
    pub(crate) fn is_as(&self, new: &Asking) -> bool {
        self.query == new.query
            && self.by_sound == new.by_sound
            && self.sieve.as_ref().map(rests) == new.sieve.as_ref().map(rests)
    }

    /// Is the order that of the pages, and all of them there?
    pub(crate) fn is_plain(&self) -> bool {
        is_plain(&self.query)
    }

    /// The blocks that are found, each with those directly under it that are found too, and under these.
    pub(crate) fn on_page(&self, lens: &mut Lens, skipped: &std::cell::Cell<usize>) -> Vec<At> {
        let Some(sieve) = self.sieve.as_ref().filter(|_| self.query.of_blocks) else { return vec![] };
        let page = lens.page;
        let rows = lens.rows();
        let mut found = sieve.fitting(lens, rows, skipped);
        if let Some(stays) = self.stays.blocks.get(&page.id) {
            found.extend(page.positions(&stays.iter().copied().collect::<Vec<_>>()).into_iter().flatten());
            found.sort_unstable();
            found.dedup();
        }
        found.retain(|&i| self.within.is_none_or(|(_, block)| page.row()[i].id != block));
        let mut results: Vec<At> = Vec::new();
        let mut within: HashMap<usize, usize> = HashMap::new(); // which of the results
        for (at, parent) in rows_of(page, &found).into_iter().zip(parents(page, &found)) {
            let is_alone = self.query.each_alone || self.stays.has(page.id, at.block);
            let holder = parent.filter(|_| !is_alone);
            let result = holder.and_then(|parent| within.get(&parent)).copied();
            within.insert(at.position, result.unwrap_or(results.len()));
            if let Some(result) = result {
                results[result].inside.push(at.block);
            } else {
                let row = (!is_plain(&self.query))
                    .then(|| Box::new(Row::of(&self.query, &self.plan, Of::Block(lens, at.position))));
                results.push(At { row, ..at });
            }
        }
        results
    }

    fn stays_as_page(&self, name: &Name) -> bool {
        name.page.is_some_and(|page| self.stays.pages.contains(&page))
    }

    /// The pages that are found, by their names.
    fn pages(&self, graph: &Snapshot, lists: &Lists, skipped: &std::cell::Cell<usize>) -> Vec<Name> {
        let Some(sieve) = self.sieve.as_ref().filter(|_| !self.query.of_blocks) else { return vec![] };
        let all = names::all_pages(graph, lists, None).into_iter();
        let fits = |n: &Name| sieve.fits_page(&own_name(graph, n), said(lists, n), &graph.settings, skipped);
        all.filter(|n| self.stays_as_page(n) || fits(n)).collect()
    }

    /// `rows`: the blocks that were found, in the order of the pages.
    pub(crate) fn answer(
        &self,
        graph: &Snapshot,
        lists: &Lists,
        run: Run,
        rows: Vec<(&Arc<Page>, &At)>,
        most: usize,
    ) -> Answer {
        let answer = if self.query.of_blocks {
            self.of_blocks(graph, lists, run, rows, most)
        } else {
            self.of_pages(graph, lists, run, most)
        };
        Answer { left_out: self.query.left_out.clone(), ..answer }
    }

    fn page_rows(&self, graph: &Snapshot, lists: &Lists, pages: &[Name]) -> Vec<Row> {
        let row = |n: &Name| {
            let of = Of::Page { name: &own_name(graph, n), said: said(lists, n), settings: &graph.settings };
            Row::of(&self.query, &self.plan, of)
        };
        pages.iter().map(row).collect()
    }

    /// Filtered, then a sample taken, then arranged: the same for blocks and for pages. `rows`: all that is found. Which of
    /// them are shown, and how many more there are.
    fn present<K: Hash>(
        &self,
        (graph, lists): (&Snapshot, &Lists),
        (run, most): (Run, usize),
        rows: &[&Row],
        key: impl Fn(usize) -> K,
        stays: impl Fn(usize) -> bool,
        mut cell: impl FnMut(usize, &Field) -> Cell,
    ) -> (Vec<usize>, crate::Arranged, usize) {
        let mut evaluated = self.plan.evaluate(&self.query, &self.seen, rows, &stays, &graph.settings, run);
        let matches = evaluated.kept.len();
        self.choose(&mut evaluated.kept, |i| key(*i), |i| stays(*i), graph, lists);
        let known: Vec<_> = evaluated.kept.iter().map(|&i| evaluated.rows.get(i).unwrap_or(rows[i])).collect();
        let (shown, mut arranged) =
            arranged(&self.query, &evaluated.found, &known, matches, (most, &|i| stays(evaluated.kept[i])), graph);
        arranged.filter_off = evaluated.off;
        let filters = self.query.shown.expressions.iter().any(|e| e.name.is_none()) && arranged.filter_off.is_none();
        arranged.unfiltered = filters.then_some(rows.len());
        let said = &self.query.shown;
        let all = evaluated.found.into_iter().chain(&said.declared).chain(said.columns.iter().flatten());
        arranged.available = all.collect::<BTreeSet<_>>().into_iter().cloned().collect();
        if arranged.view == View::Table {
            let mut of = |row: usize, field: &Field| match field {
                Field::Formula(name) => known[row].computed(name, &graph.settings, self.longest),
                _ => cell(evaluated.kept[row], field),
            };
            arranged.cells = shown.iter().map(|&row| arranged.columns.iter().map(|f| of(row, f)).collect()).collect();
        }
        let left = known.len().max(arranged.groups.iter().map(|g| g.results).sum()) - shown.len();
        (shown.into_iter().map(|i| evaluated.kept[i]).collect(), arranged, left)
    }

    fn of_blocks(
        &self,
        graph: &Snapshot,
        lists: &Lists,
        run: Run,
        rows: Vec<(&Arc<Page>, &At)>,
        most: usize,
    ) -> Answer {
        let nothing = Row::default();
        let known: Vec<&Row> = rows.iter().map(|(_, at)| at.row.as_deref().unwrap_or(&nothing)).collect();
        let stays = |i: usize| self.stays.has(rows[i].0.id, rows[i].1.block);
        let mut lenses: HashMap<PageId, Lens> = HashMap::new();
        let cell = |i: usize, field: &Field| {
            let (page, at) = rows[i];
            let lens = lenses.entry(page.id).or_insert_with(|| Lens::without_text(page, graph, &lists.heads));
            let mut of = Of::Block(lens, at.position);
            match field {
                Field::Title => of.title_cell(&|id| quotable(graph, id).map(|q| q.plain()), self.longest),
                _ => of.cell(field, self.longest),
            }
        };
        let (shown, mut arranged, left) =
            self.present((graph, lists), (run, most), &known, |i| rows[i].1.block, stays, cell);
        let shown: Vec<(&Arc<Page>, &At)> = shown.into_iter().map(|i| rows[i]).collect();
        if arranged.view == View::Table {
            for &(page, at) in &shown {
                let lens = lenses.entry(page.id).or_insert_with(|| Lens::without_text(page, graph, &lists.heads));
                let of = Of::Block(lens, at.position);
                arranged.written.push(arranged.columns.iter().map(|field| of.written(field)).collect());
                arranged.ticked.push(Of::Block(lens, at.position).state().map(|state| !state.is_open()));
            }
        }
        let ends: Vec<usize> = arranged.groups.iter().map(|group| group.shown).collect();
        let answer = cut(graph, &shown, &ends, left, self.words.as_ref().map_or(Marks::Nothing, Marks::Words));
        Answer { arranged: Some(Box::new(arranged)), ..answer }
    }

    fn of_pages(&self, graph: &Snapshot, lists: &Lists, run: Run, most: usize) -> Answer {
        let skipped = std::cell::Cell::new(0);
        let found = self.pages(graph, lists, &skipped);
        let rows = self.page_rows(graph, lists, &found);
        let known: Vec<_> = rows.iter().collect();
        let cell = |i: usize, field: &Field| {
            let name = own_name(graph, &found[i]);
            Of::Page { name: &name, said: said(lists, &found[i]), settings: &graph.settings }.cell(field, self.longest)
        };
        let stays = |i: usize| self.stays_as_page(&found[i]);
        let (shown, mut arranged, left) =
            self.present((graph, lists), (run, most), &known, |i| name_key(&found[i].name), stays, cell);
        let shown: Vec<Name> = shown.into_iter().map(|i| found[i].clone()).collect();
        if arranged.view == View::Table {
            let written = |n: &Name| {
                let page = n.page.and_then(|page| graph.pages.get(page));
                let of = |field| page.and_then(|page| page::written_of_page(page, field));
                arranged.columns.iter().map(of).collect()
            };
            arranged.written = shown.iter().map(written).collect();
        }
        let head = |n: &Name| {
            let page = graph.pages.get(n.page?)?;
            let is_seen = !visible(page.head(), page.kind()).trim().is_empty();
            is_seen.then_some(page.head().id)
        };
        arranged.heads = shown.iter().map(head).collect();
        let most = shown.len();
        Answer {
            mismatched: skipped.get(),
            arranged: Some(Box::new(arranged)),
            more: left,
            ..counted(graph, lists, shown, most)
        }
    }

    /// Of all that is found, those with a line of this property; also what the filter or the sample leaves out, for the column
    /// is theirs as well: it would stand there again, and empty.
    pub(crate) fn in_column(
        &self,
        graph: &Snapshot,
        lists: &Lists,
        rows: Vec<(&Arc<Page>, &At)>,
        name: &PropertyName,
    ) -> Vec<InColumn> {
        let field = Field::Property(name.clone());
        let of = |page: &Page, row: usize, inside: bool| {
            let written = has_property(page, row, name).then(|| match row {
                0 => written_of_page(page, &field),
                _ => written(&page.row()[row], page.kind(), &field, &graph.settings.properties),
            })??;
            Some(InColumn { page: page.id, block: (row > 0).then(|| page.row()[row].id), was: written.was, inside })
        };
        if self.query.of_blocks {
            let found = |(page, at): (&Arc<Page>, &At)| {
                let its = at.position + 1..if at.inside.is_empty() { 0 } else { page.end_of(at.position) };
                let within: HashSet<BlockId> = at.inside.iter().copied().collect();
                let inside = its.filter(|row| within.contains(&page.row()[*row].id)).map(|row| (row, true));
                let all = std::iter::once((at.position, false)).chain(inside);
                all.filter_map(|(row, inside)| of(page, row, inside)).collect::<Vec<_>>()
            };
            return rows.into_iter().flat_map(found).collect();
        }
        let pages = self.pages(graph, lists, &Default::default());
        pages.iter().filter_map(|found| of(graph.pages.get(found.page?)?, 0, false)).collect()
    }

    /// All that is found, as an outline in Markdown.
    pub(crate) fn as_text(&self, graph: &Snapshot, lists: &Lists, run: Run, rows: Vec<(&Arc<Page>, &At)>) -> String {
        let answer = self.answer(graph, lists, run, rows, usize::MAX);
        let mut text = String::new();
        for (depth, line) in in_outline(&answer, graph) {
            let said = match line {
                InAnswer::Group(of) => {
                    let words = of.iter().map(|piece| match &piece.page {
                        Some(page) => link_to(page),
                        None => piece.words.clone(),
                    });
                    format!("- {}", Some(words.collect::<String>()).filter(|w| !w.is_empty()).unwrap_or("–".into()))
                }
                InAnswer::Page(name) => format!("- {}", link_to(name)),
                InAnswer::Block(page, position) => copied(page, &[position]),
            };
            let indent = "\t".repeat(depth.into());
            said.lines().for_each(|line| text += &format!("{indent}{line}\n"));
        }
        text
    }

    /// By a number for each that the draw decides. Those that were chosen before with the same draw stay as long as they are found,
    /// whatever comes (08): only for one that is gone comes another.
    fn choose<T, K: Hash>(
        &self,
        found: &mut Vec<T>,
        key: impl Fn(&T) -> K,
        stays: impl Fn(&T) -> bool,
        graph: &Snapshot,
        lists: &Lists,
    ) {
        let Some(n) = self.query.sample else { return };
        let lot = |one: &T| {
            let mut hasher = DefaultHasher::new();
            (self.draw, key(one)).hash(&mut hasher);
            hasher.finish()
        };
        let before = lists.drawn.of(self.draw);
        let mut lots: Vec<(bool, u64)> = found.iter().map(lot).map(|lot| (!before.contains(&lot), lot)).collect();
        lots.sort_unstable();
        lots.truncate(n);
        let chosen: HashSet<u64> = lots.into_iter().map(|(_, lot)| lot).collect();
        found.retain(|one| chosen.contains(&lot(one)) || stays(one));
        // what is found while the pages are still being read is no choice among all
        if !graph.reading {
            lists.drawn.keep(self.draw, chosen);
        }
    }
}

fn own_name(graph: &Snapshot, name: &Name) -> String {
    let own = name.page.and_then(|page| graph.directory.own_name_of(page));
    own.map_or_else(|| name.name.clone(), str::to_owned)
}
fn said<'a>(lists: &'a Lists, name: &Name) -> &'a [Said] {
    name.page.map_or(&[][..], |page| lists.heads.of(page))
}

pub(crate) fn building(
    query: &AskedQuery,
    what: &Building,
    graph: &Snapshot,
    lists: &Lists,
    device: Device,
    stop: &Stop,
    meanwhile: Meanwhile,
) -> Found {
    let asked = queries::Asked { now: device.clock.now, here: query.here.as_deref(), settings: &graph.settings };
    let (mut rows, read) = match Builder::read(&query.text, query.language, asked) {
        Ok(both) => both,
        Err(refused) => return Found::NotRun(refused),
    };
    match what {
        Building::Rows => {}
        Building::Change(page, edit) => return Found::Proposed(proposed(&rows, query, *page, edit, graph, asked)),
        Building::Explain => {
            let ground = Ground::new(graph, lists, device, query.within.map(|(_, block)| block), stop, None, meanwhile);
            match explained(&rows, (&read, query.within), &ground, stop) {
                Ok(counts) => rows.counts = Some(counts),
                Err(refused) => return Found::NotRun(refused),
            }
        }
    }
    Found::Conditions(Box::new(rows))
}

/// Only if the block still asks what is shown.
fn proposed(
    rows: &Builder,
    query: &AskedQuery,
    page: PageId,
    edit: &EditCondition,
    graph: &Snapshot,
    asked: queries::Asked,
) -> Result<Proposal, String> {
    let find = || {
        let page = graph.pages.get(page)?;
        let block = &page.row()[page.position(query.within?.1)?];
        let old = page::queries(block, page.kind()).into_iter().next()?;
        (old.text == query.text && old.language == query.language).then_some((page, block, old))
    };
    let (page, block, old) = find().ok_or_else(String::new)?;
    let (language, new) = rows.edit(&query.text, query.language, edit, asked)?;
    let patch = old.changed(block, language, &new).ok_or_else(String::new)?;
    Ok(Proposal {
        letters: Letters { page: page.id, block: block.id, runs: block.letters(patch.part) },
        text: patch.text,
        print: print_of(block, page.kind()),
        leaves_logseq: language != query.language,
    })
}

/// The same question asked with one condition alone, and with one less: all at once in one walk.
fn explained(
    rows: &Builder,
    (query, within): (&Query, Option<(PageId, BlockId)>),
    ground: &Ground,
    stop: &Stop,
) -> Result<Vec<(usize, usize)>, NotRun> {
    let (graph, lists) = (ground.graph, ground.lists);
    let asking = |what: Condition| {
        let plain = Query { what: Some(what), order: vec![], sample: None, shown: Shown::default(), ..query.clone() };
        let sieve = Asking::sieve(&plain, ground)?;
        let turns = [&lists.leads, &lists.links, &lists.heads.turn].map(Clone::clone);
        Ok(Asking {
            query: plain,
            plan: Default::default(),
            sieve,
            within,
            words: None,
            draw: 0,
            seen: vec![],
            stays: Staying::default(),
            by_sound: false,
            longest: LONGEST,
            turns,
            held: Mutex::default(),
        })
    };
    let (mut ids, mut asks) = (Vec::new(), Vec::new());
    for (id, own, without) in rows.apart() {
        for (is_own, what) in [(true, Some(own)), (false, without)] {
            if let Some(what) = what {
                ids.push((id, is_own));
                asks.push(asking(what)?);
            }
        }
    }
    let mut found: Vec<usize> = asks.iter().map(|one| one.pages(graph, lists, &Default::default()).len()).collect();
    if query.of_blocks {
        let on_page = |page: &Arc<Page>, found: &mut Vec<usize>| {
            let Some(mut lens) = Lens::new(page, graph, &lists.heads, stop) else { return };
            found.resize(asks.len(), 0);
            found.iter_mut().zip(&asks).for_each(|(n, one)| *n += one.on_page(&mut lens, &Default::default()).len());
        };
        walk(&lists.in_order(graph).collect::<Vec<_>>(), stop, &mut || {}, on_page, |part: Vec<usize>| {
            found.iter_mut().zip(part).for_each(|(n, more)| *n += more);
        });
    }
    let mut counts = vec![(0, 0); ids.iter().map(|(id, _)| id + 1).max().unwrap_or(0)];
    for ((id, is_own), n) in ids.into_iter().zip(found) {
        *(if is_own { &mut counts[id].0 } else { &mut counts[id].1 }) = n;
    }
    Ok(counts)
}

/// What each of these blocks stands directly under, found in one pass: all may stand under the same one.
fn parents(page: &Page, positions: &[usize]) -> Vec<Option<usize>> {
    let row = page.row();
    let (mut above, mut wanted): (Vec<usize>, _) = (Vec::new(), positions.iter().peekable());
    let mut parents = Vec::with_capacity(positions.len());
    for (i, block) in row.iter().enumerate().filter(|(_, b)| b.is_here()) {
        if wanted.peek().is_none() {
            break;
        }
        above.truncate(above.iter().rposition(|at| row[*at].depth < block.depth).map_or(0, |last| last + 1));
        if wanted.next_if_eq(&&i).is_some() {
            parents.push(above.last().copied());
        }
        if i > 0 {
            above.push(i); // nothing stands under the head
        }
    }
    parents
}

/// A line of an answer that is shown as an outline.
pub(crate) enum InAnswer<'a> {
    Group(&'a Cell),
    Page(&'a str),
    /// With all that stands under it; `0`: what stands before the first block.
    Block(&'a Arc<Page>, usize),
}

/// The lines of an answer, each with its depth: under a group everything stands one level deeper, and a block under its page.
pub(crate) fn in_outline<'a>(answer: &'a Answer, graph: &'a Snapshot) -> Vec<(u16, InAnswer<'a>)> {
    let (mut groups, mut left) = (answer.arranged.iter().flat_map(|arranged| &arranged.groups), 0);
    let mut lines = Vec::new();
    let mut begin = |lines: &mut Vec<_>| {
        while left == 0 {
            let Some(next) = groups.next() else { return 0 };
            lines.push((0, InAnswer::Group(&next.of)));
            left = next.shown;
        }
        left -= 1;
        1
    };
    match &answer.rows {
        Found::Names(names) => {
            for name in names {
                let depth = begin(&mut lines);
                lines.push((depth, InAnswer::Page(&name.name)));
            }
        }
        Found::Blocks(sections) => {
            for section in sections {
                let Some(page) = graph.pages.get(section.page) else { continue };
                let positions = page.positions(&section.blocks.iter().map(|hit| hit.block).collect::<Vec<_>>());
                for (i, position) in positions.into_iter().enumerate() {
                    let depth = begin(&mut lines);
                    if i == 0 {
                        lines.push((depth, InAnswer::Page(&section.name)));
                    }
                    lines.extend(position.map(|position| (depth + 1, InAnswer::Block(page, position))));
                }
            }
        }
        _ => {}
    }
    lines
}

/// The whole answer to a query, once, for what is taken along or printed: nothing of it is kept or cut, and nothing stops it.
/// Without `comments` those at the margin are not among what is found, nor what stands under them.
pub(crate) fn answered_once(
    asked: &AskedQuery,
    graph: &Snapshot,
    lists: &Lists,
    clock: Clock,
    comments: bool,
) -> Result<Answer, NotRun> {
    let (stop, device) = (Stop::when_all(std::iter::empty()), Device { clock, by_sound: false });
    let mut asking = Asking::new(asked, graph, lists, device, &stop, None, &mut |_| {}).expect("nobody stops it")?;
    asking.longest = usize::MAX;
    let mut found: HashMap<PageId, Vec<At>> = HashMap::new();
    if asking.query.of_blocks && asking.query.what.is_some() {
        let pages: Vec<_> = lists.in_order(graph).collect();
        let on_page = |page: &Arc<Page>, found: &mut Vec<(PageId, Vec<At>)>| {
            let Some(mut lens) = Lens::new(page, graph, &lists.heads, &stop) else { return };
            let mut rows = asking.on_page(&mut lens, &Default::default());
            let is_comment = |at: usize| Remark::is_one(&meaning(&page.row()[at], lens.kind()));
            rows.retain(|at| comments || !above(page, at.position).into_iter().chain([at.position]).any(is_comment));
            if !rows.is_empty() {
                found.push((page.id, rows));
            }
        };
        walk(&pages, &stop, &mut || {}, on_page, |some| found.extend(some));
    }
    Ok(asking.answer(
        graph,
        lists,
        (clock.now, &Default::default()),
        in_order(graph, lists, &found).collect(),
        usize::MAX,
    ))
}
