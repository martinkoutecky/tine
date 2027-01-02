//! What `query` answers (spec/16).
use crate::commands::Said;
use crate::found::{self, Lacks};
use crate::report::{self, BlockSaid};
use crate::wire::{Code, Failure};
use crate::words;
use authority::{BlockId, PageId, Snapshot};
use facts::{Answer, Found, Name, Section};
use page::{Day, said_by_page};
use queries::{LeftOut, NotRun, WhyLeftOut, WhyNotRun};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename = "query")]
pub(crate) struct Queried {
    #[serde(flatten)]
    pub rows: Rows,
    pub total: usize,
    /// What was asked for of all of them together: `count`, `cost=sum`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub totals: Vec<TotalSaid>,
    /// Parts of the query that were not run, though the rest was.
    pub diagnostics: Vec<Diagnostic>,
    /// Parts in which nothing is chosen.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub asks_nothing: Vec<Diagnostic>,
    #[serde(flatten)]
    pub lacks: Lacks,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "anchor", rename_all = "lowercase")]
pub(crate) enum Rows {
    Block { groups: Vec<Results> },
    Page { pages: Vec<PageFound> },
}

/// Results that stand together, of one page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Results {
    pub page: String,
    /// `page` or `journal`.
    pub kind: String,
    /// Each with what stands under it. The page's own opening text has the page's name for its own.
    pub blocks: Vec<BlockSaid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct PageFound {
    /// Its file, if it has one.
    pub path: Option<String>,
    pub name: String,
    pub kind: String,
    /// `20261210`, as Logseq has it.
    pub journal_day: Option<u32>,
    pub properties: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct TotalSaid {
    pub of: String,
    pub value: String,
    /// So many values could not be counted.
    pub left_out: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Diagnostic {
    pub part: String,
    pub message: String,
}

impl Queried {
    /// `Err`: it was not run.
    pub(crate) fn of(graph: &Snapshot, answer: &Answer) -> Result<Self, Failure> {
        let (rows, shown) = match &answer.rows {
            Found::NotRun(this) => return Err(Failure::new(Code::BadArgs, why_not(this))),
            Found::Names(names) => {
                (Rows::Page { pages: names.iter().map(|n| page_found(graph, n)).collect() }, names.len())
            }
            Found::Blocks(sections) => {
                (Rows::Block { groups: groups(graph, sections) }, sections.iter().map(|s| s.blocks.len()).sum())
            }
            // no query gives them
            Found::Outline(_)
            | Found::Kinds(_)
            | Found::Conditions(_)
            | Found::Proposed(_)
            | Found::Used(_)
            | Found::Around(_)
            | Found::Text(_)
            | Found::InColumn(_)
            | Found::Taken(_)
            | Found::Printed(_)
            | Found::Quotes(_)
            | Found::Endings(_) => (Rows::Page { pages: vec![] }, 0),
        };
        let said = |part: &LeftOut| Diagnostic { part: part.part.clone(), message: why_left_out(part) };
        let (asks_nothing, not_run): (Vec<_>, Vec<_>) =
            answer.left_out.iter().partition(|part| part.why == WhyLeftOut::AsksNothing);
        let totals = answer.arranged.iter().flat_map(|arranged| &arranged.totals);
        let totals =
            totals.map(|t| TotalSaid { of: t.of.name(), value: t.value.clone(), left_out: t.left_out }).collect();
        Ok(Queried {
            rows,
            totals,
            total: shown + answer.more,
            diagnostics: not_run.into_iter().map(said).collect(),
            asks_nothing: asks_nothing.into_iter().map(said).collect(),
            lacks: Lacks::of(answer),
        })
    }
}

impl Said for Queried {
    fn as_text(&self) -> String {
        let mut out = String::new();
        match &self.rows {
            Rows::Block { groups } => {
                for group in groups {
                    let _ = writeln!(out, "# {}", group.page);
                    group.blocks.iter().for_each(|block| report::block_as_text(&mut out, block, 0));
                }
            }
            Rows::Page { pages } => out.extend(pages.iter().flat_map(|page| [&page.name, "\n"])),
        }
        for TotalSaid { of, value, left_out } in &self.totals {
            let _ = write!(out, "{of}: {value}");
            out += &if *left_out == 0 { "\n".into() } else { format!(" ({left_out} not counted)\n") };
        }
        for part in self.diagnostics.iter().chain(&self.asks_nothing) {
            let _ = writeln!(out, "{}", part.message);
        }
        out + &self.lacks.as_text()
    }
}

/// In the order of the answer: if it is sorted, a page may come again.
fn groups(graph: &Snapshot, sections: &[Section]) -> Vec<Results> {
    // sorted, a page may stand there many times
    let mut wanted: HashMap<PageId, HashSet<BlockId>> = HashMap::new();
    for section in sections {
        wanted.entry(section.page).or_default().extend(found::wanted(section));
    }
    let mut said = HashMap::new();
    let group = |section: &Section| {
        let page = graph.pages.get(section.page)?;
        let blocks = said.entry(section.page).or_insert_with(|| {
            let (name, links) = (found::name_for_command(graph, section), &graph.settings.properties);
            let mut said: HashMap<_, _> =
                report::chosen(&name, page, links, &wanted[&section.page], true).into_iter().collect();
            said.insert(page.head().id, head(&name, page));
            said
        });
        let blocks = section.blocks.iter().filter_map(|hit| blocks.remove(&hit.block)).collect();
        Some(Results { page: section.name.clone(), kind: found::kind(section).into(), blocks })
    };
    sections.iter().filter_map(group).collect()
}

/// What stands before a page's first bullet.
fn head(name: &str, page: &authority::Page) -> BlockSaid {
    BlockSaid {
        id: name.into(),
        has_id: false,
        handle: name.into(),
        raw: page::text_in_file(page.head(), page.kind()),
        collapsed: false,
        breadcrumb: vec![],
        marker: None,
        priority: None,
        heading_level: None,
        scheduled: None,
        deadline: None,
        tags: vec![],
        properties: report::of_properties(page::properties_of_page(page).iter()),
        author: None,
        children: vec![],
    }
}

fn page_found(graph: &Snapshot, name: &Name) -> PageFound {
    let page = name.page.and_then(|page| graph.pages.get(page));
    let said = page.map_or(vec![], |page| said_by_page(page, &graph.settings.properties));
    let day = Day::named(&name.name, &graph.settings.day_title);
    PageFound {
        path: page.and_then(|page| page.file.clone()),
        name: name.name.clone(),
        kind: if name.is_day { "journal" } else { "page" }.into(),
        journal_day: day.map(|d| u32::from(d.year) * 10_000 + u32::from(d.month) * 100 + u32::from(d.day)),
        properties: said.into_iter().map(|said| (said.name.as_page().to_owned(), said.value)).collect(),
    }
}

pub(crate) fn why_not(this: &NotRun) -> String {
    let part = &this.part;
    match this.why {
        WhyNotRun::DoesNotFit => words::queries_not_run_does_not_fit(part),
        WhyNotRun::NotBuilt => words::queries_not_run_not_built(part),
        WhyNotRun::NotKnown => words::queries_not_run_not_known(part),
        WhyNotRun::NotWhole => words::queries_not_run_not_whole(part),
        WhyNotRun::TooDeep => words::queries_not_run_too_deep(part),
    }
}

pub(crate) fn why_left_out(this: &LeftOut) -> String {
    let part = &this.part;
    match this.why {
        WhyLeftOut::AsInLogseq => words::queries_left_out_as_in_logseq(part),
        WhyLeftOut::AsksNothing => words::queries_left_out_asks_nothing(part),
        WhyLeftOut::InGroups => words::queries_left_out_in_groups(part),
        WhyLeftOut::NotBuilt => words::queries_left_out_not_built(part),
        WhyLeftOut::SwitchedOff => words::queries_left_out_switched_off(part),
    }
}
