//! Take a piece along (chapter 15, row 87): blocks, a page, linked references or a query's answer as clean text, Markdown,
//! Org, OPML or HTML, walking only the piece itself and reusing `page` for all syntax and format conversion.
use crate::answer::{Answer, AskedQuery, Cell};
use crate::asked::At;
use crate::brought::{AnswerLabels, Inner, Remark, brought, halves};
use crate::html::{Html, Words, escape, inner_without_signs, picture_label};
use crate::lists::Lists;
use crate::names;
use crate::query::{Clock, InAnswer, in_outline};
use page::{
    BlockLook, Filters, GivenId, Kind, Mark, MarkKind, OutlineForm, Property, PropertyName, Slot, SlotKind, Snapshot,
    Source, View, begins_with_lines, block_of, copy_in_kind, lines_of_page, link_to, meaning, outlined, paint_with,
    slots, table_of, whole_lines, words_of_head, words_quoted,
};
use queries::NotRun;
use rules::{Block, BlockId, Page, PageId, Stamp, Stand};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::ops::Range;
use std::sync::Arc;
use ts_rs::TS;

const MAX_BYTES: usize = 2 * 1024 * 1024;
const MAX_STEPS: usize = 50_000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Take {
    pub from: TakeFrom,
    pub format: TakeFormat,
    pub indent: TakeIndent,
    pub blank_lines: bool,
    pub max_depth: Option<u16>,
    pub drop_brackets: bool,
    pub drop_emphasis: bool,
    pub drop_tags: bool,
    pub drop_properties: bool,
    pub comments: bool,
    pub labels: TakeLabels,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum TakeFrom {
    Page {
        #[ts(as = "page::PageName")]
        name: String,
        page: Option<PageId>,
    },
    Blocks(Vec<(PageId, Vec<BlockId>)>),
    Query(Box<AskedQuery>),
    LinksTo {
        #[ts(as = "page::PageName")]
        page: String,
        words: String,
        filters: Option<Filters>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum TakeFormat {
    Text,
    Markdown,
    Org,
    Opml,
    Html,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum TakeIndent {
    Tab,
    Two,
    Four,
    None,
}

impl TakeIndent {
    fn unit(self) -> &'static str {
        match self {
            Self::Tab => "\t",
            Self::Two => "  ",
            Self::Four => "    ",
            Self::None => "",
        }
    }
}

/// Localized labels from `words/en/take.txt`, so no English sentence lives in Rust.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TakeLabels {
    pub comment: String,
    pub cut_short: String,
    pub missing: String,
    pub cycle: String,
    pub large_block: String,
    pub not_read: String,
    pub resolved: String,
    pub answer: AnswerLabels,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Taken {
    pub title: String,
    pub state: TakeState,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum TakeState {
    Absent,
    Empty,
    /// `plain`: of HTML, the same as clean text, for programs that take no HTML from the clipboard.
    Ready {
        text: String,
        plain: Option<String>,
        notes: Vec<TakeNote>,
    },
}

/// What the user is told of the piece. Of what is missing the piece itself says it too.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum TakeNote {
    CutSize,
    Cycle,
    MissingRef,
    LargeBlock,
    CutQueries,
    /// A query or links were asked for while the file of some page can't be read.
    NotRead,
    QueryNotRun(NotRun),
    /// So many rows were folded, and what stands under them went along.
    Folded(usize),
    /// Only their names went along.
    Pictures,
}

/// Shared URL scheme check (used for HTML links here and for opening addresses in `doors`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddressKind {
    WebOrMail,
    Other,
    Refused,
}

pub fn address_kind(address: &str) -> AddressKind {
    let Some((scheme, rest)) = address.split_once(':') else { return AddressKind::Refused };
    let is = |names: &[&str]| names.iter().any(|name| scheme.eq_ignore_ascii_case(name));
    let is_scheme = scheme.len() > 1
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c));
    if !is_scheme || rest.is_empty() || is(&["javascript", "vbscript", "data", "blob", "about", "tine-file"]) {
        return AddressKind::Refused;
    }
    let is_plain = !address.chars().any(|c| c.is_control() || c.is_whitespace());
    if is_plain && is(&["http", "https", "mailto"]) { AddressKind::WebOrMail } else { AddressKind::Other }
}

#[derive(Default)]
pub(crate) struct TakeDeps {
    pub(crate) pages: HashSet<PageId>,
    pub(crate) uses_links: bool,
    pub(crate) uses_query: bool,
    pub(crate) still_reading: bool,
}

