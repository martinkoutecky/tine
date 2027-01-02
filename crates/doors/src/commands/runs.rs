//! Runs: what an agent wrote, as entries in Git (chapter 16, Taking an agent's work back). They touch what is outside the graph.
use super::desk::{Desk, Result, not_in_file, uncertain};
use super::frame::{Outside, Said, command};
use super::given::{Agent, Message};
use crate::git::{Changed, Ended, Entry, History};
use crate::report::{self, Recorded};
use crate::wire::{Begun, Code, Failure, Refusal};
use authority::{Expects, Page, PageId, TakeBack, Told, What};
use serde::Serialize;
use std::fmt::Write;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// What was done to pages: each before and after.
pub(super) type OnPages = Vec<(Arc<Page>, Arc<Page>)>;

/// Where a run's writes are recorded.
pub(super) struct Ledger {
    history: History,
    run: String,
    agent: String,
}

/// From before a write of a run until Git has it, no other is made: else an entry would hold what the next one wrote.
pub(crate) fn alone() -> MutexGuard<'static, ()> {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner)
}

command! {
    RunBegin "run begin": "for what an agent is about to write; answers with an id for --run" {}
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename = "run")]
pub(crate) struct RunBegun {
    pub run: String,
    pub branch: String,
}

impl Outside for RunBegin {
    type Answer = RunBegun;

    fn answer(&self, desk: &mut Desk, _: &mut dyn FnMut(Begun)) -> Result<RunBegun> {
        let _alone = alone();
        let run = store::outside::new_id();
        let branch = desk.history()?.begin(&run).map_err(no_git)?;
        Ok(RunBegun { run, branch })
    }
}

impl Said for RunBegun {
    fn as_text(&self) -> String {
        format!("{}\n", self.run)
    }
}

command! {
    RunShow "run show ID": "its entries in Git" { run: String = "the id of a run" }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename = "run-commits")]
pub(crate) struct RunCommits {
    pub run: String,
    /// The oldest first.
    pub commits: Vec<Entry>,
}

impl Outside for RunShow {
    type Answer = RunCommits;

    fn answer(&self, desk: &mut Desk, _: &mut dyn FnMut(Begun)) -> Result<RunCommits> {
        let _alone = alone();
        let history = desk.history()?;
        let commits = history.entries(&self.run, began(&history, &self.run)?).map_err(no_git)?;
        Ok(RunCommits { run: self.run.clone(), commits })
    }
}

impl Said for RunCommits {
    fn as_text(&self) -> String {
        let line = |Entry { commit, agent, subject, .. }: &Entry| format!("{commit} {agent}: {subject}\n");
        self.commits.iter().map(line).collect()
    }
}

command! {
    RunEnd "run end ID [-m SUMMARY]": "makes one entry of them, if nobody else has written since" {
        summary: Message,
        run: String = "the id of a run",
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename = "run-end")]
pub(crate) struct RunEnded {
    pub squashed: bool,
    /// The run's entries as they are now.
    pub commits: Vec<String>,
    pub kept_because: Option<String>,
}

impl Outside for RunEnd {
    type Answer = RunEnded;

    fn answer(&self, desk: &mut Desk, _: &mut dyn FnMut(Begun)) -> Result<RunEnded> {
        let _alone = alone();
        let history = desk.history()?;
        let ended = history.end(&self.run, began(&history, &self.run)?, self.summary.0.as_deref()).map_err(no_git)?;
        Ok(match ended {
            Ended::Folded(commit) => RunEnded { squashed: true, commits: vec![commit], kept_because: None },
            Ended::Kept(commits, why) => RunEnded { squashed: false, commits, kept_because: Some(why.into()) },
        })
    }
}

impl Said for RunEnded {
    fn as_text(&self) -> String {
        match &self.kept_because {
            None => format!("one entry now: {}\n", self.commits.join(" ")),
            Some(why) => format!("the entries stay as they are: {why}\n"),
        }
    }
}

