//! What `search`, `pages` and `refs` answer (spec/16). Every block comes with a name that the next command can use; it is
//! read off the same graph the answer was found in.
use crate::commands::Said;
use crate::find::placed;
use crate::report::{self, BlockSaid};
use authority::{BlockId, Page, PageId, Snapshot};
use facts::{Answer, Found, Name, Section, Whole};
use page::visible;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use std::ops::Not;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename = "search")]
pub(crate) struct Searched {
    pub hits: Vec<Hit>,
    pub has_more: HasMore,
    #[serde(flatten)]
    pub lacks: Lacks,
}

/// What an answer may lack, and why.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub(crate) struct Lacks {
    #[serde(default, skip_serializing_if = "Not::not")]
    still_reading: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    not_read: Vec<NotRead>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct NotRead {
    page: String,
    why: String,
}

impl Lacks {
    pub(crate) fn of(answer: &Answer) -> Self {
        let not_read = |n: &facts::NotRead| NotRead { page: n.name.clone(), why: n.why.clone() };
        let not_read = answer.not_read.iter().map(not_read).collect();
        Lacks { still_reading: answer.whole != Whole::Yes, not_read }
    }

    /// Of two answers that are given as one; what could not be read is the same for both.
    pub(crate) fn and(self, other: Lacks) -> Self {
        Lacks { still_reading: self.still_reading || other.still_reading, ..other }
    }

    /// Else what is not found may be where nobody could look.
    pub(crate) fn is_none(&self) -> bool {
        !self.still_reading && self.not_read.is_empty()
    }