pub(crate) enum TakeMatches<'a> {
    Query(Result<Box<Answer>, &'a NotRun>),
    Links(Vec<(&'a Arc<Page>, &'a At)>),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Active {
    Page(PageId),
    Block(PageId, BlockId),
}

enum Item {
    HeadProps(Vec<Property>),
    Block {
        depth: u16,
        text: String,
        kind: Kind,
        look: BlockLook,
        comment: Option<Remark>,
    },
    Heading {
        depth: u16,
        name: String,
        is_page: bool,
    },
    /// The first row says what stands in the others.
    Table {
        depth: u16,
        rows: Vec<Vec<String>>,
        totals: String,
    },
    Note {
        depth: u16,
        text: String,
    },
}

enum Task {
    Page {
        id: PageId,
        depth: u16,
        is_whole: bool,
    },
    Subtree {
        page: PageId,
        pos: usize,
        depth: u16,
        in_comment: bool,
    },
    Item(Item),
    Leave(Active),
    /// From here on, or no longer, it is what an embed or an answer brings in.
    BringsIn(bool),
}

pub(crate) fn take(
    opts: &Take,
    graph: &Snapshot,
    clock: Clock,
    lists: &Lists,
    matches: Option<TakeMatches<'_>>,
) -> (Taken, TakeDeps) {
    let deps = TakeDeps { still_reading: graph.reading, ..Default::default() };
    let mut b = Builder {
        opts,
        graph,
        clock,
        lists,
        deps,
        items: vec![],
        notes: vec![],
        active: vec![],
        folded: 0,
        steps: 0,
        est_bytes: 0,
        brought: 0,
        cut: false,
    };
    let (title, absent) = b.collect(matches);
    if absent && !b.deps.still_reading {
        return (Taken { title, state: TakeState::Absent }, b.deps);
    }
    b.says_what_is_missing();
    let text = render(&title, &b.items, opts);
    if b.items.is_empty() || text.trim().is_empty() {
        return (Taken { title, state: TakeState::Empty }, b.deps);
    }
    let as_text = Take { format: TakeFormat::Text, ..opts.clone() };
    let plain = (opts.format == TakeFormat::Html).then(|| render(&title, &b.items, &as_text));
    (Taken { title, state: TakeState::Ready { text, plain, notes: b.notes } }, b.deps)
}

struct Builder<'a> {
    opts: &'a Take,
    graph: &'a Snapshot,
    clock: Clock,
    lists: &'a Lists,
    deps: TakeDeps,
    items: Vec<Item>,
    notes: Vec<TakeNote>,
    active: Vec<Active>,
    folded: usize,
    steps: usize,
    est_bytes: usize,
    /// So many embeds and answers stand around what is taken now.
    brought: usize,
    cut: bool,
}

impl<'a> Builder<'a> {
    fn touch(&mut self, page: PageId) {
        self.deps.pages.insert(page);
    }
    fn note(&mut self, note: TakeNote) {
        if !self.notes.contains(&note) {
            self.notes.push(note);
        }
    }
    /// Only for what embeds, answers and references bring in, as they can multiply: what he chose himself goes along whole.
    fn hit_budget(&mut self, bytes: usize) -> bool {
        self.steps += 1;
        self.est_bytes = self.est_bytes.saturating_add(bytes);
        let over = self.steps > MAX_STEPS || self.est_bytes > MAX_BYTES;
        if over {
            self.cut = true;
            self.note(TakeNote::CutSize);
        }
        over
    }
    /// The language in which a block goes along; plain text, OPML and HTML are made of its own.
    fn target_kind(&self, source: Kind) -> Kind {
        match self.opts.format {
            TakeFormat::Markdown => Kind::Markdown,
            TakeFormat::Org => Kind::Org,
            _ => source,
        }
    }

    /// At the end of the piece a line for all that is not in it, and for the window what else is to be known.
    fn says_what_is_missing(&mut self) {
        let rests = self.deps.uses_query || self.deps.uses_links || self.notes.contains(&TakeNote::MissingRef);
        if rests && !self.graph.not_read.is_empty() {
            self.note(TakeNote::NotRead);
        }
        let labels = &self.opts.labels;
        for note in &self.notes {
            let text = match note {
                TakeNote::CutSize => &labels.cut_short,
                TakeNote::LargeBlock => &labels.large_block,
                TakeNote::CutQueries => &labels.answer.too_many,
                TakeNote::NotRead => &labels.not_read,
                // these stand where it is, or nothing is missing
                TakeNote::Cycle
                | TakeNote::MissingRef
                | TakeNote::QueryNotRun(_)
                | TakeNote::Folded(_)
                | TakeNote::Pictures => continue,
            };
            self.items.push(Item::Note { depth: 0, text: text.clone() });
        }
        if self.folded > 0 {
            self.note(TakeNote::Folded(self.folded));
        }
    }

    fn is_too_deep(&self, depth: u16) -> bool {
        self.opts.max_depth.is_some_and(|max| depth >= max)
    }