command! {
    RunRevert "run revert ID": "takes back what it wrote and nobody has changed since; itself a run" {
        agent: Agent,
        run: String = "the id of a run",
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename = "run-revert")]
pub(crate) struct RunReverted {
    /// The run that took it back; to be taken back like any other.
    pub revert_run: String,
    pub pages: Vec<PageReverted>,
    /// So many references to blocks lead nowhere now; `None`: nobody knows yet.
    pub links_lost: Option<u32>,
    pub git: Recorded,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct PageReverted {
    /// Its file.
    pub page: String,
    /// Something on it was taken back, and its file holds that.
    pub reverted: bool,
    pub rev: Option<String>,
    pub kept: Vec<TextKept>,
    pub error: Option<String>,
}

/// What was not taken back, and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct TextKept {
    pub text: String,
    pub reason: String,
}

impl Outside for RunRevert {
    type Answer = RunReverted;

    /// By one wish.
    fn answer(&self, desk: &mut Desk, begun: &mut dyn FnMut(Begun)) -> Result<RunReverted> {
        let _alone = alone();
        let run = &self.run[..];
        let history = desk.history()?;
        let began = history.began(run).map_err(no_git)?.ok_or_else(|| no_run(run))?;
        let mut pages: Vec<authority::Written> = Vec::new();
        for Changed { file, before, after } in history.writes(run, began).map_err(no_git)? {
            let text = |bytes: Option<Vec<u8>>| bytes.map(String::from_utf8).transpose();
            let (Ok(before), Ok(after)) = (text(before), text(after)) else {
                return Err(no_git(format!("{file} was no text")));
            };
            let write = authority::Write { before, after };
            if let Some(page) = pages.iter_mut().find(|page| page.file == file) {
                page.writes.push(write);
                continue;
            }
            let graph = desk.until_read()?;
            let page = match graph.directory.file_at(&file) {
                Some(page) => page,
                None => desk.page_named(graph.directory.name_of_file(&file))?.page.id, // it was deleted
            };
            pages.push(authority::Written { page, file, writes: vec![write] });
        }
        if pages.is_empty() {
            return Err(Failure::new(Code::Refused(Refusal::CannotBeDone), "the run has written nothing"));
        }
        let on: Vec<(PageId, String)> = pages.iter().map(|page| (page.page, page.file.clone())).collect();
        let revert_run = store::outside::new_id();
        history.begin(&revert_run).map_err(no_git)?;
        let ledger = Ledger { history, run: revert_run.clone(), agent: self.agent.0.clone() };
        desk.is_recordable(&ledger, on.iter().map(|(page, file)| (*page, Some(file.clone()))))?;

        let (accepted, in_files) = desk.do_wish(What::TakeBack(TakeBack { pages }), Expects::Nothing, |asked| {
            begun(Begun { asked, kept: None })
        })?;
        let (_, mut on_pages) = in_files.ok_or_else(|| not_in_file(&desk.graph))?;
        let owed = desk.graph.standing().owed;
        on_pages.retain(|(_, page)| !owed.iter().any(|o| o.page == page.id));
        let git = desk.record(&ledger, format!("Take back run {run}"), &on_pages, Some(run));
        let graph = desk.graph.snapshot();
        let told = |(page, file): (PageId, String)| {
            let is_owed = owed.iter().any(|o| o.page == page);
            let kept = accepted.told.iter().filter_map(|told| match told {
                Told::NotTakenBack { page: on, text, why } if *on == page => {
                    Some(TextKept { text: text.clone(), reason: report::why_kept(why).into() })
                }
                _ => None,
            });
            PageReverted {
                page: file,
                reverted: on_pages.iter().any(|(_, after)| after.id == page),
                rev: graph.pages.get(page).filter(|page| page.file.is_some()).map(|page| report::rev(page)),
                kept: kept.collect(),
                error: is_owed.then(|| "taken back, but not yet in the file".into()),
            }
        };
        let pages = on.into_iter().map(told).collect();
        let links_lost = accepted.told.iter().find_map(|told| match told {
            Told::LinksLeadNowhere { links, .. } => Some(Some(*links)),
            Told::LinksMayLeadNowhere => Some(None),
            _ => None,
        });
        Ok(RunReverted { revert_run, pages, links_lost: links_lost.unwrap_or(Some(0)), git })
    }

    fn when_lost(&self) -> Failure {
        uncertain("the run was taken back, but Tine was started anew before it could say how far")
    }
}

