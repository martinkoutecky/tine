//! Commands that find something in the whole graph, or say how it is.
use super::desk::{Desk, Result, Role, no_block, no_page};
use super::frame::{Reads, Said, command};
use super::given::{GraphNext, Most};
use crate::found::{self, HasMore, Lacks, Referring, Searched};
use crate::queried::Queried;
use crate::report;
use authority::{PageId, Snapshot};
use facts::{AskedQuery, Question};
use page::{GivenId, GroupBy, Language, QueryText, ReadOnly};
use queries::{LeftOut, WhyLeftOut};
use serde::Serialize;
use std::fmt::Write;
use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

command! {
    Search "search TEXT [--pages N] [--blocks N]": "pages by name, and blocks with these words: 'soil OR peat -north'" {
        pages: Most<20>,
        blocks: Most<50>,
        text: String = "what to look for",
    }
}

impl Reads for Search {
    type Answer = Searched;

    fn answer(&self, desk: &mut Desk) -> Result<Searched> {
        let Search { text, pages: Most(pages), blocks: Most(blocks) } = self;
        let names = Question::Names { typed: text.clone() };
        let words = Question::Words { typed: text.clone(), on: None };
        let mut wanted = vec![(names, *pages), (words, *blocks)];
        wanted.retain(|(_, most)| *most > 0);
        let mut said =
            Searched { hits: vec![], has_more: HasMore { pages: false, blocks: false }, lacks: Lacks::default() };
        for (graph, answer) in desk.ask(wanted)? {
            said.lacks = said.lacks.and(Lacks::of(&answer));
            if matches!(answer.rows, facts::Found::Names(_)) {
                said.has_more.pages = answer.more > 0;
                said.hits.extend(found::pages_named(&answer));
            } else {
                said.has_more.blocks = answer.more > 0;
                said.hits.extend(found::blocks_found(&graph, &answer));
            }
        }
        Ok(said)
    }
}

command! {
    Refs "refs NAME | ID --block": "the blocks that link to a page, or refer to a block" {
        block: bool,
        to: String = "the name of a page, or with --block the id of a block",
    }
}

impl Reads for Refs {
    type Answer = Referring;

    fn answer(&self, desk: &mut Desk) -> Result<Referring> {
        let question = if self.block {
            Question::RefersTo { id: GivenId::of(&self.to) }
        } else {
            Question::LinksTo { page: self.to.clone(), words: String::new(), filters: Some(Default::default()) }
        };
        let (graph, answer) = desk.ask_one(question)?;
        let said = Referring::of(&self.to, self.block, &graph, &answer);
        let is_there = if self.block {
            graph.directory.who_has(&GivenId::of(&self.to), &graph.pages) != page::Answer::Is(None)
        } else {
            graph.directory.page_named(&self.to) != page::Answer::Is(None)
        };
        if is_there || !said.groups.is_empty() || !said.lacks.is_none() {
            return Ok(said);
        }
        Err(if self.block { no_block(&self.to) } else { no_page(&self.to) })
    }
}

command! {
    Query "query TEXT [--tql]": "what a query finds: '(property rating 5)'; --tql: in Tine's own language" {
        language: Language,
        text: String = "a query",
    }
}

impl Reads for Query {
    type Answer = Queried;

    /// Without groups, in which a result can stand twice. No page is in view here, so `<% current page %>` is the home page or today.
    fn answer(&self, desk: &mut Desk) -> Result<Queried> {
        let (graph, mut answer) = whole_answer(desk, QueryText::alone(&self.text, self.language), None)?;
        if let Some(GroupBy::Field(by)) = answer.arranged.as_ref().and_then(|arranged| arranged.plain.group.as_ref()) {
            let part = LeftOut { part: by.name(), why: WhyLeftOut::InGroups };
            answer.left_out.push(part);
        }
        Queried::of(&graph, &answer)
    }
}

/// Without groups. `here`: the page on which it stands.
pub(super) fn whole_answer(
    desk: &Desk,
    query: QueryText,
    here: Option<String>,
) -> Result<(Arc<Snapshot>, facts::Answer)> {
    let QueryText { text, language, mut looks, .. } = query;
    looks.blocks.group = Some(GroupBy::Nothing);
    looks.pages.group = Some(GroupBy::Nothing);
    let (within, half) = (None, None);
    let asked = AskedQuery { text, language, looks, here, within, draw: draw(), half, seen: vec![], stays: vec![] };
    desk.ask_one(Question::Query(asked))
}

/// Another sample at each call.
fn draw() -> u32 {
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    since.map_or(0, |since| since.subsec_nanos())
}

command! {
    Status "status": "who has the graph" {}
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename = "status")]
pub(crate) struct HeldBy {
    /// `app` or `serve`; `None`: nobody has the graph.
    pub owner: Option<String>,
    pub graph: String,
    pub version: String,
    /// `ready`, or `reading` as long as not every file was read after the start.
    pub state: String,
    /// So many pages have something that is not in their files yet.
    pub unsaved: usize,
}