    fn collect(&mut self, matches: Option<TakeMatches<'_>>) -> (String, bool) {
        let mut stack = Vec::new();
        let title = match &self.opts.from {
            TakeFrom::Page { name, page } => {
                // one that is gone is not another that has its name now
                let resolved = match (*page, self.graph.directory.page_named(name)) {
                    (Some(id), _) => Some(id),
                    (None, page::Answer::Is(id)) => id,
                    (None, page::Answer::NotYet) => {
                        self.deps.still_reading = true;
                        return (name.clone(), false);
                    }
                };
                let Some(id) = resolved.filter(|id| self.graph.pages.get(*id).is_some()) else {
                    return (name.clone(), true);
                };
                let title = self.graph.directory.name_of(id).unwrap_or(name).to_owned();
                self.touch(id);
                if self.opts.max_depth != Some(0) {
                    stack.push(Task::Page { id, depth: 0, is_whole: true });
                }
                title
            }
            TakeFrom::Blocks(groups) => {
                let (mut found, mut any) = (BTreeMap::<PageId, Vec<usize>>::new(), false);
                for (pid, bids) in groups {
                    let (stands, asked) = self.graph.pages.find_all_by(*pid, bids);
                    asked.into_iter().for_each(|p| self.touch(p));
                    for stand in stands {
                        if let Stand::At { page, position, .. } = stand
                            && self.graph.pages.get(page).is_some_and(|p| p.row()[position].is_here())
                        {
                            any = true;
                            found.entry(page).or_default().push(position);
                        }
                    }
                }
                if !any {
                    return (String::new(), true);
                }
                let (mut title, mut roots) = (String::new(), Vec::new());
                for (pid, mut positions) in found {
                    let Some(p) = self.graph.pages.get(pid) else { continue };
                    positions.sort_unstable();
                    positions.dedup();
                    let mut end = 0;
                    for pos in positions {
                        if pos < end {
                            continue;
                        }
                        if title.is_empty() {
                            title = page::beginning(&p.row()[pos], p.kind());
                        }
                        roots.push((pid, pos));
                        end = p.end_of(pos);
                    }
                }
                if self.opts.max_depth != Some(0) {
                    roots
                        .into_iter()
                        .rev()
                        .for_each(|(page, pos)| stack.push(Task::Subtree { page, pos, depth: 0, in_comment: false }));
                }
                title
            }
            TakeFrom::Query(asked) => {
                self.deps.uses_query = true;
                match matches {
                    Some(TakeMatches::Query(Ok(answer))) if !self.is_too_deep(0) => {
                        self.push_answer(&answer, 0, &mut stack)
                    }
                    Some(TakeMatches::Query(Err(refused))) => self.push_query_error(refused, 0, &mut stack),
                    _ => {}
                }
                asked.here.clone().unwrap_or_default()
            }
            TakeFrom::LinksTo { page, .. } => {
                self.deps.uses_links = true;
                if let Some(TakeMatches::Links(rows)) = matches
                    && self.opts.max_depth != Some(0)
                {
                    let mut by_page: Vec<(PageId, Vec<&At>)> = Vec::new();
                    for (p, at) in rows {
                        self.touch(p.id);
                        match by_page.last_mut() {
                            Some((id, l)) if *id == p.id => l.push(at),
                            _ => by_page.push((p.id, vec![at])),
                        }
                    }
                    for (pid, ats) in by_page.into_iter().rev() {
                        let name = self.graph.directory.name_of(pid).unwrap_or_default().to_owned();
                        let ids: HashSet<BlockId> = ats.iter().map(|a| a.block).collect();
                        for a in ats.into_iter().filter(|a| !a.above.iter().any(|u| ids.contains(u))).rev() {
                            stack.push(Task::Subtree { page: pid, pos: a.position, depth: 1, in_comment: false });
                        }
                        stack.push(Task::Item(Item::Heading { depth: 0, name, is_page: true }));
                    }
                }
                page.clone()
            }
        };
        while let Some(task) = stack.pop() {
            if self.cut {
                break;
            }
            match task {
                Task::Leave(key) => {
                    if let Some(i) = self.active.iter().rposition(|k| *k == key) {
                        self.active.remove(i);
                    }
                }
                Task::Item(item) => {
                    if self.brought == 0 || !self.hit_budget(item_len(&item)) {
                        self.items.push(item);
                    }
                }
                Task::BringsIn(true) => self.brought += 1,
                Task::BringsIn(false) => self.brought -= 1,
                Task::Page { id, depth, is_whole } => self.expand_page(id, depth, is_whole, &mut stack),
                Task::Subtree { page, pos, depth, in_comment } => {
                    self.expand_subtree(page, pos, depth, in_comment, &mut stack)
                }
            }
        }
        (title, false)
    }

    fn expand_page(&mut self, id: PageId, depth: u16, is_whole: bool, stack: &mut Vec<Task>) {
        let key = Active::Page(id);
        if self.active.contains(&key) {
            self.note(TakeNote::Cycle);
            return stack.push(Task::Item(Item::Note { depth, text: self.opts.labels.cycle.clone() }));
        }
        let Some(page) = self.graph.pages.get(id) else {
            if !self.deps.still_reading {
                self.note(TakeNote::MissingRef);
                stack.push(Task::Item(Item::Note { depth, text: self.opts.labels.missing.clone() }));
            }
            return;
        };
        self.touch(id);
        self.active.push(key);
        stack.push(Task::Leave(key));
        let (mut roots, mut pos) = (Vec::new(), 1);
        while pos < page.row().len() {
            let is_here = page.row()[pos].is_here();
            roots.extend(is_here.then_some(pos));
            pos = if is_here { page.end_of(pos) } else { pos + 1 };
        }
        roots.into_iter().rev().for_each(|pos| stack.push(Task::Subtree { page: id, pos, depth, in_comment: false }));
        let kind = page.kind();
        self.push_block(&words_of_head(page), kind, None, id, depth, stack);
        if is_whole {
            let mut said = lines_of_page(page);
            said.retain(|p| !self.is_dropped(p));
            if !said.is_empty() {
                stack.push(Task::Item(Item::HeadProps(said)));
            }
        }
    }

    fn is_dropped(&self, p: &Property) -> bool {
        self.graph.settings.quiet.holds(&p.name)
            || self.opts.drop_properties
            || (self.opts.drop_tags && p.name == PropertyName::TAGS)
    }

    fn expand_subtree(&mut self, pid: PageId, pos: usize, depth: u16, in_comment: bool, stack: &mut Vec<Task>) {
        if self.is_too_deep(depth) {
            return;
        }
        let Some(page) = self.graph.pages.get(pid) else { return };
        let block = &*block_of(page, pos);
        if !block.is_here() {
            return;
        }
        self.touch(pid);
        let (kind, said) = (page.kind(), meaning(block, page.kind()));
        let is_comment = Remark::is_one(&said);
        if is_comment && !self.opts.comments {
            return;
        }
        let comment = Remark::of(&said, in_comment);
        let key = Active::Block(pid, block.id);
        if self.active.contains(&key) {
            self.note(TakeNote::Cycle);
            return stack.push(Task::Item(Item::Note { depth, text: self.opts.labels.cycle.clone() }));
        }
        self.active.push(key);
        stack.push(Task::Leave(key));
        let (end, child_depth) = (page.end_of(pos), depth.saturating_add(1));
        if !self.is_too_deep(child_depth) {
            let (mut kids, mut c) = (Vec::new(), pos + 1);
            while c < end {
                if !page.row()[c].is_here() {
                    c += 1;
                    continue;
                }
                kids.push(c);
                c = page.end_of(c);
            }
            self.folded += usize::from(said.folded() && !kids.is_empty());
            kids.into_iter().rev().for_each(|c| {
                stack.push(Task::Subtree {
                    page: pid,
                    pos: c,
                    depth: child_depth,
                    in_comment: in_comment || is_comment,
                })
            });
        }
        self.push_block(block, kind, comment, pid, depth, stack);
    }

