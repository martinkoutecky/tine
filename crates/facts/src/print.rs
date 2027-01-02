//! Print and PDF (chapter 15, row 88): a whole page as one piece of HTML, as the window shows it, with embeds, answers of
//! queries and short names, in the classes of its styles.
use crate::answer::{Cell, Found, Group, Section};
use crate::asked::{line_of, quotable};
use crate::brought::{AnswerLabels, Brought, Inner, Remark, brought, halves};
use crate::endings::endings;
use crate::html::{Html, Paper, Words, escape, letters_on};
use crate::lists::Lists;
use crate::names;
use crate::query::Clock;
use crate::site::{Addresses, in_address, sign_of};
use crate::take::TakeDeps;
use page::{
    Direction, Field, GivenId, Icon, Language, Mark, MarkKind, Meaning, Property, PropertyName, Slot, SlotKind,
    Snapshot, Source, TotalOf, View, direction, has_from_right, icon_of, lines_of_page, links_in_values, meaning,
    paint_with, quoted, slots, table_of_children, value_as_read, value_painted, words_of_head, written_html,
};
use queries::{NotRun, Query};
use rules::{Block, BlockId, Page, PageId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::Range;
use ts_rs::TS;

const MAX_EXPAND_STEPS: usize = 50_000;
const ROWS: &str = "<div class=\"cm-editor\"><div class=\"cm-content\">\n";
const MAX_EXPAND_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PrintPage {
    #[ts(as = "page::PageName")]
    pub name: String,
    pub page: Option<PageId>,
    pub expand_folded: bool,
    pub comments: bool,
    pub short_names: bool,
    pub shows_arrows: bool,
    pub document_mode: bool,
    pub labels: PrintLabels,
}

/// Localized labels from `words/en`, so no English sentence lives in Rust.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PrintLabels {
    pub comment: String,
    pub resolved: String,
    pub missing: String,
    pub empty_block: String,
    pub cycle: String,
    pub query_title: String,
    pub query_empty: String,
    pub query_no_results: String,
    pub hours: String,
    pub minutes: String,
    pub answer: AnswerLabels,
    pub box_names: BTreeMap<String, String>,
    /// The columns of a table, but for properties and formulas.
    pub fields: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Printable {
    pub title: String,
    pub icon: Option<Icon>,
    pub state: PrintState,
    pub pages: Vec<PageId>,
    pub pictures: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum PrintState {
    Absent,
    Empty,
    TooLarge,
    Ready { html: String },
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Active {
    Page(PageId),
    Block(PageId, BlockId),
}

#[derive(Default)]
struct QueryHead {
    depth: u16,
    title: String,
    half: Option<String>,
    problems: Vec<String>,
    note: Option<String>,
    totals: Vec<String>,
    /// It is all that its block shows, and has the bullet.
    is_row: bool,
}

/// What a property of a page is: as it is read, or with what leads elsewhere in it.
enum Value {
    Read(String),
    Painted(String, Vec<Mark>, Vec<Slot>),
}

enum Node {
    HeadProps(Vec<(String, Value)>),
    HeadText {
        page: PageId,
        depth: u16,
        words: Block,
        skip: Vec<Range<usize>>,
    },
    Block {
        page: PageId,
        pos: usize,
        depth: u16,
        has_children: bool,
        folded: bool,
        is_embed: bool,
        embed_begins: bool,
        number: Option<String>,
        author: Option<String>,
        author_named: bool,
        comment: Option<Remark>,
        skip: Vec<Range<usize>>,
        said: Box<Meaning>,
        /// It is no copy: here it has its own address.
        is_itself: bool,
    },
    /// What a reader of a website opens and folds: its line follows, then `FoldLine`, then what is folded.
    FoldBegins,
    FoldLine,
    FoldEnds,
    QueryHead(QueryHead),
    QueryTable {
        depth: u16,
        columns: Vec<Field>,
        cells: Vec<Vec<Cell>>,
        ticked: Vec<Option<bool>>,
        groups: Vec<Group>,
        totals: Vec<String>,
    },
    QueryGroup {
        depth: u16,
        cell: Cell,
        results: usize,
        totals: Vec<String>,
    },
    QueryPageHead {
        depth: u16,
        name: String,
    },
    QueryWay {
        depth: u16,
        page: Option<String>,
        crumbs: Vec<Cell>,
    },
    QueryPages {
        depth: u16,
        names: Vec<String>,
    },
    Tree {
        depth: u16,
        under: String,
        pages: Vec<String>,
    },
    Note {
        depth: u16,
        text: String,
    },
}

pub(crate) fn build_print(opts: &PrintPage, graph: &Snapshot, clock: Clock, lists: &Lists) -> (Printable, TakeDeps) {
    let mut b = PrintBuilder::new(opts, graph, clock, lists, None);
    // one that is gone is not another that has its name now
    let id = match (opts.page, graph.directory.page_named(&opts.name)) {
        (Some(id), _) => Some(id),
        (None, page::Answer::Is(id)) => id,
        (None, page::Answer::NotYet) => {
            b.deps.still_reading = true;
            None
        }
    };
    let page = id.and_then(|id| graph.pages.get(id));
    let title = page.and_then(|page| graph.directory.name_of(page.id)).unwrap_or(&opts.name).to_owned();
    let icon = page.and_then(|page| icon_of(page));
    if let Some(page) = page {
        b.whole_page(page);
    }
    let mut pictures = Vec::new();
    let state = if page.is_none() && !b.deps.still_reading {
        PrintState::Absent
    } else if b.too_large {
        PrintState::TooLarge
    } else if b.nodes.is_empty() {
        PrintState::Empty
    } else {
        let (html, found) = b.render_document(&title, icon.as_ref());
        pictures = found;
        PrintState::Ready { html }
    };
    let pages = b.deps.pages.iter().copied().collect();
    (Printable { title, icon, state, pages, pictures }, b.deps)
}

/// Draws pages as HTML: one on paper, or one after the other for a website, whose `graph` is a `View`.
pub(crate) struct PrintBuilder<'a> {
    opts: &'a PrintPage,
    graph: &'a Snapshot,
    clock: Clock,
    lists: &'a Lists,
    site: Option<&'a Addresses<'a>>,
    deps: TakeDeps,
    nodes: Vec<Node>,
    active: HashSet<Active>,
    expand_steps: usize,
    expand_bytes: usize,
    too_large: bool,
}

impl<'a> PrintBuilder<'a> {
    pub(crate) fn new(
        opts: &'a PrintPage,
        graph: &'a Snapshot,
        clock: Clock,
        lists: &'a Lists,
        site: Option<&'a Addresses<'a>>,
    ) -> Self {
        PrintBuilder {
            opts,
            graph,
            clock,
            lists,
            site,
            deps: TakeDeps { still_reading: graph.reading, ..Default::default() },
            nodes: Vec::new(),
            active: HashSet::new(),
            expand_steps: 0,
            expand_bytes: 0,
            too_large: false,
        }
    }

    fn whole_page(&mut self, page: &Page) {
        self.touch(page.id);
        self.active.insert(Active::Page(page.id));
        self.collect_head_props(page);
        self.collect_head_words(page, 0, false);
        self.walk_range(page.id, 1..page.row().len(), 0, false, false, false);
    }

    /// Of a query, which isn't asked: it may name what is not published, so readers of a website are not told what it says.
    fn part(&self, written: String) -> String {
        if self.site.is_some() { "…".into() } else { written }
    }

    /// For a website. `None`: it brings in too much.
    pub(crate) fn page_of_site(&mut self, page: &Page) -> Option<String> {
        self.whole_page(page);
        let name = self.graph.directory.name_of(page.id).unwrap_or(&page.name);
        (!self.too_large).then(|| self.render_document(name, icon_of(page).as_ref()).0)
    }

    /// For a website: what links to one of its pages, each block with what stands under it. `None`: nothing does.
    pub(crate) fn links_back(&mut self, sections: Vec<Section>) -> Option<String> {
        for section in sections {
            let Some(page) = self.graph.pages.get(section.page) else { continue };
            self.nodes.push(Node::QueryPageHead { depth: 0, name: section.name });
            for hit in section.blocks {
                if !hit.above.is_empty() {
                    let crumbs = hit.above.iter().map(|above| line_of(self.graph, page, above.block)).collect();
                    self.nodes.push(Node::QueryWay { depth: 0, page: None, crumbs });
                }
                match page.position(hit.block) {
                    Some(0) => self.collect_head_props(page),
                    Some(pos) => self.walk_range(page.id, pos..page.end_of(pos), 0, false, true, true),
                    None => {}
                }
                if self.too_large {
                    self.nodes.push(Node::Note { depth: 0, text: "…".into() });
                    return Some(self.render_nodes());
                }
            }
        }
        (!self.nodes.is_empty()).then(|| self.render_nodes())
    }

    fn touch(&mut self, page: PageId) {
        self.deps.pages.insert(page);
    }
    fn hit_expand_budget(&mut self, bytes: usize) -> bool {
        self.expand_steps += 1;
        self.expand_bytes = self.expand_bytes.saturating_add(bytes);
        if self.expand_steps > MAX_EXPAND_STEPS || self.expand_bytes > MAX_EXPAND_BYTES {
            self.too_large = true;
            return true;
        }
        false
    }

    fn collect_head_props(&mut self, page: &Page) {
        // as in the window: its title says its name and its icon
        let is_above = |p: &Property| [PropertyName::TITLE, PropertyName::of("icon")].contains(&p.name);
        // whoever reads a website sees that it is published
        let is_told = |p: &Property| self.site.is_some() && p.name == PropertyName::PUBLIC;
        let quiet = &self.graph.settings.quiet;
        let said = lines_of_page(page).into_iter().filter(|p| !quiet.holds(&p.name) && !is_above(p) && !is_told(p));
        let (kind, links) = (page.kind(), &self.graph.settings.properties);
        let quoted = |id: &GivenId| Some(quotable(self.graph, id)?.plain().words);
        let value = |p: &Property| match self.site {
            Some(_) => {
                let (text, marks, slots) = value_painted(p, kind, links);
                Value::Painted(text, marks, slots)
            }
            None => Value::Read(value_as_read(p, kind, links, &quoted)),
        };
        let said: Vec<_> = said.map(|p| (value(&p), p.spelled)).map(|(v, k)| (k, v)).collect();
        if !said.is_empty() {
            self.nodes.push(Node::HeadProps(said));
        }
    }

    fn collect_head_words(&mut self, page: &Page, depth: u16, in_answer: bool) {
        let (kind, head) = (page.kind(), page.head());
        let words = words_of_head(page);
        let inner = brought(&words, kind);
        let skip = beside(&words, &meaning(&words, kind), &inner);
        let shown = Words { text: words.text(), marks: &[], slots: &[], skip: &skip, own: &[] };
        if shown.says_anything() {
            self.nodes.push(Node::HeadText { page: page.id, depth, words, skip });
        }
        self.bring(inner, (page.id, head.id), depth, in_answer, false);
    }

    /// What a block brings in, below it.
    fn bring(&mut self, inner: Brought, within: (PageId, BlockId), depth: u16, in_answer: bool, folded: bool) {
        for (_, what) in inner.parts {
            if self.too_large {
                return;
            }
            match what {
                Inner::Embed(source) if !folded => self.expand_embed(source, depth, in_answer),
                Inner::Tree(under) if !folded => {
                    self.deps.uses_links = true;
                    let pages = names::all_pages(self.graph, self.lists, Some(&under));
                    let pages = pages.into_iter().map(|p| p.name).collect();
                    self.nodes.push(Node::Tree { depth, under, pages });
                }
                Inner::Embed(_) | Inner::Tree(_) => {}
                Inner::Query(query) => self.expand_query(*query, within, depth, in_answer, folded),
            }
        }
        if inner.has_more && !in_answer {
            let problems = vec![self.opts.labels.answer.too_many.clone()];
            self.nodes.push(Node::QueryHead(QueryHead { depth, problems, ..Default::default() }));
        }
    }

    fn walk_range(
        &mut self,
        pid: PageId,
        range: Range<usize>,
        base_depth: u16,
        is_embed: bool,
        in_answer: bool,
        is_expansion: bool,
    ) {
        let Some(page) = self.graph.pages.get(pid) else { return };
        self.touch(pid);
        let (rows, kind) = (page.row(), page.kind());
        let Some(root_depth) = rows[range.clone()].iter().find(|b| b.is_here()).map(|b| b.depth) else { return };
        let mut skip_all_below: Option<u16> = None;
        let mut folded_below: Option<u16> = None;
        let mut comment_below: Option<u16> = None;
        let mut numbered: Vec<(u16, u32)> = Vec::new();
        let mut last_author: Option<String> = None;
        let mut embed_begins = is_embed;
        let mut open_folds: Vec<u16> = Vec::new();

        for i in range.clone() {
            if self.too_large {
                break;
            }
            let block = &rows[i];
            if !block.is_here() {
                continue;
            }
            for _ in open_folds.extract_if(.., |depth| block.depth <= *depth) {
                self.nodes.push(Node::FoldEnds);
            }
            if comment_below.is_some_and(|d| block.depth <= d) {
                comment_below = None;
            }
            if skip_all_below.is_some_and(|d| block.depth <= d) {
                skip_all_below = None;
            }
            if folded_below.is_some_and(|d| block.depth <= d) {
                folded_below = None;
            }
            if skip_all_below.is_some() {
                continue;
            }
            if let Some(fd) = folded_below
                && comment_below.is_none()
                && (!self.opts.comments || block.depth != fd.saturating_add(1))
            {
                continue;
            }
            let said = meaning(block, kind);
            let is_comment = Remark::is_one(&said);
            if folded_below.is_some() && comment_below.is_none() && !is_comment {
                continue;
            }
            if is_expansion && self.hit_expand_budget(block.text().len() + 64) {
                break;
            }
            if is_comment && !self.opts.comments {
                skip_all_below = Some(block.depth);
                continue;
            }
            if is_comment {
                comment_below = Some(block.depth);
            }
            let in_c = comment_below.is_some();
            let comment = Remark::of(&said, in_c);
            let depth = base_depth.saturating_add(block.depth.saturating_sub(root_depth));
            let has_child_rows =
                rows[i + 1..range.end].iter().find(|b| b.is_here()).is_some_and(|n| n.depth > block.depth);
            let folded = said.folded() && !self.opts.expand_folded;
            while numbered.last().is_some_and(|(d, _)| *d > block.depth) {
                numbered.pop();
            }
            let number = if said.is_numbered() {
                match numbered.last_mut() {
                    Some((d, n)) if *d == block.depth => {
                        *n += 1;
                        Some(format!("{n}."))
                    }
                    _ => {
                        numbered.push((block.depth, 1));
                        Some("1.".into())
                    }
                }
            } else {
                if numbered.last().is_some_and(|(d, _)| *d == block.depth) {
                    numbered.pop();
                }
                None
            };
            let author = (!in_c).then(|| said.author().map(str::to_owned)).flatten();
            let author_named = author.is_some() && last_author != author;
            last_author = author.clone();

            let inner = brought(block, kind);
            let skip = beside(block, &said, &inner);
            // as in the window, in the place of its rows
            let table = table_of_children(block, kind).filter(|_| !folded && !in_answer && has_child_rows);
            let has_inner = !inner.parts.is_empty();
            let asks = inner.parts.iter().any(|(_, what)| matches!(what, Inner::Query(_)));
            let has_visible = Words { text: block.text(), marks: &[], slots: &[], skip: &skip, own: &[] }
                .says_anything()
                || comment.is_some()
                || !said.clocks.is_empty();
            let folds = self.site.is_some() && said.folded() && (has_child_rows || has_inner);
            if folds {
                open_folds.push(block.depth);
                self.nodes.push(Node::FoldBegins);
            }
            let emitted = has_visible || !has_inner || folded && !asks;
            if emitted {
                self.nodes.push(Node::Block {
                    page: pid,
                    pos: i,
                    depth,
                    has_children: has_child_rows || has_inner,
                    folded,
                    is_embed,
                    embed_begins,
                    number,
                    author,
                    author_named,
                    comment,
                    skip,
                    said: Box::new(said),
                    is_itself: !is_expansion,
                });
                embed_begins = false;
            }
            let inner_depth = if emitted { depth.saturating_add(1) } else { depth };
            if folds && emitted {
                self.nodes.push(Node::FoldLine);
            }
            let asked_first = matches!(inner.parts.first(), Some((_, Inner::Query(_))));
            let first = self.nodes.len();
            self.bring(inner, (pid, block.id), inner_depth, in_answer, folded);
            if asked_first && let Some(Node::QueryHead(head)) = self.nodes.get_mut(first) {
                head.is_row = !emitted;
            }
            if folds && !emitted {
                // the head of its query is all that it shows
                let has_head = matches!(self.nodes.get(first), Some(Node::QueryHead(_)));
                self.nodes.insert(first + usize::from(has_head), Node::FoldLine);
            }
            if let Some(table) = table {
                self.expand_query(table, (pid, block.id), inner_depth, in_answer, folded);
                skip_all_below = Some(block.depth);
                continue;
            }
            if folded {
                if folded_below.is_none() && comment_below.is_none() {
                    folded_below = Some(block.depth);
                } else {
                    skip_all_below = Some(block.depth);
                }
                continue;
            }
        }
        self.nodes.extend(open_folds.iter().map(|_| Node::FoldEnds));
    }

    fn expand_embed(&mut self, source: Source, depth: u16, in_answer: bool) {
        match source {
            Source::Page(name) => match self.graph.directory.page_named(&name) {
                page::Answer::NotYet => self.deps.still_reading = true,
                page::Answer::Is(None) => self.nodes.push(Node::Note { depth, text: self.opts.labels.missing.clone() }),
                page::Answer::Is(Some(id)) => {
                    let key = Active::Page(id);
                    if !self.active.insert(key) {
                        self.nodes.push(Node::Note { depth, text: self.opts.labels.cycle.clone() });
                        return;
                    }
                    if let Some(p) = self.graph.pages.get(id) {
                        self.touch(id);
                        self.collect_head_words(p, depth, in_answer);
                        self.walk_range(id, 1..p.row().len(), depth, true, in_answer, true);
                    } else if !self.deps.still_reading {
                        self.nodes.push(Node::Note { depth, text: self.opts.labels.missing.clone() });
                    }
                    self.active.remove(&key);
                }
            },
            Source::Block(id) => match self.graph.directory.who_has(&id, &self.graph.pages) {
                page::Answer::NotYet => self.deps.still_reading = true,
                page::Answer::Is(None) => self.nodes.push(Node::Note { depth, text: self.opts.labels.missing.clone() }),
                page::Answer::Is(Some((pid, bid))) => {
                    let key = Active::Block(pid, bid);
                    if !self.active.insert(key) {
                        self.nodes.push(Node::Note { depth, text: self.opts.labels.cycle.clone() });
                        return;
                    }
                    if let Some(p) = self.graph.pages.get(pid)
                        && let Some(pos) = p.position(bid)
                    {
                        self.walk_range(pid, pos..p.end_of(pos), depth, true, in_answer, true);
                    }
                    self.active.remove(&key);
                }
            },
        }
    }

    fn expand_query(
        &mut self,
        q: page::QueryText,
        within: (PageId, BlockId),
        depth: u16,
        in_answer: bool,
        folded: bool,
    ) {
        self.deps.uses_query = true;
        let is_under = q.language == Language::Under;
        let untitled = || if is_under { String::new() } else { self.opts.labels.query_title.clone() };
        let title = q.title.clone().unwrap_or_else(untitled);
        if q.asks_nothing {
            let note = Some(self.opts.labels.query_empty.clone());
            return self.nodes.push(Node::QueryHead(QueryHead { depth, title, note, ..Default::default() }));
        }
        // in an answer none is asked, as in the window: two that find each other would never end
        if in_answer {
            return self.nodes.push(Node::QueryHead(QueryHead { depth, title, ..Default::default() }));
        }
        let labels = &self.opts.labels;
        if folded {
            // nobody asks for the answer, but that there is none is said
            let here = self.graph.directory.name_of(within.0);
            let asked = queries::Asked { now: self.clock.now, here, settings: &self.graph.settings };
            let refused = Query::read(&q.text, q.language, &q.looks, None, asked)
                .err()
                .map(|why| NotRun { part: self.part(why.part), ..why });
            let problems = refused.iter().map(|refused| labels.answer.why_not(refused)).collect();
            return self.nodes.push(Node::QueryHead(QueryHead { depth, title, problems, ..Default::default() }));
        }
        for (idx, (half, answer)) in
            halves(&q, within, self.graph, self.lists, self.clock, self.opts.comments).into_iter().enumerate()
        {
            let half = half.map(|half| labels.answer.half(half));
            let title = if idx == 0 { title.clone() } else { String::new() };
            let answer = match answer {
                Ok(mut answer) => {
                    answer.left_out.iter_mut().for_each(|left| left.part = self.part(std::mem::take(&mut left.part)));
                    answer
                }
                Err(refused) => {
                    let refused = NotRun { part: self.part(refused.part), ..refused };
                    let problems = vec![labels.answer.why_not(&refused)];
                    let head = QueryHead { depth, title, half, problems, ..Default::default() };
                    self.nodes.push(Node::QueryHead(head));
                    continue;
                }
            };
            // Record ALL selected pages into deps.pages (including table rows and page matches).
            match &answer.rows {
                Found::Names(ns) => {
                    for n in ns {
                        if let Some(pid) = n.page {
                            self.touch(pid);
                        }
                    }
                }
                Found::Blocks(sections) => {
                    for s in sections {
                        self.touch(s.page);
                    }
                }
                _ => {}
            }
            let (problems, sampled) = (labels.answer.left_out(&answer), labels.answer.sampled(&answer));
            let Some(arranged) = answer.arranged else { continue };
            let totals: Vec<String> = if arranged.view != View::Table {
                arranged.totals.iter().map(|total| labels.answer.total(total)).collect()
            } else {
                vec![]
            };
            let note = if arranged.results == 0 { Some(labels.query_no_results.clone()) } else { sampled };
            // a block that shows its own rows as a table says by itself what they are
            if !is_under || !problems.is_empty() || note.is_some() {
                let head = QueryHead { depth, title, half, problems, note, totals, is_row: false };
                self.nodes.push(Node::QueryHead(head));
            }
            if arranged.results == 0 {
                continue;
            }
            let body_depth = depth.saturating_add(u16::from(!is_under));
            if arranged.view == View::Table {
                let est: usize = arranged
                    .cells
                    .iter()
                    .flat_map(|r| r.iter())
                    .flat_map(|c| c.iter())
                    .map(|p| p.words.len() + 8)
                    .sum();
                if self.hit_expand_budget(est) {
                    return;
                }
                self.nodes.push(Node::QueryTable {
                    depth: body_depth,
                    columns: arranged.columns,
                    cells: arranged.cells,
                    ticked: arranged.ticked,
                    groups: arranged.groups,
                    totals: arranged.totals.iter().map(|total| labels.answer.total(total)).collect(),
                });
                continue;
            }
            let mut groups = arranged.groups.into_iter();
            let mut left = 0usize;
            let has_groups = !groups.as_slice().is_empty();
            let mut next_group = |nodes: &mut Vec<Node>| -> u16 {
                if !has_groups {
                    return body_depth;
                }
                while left == 0 {
                    let Some(g) = groups.next() else { return body_depth };
                    if g.shown == 0 {
                        continue;
                    }
                    nodes.push(Node::QueryGroup {
                        depth: body_depth,
                        totals: of_group(&g, labels),
                        cell: g.of,
                        results: g.results,
                    });
                    left = g.shown;
                }
                left -= 1;
                body_depth.saturating_add(1)
            };
            match answer.rows {
                Found::Names(ns) => {
                    if !has_groups {
                        self.nodes.push(Node::QueryPages {
                            depth: body_depth,
                            names: ns.into_iter().map(|n| n.name).collect(),
                        });
                    } else {
                        for n in ns {
                            let d = next_group(&mut self.nodes);
                            self.nodes.push(Node::QueryPages { depth: d, names: vec![n.name] });
                        }
                    }
                }
                Found::Blocks(sections) => {
                    let has_pages =
                        arranged.by_page && arranged.view != View::Excerpts && arranged.group != Some(Field::Page);
                    for section in sections {
                        for (bi, hit) in section.blocks.into_iter().enumerate() {
                            if self.too_large {
                                return;
                            }
                            let d = next_group(&mut self.nodes);
                            if has_pages && bi == 0 {
                                self.nodes.push(Node::QueryPageHead { depth: d, name: section.name.clone() });
                            }
                            let is_under_page = has_pages || arranged.group == Some(Field::Page);
                            let Some(p) = self.graph.pages.get(section.page) else { continue };
                            if arranged.ways && (!is_under_page || !hit.above.is_empty()) {
                                self.nodes.push(Node::QueryWay {
                                    depth: d,
                                    page: (!is_under_page).then(|| section.name.clone()),
                                    crumbs: hit.above.iter().map(|above| line_of(self.graph, p, above.block)).collect(),
                                });
                            }
                            let row_depth = if has_pages { d.saturating_add(1) } else { d };
                            match p.position(hit.block) {
                                Some(0) => {
                                    self.collect_head_props(p);
                                    self.collect_head_words(p, row_depth, true);
                                }
                                Some(pos) => {
                                    let end = if arranged.view == View::Excerpts { pos + 1 } else { p.end_of(pos) };
                                    self.walk_range(section.page, pos..end, row_depth, false, true, true);
                                }
                                None => {}
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn compute_endings(&self) -> HashMap<String, String> {
        let mut names_set = HashSet::new();
        let add = |s: &str, set: &mut HashSet<String>| {
            if s.contains('/') {
                set.insert(s.to_owned());
            }
        };
        for node in &self.nodes {
            match node {
                Node::Block { page, pos, .. } => {
                    let Some(p) = self.graph.pages.get(*page) else { continue };
                    let block = &p.row()[*pos];
                    if block.text().len() <= 100_000 {
                        let kind = p.kind();
                        collect_path_marks(&paint_with(block, kind, &self.graph.settings.macros), &mut names_set);
                        for s in slots(block, kind) {
                            if let SlotKind::Reference(id) = s.what
                                && let page::Answer::Is(Some((rp, rb))) =
                                    self.graph.directory.who_has(&id, &self.graph.pages)
                                && let Some(page) = self.graph.pages.get(rp)
                                && let Some(row) = page.block(rb)
                            {
                                collect_path_marks(
                                    &quoted(row, page.kind(), &self.graph.settings.macros).marks,
                                    &mut names_set,
                                );
                            }
                        }
                    }
                }
                Node::HeadText { page, words, .. } => {
                    let Some(p) = self.graph.pages.get(*page) else { continue };
                    let marks = paint_with(words, p.kind(), &self.graph.settings.macros);
                    collect_path_marks(&marks, &mut names_set);
                }
                Node::QueryTable { cells, groups, .. } => {
                    for p in cells.iter().flatten().flatten().chain(groups.iter().flat_map(|g| g.of.iter())) {
                        if let Some(pg) = &p.page {
                            add(pg, &mut names_set);
                        }
                    }
                }
                Node::QueryGroup { cell, .. } => {
                    for p in cell {
                        if let Some(pg) = &p.page {
                            add(pg, &mut names_set);
                        }
                    }
                }
                Node::QueryPageHead { name, .. } => add(name, &mut names_set),
                Node::QueryWay { page: Some(name), .. } => add(name, &mut names_set),
                Node::QueryPages { names: ns, .. } | Node::Tree { pages: ns, .. } => {
                    ns.iter().for_each(|n| add(n, &mut names_set));
                }
                _ => {}
            }
        }
        if names_set.is_empty() {
            return HashMap::new();
        }
        let list: Vec<String> = names_set.into_iter().collect();
        let short = endings(self.graph, self.lists, &list);
        list.into_iter().zip(short).collect()
    }

    fn html(&self) -> Html<'a> {
        let labels = &self.opts.labels;
        Html {
            paper: Some(Paper {
                graph: self.graph,
                shows_arrows: self.opts.shows_arrows,
                endings: if self.opts.short_names { self.compute_endings() } else { HashMap::new() },
                box_names: &labels.box_names,
                missing: &labels.missing,
                empty_block: &labels.empty_block,
                pictures: BTreeSet::new(),
                quoted: BTreeSet::new(),
                still_reading: false,
                site: self.site,
            }),
            drop_brackets: true,
            ..Default::default()
        }
    }

    /// The rows alone.
    fn render_nodes(&mut self) -> String {
        let mut html = self.html();
        self.render_rows(&mut html);
        html.out
    }

    fn render_rows(&mut self, html: &mut Html<'_>) {
        html.out.push_str(ROWS);
        for node in std::mem::take(&mut self.nodes) {
            self.render_node(node, html);
        }
        html.out.push_str("</div></div>\n");
    }

    fn render_document(&mut self, title: &str, icon: Option<&Icon>) -> (String, Vec<String>) {
        let mut html = self.html();
        let doc_cls = if self.opts.document_mode { " document-mode" } else { "" };
        html.out.push_str(&format!(
            "<article class=\"print-page{doc_cls}\">\n<header class=\"print-head\">\n<h1 class=\"title\" dir=\"auto\">"
        ));
        match icon {
            Some(Icon::Words(w)) => {
                html.out.push_str(&format!("<span class=\"page-icon\">{}</span> ", escape(w, false)))
            }
            Some(Icon::Picture(f)) => {
                html.picture(f, "", " class=\"page-icon\"");
                html.out.push(' ');
            }
            None => {}
        }
        html.out.push_str(&escape(title, false));
        html.out.push_str("</h1>\n</header>\n");
        self.render_rows(&mut html);
        html.out.push_str("</article>\n");
        let paper = html.paper.expect("it is paper");
        self.deps.pages.extend(paper.quoted);
        self.deps.still_reading |= paper.still_reading;
        (html.out, paper.pictures.into_iter().collect())
    }

    fn render_node(&self, node: Node, html: &mut Html<'_>) {
        match node {
            Node::HeadProps(ps) => {
                html.out.push_str("<dl class=\"print-props\">");
                for (k, v) in ps {
                    html.out.push_str(&format!(
                        "<div class=\"print-prop\"><dt>{}</dt><dd dir=\"auto\">",
                        escape(&k, false)
                    ));
                    match v {
                        Value::Read(words) => html.out.push_str(&escape(&words, false)),
                        Value::Painted(text, marks, slots) => html.value(&text, &marks, &slots),
                    }
                    html.out.push_str("</dd></div>");
                }
                html.out.push_str("</dl>\n");
            }
            Node::HeadText { page, depth, words, skip } => {
                let Some(p) = self.graph.pages.get(page) else { return };
                html.out.push_str(&format!(
                    "<div class=\"row Head\" style=\"--depth:{depth}\"{}>",
                    way_of(&words, p.kind())
                ));
                let said = meaning(&words, p.kind());
                self.render_words(&words, p.kind(), &said, &skip, 0, html);
                html.out.push_str("</div>\n");
            }
            Node::Block {
                page,
                pos,
                depth,
                has_children,
                folded,
                is_embed,
                embed_begins,
                number,
                author,
                author_named,
                comment,
                skip,
                said,
                is_itself,
            } => {
                let Some(p) = self.graph.pages.get(page) else { return };
                let (block, kind, from) = (&p.row()[pos], p.kind(), html.out.len());
                let look = said.look();
                let is_heading = said.heading.is_some() || look.heading.is_some();
                let bullet = if folded {
                    "folded"
                } else if has_children {
                    "open"
                } else {
                    "leaf"
                };
                let mut cls = format!("row {bullet}");
                if number.is_some() {
                    cls.push_str(" numbered");
                }
                if is_embed {
                    cls.push_str(if embed_begins { " embed begins" } else { " embed" });
                }
                if author.is_some() {
                    cls.push_str(if author_named { " signed named" } else { " signed" });
                }
                if look.ground.is_some() {
                    cls.push_str(" ground");
                }
                if comment.is_some() {
                    cls.push_str(" print-comment");
                }
                if is_heading {
                    cls.push_str(" print-heading");
                }
                let mut style = format!("--depth:{depth}");
                if let Some(a) = &author {
                    style.push_str(&format!(";--author:{}", hue_of(a)));
                }
                if let Some(g) = &look.ground {
                    style.push_str(&format!(";--tint:{};color:{}", escape(&g.color, true), letters_on(g)));
                }
                html.out.push_str(&format!("<div class=\"{cls}\" style=\"{style}\"{}", way_of(block, kind)));
                if let Some(num) = &number {
                    html.out.push_str(&format!(" data-number=\"{}\"", escape(num, true)));
                }
                if let Some(a) = &author {
                    html.out.push_str(&format!(" data-author=\"{}\"", escape(a, true)));
                }
                let sign = self.site.filter(|_| is_itself).map(|_| sign_of(self.graph, p, pos));
                if let Some(sign) = &sign {
                    html.out.push_str(&format!(" id=\"{}\"", escape(sign, true)));
                }
                html.out.push('>');
                if let Some(sign) = &sign {
                    html.out.push_str(&format!("<a class=\"at\" href=\"#{}\"></a>", in_address(sign)));
                }
                if let Some(meta) = &comment {
                    html.out.push_str(&format!(
                        "<div class=\"comment-head\">{}</div>",
                        escape(&meta.says(&self.opts.labels.comment, &self.opts.labels.resolved), false)
                    ));
                }
                self.render_words(block, kind, &said, &skip, depth, html);
                if !said.clocks.is_empty() {
                    let text = format_worked(&said.clocks, self.clock.now, &self.opts.labels);
                    let runs = said.clocks.iter().any(|c| c.runs);
                    let wcls = if runs { "worked runs" } else { "worked" };
                    html.out.push_str(&format!(
                        "<span class=\"slot\"><span class=\"{wcls}\">{}</span></span>",
                        escape(&text, false)
                    ));
                }
                html.out.push_str("</div>\n");
                if let Some(site) = self.site.filter(|_| is_itself) {
                    site.drew(block.id, &html.out[from..]);
                }
            }
            Node::FoldBegins => html.out.push_str("<details class=\"fold\"><summary>"),
            Node::FoldLine => html.out.push_str("</summary>\n"),
            Node::FoldEnds => html.out.push_str("</details>\n"),
            Node::QueryHead(QueryHead { depth, title, half, problems, note, totals, is_row }) => {
                let kind = if is_row { "leaf" } else { "Head" };
                html.out.push_str(&format!(
                    "<div class=\"row {kind} print-query-head\" style=\"--depth:{depth}\"><header class=\"query\">"
                ));
                if !title.is_empty() {
                    html.out.push_str(&format!("<strong class=\"query-name\">{}</strong>", escape(&title, false)));
                }
                if let Some(h) = half {
                    html.out.push_str(&format!(" <strong>{}</strong>", escape(&h, false)));
                }
                for p in problems {
                    html.out.push_str(&format!("<p class=\"problem\">{}</p>", escape(&p, false)));
                }
                if let Some(n) = note {
                    html.out.push_str(&format!("<p class=\"none\">{}</p>", escape(&n, false)));
                }
                if !totals.is_empty() {
                    html.out.push_str("<p class=\"totals\">");
                    for t in totals {
                        html.out.push_str(&format!("<span>{}</span>", escape(&t, false)));
                    }
                    html.out.push_str("</p>");
                }
                html.out.push_str("</header></div>\n");
            }
            Node::QueryTable { depth, columns, cells, ticked, groups, totals } => {
                html.out.push_str(&format!(
                    "<div class=\"row Head\" style=\"--depth:{depth}\"><div class=\"answer-table\"><table><thead><tr>"
                ));
                for col in &columns {
                    html.out.push_str(&format!("<th>{}</th>", escape(&self.opts.labels.field(col), false)));
                }
                html.out.push_str("</tr></thead><tbody>");
                let mut group_iter = groups.iter();
                let mut left = 0usize;
                let has_groups = !groups.is_empty();
                for (ri, row) in cells.iter().enumerate() {
                    if has_groups {
                        while left == 0 {
                            let Some(g) = group_iter.next() else { break };
                            if g.shown == 0 {
                                continue;
                            }
                            html.out
                                .push_str(&format!("<tr><th scope=\"rowgroup\" colspan=\"{}\">", columns.len().max(1)));
                            render_cell(&g.of, html);
                            html.out.push_str(&format!(" <span class=\"none\">{}</span>", g.results));
                            push_totals(&of_group(g, &self.opts.labels), html);
                            html.out.push_str("</th></tr>");
                            left = g.shown;
                        }
                        left = left.saturating_sub(1);
                    }
                    html.out.push_str("<tr>");
                    for (ci, cell) in row.iter().enumerate() {
                        html.out.push_str("<td dir=\"auto\">");
                        if ci == 0
                            && columns.first() == Some(&Field::Title)
                            && let Some(done) = ticked.get(ri).copied().flatten()
                        {
                            html.out.push_str(&format!("<span class=\"tick\">{}</span>", if done { "☑" } else { "☐" }));
                        }
                        render_cell(cell, html);
                        html.out.push_str("</td>");
                    }
                    html.out.push_str("</tr>");
                }
                html.out.push_str("</tbody>");
                if !totals.is_empty() {
                    html.out.push_str(&format!(
                        "<tfoot><tr><td colspan=\"{}\">{}</td></tr></tfoot>",
                        columns.len().max(1),
                        escape(&totals.join(" · "), false)
                    ));
                }
                html.out.push_str("</table></div></div>\n");
            }
            Node::QueryGroup { depth, cell, results, totals } => {
                html.out.push_str(&format!(
                        "<div class=\"row Head print-heading\" style=\"--depth:{depth}\"><div class=\"group of-answer\"><strong>"
                    ));
                if cell.is_empty() {
                    html.out.push('–');
                } else {
                    render_cell(&cell, html);
                }
                html.out.push_str(&format!("</strong><span class=\"none\">{results}</span>"));
                push_totals(&totals, html);
                html.out.push_str("</div></div>\n");
            }
            Node::QueryPageHead { depth, name } => {
                html.out.push_str(&format!(
                    "<div class=\"row Head print-heading\" style=\"--depth:{depth}\"><div class=\"group\">"
                ));
                html.page(&name);
                html.out.push_str("</div></div>\n");
            }
            Node::QueryWay { depth, page, crumbs } => {
                html.out.push_str(&format!("<div class=\"row Head\" style=\"--depth:{depth}\"><div class=\"way\">"));
                if let Some(p) = page {
                    html.page(&p);
                }
                for c in crumbs {
                    html.out.push_str("<span> › ");
                    render_cell(&c, html);
                    html.out.push_str("</span>");
                }
                html.out.push_str("</div></div>\n");
            }
            Node::QueryPages { depth, names: ns } => {
                html.out.push_str(&format!("<div class=\"row Head\" style=\"--depth:{depth}\"><ul class=\"pages\">"));
                for n in ns {
                    html.entry(&n);
                }
                html.out.push_str("</ul></div>\n");
            }
            Node::Tree { depth, under, pages } => {
                html.out.push_str(&format!(
                        "<div class=\"row Head\" style=\"--depth:{depth}\"><div class=\"names-under\"><span class=\"page\" dir=\"auto\">{}</span><ul class=\"tree\">",
                        escape(&under, false)
                    ));
                for p in pages {
                    html.entry(&p);
                }
                html.out.push_str("</ul></div></div>\n");
            }
            Node::Note { depth, text } => {
                html.out.push_str(&format!(
                    "<div class=\"row Head\" style=\"--depth:{depth}\"><span class=\"none\">{}</span></div>\n",
                    escape(&text, false)
                ));
            }
        }
    }

    fn render_words(
        &self,
        block: &Block,
        kind: page::Kind,
        said: &Meaning,
        skip: &[Range<usize>],
        depth: u16,
        html: &mut Html<'_>,
    ) {
        let (mut marks, slots) = (paint_with(block, kind, &self.graph.settings.macros), slots(block, kind));
        if self.site.is_some() {
            marks.extend(links_in_values(block, kind, &self.graph.settings.properties));
        }
        let own = if self.site.is_some() { written_html(block, kind) } else { vec![] };
        let words = Words { text: block.text(), marks: &marks, slots: &slots, skip, own: &own };
        html.is_mixed = has_from_right(block.text());
        html.block(words, said, &said.look(), Some(depth));
        html.is_mixed = false;
    }
}

impl PrintLabels {
    fn field(&self, field: &Field) -> String {
        match field {
            Field::Property(name) => name.as_page().to_owned(),
            Field::Formula(_) => field.name().trim_start_matches("formula:").to_owned(),
            own => self.fields.get(&format!("{own:?}")).cloned().unwrap_or_else(|| own.name()),
        }
    }
}

/// The way a row is read, as on the screen; none: as the outline goes.
fn way_of(block: &Block, kind: page::Kind) -> &'static str {
    match direction(block, kind) {
        Some(Direction::LeftToRight) => " dir=\"ltr\"",
        Some(Direction::RightToLeft) => " dir=\"rtl\"",
        None => "",
    }
}

fn collect_path_marks(marks: &[Mark], out: &mut HashSet<String>) {
    for m in marks {
        match &m.kind {
            MarkKind::Path(name) if name.contains('/') => {
                out.insert(name.clone());
            }
            MarkKind::Becomes { marks, .. } => collect_path_marks(marks, out),
            _ => {}
        }
    }
}

fn render_cell(cell: &Cell, html: &mut Html<'_>) {
    for piece in cell {
        match &piece.page {
            Some(page) => {
                html.page_as(page, &piece.words);
            }
            None if piece.covered => html.covered(&piece.words),
            None => html.out.push_str(&escape(&piece.words, false)),
        }
    }
}

fn hue_of(name: &str) -> u32 {
    name.chars().fold(0u32, |sum, ch| (sum * 31 + ch as u32) % 360)
}

/// What a block does not show in its own row: what is hidden, and what it brings in.
fn beside(block: &Block, said: &Meaning, inner: &Brought) -> Vec<Range<usize>> {
    let mut skip = said.hidden(block.text());
    skip.extend(inner.parts.iter().map(|(part, _)| strip_span(block.text(), part.clone())));
    merge_ranges(skip)
}

/// Its results stand beside them already.
fn of_group(group: &Group, labels: &PrintLabels) -> Vec<String> {
    group.totals.iter().filter(|total| total.of != TotalOf::Count).map(|total| labels.answer.total(total)).collect()
}

fn push_totals(totals: &[String], html: &mut Html<'_>) {
    if !totals.is_empty() {
        let said: String = totals.iter().map(|total| format!("<span>{}</span>", escape(total, false))).collect();
        html.out.push_str(&format!(" <span class=\"totals\">{said}</span>"));
    }
}

fn strip_span(text: &str, r: Range<usize>) -> Range<usize> {
    let line_start = text[..r.start].rfind('\n').map_or(0, |n| n + 1);
    let line_end = text[r.end..].find('\n').map_or(text.len(), |n| r.end + n);
    if text[line_start..r.start].trim().is_empty() && text[r.end..line_end].trim().is_empty() {
        // with one of its line ends
        if line_end < text.len() { line_start..line_end + 1 } else { line_start.saturating_sub(1)..line_end }
    } else {
        r
    }
}

fn merge_ranges(mut ranges: Vec<Range<usize>>) -> Vec<Range<usize>> {
    ranges.sort_by_key(|r| r.start);
    let mut out: Vec<Range<usize>> = Vec::new();
    for r in ranges {
        if r.start >= r.end {
            continue;
        }
        match out.last_mut() {
            Some(last) if last.end >= r.start => last.end = last.end.max(r.end),
            _ => out.push(r),
        }
    }
    out
}

fn format_worked(clocks: &[page::Clock], now: page::Moment, labels: &PrintLabels) -> String {
    let secs: i64 = clocks.iter().map(|c| c.seconds(now)).sum();
    let (h, m) = (secs / 3600, (secs / 60) % 60);
    let mut parts = Vec::new();
    if h > 0 {
        parts.push(labels.hours.replace("{n}", &h.to_string()));
    }
    if m > 0 || h == 0 {
        parts.push(labels.minutes.replace("{n}", &m.to_string()));
    }
    parts.join(" ")
}