    pub(crate) fn as_text(&self) -> String {
        let not_read = |n: &NotRead| format!("could not be read, so something may be missing: {}: {}\n", n.page, n.why);
        let not_read = self.not_read.iter().map(not_read).collect::<String>();
        not_read + if self.still_reading { "still reading the graph: there may be more\n" } else { "" }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct HasMore {
    pub pages: bool,
    pub blocks: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "entity", rename_all = "lowercase")]
pub(crate) enum Hit {
    /// `page` is another name if `display_text` is an alias of it.
    Page { display_text: String, page: String },
    Block {
        /// Its lines, without those that a user does not see.
        display_text: String,
        page: String,
        /// `PAGE/POS~FP`. `None`: the page's own properties.
        block: Option<String>,
        /// Of the page: `page` or `journal`.
        kind: String,
        /// The page's file.
        path: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename = "pages")]
pub(crate) struct Listed {
    pub namespace: Option<String>,
    pub pages: Vec<PageListed>,
    #[serde(flatten)]
    pub lacks: Lacks,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct PageListed {
    pub name: String,
    /// Its file; `None`: it is only linked to.
    pub id: Option<String>,
    pub journal: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename = "refs")]
pub(crate) struct Referring {
    pub target: String,
    /// Is it a block that is referred to?
    pub block: bool,
    pub groups: Vec<Group>,
    #[serde(flatten)]
    pub lacks: Lacks,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Group {
    pub page: String,
    /// `page` or `journal`.
    pub kind: String,
    /// The page's own properties, if they refer to it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pre_block: Option<String>,
    /// Those that refer to it, each with what stands under it.
    pub blocks: Vec<BlockSaid>,
}

fn names(answer: &Answer) -> &[Name] {
    if let Found::Names(names) = &answer.rows { names } else { &[] }
}
fn sections(answer: &Answer) -> &[Section] {
    if let Found::Blocks(pages) = &answer.rows { pages } else { &[] }
}

pub(crate) fn pages_named(answer: &Answer) -> impl Iterator<Item = Hit> {
    names(answer)
        .iter()
        .map(|n| Hit::Page { display_text: n.name.clone(), page: n.alias_of.clone().unwrap_or_else(|| n.name.clone()) })
}

pub(crate) fn blocks_found(graph: &Snapshot, answer: &Answer) -> Vec<Hit> {
    let on_page = |section: &Section| {
        let Some(page) = graph.pages.get(section.page) else { return vec![] };
        let found = wanted(section);
        let name = name_for_command(graph, section);
        let names: HashMap<BlockId, String> = placed(page)
            .filter(|p| found.contains(&p.block.id))
            .map(|p| (p.block.id, format!("{name}/{}", p.name())))
            .collect();
        let hit = |row: &facts::Hit| {
            let block = page.block(row.block)?;
            Some(Hit::Block {
                display_text: visible(block, page.kind()),
                page: section.name.clone(),
                block: names.get(&row.block).cloned(),
                kind: kind(section).into(),
                path: page.file.clone().unwrap_or_default(),
            })
        };
        section.blocks.iter().filter_map(hit).collect()
    };
    sections(answer).iter().flat_map(on_page).collect()
}

/// By which the next command finds the page, also where several files claim its name.
pub(crate) fn name_for_command(graph: &Snapshot, section: &Section) -> String {
    graph.directory.unmistakable(section.page).unwrap_or_else(|| section.name.clone())
}

pub(crate) fn wanted(section: &Section) -> HashSet<BlockId> {
    section.blocks.iter().map(|hit| hit.block).collect()
}

pub(crate) fn kind(section: &Section) -> &'static str {
    if section.is_day { "journal" } else { "page" }
}

impl Listed {
    pub(crate) fn of(namespace: Option<String>, graph: &Snapshot, answer: &Answer) -> Self {
        let file = |page: PageId| graph.pages.get(page)?.file.clone();
        let listed = |n: &Name| PageListed { name: n.name.clone(), id: n.page.and_then(file), journal: n.is_day };
        Listed { namespace, pages: names(answer).iter().map(listed).collect(), lacks: Lacks::of(answer) }
    }
}

impl Referring {
    pub(crate) fn of(target: &str, block: bool, graph: &Snapshot, answer: &Answer) -> Self {
        Referring { target: target.into(), block, groups: groups(graph, answer), lacks: Lacks::of(answer) }
    }
}

fn groups(graph: &Snapshot, answer: &Answer) -> Vec<Group> {
    let group = |section: &Section| {
        let page: &Arc<Page> = graph.pages.get(section.page)?;
        let wanted = wanted(section);
        let (name, links) = (name_for_command(graph, section), &graph.settings.properties);
        Some(Group {
            page: section.name.clone(),
            kind: kind(section).into(),
            pre_block: wanted.contains(&page.head().id).then(|| page::text_in_file(page.head(), page.kind())),
            // one that stands under another one comes with that one, and is not told twice
            blocks: report::chosen(&name, page, links, &wanted, false).into_iter().map(|(_, said)| said).collect(),
        })
    };
    sections(answer).iter().filter_map(group).collect()
}

// --- as text

impl Said for Searched {
    fn as_text(&self) -> String {
        let mut out = String::new();
        for hit in &self.hits {
            let _ = match hit {
                Hit::Page { display_text, page } if display_text == page => writeln!(out, "{page}"),
                Hit::Page { display_text, page } => writeln!(out, "{display_text} = {page}"),
                Hit::Block { display_text, page, block, .. } => {
                    let name = block.as_ref().unwrap_or(page);
                    writeln!(out, "{name} {}", display_text.trim_end().replace('\n', "\n     "))
                }
            };
        }
        for (is_so, what) in [(self.has_more.pages, "--pages"), (self.has_more.blocks, "--blocks")] {
            if is_so {
                let _ = writeln!(out, "there are more; {what} N gives more of them");
            }
        }
        out + &self.lacks.as_text()
    }
}

impl Said for Listed {
    fn as_text(&self) -> String {
        self.pages.iter().map(|page| page.name.clone() + "\n").collect::<String>() + &self.lacks.as_text()
    }
}

impl Group {
    pub(crate) fn as_text(&self) -> String {
        let mut out = format!("# {}\n", self.page);
        out.extend(self.pre_block.iter().flat_map(|head| head.lines()).flat_map(|line| [line, "\n"]));
        self.blocks.iter().for_each(|block| report::block_as_text(&mut out, block, 0));
        out
    }
}

impl Said for Referring {
    fn as_text(&self) -> String {
        let mut out = String::new();
        self.groups.iter().for_each(|group| out += &group.as_text());
        out + &self.lacks.as_text()
    }
}