    /// What this block alone says, if it says anything, and below it what it brings in.
    fn push_block(
        &mut self,
        block: &Block,
        kind: Kind,
        comment: Option<Remark>,
        pid: PageId,
        depth: u16,
        stack: &mut Vec<Task>,
    ) {
        let child_depth = depth.saturating_add(1);
        let inner = brought(block, kind);
        let strip = inner.parts.iter().map(|(part, _)| part.clone()).collect();
        let left = Block::new(block.id, block.depth, without(block.text(), strip), block.id.0);
        if inner.has_more {
            self.note(TakeNote::CutQueries); // `page` gives no more of one block
        }
        let remaining = self.said_in(&left, kind, self.target_kind(kind));
        // a comment that is nothing but an embed has to say that it is one
        let has_row = !remaining.trim().is_empty() || comment.is_some();
        let inner_depth = if has_row { child_depth } else { depth };
        if !self.is_too_deep(inner_depth) {
            for (_, what) in inner.parts.into_iter().rev() {
                match what {
                    Inner::Tree(under) => {
                        self.deps.uses_links = true;
                        for p in names::all_pages(self.graph, self.lists, Some(&under)).into_iter().rev() {
                            stack.push(Task::Item(Item::Heading { depth: inner_depth, name: p.name, is_page: true }));
                        }
                    }
                    Inner::Query(query) => {
                        self.deps.uses_query = true;
                        stack.push(Task::BringsIn(false));
                        let halves =
                            halves(&query, (pid, block.id), self.graph, self.lists, self.clock, self.opts.comments);
                        for (_, answer) in halves.into_iter().rev() {
                            match answer {
                                Ok(answer) => self.push_answer(&answer, inner_depth, stack),
                                Err(refused) => self.push_query_error(&refused, inner_depth, stack),
                            }
                        }
                        stack.push(Task::BringsIn(true));
                    }
                    Inner::Embed(source) => {
                        stack.push(Task::BringsIn(false));
                        self.push_embed(source, inner_depth, stack);
                        stack.push(Task::BringsIn(true));
                    }
                }
            }
        }
        if has_row {
            stack.push(Task::Item(Item::Block {
                depth,
                text: remaining,
                kind: self.target_kind(kind),
                look: meaning(block, kind).look(),
                comment,
            }));
        }
    }

    fn push_embed(&mut self, source: Source, depth: u16, stack: &mut Vec<Task>) {
        // embeds that double may have no words to be counted
        if self.hit_budget(0) {
            return;
        }
        let missing = |b: &mut Self, stack: &mut Vec<Task>| {
            b.note(TakeNote::MissingRef);
            stack.push(Task::Item(Item::Note { depth, text: b.opts.labels.missing.clone() }));
        };
        match source {
            Source::Page(name) => match self.graph.directory.page_named(&name) {
                page::Answer::Is(Some(id)) => stack.push(Task::Page { id, depth, is_whole: false }),
                page::Answer::NotYet => self.deps.still_reading = true,
                page::Answer::Is(None) => missing(self, stack),
            },
            Source::Block(id) => match self.graph.directory.who_has(&id, &self.graph.pages) {
                page::Answer::Is(Some((page, bid))) => {
                    if let Some(pos) = self.graph.pages.get(page).and_then(|p| p.position(bid)) {
                        stack.push(Task::Subtree { page, pos, depth, in_comment: false });
                    }
                }
                page::Answer::NotYet => self.deps.still_reading = true,
                page::Answer::Is(None) => missing(self, stack),
            },
        }
    }

    fn push_query_error(&mut self, refused: &NotRun, depth: u16, stack: &mut Vec<Task>) {
        self.note(TakeNote::QueryNotRun(refused.clone()));
        // there is no head of a query here under which the reason would speak for itself
        let (what, why) = (&self.opts.labels.answer.not_run, self.opts.labels.answer.why_not(refused));
        let text = if why.starts_with(what) { why } else { format!("{what}: {why}") };
        stack.push(Task::Item(Item::Note { depth, text }));
    }

    /// Its words; with links to pages where that language has any.
    fn cell(&self, cell: &Cell) -> String {
        let has_links = matches!(self.opts.format, TakeFormat::Markdown | TakeFormat::Org) && !self.opts.drop_brackets;
        let said = cell.iter().map(|piece| match &piece.page {
            Some(page) if has_links => link_to(page),
            _ => piece.words.clone(),
        });
        said.collect()
    }

    fn push_answer(&mut self, answer: &Answer, depth: u16, stack: &mut Vec<Task>) {
        let labels = &self.opts.labels.answer;
        let said: Vec<_> = labels.left_out(answer).into_iter().chain(labels.sampled(answer)).collect();
        self.push_rows(answer, depth, stack);
        stack.extend(said.into_iter().rev().map(|text| Task::Item(Item::Note { depth, text })));
    }