impl HeldBy {
    pub(crate) fn nobody(graph: &Path) -> Self {
        HeldBy {
            owner: None,
            graph: graph.display().to_string(),
            version: crate::places::VERSION.into(),
            state: "closed".into(),
            unsaved: 0,
        }
    }
}

impl Reads for Status {
    type Answer = HeldBy;

    fn answer(&self, desk: &mut Desk) -> Result<HeldBy> {
        let graph = desk.graph.snapshot();
        Ok(HeldBy {
            owner: Some(if matches!(desk.role, Role::App(_)) { "app" } else { "serve" }.into()),
            graph: desk.folder.display().to_string(),
            version: crate::places::VERSION.into(),
            state: if graph.reading { "reading" } else { "ready" }.into(),
            unsaved: desk.graph.standing().owed.len(),
        })
    }
}

impl Said for HeldBy {
    fn as_text(&self) -> String {
        match &self.owner {
            None => "nobody\n".into(),
            Some(owner) => format!("{owner} {} {}\n", self.version, self.state),
        }
    }
}

command! {
    Doctor "doctor [GRAPH]": "can everything be read, and does each name lead to one page?" { graph: GraphNext }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename = "doctor")]
pub(crate) struct Examined {
    pub graph: String,
    /// So many pages have a file.
    pub pages: usize,
    pub problems: Vec<Problem>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "problem", rename_all = "kebab-case")]
pub(crate) enum Problem {
    /// The settings hold for no page, so all can only be read.
    SettingsBroken,
    /// Nobody knows what stands in it.
    CannotRead { file: String, why: String },
    /// Tine leaves the file as it is.
    ReadOnly { file: String, why: String },
    /// Several files claim this name; the first has it.
    NameDoubled { name: String, files: Vec<String> },
}

impl Reads for Doctor {
    type Answer = Examined;

    /// Can all be read, and does each name lead to one page?
    fn answer(&self, desk: &mut Desk) -> Result<Examined> {
        let graph = desk.until_read()?;
        let file = |page: PageId| graph.pages.get(page).and_then(|page| page.file.clone()).unwrap_or_default();
        let cannot_read =
            graph.not_read.iter().map(|(page, why)| Problem::CannotRead { file: file(*page), why: why.clone() });
        let mut problems: Vec<Problem> = cannot_read.collect();
        let read_only = desk.graph.standing().read_only;
        let is_broken = read_only.iter().any(|(_, why)| *why == ReadOnly::NoSettings);
        problems.extend(
            read_only
                .into_iter()
                .filter(|(_, why)| *why != ReadOnly::NoSettings)
                .map(|(page, why)| Problem::ReadOnly { file: file(page), why: report::why_read_only(&why) }),
        );
        problems.sort_by(|a, b| a.file().cmp(&b.file()));
        if is_broken {
            problems.insert(0, Problem::SettingsBroken);
        }
        let doubled = graph.directory.doubled_names();
        problems.extend(doubled.into_iter().map(|(name, pages)| Problem::NameDoubled {
            name: name.to_owned(),
            files: pages.into_iter().map(file).collect(),
        }));
        let pages = graph.pages.iter().filter(|page| page.file.is_some()).count();
        Ok(Examined { graph: desk.folder.display().to_string(), pages, problems })
    }
}

impl Problem {
    /// The one file it is about.
    pub(crate) fn file(&self) -> Option<&str> {
        match self {
            Problem::CannotRead { file, .. } | Problem::ReadOnly { file, .. } => Some(file),
            Problem::SettingsBroken | Problem::NameDoubled { .. } => None,
        }
    }
}

impl Said for Examined {
    fn as_text(&self) -> String {
        let mut out = String::new();
        for problem in &self.problems {
            let _ = match problem {
                Problem::SettingsBroken => {
                    writeln!(out, "logseq/config.edn can't be read, so no page can be changed")
                }
                Problem::CannotRead { file, why } => writeln!(out, "{file} can't be read: {why}"),
                Problem::ReadOnly { file, why } => writeln!(out, "{file} can only be read: {why}"),
                Problem::NameDoubled { name, files } => {
                    writeln!(out, "several files claim the name {name}: {}", files.join(", "))
                }
            };
        }
        let files = if self.pages == 1 { "1 page".into() } else { format!("{} pages", self.pages) };
        let _ = match self.problems.len() {
            0 => writeln!(out, "{files}, all can be read"),
            1 => writeln!(out, "{files}, 1 problem"),
            n => writeln!(out, "{files}, {n} problems"),
        };
        out
    }
    /// 1 if it has found something; a page that is only read is worth telling, but no fault of the graph (Q66).
    fn exit(&self) -> u8 {
        u8::from(self.problems.iter().any(|problem| !matches!(problem, Problem::ReadOnly { .. })))
    }
}