impl Said for RunReverted {
    fn as_text(&self) -> String {
        let mut out = format!("taken back by run {}\n", self.revert_run);
        for PageReverted { page, reverted, kept, error, .. } in &self.pages {
            let _ = match error {
                Some(why) => writeln!(out, "{page}: not taken back: {why}"),
                None if *reverted => writeln!(out, "{page}: taken back"),
                None => writeln!(out, "{page}: nothing changed"),
            };
            for TextKept { text, reason } in kept {
                let _ = writeln!(out, "  left as it is, {reason}: {}", report::first_line(text));
            }
        }
        let _ = match self.links_lost {
            Some(0) => Ok(()),
            Some(1) => writeln!(out, "1 reference to a block leads nowhere now"),
            Some(links) => writeln!(out, "{links} references to blocks lead nowhere now"),
            None => writeln!(out, "whether references lead nowhere now isn't known yet"),
        };
        out + &self.git.as_text()
    }
}

fn began(history: &History, run: &str) -> Result<git2::Oid> {
    history.began(run).map_err(no_git)?.ok_or_else(|| no_run(run))
}
fn no_git(why: impl std::fmt::Display) -> Failure {
    Failure::new(Code::Refused(Refusal::Git), why)
}
fn no_run(run: &str) -> Failure {
    Failure::new(Code::NotFound, format!("there is no run {run}"))
}

// --- a write of a run

impl Desk {
    fn history(&self) -> Result<History> {
        History::of(&self.folder).map_err(no_git)
    }

    pub(super) fn ledger(&self, run: String, agent: String) -> Result<Ledger> {
        Ok(Ledger { history: self.history()?, run, agent })
    }

    /// Refused is before anything is written.
    /// `on`: the pages, and which file one gets that has none now, if that is known.
    pub(super) fn is_recordable(
        &self,
        Ledger { history, run, .. }: &Ledger,
        on: impl Iterator<Item = (PageId, Option<String>)>,
    ) -> Result<()> {
        let began = history.began(run).map_err(no_git)?.ok_or_else(|| no_run(run))?;
        let graph = self.graph.snapshot();
        for (page, gets) in on {
            let Some(page) = graph.pages.get(page) else { continue };
            let (file, now) = match (&page.file, gets, graph.directory.file_for(&self.name(page))) {
                (Some(file), ..) => (file.clone(), self.graph.text_of(page.id)),
                (None, Some(file), _) | (None, None, page::FileFor::Free(file)) => (file, None),
                (None, None, page::FileFor::Taken(_) | page::FileFor::LeftOut) => continue, // the wish itself is refused, or finds another name
            };
            history.takes(began, &file, now.as_deref().map(str::as_bytes)).map_err(no_git)?;
        }
        Ok(())
    }

    pub(super) fn record(
        &self,
        ledger: &Ledger,
        subject: String,
        on_pages: &OnPages,
        reverts: Option<&str>,
    ) -> Recorded {
        let holds = |page: &Page| match page.file {
            Some(_) => {
                self.graph.as_file(page).map(|text| Some(text.into_bytes())).ok_or("a page can't be written out")
            }
            None => Ok(None),
        };
        let mut changed = Vec::new();
        for (before, after) in on_pages {
            let Some(file) = after.file.as_ref().or(before.file.as_ref()) else { continue };
            match (holds(before), holds(after)) {
                (Ok(before), Ok(after)) => changed.push(Changed { file: file.clone(), before, after }),
                (Err(why), _) | (_, Err(why)) => return Recorded::not(why),
            }
        }
        match ledger.history.record(&ledger.run, &ledger.agent, &subject, &changed, reverts) {
            Ok(commit) => {
                let message = commit.is_some().then_some(subject);
                Recorded { committed: commit.is_some(), commit, error: None, message }
            }
            Err(why) => Recorded::not(why),
        }
    }

    /// The first line of the entry in Git.
    pub(super) fn subject(&self, what: &What, page: PageId) -> String {
        let graph = self.graph.snapshot();
        let name = graph.directory.name_of(page).unwrap_or_default();
        match what {
            What::Add(_) => format!("Add to {name}"),
            What::Move(_) => format!("Move to {name}"),
            What::Delete(_) => format!("Delete from {name}"),
            What::CreatePage(_) => format!("Create {name}"),
            What::DeletePage(_) => format!("Delete {name}"),
            _ => format!("Edit {name}"),
        }
    }
}