    fn push_rows(&mut self, answer: &Answer, depth: u16, stack: &mut Vec<Task>) {
        let Some(arranged) = &answer.arranged else { return };
        if arranged.view == View::Table {
            let mut rows = vec![arranged.columns.iter().map(|field| field.name()).collect()];
            rows.extend(arranged.cells.iter().map(|row| row.iter().map(|cell| self.cell(cell)).collect()));
            let totals: Vec<_> = arranged.totals.iter().map(|total| self.opts.labels.answer.total(total)).collect();
            if !arranged.columns.is_empty() && (rows.len() > 1 || !totals.is_empty()) {
                stack.push(Task::Item(Item::Table { depth, rows, totals: totals.join(" · ") }));
            }
            return;
        }
        let mut lines = Vec::new();
        for (under, line) in in_outline(answer, self.graph) {
            let depth = depth.saturating_add(under);
            match line {
                InAnswer::Group(of) => {
                    let name = Some(self.cell(of)).filter(|words| !words.is_empty()).unwrap_or("–".into());
                    lines.push(Task::Item(Item::Heading { depth, name, is_page: false }));
                }
                InAnswer::Page(name) => {
                    lines.push(Task::Item(Item::Heading { depth, name: name.to_owned(), is_page: true }));
                }
                InAnswer::Block(page, pos) => {
                    lines.push(Task::Subtree { page: page.id, pos, depth, in_comment: false });
                }
            }
        }
        stack.extend(lines.into_iter().rev());
    }

    /// The block as it goes along, in the language `to`: first what is hidden goes, then it is turned, and only then macros and
    /// references are put in, each already in that language.
    fn said_in(&mut self, block: &Block, kind: Kind, to: Kind) -> String {
        let made = |text: String| Block::new(block.id, block.depth, text, block.id.0);
        // the size of a heading is a property in Org, and signs in Markdown
        let is_size = |p: &Property| kind == Kind::Org && to == Kind::Markdown && p.name == PropertyName::HEADING;
        let hidden = meaning(block, kind).hidden_with(block.text(), |p| !is_size(p) && self.is_dropped(p));
        let seen = made(without(block.text(), hidden));
        let marks = paint_with(&seen, kind, &self.graph.settings.macros);
        if marks.iter().any(|m| m.kind == MarkKind::Plain) {
            self.note(TakeNote::LargeBlock);
            return seen.text().trim_matches('\n').to_owned();
        }
        let holds = |all: &[Range<usize>], m: &Mark| all.iter().any(|a| a.start <= m.from && m.to <= a.end);
        let is_whole = |m: &&Mark| matches!(m.kind, MarkKind::CodeBlock | MarkKind::Quote | MarkKind::Box(_));
        let wholes: Vec<_> = marks.iter().filter(is_whole).map(|m| m.from..m.to).collect();
        let is_comment = |m: &&Mark| m.kind == MarkKind::Fence && !holds(&wholes, m);
        let mut unseen = whole_lines(seen.text(), marks.iter().filter(is_comment).map(|m| m.from..m.to).collect());
        // signs that belong to nothing: `@@html: ... @@`
        let has_sign = |o: &Mark, m: &Mark| {
            let is_beside = o.kind == MarkKind::Footnote && (o.from == m.to || o.to == m.from);
            o.kind != MarkKind::Sign && (is_beside || o.from <= m.from && m.to <= o.to)
        };
        let is_alone =
            |m: &&Mark| m.kind == MarkKind::Sign && m.to - m.from > 1 && !marks.iter().any(|o| has_sign(o, m));
        unseen.extend(marks.iter().filter(is_alone).map(|m| m.from..m.to));
        let mut turned = without(seen.text(), unseen);
        if kind != to {
            turned = copy_in_kind(&made(turned), kind, to);
            let quiet = &self.graph.settings.quiet;
            let hidden = meaning(&made(turned.clone()), to).hidden_with(&turned, |p| quiet.holds(&p.name));
            turned = without(&turned, hidden);
        }
        let turned = made(turned);
        let mut text = self.with_words_put_in(&turned, to);
        let Take { drop_brackets: brackets, drop_emphasis: emphasis, drop_tags: tags, .. } = *self.opts;
        if matches!(self.opts.format, TakeFormat::Markdown | TakeFormat::Org) && (brackets || emphasis || tags) {
            text = clean_marks(&text, to, CleanMode::Keep { brackets, emphasis, tags });
        }
        text.trim_matches('\n').to_owned()
    }

    /// What macros, references and covered words say stands in their place.
    fn with_words_put_in(&mut self, block: &Block, kind: Kind) -> String {
        let (text, block_slots) = (block.text(), slots(block, kind));
        let marks = paint_with(block, kind, &self.graph.settings.macros);
        let code = protected_ranges(&meaning(block, kind), &marks, &[], false);
        let in_code = |r: &Range<usize>| code.iter().any(|c| c.start <= r.start && r.end <= c.end);
        let mut edits: Vec<(Range<usize>, String)> = Vec::new();
        let mut tags = Vec::new();
        for m in &marks {
            let r = m.from..m.to;
            if in_code(&r) {
                continue;
            }
            match &m.kind {
                MarkKind::Becomes { text, .. } if kind == Kind::Org => {
                    let said = Block::new(block.id, 0, text.clone(), block.id.0);
                    edits.push((r, copy_in_kind(&said, Kind::Markdown, Kind::Org)));
                }
                MarkKind::Becomes { text, .. } => edits.push((r, text.clone())),
                MarkKind::BlockLink(_) if block_slots.iter().any(|s| s.from == m.from && s.to == m.to) => {}
                MarkKind::BlockLink(_) | MarkKind::Cloze => {
                    edits.push((r.clone(), inner_without_signs(text, &r, &marks)));
                }
                MarkKind::Tag(_) if self.opts.drop_tags => tags.push(r),
                _ => {}
            }
        }
        edits.extend(without_tags(text, tags));
        for slot in block_slots.iter().filter(|s| !in_code(&(s.from..s.to))) {
            match &slot.what {
                SlotKind::Reference(id) => edits.push((slot.from..slot.to, self.resolve_ref(id, kind))),
                SlotKind::Picture { .. } => self.note(TakeNote::Pictures),
                _ => {}
            }
        }
        apply_edits(text, edits)
    }

