//! Commands about whole pages.
use super::desk::{Desk, PageWanted, Result, Role, Touched, busy, expects_rev, no_page};
use super::frame::{Plan, Reads, Said, Wishes, command};
use super::given::{DayWanted, NoRun, Yes};
use crate::found::Listed;
use crate::links::{TineLink, graph_id};
use crate::report::{PageRead, PagesRead, Recorded, Written, page_as_text};
use crate::wire::{Code, Failure, Refusal};
use crate::{IsAt, Show};
use authority::{Accepted, Change, CreatePage, DeletePage, Expects, PageId, RenamePage, Told, What};
use facts::{Found, Question, Whole};
use page::print_of_page;
use serde::{Deserialize, Serialize};
use std::fmt::Write;

command! {
    PageShow "page show NAME...": "a page with the names of its blocks; or several, one after the other" {
        names: Vec<String> = "the name of a page",
    }
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub(crate) enum PagesShown {
    Page(Box<PageRead>),
    PagesRead(PagesRead),
}

impl Reads for PageShow {
    type Answer = PagesShown;

    /// Of several, one that does not come keeps none of the others back.
    fn answer(&self, desk: &mut Desk) -> Result<PagesShown> {
        let mut read = |name: &String| desk.read(&PageWanted::Named(name.clone()));
        if let [name] = &self.names[..] {
            return read(name).map(|page| PagesShown::Page(Box::new(page)));
        }
        let mut each = |name: &String| {
            let named = |failure: Failure| match failure.code {
                Code::NotFound => failure, // says the name itself
                _ => Failure { message: format!("{name}: {}", failure.message), ..failure },
            };
            (name.clone(), read(name).map_err(named))
        };
        Ok(PagesShown::PagesRead(PagesRead { pages: self.names.iter().map(&mut each).collect() }))
    }
}

impl PagesShown {
    fn that_came(&self) -> Vec<&PageRead> {
        match self {
            PagesShown::Page(page) => vec![page],
            PagesShown::PagesRead(read) => read.pages.iter().filter_map(|(_, page)| page.as_ref().ok()).collect(),
        }
    }
}

impl Said for PagesShown {
    fn as_text(&self) -> String {
        self.that_came().into_iter().map(page_as_text).collect::<Vec<_>>().join("\n")
    }
    fn remarks(&self) -> Vec<String> {
        self.that_came().into_iter().filter_map(PageRead::remark).collect()
    }
    fn failures(&self) -> Vec<Failure> {
        match self {
            PagesShown::Page(_) => vec![],
            PagesShown::PagesRead(read) => read.pages.iter().filter_map(|(_, page)| page.clone().err()).collect(),
        }
    }
}

command! {
    Journal "journal [DATE]": "a day: YYYY-MM-DD, today, yesterday, -7d" { day: DayWanted }
}

#[derive(Serialize)]
#[serde(tag = "kind", rename = "journal")]
pub(crate) struct DayRead {
    #[serde(flatten)]
    page: PageRead,
}

impl Reads for Journal {
    type Answer = DayRead;

    fn answer(&self, desk: &mut Desk) -> Result<DayRead> {
        desk.read(&self.day.0).map(|page| DayRead { page })
    }
}

impl Said for DayRead {
    fn as_text(&self) -> String {
        page_as_text(&self.page)
    }
    fn remarks(&self) -> Vec<String> {
        self.page.remark().into_iter().collect()
    }
}

command! {
    PageCurrent "page current": "the page of the window that was in front last, with links to it and to the block" {}
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub(crate) enum WhereOneIs {
    CurrentPage(CurrentPage),
    NoCurrentPage { reason: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct CurrentPage {
    pub name: String,
    pub url: String,
    /// `None`: the cursor is in no block, or in one that has no lasting id.
    pub block_url: Option<String>,
}

impl WhereOneIs {
    /// Also said by whoever finds that nobody has the graph.
    pub(crate) fn no_window() -> Self {
        Self::none("Tine has no window open on this graph")
    }
    fn none(reason: &str) -> Self {
        WhereOneIs::NoCurrentPage { reason: reason.into() }
    }
}

impl Reads for PageCurrent {
    type Answer = WhereOneIs;

    fn answer(&self, desk: &mut Desk) -> Result<WhereOneIs> {
        let Role::App(windows) = &desk.role else { return Ok(WhereOneIs::no_window()) };
        let Some(IsAt { show, page, block }) = windows.is_at() else { return Ok(WhereOneIs::no_window()) };
        let page = match (page, show) {
            (_, Show::View { .. }) => {
                return Ok(WhereOneIs::none("the window shows a view that is no page, as the list of all pages is"));
            }
            (Some(page), _) => desk.whole(page)?,
            // it is just coming
            (None, Show::Page(name)) => desk.page_named(name)?,
            (None, Show::Block(zoomed)) => desk.page_named(zoomed.page)?,
            (None, Show::Journal) => desk.page(&PageWanted::Day(0))?,
        };
        let name = desk.name(&page.page);
        // it may stand in an embed, on another page
        let block = block.and_then(|block| {
            let graph = desk.graph.snapshot();
            let (on, block) = graph.pages.iter().find_map(|page| Some((page, page.block(block)?)))?;
            page::meaning(block, on.kind()).id()
        });
        let graph = desk.graph.part("logseq/tine-graph-id", 0, u64::MAX).and_then(|part| graph_id(&part.bytes));
        Ok(WhereOneIs::CurrentPage(CurrentPage {
            url: TineLink::Page { name: name.clone(), graph }.to_string(),
            block_url: block.map(|id| TineLink::Block(id).to_string()),
            name,
        }))
    }
}

impl Said for WhereOneIs {
    fn as_text(&self) -> String {
        match self {
            WhereOneIs::CurrentPage(CurrentPage { name, url, block_url }) => {
                let of_block = block_url.iter().map(|url| format!("{url}\n")).collect::<String>();
                format!("{name}\n{url}\n{of_block}")
            }
            WhereOneIs::NoCurrentPage { .. } => String::new(), // told as a failure
        }
    }
    fn failures(&self) -> Vec<Failure> {
        match self {
            WhereOneIs::CurrentPage(_) => vec![],
            WhereOneIs::NoCurrentPage { reason } => vec![Failure::new(Code::NotFound, reason)],
        }
    }
}

command! {
    Pages "pages [--namespace NAME]": "all pages, or those under a name" { namespace: Option<String> }
}

impl Reads for Pages {
    type Answer = Listed;

    fn answer(&self, desk: &mut Desk) -> Result<Listed> {
        let (graph, answer) = desk.ask_one(Question::Pages { under: self.namespace.clone() })?;
        Ok(Listed::of(self.namespace.clone(), &graph, &answer))
    }
}

command! {
    PageCreate "page create NAME": "a new page, with its file" { page: String = "the name of the page" }
}

impl Wishes for PageCreate {
    type Kept = Touched;
    type Answer = Written;

    fn plan(&self, desk: &mut Desk) -> Result<Plan<Touched>> {
        desk.until_read()?; // an alias or a title in any file could be this name
        let page = desk.page_named(self.page.trim().into())?.page;
        let kept = Touched { page: desk.name(&page), at: 0, line: None };
        let what = What::CreatePage(CreatePage { page: page.id, was_free: page.file.is_none() });
        Ok(Plan { what, expects: Expects::Nothing, page: page.id, kept })
    }

    fn told(&self, desk: &mut Desk, kept: Touched, accepted: &Accepted) -> Result<Written> {
        desk.written(&kept, accepted)
    }
}

command! {
    PageRename "page rename OLD NEW [--yes]": "links to it follow; --yes: also if some lead to NEW already" {
        page: String = "the name of the page",
        name: String = "its new name",
        yes: Yes,
        run: NoRun,
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Before {
    /// The name it had.
    old: String,
    /// The pages that linked to the new name already.
    linked: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename = "page-renamed")]
pub(crate) struct PageRenamed {
    pub old: String,
    pub name: String,
    pub report: Followed,
}

/// What went along with a page's name.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub(crate) struct Followed {
    /// Its own name, and those of the pages under it.
    pub renamed: Vec<Names>,
    /// The other pages in which links were changed.
    pub touched: Vec<String>,
    /// The pages in which the old name still stands somewhere.
    pub skipped: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Names {
    pub old: String,
    pub name: String,
}

impl Wishes for PageRename {
    type Kept = Before;
    type Answer = PageRenamed;

    fn plan(&self, desk: &mut Desk) -> Result<Plan<Before>> {
        let page = desk.page_meant(&self.page)?.page;
        let directory = &desk.graph.snapshot().directory;
        let old = directory.name_of(page.id).unwrap_or(&page.name).to_owned(); // by which its links are found
        if page.file.is_none() && desk.link_to(&old)?.is_empty() {
            return Err(no_page(&old));
        }
        let kept = Before { old, linked: desk.link_to(self.name.trim())? };
        let what = What::RenamePage(RenamePage {
            page: page.id,
            name: self.name.clone(),
            is_sure: self.yes.0,
            into: vec![],
            takes_alias: false,
            had: None,
        });
        Ok(Plan { what, expects: Expects::Nothing, page: page.id, kept })
    }

    fn told(&self, desk: &mut Desk, kept: Before, accepted: &Accepted) -> Result<PageRenamed> {
        let page = desk.now(self.name.trim())?;
        let name = desk.name(&page);
        let report = desk.followed(accepted, &kept, &name)?;
        Ok(PageRenamed { old: kept.old, name, report })
    }
}

impl Desk {
    /// The pages with links to this one: all, as something is decided by them.
    fn link_to(&mut self, page: &str) -> Result<Vec<String>> {
        let to = Question::LinksTo { page: page.into(), words: String::new(), filters: Some(Default::default()) };
        let answer = self.ask_one(to)?.1;
        if answer.whole != Whole::Yes {
            return Err(busy());
        }
        Ok(match answer.rows {
            Found::Blocks(pages) => pages.into_iter().map(|section| section.name).collect(),
            _ => vec![],
        })
    }

    /// What went along.
    fn followed(&mut self, accepted: &Accepted, before: &Before, new: &str) -> Result<Followed> {
        let graph = self.graph.snapshot();
        let mut followed = Followed::default();
        let mut renamed: Vec<PageId> = Vec::new();
        for change in &accepted.edit.0 {
            if let Change::Name { page, name } = change {
                renamed.push(*page);
                // the pages under it keep the rest of their names
                let old = &before.old;
                let had = name.strip_prefix(new).map_or_else(|| old.clone(), |rest| format!("{old}{rest}"));
                followed.renamed.push(Names { old: had, name: name.clone() });
            }
        }
        if self.is_new_start {
            for Names { name, .. } in &followed.renamed {
                followed.touched.extend(self.link_to(name)?);
            }
            followed.touched.retain(|page| {
                !before.linked.contains(page) && !followed.renamed.iter().any(|Names { name, .. }| name == page)
            });
        } else {
            let on = accepted.edit.0.iter().filter_map(|change| match change {
                Change::Type { spot, .. } => Some(spot.page),
                Change::Erase { letters } => Some(letters.page),
                _ => None,
            });
            let on = on.filter(|page| !renamed.contains(page));
            followed.touched.extend(on.filter_map(|page| graph.directory.name_of(page).map(str::to_owned)));
        }
        for told in &accepted.told {
            if let Told::LeftOut { pages } | Told::OldNameStays { pages, .. } = told {
                followed.skipped.extend(pages.iter().cloned());
            }
        }
        followed.renamed.sort_by(|a, b| a.old.cmp(&b.old));
        for names in [&mut followed.touched, &mut followed.skipped] {
            names.sort_unstable();
            names.dedup();
        }
        Ok(followed)
    }
}

impl Said for PageRenamed {
    fn as_text(&self) -> String {
        let PageRenamed { old, name, report } = self;
        let mut out = format!("renamed {old} to {name}\n");
        for Names { old, name } in report.renamed.iter().filter(|names| names.name != *name) {
            let _ = writeln!(out, "with it {old} to {name}");
        }
        for page in &report.touched {
            let _ = writeln!(out, "links changed in {page}");
        }
        for page in &report.skipped {
            let _ = writeln!(out, "the old name still stands in {page}");
        }
        out
    }
}

command! {
    PageDelete "page delete NAME --yes [--rev REV]": "its file goes to the graph's trash" {
        page: String = "the name of the page",
        rev: Option<String>,
        yes: Yes,
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename = "page-deleted")]
pub(crate) struct PageDeleted {
    /// The file it had.
    pub page: String,
    pub name: String,
    /// The blocks elsewhere that refer to what is gone.
    pub broken_refs: Vec<String>,
    pub git: Option<Recorded>,
}

impl Wishes for PageDelete {
    type Kept = PageDeleted;
    type Answer = PageDeleted;

    fn plan(&self, desk: &mut Desk) -> Result<Plan<PageDeleted>> {
        let page = desk.page_meant(&self.page)?.page;
        let name = desk.name(&page);
        let file = page.file.clone().ok_or_else(|| no_page(&name))?;
        let expects = expects_rev(&page, self.rev.clone())?.unwrap_or_default();
        let all: Vec<_> = page.blocks().collect();
        let broken_refs = desk.breaks(&page, &all)?;
        if !self.yes.0 {
            let who = broken_refs.join(", ");
            let refers = if who.is_empty() { who } else { format!("; {who} would refer to nothing") };
            let what = format!("--yes deletes {name}{refers}");
            return Err(Failure::new(Code::Refused(Refusal::Confirmation), what));
        }
        let what = What::DeletePage(DeletePage { page: page.id, print: print_of_page(&page), called: None });
        Ok(Plan { what, expects, page: page.id, kept: PageDeleted { page: file, name, broken_refs, git: None } })
    }

    fn told(&self, _: &mut Desk, kept: PageDeleted, _: &Accepted) -> Result<PageDeleted> {
        Ok(kept)
    }
}

impl Said for PageDeleted {
    fn as_text(&self) -> String {
        let mut out = format!("deleted {}; {} is in the graph's trash\n", self.name, self.page);
        for block in &self.broken_refs {
            let _ = writeln!(out, "still refers to it: {block}");
        }
        out.extend(self.git.iter().map(Recorded::as_text));
        out
    }
    fn recorded(&mut self, by_git: Recorded) {
        self.git = Some(by_git);
    }
}

impl Desk {
    fn read(&mut self, wanted: &PageWanted) -> Result<PageRead> {
        let news = self.page(wanted)?;
        let page = &news.page;
        if page.file.is_none() && page.blocks().next().is_none() {
            return Err(no_page(&page.name));
        }
        let name = self.name(page);
        let graph = self.graph.snapshot();
        let others = graph.directory.others_of_name(page.id).into_iter();
        let same_name = others.filter_map(|other| graph.pages.get(other)?.file.clone()).collect();
        Ok(PageRead::of(&name, &news, self.graph.text_of(page.id), self.is_a_day(page), same_name))
    }
}