    fn resolve_ref(&mut self, id: &GivenId, to: Kind) -> String {
        match self.graph.directory.who_has(id, &self.graph.pages) {
            page::Answer::NotYet => {
                self.deps.still_reading = true;
                self.opts.labels.missing.clone()
            }
            page::Answer::Is(None) => {
                self.note(TakeNote::MissingRef);
                self.opts.labels.missing.clone()
            }
            page::Answer::Is(Some((pid, bid))) => {
                let key = Active::Block(pid, bid);
                if self.active.contains(&key) {
                    self.note(TakeNote::Cycle);
                    return self.opts.labels.cycle.clone();
                }
                let Some(page) = self.graph.pages.get(pid) else {
                    self.note(TakeNote::MissingRef);
                    return self.opts.labels.missing.clone();
                };
                self.touch(pid);
                let Some(row) = page.block(bid) else {
                    self.note(TakeNote::MissingRef);
                    return self.opts.labels.missing.clone();
                };
                let kind = page.kind();
                let line = words_quoted(row, kind, &self.graph.settings.macros);
                let words = row.text()[line.clone()].trim().to_owned();
                if self.hit_budget(words.len() + 64) {
                    return self.opts.labels.cut_short.clone();
                }
                if meaning(row, kind).is_in_code(line.start) {
                    return words;
                }
                self.active.push(key);
                let said = self.said_in(&Block::new(row.id, 0, words, row.id.0), kind, to);
                self.active.pop();
                said
            }
        }
    }
}

fn protected_ranges(
    said: &page::Meaning,
    marks: &[Mark],
    block_slots: &[Slot],
    inline_code: bool,
) -> Vec<Range<usize>> {
    said.code
        .iter()
        .map(|c| c.lines.clone())
        .chain(
            marks
                .iter()
                .filter(|m| m.kind == MarkKind::CodeBlock || (inline_code && m.kind == MarkKind::Code))
                .map(|m| m.from..m.to),
        )
        .chain(block_slots.iter().filter(|s| matches!(s.what, SlotKind::Formula { .. })).map(|s| s.from..s.to))
        .collect()
}

fn without(text: &str, parts: Vec<Range<usize>>) -> String {
    apply_edits(text, parts.into_iter().map(|part| (part, String::new())).collect())
}

fn apply_edits(text: &str, mut edits: Vec<(Range<usize>, String)>) -> String {
    edits.retain(|(r, _)| r.start <= r.end && r.end <= text.len());
    edits.sort_by_key(|(r, _)| (r.start, std::cmp::Reverse(r.end)));
    let (mut out, mut at) = (String::with_capacity(text.len()), 0usize);
    for (r, repl) in edits {
        if r.start < at {
            continue;
        }
        out.push_str(&text[at..r.start]);
        out.push_str(&repl);
        at = r.end;
    }
    out.push_str(&text[at..]);
    out
}

/// Those that stand beside each other go as one, with one of the blanks around them.
fn without_tags(text: &str, tags: Vec<Range<usize>>) -> impl Iterator<Item = (Range<usize>, String)> {
    let mut all: Vec<Range<usize>> = Vec::new();
    for tag in tags {
        match all.last_mut() {
            Some(last) if text.get(last.end..tag.start).is_some_and(|t| t.trim_matches(' ').is_empty()) => {
                last.end = tag.end
            }
            _ => all.push(tag),
        }
    }
    all.into_iter().map(|part| (trim_space(text, part), String::new()))
}

fn trim_space(text: &str, r: Range<usize>) -> Range<usize> {
    let before = r.start > 0 && text.as_bytes()[r.start - 1] == b' ';
    let after = text.as_bytes().get(r.end) == Some(&b' ');
    if before && (after || r.end == text.len() || text.as_bytes()[r.end] == b'\n') {
        r.start - 1..r.end
    } else if after && (r.start == 0 || text.as_bytes()[r.start - 1] == b'\n') {
        r.start..r.end + 1
    } else {
        r
    }
}

enum CleanMode {
    Keep { brackets: bool, emphasis: bool, tags: bool },
    Plain { keep_brackets: bool },
}

fn clean_marks(text: &str, kind: Kind, mode: CleanMode) -> String {
    let block = Block::new(BlockId(Stamp::new(0, 0)), 0, text.to_owned(), Stamp::new(0, 0));
    let (said, marks, block_slots) = (meaning(&block, kind), paint_with(&block, kind, &[]), slots(&block, kind));
    let protected = protected_ranges(&said, &marks, &block_slots, matches!(mode, CleanMode::Keep { .. }));
    let is_prot = |r: &Range<usize>| protected.iter().any(|p| p.start <= r.start && r.end <= p.end);
    let mut edits = Vec::new();
    match mode {
        CleanMode::Keep { brackets, emphasis, tags } => {
            let goes = |kind: &MarkKind| match kind {
                MarkKind::PageLink(_) => brackets,
                MarkKind::Bold
                | MarkKind::Italic
                | MarkKind::Strike
                | MarkKind::Underline
                | MarkKind::Highlight
                | MarkKind::Raised
                | MarkKind::Lowered
                | MarkKind::Colored(_) => emphasis,
                _ => false,
            };
            let free = |m: &&Mark| !is_prot(&(m.from..m.to));
            // each sign belongs to the closest thing around it, and goes only with that
            for sign in marks.iter().filter(|m| m.kind == MarkKind::Sign).filter(free) {
                let around =
                    marks.iter().filter(|o| o.kind != MarkKind::Sign && o.from <= sign.from && sign.to <= o.to);
                if around.min_by_key(|o| o.to - o.from).is_some_and(|of| goes(&of.kind)) {
                    edits.push((sign.from..sign.to, String::new()));
                }
            }
            let named = marks.iter().filter(|m| tags && matches!(m.kind, MarkKind::Tag(_))).filter(free);
            edits.extend(without_tags(text, named.map(|m| m.from..m.to).collect()));
        }
        CleanMode::Plain { keep_brackets } => {
            let links: Vec<_> = marks
                .iter()
                .filter(|m| matches!(m.kind, MarkKind::PageLink(_) | MarkKind::Tag(_)))
                .map(|m| m.from..m.to)
                .collect();
            for s in &block_slots {
                if let SlotKind::Picture { file, name, .. } = &s.what {
                    edits.push((s.from..s.to, picture_label(name, file)));
                }
            }
            for m in &marks {
                let r = m.from..m.to;
                if is_prot(&r) {
                    continue;
                }
                match &m.kind {
                    MarkKind::Sign if !(keep_brackets && links.iter().any(|l| l.start <= m.from && m.to <= l.end)) => {
                        edits.push((r, String::new()))
                    }
                    MarkKind::Shown(u) => edits.push((r, u.clone())),
                    MarkKind::Bullet(b) => edits.push((r, format!("{b} "))),
                    MarkKind::Check(done) => edits.push((r, if *done { "[x] " } else { "[ ] " }.into())),
                    MarkKind::BoxName(name) => edits.push((r, format!("{name}: "))),
                    _ => {}
                }
            }
        }
    }
    let out = apply_edits(text, edits);
    if matches!(mode, CleanMode::Plain { .. }) { out.trim().to_owned() } else { out }
}

fn comment_prefix(remark: &Remark, labels: &TakeLabels) -> String {
    format!("[{}]", remark.says(&labels.comment, &labels.resolved))
}

fn item_len(item: &Item) -> usize {
    match item {
        Item::HeadProps(said) => said.iter().map(|p| p.line.len()).sum(),
        Item::Block { text, .. } | Item::Note { text, .. } => text.len() + 16,
        Item::Heading { name, .. } => name.len() + 16,
        Item::Table { rows, totals, .. } => rows.iter().flatten().map(String::len).sum::<usize>() + totals.len() + 32,
    }
}

fn render(title: &str, items: &[Item], opts: &Take) -> String {
    match opts.format {
        TakeFormat::Text => render_text(items, opts),
        TakeFormat::Markdown => render_notes(items, opts, Kind::Markdown),
        TakeFormat::Org => render_notes(items, opts, Kind::Org),
        TakeFormat::Opml => render_opml(title, items, opts),
        TakeFormat::Html => render_html(title, items, opts),
    }
}

/// With who has written it and when before it, if it is a comment. What is made of whole lines begins a new one.
fn with_comment(text: String, kind: Kind, comment: Option<&Remark>, opts: &Take) -> String {
    let Some(comment) = comment else { return text };
    let between = if begins_with_lines(&text, kind) { "\n" } else { " " };
    format!("{}{between}{text}", comment_prefix(comment, &opts.labels)).trim_end().to_owned()
}

/// As Markdown or Org, which `page` writes.
fn render_notes(items: &[Item], opts: &Take, kind: Kind) -> String {
    let (mut head, mut blocks) = (&[][..], Vec::new());
    for item in items {
        blocks.push(match item {
            Item::HeadProps(said) => {
                head = said;
                continue;
            }
            Item::Block { depth, text, comment, .. } => {
                (*depth, with_comment(text.clone(), kind, comment.as_ref(), opts))
            }
            Item::Heading { depth, name, is_page: true } if !opts.drop_brackets => (*depth, link_to(name)),
            Item::Heading { depth, name, .. } => (*depth, name.clone()),
            Item::Table { depth, rows, totals } => {
                (*depth, format!("{}\n\n{totals}", table_of(rows, kind)).trim_end().to_owned())
            }
            Item::Note { depth, text } => (*depth, format!("[{text}]")),
        });
    }
    outlined(OutlineForm { kind, indent: opts.indent.unit(), blank_lines: opts.blank_lines }, head, blocks)
}

fn property_as_read(p: &Property) -> String {
    format!("{}: {}", p.spelled, p.value.trim())
}

fn render_text(items: &[Item], opts: &Take) -> String {
    let blocks = items.iter().map(|item| {
        let (depth, text) = match item {
            Item::HeadProps(said) => (0, said.iter().map(property_as_read).collect::<Vec<_>>().join("\n")),
            Item::Block { depth, text, kind, comment, .. } => {
                let words = clean_marks(text, *kind, CleanMode::Plain { keep_brackets: false });
                (*depth, with_comment(words, *kind, comment.as_ref(), opts))
            }
            Item::Heading { depth, name, .. } => (*depth, name.clone()),
            Item::Table { depth, rows, totals } => {
                let lines: Vec<String> = rows.iter().map(|row| row.join("\t")).collect();
                (*depth, format!("{}\n{totals}", lines.join("\n")).trim_end().to_owned())
            }
            Item::Note { depth, text } => (*depth, format!("[{text}]")),
        };
        let pad = opts.indent.unit().repeat(depth.into());
        let lines = text.split('\n').map(|line| if line.is_empty() { String::new() } else { format!("{pad}{line}") });
        lines.collect::<Vec<_>>().join("\n")
    });
    blocks.collect::<Vec<_>>().join(if opts.blank_lines { "\n\n" } else { "\n" })
}

fn render_opml(title: &str, items: &[Item], opts: &Take) -> String {
    let mut flat: Vec<(u16, String)> = Vec::new();
    for item in items {
        match item {
            Item::HeadProps(said) => flat.extend(said.iter().map(|p| (0, property_as_read(p)))),
            Item::Block { depth, text, kind, comment, .. } => {
                let words = clean_marks(text, *kind, CleanMode::Plain { keep_brackets: !opts.drop_brackets });
                flat.push((*depth, with_comment(words, *kind, comment.as_ref(), opts)));
            }
            Item::Heading { depth, name, is_page } => {
                flat.push((*depth, if *is_page && !opts.drop_brackets { link_to(name) } else { name.clone() }))
            }
            Item::Table { depth, rows, totals } => {
                let under = |i: usize| depth.saturating_add(u16::from(i > 0));
                flat.extend(rows.iter().enumerate().map(|(i, row)| (under(i), row.join(" | "))));
                flat.extend((!totals.is_empty()).then(|| (under(1), totals.clone())));
            }
            Item::Note { depth, text } => flat.push((*depth, format!("[{text}]"))),
        }
    }
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<opml version=\"2.0\">\n  <head>\n    <title>{}</title>\n  </head>\n  <body>\n",
        escape(title, false)
    );
    let mut stack: Vec<u16> = Vec::new();
    for (i, (depth, text)) in flat.iter().enumerate() {
        while stack.last().is_some_and(|d| *d >= *depth) {
            stack.pop();
            out.push_str(&format!("{}</outline>\n", "  ".repeat(stack.len() + 2)));
        }
        let pad = "  ".repeat(stack.len() + 2);
        let attr = escape(text, true);
        if flat.get(i + 1).is_some_and(|(next, _)| *next > *depth) {
            out.push_str(&format!("{pad}<outline text=\"{attr}\">\n"));
            stack.push(*depth);
        } else {
            out.push_str(&format!("{pad}<outline text=\"{attr}\"/>\n"));
        }
    }
    while stack.pop().is_some() {
        out.push_str(&format!("{}</outline>\n", "  ".repeat(stack.len() + 2)));
    }
    out.push_str("  </body>\n</opml>");
    out
}

fn render_html(title: &str, items: &[Item], opts: &Take) -> String {
    let mut out = format!(
        "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<title>{}</title>\n</head>\n<body>\n",
        escape(title, false)
    );
    let mut stack: Vec<u16> = Vec::new();
    let close_all = |out: &mut String, stack: &mut Vec<u16>| {
        while stack.pop().is_some() {
            out.push_str("</li>\n</ul>\n");
        }
    };
    let open_to = |out: &mut String, stack: &mut Vec<u16>, depth: u16| {
        while stack.last().is_some_and(|d| *d > depth) {
            stack.pop();
            out.push_str("</li>\n</ul>\n");
        }
        if stack.last() == Some(&depth) {
            out.push_str("</li>\n<li>");
        } else {
            out.push_str("<ul>\n<li>");
            stack.push(depth);
        }
    };
    for item in items {
        match item {
            Item::HeadProps(said) => {
                close_all(&mut out, &mut stack);
                out.push_str("<dl class=\"properties\">\n");
                said.iter().for_each(|p| {
                    let (name, value) = (escape(&p.spelled, false), escape(p.value.trim(), false));
                    out.push_str(&format!("<dt>{name}</dt><dd>{value}</dd>\n"))
                });
                out.push_str("</dl>\n");
            }
            Item::Block { depth, text, kind, look, comment } => {
                open_to(&mut out, &mut stack, *depth);
                let body = html_block(text, *kind, look, opts);
                match comment {
                    Some(m) => out.push_str(&format!(
                        "<aside class=\"comment\"><header>{}</header><div>{body}</div></aside>",
                        escape(&comment_prefix(m, &opts.labels), false)
                    )),
                    None => out.push_str(&body),
                }
            }
            Item::Heading { depth, name, is_page } => {
                open_to(&mut out, &mut stack, *depth);
                let label = if *is_page && !opts.drop_brackets { link_to(name) } else { name.clone() };
                out.push_str(&format!(
                    "<span class=\"{}\">{}</span>",
                    if *is_page { "page-link" } else { "group" },
                    escape(&label, false)
                ));
            }
            Item::Table { depth, rows, totals } => {
                let (headers, rows) = rows.split_first().expect("it has a first row");
                open_to(&mut out, &mut stack, *depth);
                out.push_str("<table><thead><tr>");
                headers.iter().for_each(|h| out.push_str(&format!("<th>{}</th>", escape(h, false))));
                out.push_str("</tr></thead><tbody>");
                for r in rows {
                    out.push_str("<tr>");
                    r.iter().for_each(|c| out.push_str(&format!("<td>{}</td>", escape(c, false))));
                    out.push_str("</tr>");
                }
                out.push_str("</tbody>");
                if !totals.is_empty() {
                    out.push_str(&format!(
                        "<tfoot><tr><td colspan=\"{}\">{}</td></tr></tfoot>",
                        headers.len().max(1),
                        escape(totals, false)
                    ));
                }
                out.push_str("</table>");
            }
            Item::Note { depth, text } => {
                open_to(&mut out, &mut stack, *depth);
                out.push_str(&format!("<p class=\"note\">{}</p>", escape(text, false)));
            }
        }
    }
    close_all(&mut out, &mut stack);
    out.push_str("</body>\n</html>");
    out
}

fn html_block(text: &str, kind: Kind, look: &BlockLook, opts: &Take) -> String {
    let block = Block::new(BlockId(Stamp::new(0, 0)), 0, text.to_owned(), Stamp::new(0, 0));
    let (marks, slots) = (paint_with(&block, kind, &[]), slots(&block, kind));
    let Take { drop_brackets, drop_emphasis, drop_tags, .. } = *opts;
    let mut html = Html { drop_brackets, drop_emphasis, drop_tags, ..Default::default() };
    html.block(Words { text, marks: &marks, slots: &slots, skip: &[], own: &[] }, &meaning(&block, kind), look, None);
    html.out
}
