//! What commands look at and wish with: the graph this process holds, by the names a command has.
use super::runs::OnPages;
use crate::answers::{Questions, To};
use crate::find::{self, Mark, Name, NotFound};
use crate::report::{self, Written};
use crate::wire::{Asked, Code, Failure, Refusal};
use crate::{Windows, words};
use authority::{
    Accepted, Answers, Block, BlockId, Change, Connection, Expects, News, Page, PageId, PageNews, Place, Reason,
    Refused, Running, Seen, Snapshot, WaitsFor, What, Who, WhyNotInCell,
};
use facts::{Liking, Question, Whole};
use page::{Answer, Day, GivenId, LinksLost, ReadOnly, name_key, print_of, print_of_page};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread::sleep;
use std::time::{Duration, Instant};

/// A graph that does not answer for so long is busy; a file that can't be written for so long is "not yet" (N3, N8).
pub(super) const PATIENCE: Duration = Duration::from_secs(10);
/// A large graph on an old computer is read in this time.
const READING: Duration = Duration::from_secs(60);
/// So long a question waits for the whole answer; then it takes what there is (15, F5).
const WHOLE: Duration = Duration::from_secs(8);
/// An answer, with the graph it was found in.
type Found = (Arc<Snapshot>, facts::Answer);
pub(super) type Result<T> = std::result::Result<T, Failure>;

/// Who has the graph, for `status`.
#[derive(Clone)]
pub(crate) enum Role {
    App(Arc<Windows>),
    Serve,
}

pub(crate) struct Desk {
    pub(super) folder: PathBuf,
    pub(super) graph: Running,
    pub(super) questions: Arc<Questions>,
    pub(super) role: Role,
    pub(super) connection: Connection,
    /// The wish was done by an earlier holder, so the stamps in what was accepted mean nothing any more.
    pub(super) is_new_start: bool,
}

/// A page as commands name it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum PageWanted {
    Named(String),
    /// So many days from today.
    Day(i64),
    Date {
        year: u16,
        month: u8,
        day: u8,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Beside {
    pub how: How,
    pub block: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum How {
    Under,
    After,
    Before,
}

/// Where something is about to be written: by this it is found after a restart.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Touched {
    pub page: String,
    /// So many blocks stand above it.
    pub at: usize,
    /// The first line of a block that is there already.
    pub line: Option<String>,
}

impl Drop for Desk {
    fn drop(&mut self) {
        self.graph.gone(self.connection.hello.sender);
        self.questions.has_gone(self.connection.hello.sender);
    }
}

impl Desk {
    /// Whether all is in the files, and what was changed; `None`: nobody has said it.
    pub(super) fn do_wish(
        &mut self,
        what: What,
        expects: Expects,
        begun: impl FnOnce(Asked),
    ) -> Result<(Accepted, Option<(bool, OnPages)>)> {
        let wish = self.connection.wish(what, Who::Agent, expects);
        let sender = self.connection.hello.sender;
        let mine = 1;
        let answers = Answers::Ticket { sender, ticket: mine };
        begun(Asked { sender, ticket: mine });
        self.graph.ask_for(sender, mine, wish);
        let mut waits = None;
        let mut answer = |news| match news {
            News::Accepted(accepted) if accepted.answers == answers => Some(Ok(accepted)),
            News::Refused(Refused { answers: to, reason }) if to == answers => Some(Err(match (&waits, reason) {
                (Some(on), Reason::CalledOff) => not_done(on),
                (_, reason) => refusal(reason),
            })),
            News::Waits(told) if told.answers == answers => {
                waits = Some(told.on);
                None
            }
            _ => None,
        };
        let mut accepted = self.wait(PATIENCE, &mut answer);
        if accepted.is_none() {
            // it is refused now, or was done just before: what a command has called not done never happens later
            self.graph.call_off(answers);
            accepted = self.wait(PATIENCE, &mut answer);
        }
        let accepted = accepted.ok_or_else(|| uncertain("no answer came"))??;
        let in_files = self.wait(PATIENCE + Duration::from_secs(1), |news| match news {
            News::InFiles { ticket, all, pages } if ticket == mine => Some((all, pages)),
            _ => None,
        });
        Ok((accepted, in_files))
    }

    // --- what came of it

    /// The page as it is now.
    pub(super) fn now(&mut self, name: &str) -> Result<Arc<Page>> {
        let page = self.page_named(name.into())?.page.id;
        let page = self.graph.snapshot().pages.get(page).cloned();
        page.ok_or_else(|| Failure::new(Code::Internal, "the page is gone"))
    }

    /// The page a wish has written to, and the blocks it has made or changed there.
    pub(super) fn touched(&mut self, touched: &Touched, accepted: &Accepted) -> Result<(Arc<Page>, Vec<BlockId>)> {
        let page = self.now(&touched.page)?;
        let blocks = if self.is_new_start { found_again(&page, touched, accepted) } else { blocks_of(accepted) };
        Ok((page, blocks))
    }

    pub(super) fn written(&mut self, touched: &Touched, accepted: &Accepted) -> Result<Written> {
        let (page, blocks) = self.touched(touched, accepted)?;
        Ok(Written::of(&self.name(&page), &page, &blocks))
    }

    // --- questions

    pub(super) fn ask_one(&self, question: Question) -> Result<Found> {
        Ok(self.ask(vec![(question, usize::MAX)])?.remove(0))
    }

    /// All at once, each with how many rows are wanted; the answers in the same order.
    pub(super) fn ask(&self, wanted: Vec<(Question, usize)>) -> Result<Vec<Found>> {
        let until = Instant::now() + WHOLE;
        let ask = |(number, (question, most))| {
            let (to, come) = mpsc::channel();
            self.questions.ask(
                self.connection.hello.sender,
                number,
                question,
                Liking::default(),
                most,
                To::Command(to),
            );
            come
        };
        let all: Vec<Receiver<_>> = (0..).zip(wanted).map(ask).collect();
        let answer_from = |come: Receiver<(Arc<Snapshot>, Option<facts::Answer>)>| {
            let mut last = None;
            while let Ok((graph, answer)) = come.recv_timeout(until.saturating_duration_since(Instant::now())) {
                let answer =
                    answer.ok_or_else(|| Failure::new(Code::Internal, "Tine breaks down over this question"))?;
                let is_whole = answer.whole == Whole::Yes;
                last = Some((graph, answer));
                if is_whole {
                    break;
                }
            }
            last.ok_or_else(busy)
        };
        all.into_iter().map(answer_from).collect()
    }

    // --- what is there

    /// The block, with what the wish is to expect: that it has the words the name was given for, or that the page is as it
    /// was read; or nothing, if whoever commands overwrites whatever stands there.
    pub(super) fn proved(
        &mut self,
        block: &str,
        rev: Option<String>,
        overwrite: bool,
    ) -> Result<(Arc<Page>, BlockId, Expects)> {
        let name = find::name_of(block).ok_or_else(|| no_name(block))?;
        let page = self.page_of_block(block)?;
        let of_page = expects_rev(&page, rev)?;
        let id = self.block_on(&page, &name, of_page.is_some())?;
        let has_mark = matches!(&name, Name::OnPage(_, Mark { print: Some(_), .. }));
        let block = page.block(id).ok_or_else(gone)?;
        let words =
            || Expects::Words { page: page.id, blocks: vec![Seen { block: id, print: print_of(block, page.kind()) }] };
        let expects = match of_page {
            Some(expects) => expects,
            None if has_mark => words(),
            None if overwrite && matches!(name, Name::Id(_)) => Expects::Nothing,
            None => return Err(self.proof_wanted(&page, id)),
        };
        Ok((page, id, expects))
    }

    /// The same for who takes away what stands under the block as well: a name proves that too, if it is as it was read.
    pub(super) fn proved_with_all(
        &mut self,
        block: &str,
        rev: Option<String>,
        overwrite: bool,
    ) -> Result<(Arc<Page>, BlockId, Expects)> {
        let (page, id, expects) = self.proved(block, rev, overwrite)?;
        if let (Expects::Words { .. }, Some(Name::OnPage(_, mark))) = (&expects, find::name_of(block)) {
            let is = find::placed(&page).find(|p| p.block.id == id).map(|p| p.mark());
            if is != mark.print {
                return Err(Failure::new(Code::Stale, "what stands under the block has changed; read it again"));
            }
        }
        Ok((page, id, expects))
    }

    pub(super) fn place(&mut self, beside: &Beside, rev_given: bool) -> Result<(Arc<Page>, Place)> {
        let name = find::name_of(&beside.block).ok_or_else(|| no_name(&beside.block))?;
        let page = self.page_of_block(&beside.block)?;
        let block = self.block_on(&page, &name, rev_given)?;
        let position = page.position(block).ok_or_else(gone)?;
        let beside_it = page.place_of(position);
        let place = match beside.how {
            How::Before => beside_it,
            How::After => Place { after: Some(block), ..beside_it },
            How::Under => {
                let depth = page.row()[position].depth + 1;
                let under = &page.row()[position + 1..page.end_of(position)];
                let last = under.iter().rfind(|b| b.is_here() && b.depth == depth);
                Place { page: page.id, under: Some(block), after: last.map(|b| b.id) }
            }
        };
        Ok((page, place))
    }

    pub(super) fn block_on(&self, page: &Page, name: &Name, position_counts: bool) -> Result<BlockId> {
        let mark = match name {
            Name::Id(id) => return self.block_with_id(id).map(|(_, block)| block),
            Name::OnPage(_, mark) => mark,
        };
        let found = if position_counts {
            find::find(page, &Mark { print: None, ..mark.clone() })
        } else {
            find::find(page, mark)
        };
        match found {
            Ok(block) if mark.print.is_none() && !position_counts => Err(self.proof_wanted(page, block)),
            Ok(block) => Ok(block),
            Err(NotFound::Changed) => Err(Failure::new(Code::Stale, "no block of the page has these words now")),
            Err(NotFound::Ambiguous) => Err(Failure::new(Code::Stale, "several blocks of the page have these words")),
        }
    }

    fn proof_wanted(&self, page: &Page, block: BlockId) -> Failure {
        let name = find::placed(page).find(|p| p.block.id == block).map(|p| p.name()).unwrap_or_default();
        let handle = format!("{}/{name}", self.name(page));
        let what = format!("read the block first, then name it {handle}");
        Failure { handle: Some(handle), ..Failure::new(Code::Refused(Refusal::RevisionRequired), what) }
    }

    /// Where a block with these words stands now, for after a restart.
    pub(super) fn touches(&self, page: &Page, block: BlockId) -> Touched {
        let position = page.position(block).unwrap_or(0);
        let line = page.block(block).map(|b| first_line(b.text()).to_owned());
        Touched { page: self.name(page), at: blocks_before(page, position), line }
    }

    /// The blocks whose references lead nowhere once these are gone from their page, by their names.
    pub(super) fn breaks(&self, page: &Page, going: &[&Arc<Block>]) -> Result<Vec<String>> {
        let going: HashSet<BlockId> = going.iter().map(|b| b.id).collect();
        let row = page.row().iter().filter(|b| !going.contains(&b.id)).cloned().collect();
        let after = page.with_row(row);
        self.names_of(self.until_read()?.directory.links_lost([(page, &after)]))
    }

    /// The same of blocks that are gone by now; `ids`: those they had.
    pub(super) fn broken(&self, ids: impl IntoIterator<Item = GivenId>) -> Result<Vec<String>> {
        self.names_of(self.until_read()?.directory.leads_nowhere(ids))
    }

    /// What would refer to nothing stays, unless `--yes` says otherwise.
    pub(super) fn unconfirmed(what: impl std::fmt::Display, broken_refs: Vec<String>) -> Failure {
        let who = broken_refs.join(", ");
        let what = if who.is_empty() { what.to_string() } else { format!("{what}; {who} would refer to nothing") };
        Failure { broken_refs: broken_refs.into(), ..Failure::new(Code::Refused(Refusal::Confirmation), what) }
    }

    fn names_of(&self, lost: page::Answer<LinksLost>) -> Result<Vec<String>> {
        let page::Answer::Is(lost) = lost else { return Err(busy()) };
        let graph = self.graph.snapshot();
        let name = |(on, block): (PageId, BlockId)| {
            let on = graph.pages.get(on)?;
            // what stands before the first block has no name but the page's
            let placed = find::placed(on).find(|p| p.block.id == block);
            Some(placed.map_or_else(|| self.name(on), |placed| format!("{}/{}", self.name(on), placed.name())))
        };
        Ok(lost.from.into_iter().filter_map(name).collect())
    }

    /// By which a command finds it again.
    pub(super) fn name(&self, page: &Page) -> String {
        self.graph.snapshot().directory.unmistakable(page.id).unwrap_or_else(|| page.name.clone())
    }

    pub(super) fn is_a_day(&self, page: &Page) -> bool {
        self.graph.snapshot().directory.day_of(page.id).is_some()
    }

    pub(super) fn page(&mut self, wanted: &PageWanted) -> Result<PageNews> {
        let day = match *wanted {
            PageWanted::Named(ref name) => return self.page_meant(name),
            PageWanted::Day(from_today) => Running::now().day.plus(from_today),
            PageWanted::Date { year, month, day } => {
                Day::new(year, month, day).ok_or_else(|| Failure::new(Code::BadArgs, "there is no such day"))?
            }
        };
        let name = self.graph.snapshot().directory.name_of_day(day);
        self.page_named(name)
    }

    /// Two files that claim one name are for the user to settle: nobody guesses which of them is meant (chapter 16). Each is
    /// reached by its name with its file, or by the path.
    pub(super) fn page_meant(&mut self, name: &str) -> Result<PageNews> {
        let graph = self.until_read()?;
        let directory = &graph.directory;
        if let Some(page) = directory.file_meant(name) {
            return self.whole(page);
        }
        let name_of_page = match directory.page_named(name) {
            Answer::Is(Some(page)) => directory.own_name_of(page).unwrap_or(name), // a day has many spellings
            _ => name,
        };
        // by an alias only one is meant
        let is_own = name_key(name) == name_key(name_of_page) || Day::named(name, &graph.settings.day_title).is_some();
        let files = if is_own { directory.whose_files(name_of_page) } else { vec![] };
        if files.len() > 1 {
            let candidates = files.iter().filter_map(|page| directory.unmistakable(*page)).collect();
            let what = format!("{} files claim the name {name}", files.len());
            return Err(Failure { candidates, ..Failure::new(Code::Ambiguous, what) });
        }
        self.page_named(name.into())
    }

    pub(super) fn page_named(&mut self, name: String) -> Result<PageNews> {
        let sender = self.connection.hello.sender;
        self.graph.page_of(sender, name.clone());
        let page = self.wait(PATIENCE, |news| match news {
            News::Named { name: of, page } if of == name => Some(page),
            _ => None,
        });
        self.whole(page.ok_or_else(busy)?)
    }

    /// The page as it is now, when its file has been read.
    pub(super) fn whole(&mut self, page: PageId) -> Result<PageNews> {
        let sender = self.connection.hello.sender;
        self.graph.listen(sender, vec![]); // a page that is listened to already is not sent again
        self.graph.listen(sender, vec![page]);
        let whole = self.wait(PATIENCE, |news| match news {
            News::Page(news) if news.page.id == page && (!news.unread || cannot_read(&news).is_some()) => Some(news),
            _ => None,
        });
        let whole = whole.ok_or_else(busy)?;
        match cannot_read(&whole) {
            Some(why) => Err(Failure::new(Code::Busy, words::refused_cannot_read(&whole.page.name, why))),
            None => Ok(whole),
        }
    }

    pub(super) fn page_of_block(&mut self, block: &str) -> Result<Arc<Page>> {
        match find::name_of(block).ok_or_else(|| no_name(block))? {
            Name::OnPage(page, _) => Ok(self.page_meant(&page)?.page),
            Name::Id(id) => {
                let (page, _) = self.block_with_id(&id)?;
                Ok(self.whole(page)?.page)
            }
        }
    }

    pub(super) fn block_with_id(&self, id: &GivenId) -> Result<(PageId, BlockId)> {
        let graph = self.until_read()?;
        let page::Answer::Is(who) = graph.directory.who_claims(id, &graph.pages) else { return Err(busy()) };
        match who[..] {
            [] => Err(no_block(id.as_written())),
            [found] => Ok(found),
            _ => {
                let pages = who.iter().filter_map(|(page, _)| graph.directory.unmistakable(*page));
                let what = format!("{} blocks have the id {id}", who.len());
                Err(Failure { candidates: pages.collect(), ..Failure::new(Code::Ambiguous, what) })
            }
        }
    }

    /// After a start: until every file was read, as one of them could have the id that is looked for.
    pub(super) fn until_read(&self) -> Result<Arc<authority::Snapshot>> {
        until_read(&self.graph)
    }

    /// The first news that `wanted` takes; `None` if none has come in time.
    pub(super) fn wait<T>(&mut self, patience: Duration, mut wanted: impl FnMut(News) -> Option<T>) -> Option<T> {
        let until = Instant::now() + patience;
        loop {
            match self.connection.news.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(news) => {
                    if let Some(found) = wanted(news) {
                        return Some(found);
                    }
                }
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return None,
            }
        }
    }
}

/// So many blocks stand above this place in the row.
pub(super) fn blocks_before(page: &Page, position: usize) -> usize {
    page.row()[..position].iter().skip(1).filter(|b| b.is_here()).count()
}

/// Those that an act has made or changed.
fn blocks_of(accepted: &Accepted) -> Vec<BlockId> {
    let mut blocks = Vec::new();
    for change in &accepted.edit.0 {
        match change {
            Change::Put { blocks: fresh, .. } => blocks.extend(fresh.iter().map(|f| f.id)),
            Change::Move { roots, .. } => blocks.extend(roots),
            Change::Type { spot, .. } => blocks.push(spot.block),
            _ => {}
        }
    }
    blocks
}

/// The same after a restart: of the blocks with their first lines those that stand next to where they were written.
fn found_again(page: &Page, touched: &Touched, accepted: &Accepted) -> Vec<BlockId> {
    let changes = &accepted.edit.0;
    let fresh = || changes.iter().filter_map(|c| if let Change::Put { blocks, .. } = c { Some(blocks) } else { None });
    let is_of_old_one = |change: &Change| match change {
        Change::Type { spot, .. } => !fresh().flatten().any(|f| f.id == spot.block),
        Change::Move { .. } => true,
        _ => false,
    };
    let old = touched.line.as_deref().filter(|_| changes.iter().any(is_of_old_one));
    let lines = old.into_iter().chain(fresh().flatten().map(|f| first_line(&f.text)));
    let row: Vec<&Arc<Block>> = page.blocks().collect();
    let mut found: Vec<usize> = Vec::new();
    for line in lines {
        let fits = |at: &usize| first_line(row[*at].text()) == line && !found.contains(at);
        // the first is the one next to where it was, the others follow it
        let next = found.last().and_then(|last| (last + 1..row.len()).find(fits));
        let nearest = || (0..row.len()).filter(fits).min_by_key(|at| at.abs_diff(touched.at));
        let one = next.or_else(nearest);
        found.extend(one);
    }
    if found.is_empty() && old.is_some() {
        found.extend(Some(touched.at).filter(|at| *at < row.len()));
    }
    found.into_iter().map(|at| row[at].id).collect()
}

fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or_default().trim()
}

pub(super) fn expects_rev(page: &Page, rev: Option<String>) -> Result<Option<Expects>> {
    match rev {
        None => Ok(None),
        Some(rev) if rev == report::rev(page) => Ok(Some(Expects::Page { page: page.id, print: print_of_page(page) })),
        Some(_) => {
            let rev = report::rev(page);
            let what = format!("the page has changed; it is at rev {rev} now");
            Err(Failure { rev: Some(rev), ..Failure::new(Code::Stale, what) })
        }
    }
}

pub(super) fn no_name(block: &str) -> Failure {
    Failure::new(Code::BadArgs, format!("`{block}` names no block: PAGE/POS~FP as a read prints it, or its id"))
}
pub(super) fn no_page(name: &str) -> Failure {
    Failure::new(Code::NotFound, format!("there is no page {name}"))
}
pub(super) fn no_block(id: &str) -> Failure {
    Failure::new(Code::NotFound, format!("no block has the id {id}"))
}
pub(super) fn gone() -> Failure {
    Failure::new(Code::Stale, "the block is gone")
}
/// It was called off, because that did not come.
pub(super) fn not_done(on: &WaitsFor) -> Failure {
    let what = match on {
        WaitsFor::Window => words::refused_window_owes(),
        WaitsFor::Page(_) => words::refused_no_answer(),
        WaitsFor::Backup | WaitsFor::File | WaitsFor::Plugin | WaitsFor::Reading => words::refused_called_off(),
    };
    Failure::new(Code::Busy, what)
}
pub(crate) fn until_read(graph: &Running) -> Result<Arc<Snapshot>> {
    let until = Instant::now() + READING;
    loop {
        let now = graph.snapshot();
        if !now.reading {
            return Ok(now);
        }
        if Instant::now() > until {
            return Err(busy());
        }
        sleep(Duration::from_millis(10));
    }
}

pub(super) fn busy() -> Failure {
    Failure::new(Code::Busy, "the graph does not answer; nothing was changed")
}
pub(super) fn uncertain(why: &str) -> Failure {
    Failure::new(Code::Uncertain, format!("{why}; read before you try again"))
}
fn cannot_read(news: &PageNews) -> Option<&str> {
    if let Some(ReadOnly::CannotRead(why)) = &news.read_only { Some(why) } else { None }
}
/// What went wrong after the wish was accepted: that it was not done is not true then.
pub(super) fn but_done(failure: Failure) -> Failure {
    if failure.code == Code::Uncertain { failure } else { uncertain("it was done, but what came of it can't be told") }
}
pub(super) fn not_in_file() -> Failure {
    uncertain("accepted, but not yet in the file")
}

pub(super) fn refusal(reason: Reason) -> Failure {
    let candidates = if let Reason::NameIsLinked { on, .. } = &reason { on.clone() } else { vec![] };
    let code = match reason {
        Reason::BreaksTine(_) => Code::Internal,
        Reason::CalledOff => Code::Busy,
        Reason::CannotLog | Reason::CannotReadBackup(_) | Reason::CannotWrite(..) | Reason::NoBackup(_) => {
            Code::NotSafe
        }
        Reason::ChangedSince(_) | Reason::NotAsAsked | Reason::PageChangedSince(_) => Code::Stale,
        Reason::NotInCell(ref it) if it.why == WhyNotInCell::Changed => Code::Stale,
        Reason::DoesNotReadBack | Reason::SaysOtherwiseThere { .. } | Reason::NoFreeId => {
            Code::Refused(Refusal::DoesNotReadBack)
        }
        Reason::NameIsAlias { .. }
        | Reason::NameIsTaken(_)
        | Reason::TitleIsTaken { .. }
        | Reason::OtherSyntax(_)
        | Reason::WouldMerge { .. } => Code::Refused(Refusal::PageExists),
        Reason::NameIsLinked { .. } => Code::Refused(Refusal::Confirmation), // `--yes` says it
        Reason::NoAnswer(_) => Code::Busy,
        Reason::LeadsNowhere
        | Reason::NoFile(_)
        | Reason::NoOldText
        | Reason::NoTemplate(_)
        | Reason::NotKept
        | Reason::PlaceIsGone { .. } => Code::NotFound,
        Reason::NoColumnName(_) | Reason::NoDate | Reason::NoNextTime(_) | Reason::NotInCell(_) => Code::BadArgs,
        Reason::NotKnown => Code::Uncertain,
        Reason::NotYet | Reason::OnlyCapitalsDiffer => Code::Refused(Refusal::NotBuilt),
        Reason::IsReferredTo(_) => Code::Refused(Refusal::BrokenRef),
        Reason::RenamesPage => Code::Refused(Refusal::RenamesPage),
        Reason::ReadOnly(..) => Code::Refused(Refusal::ReadOnly),
        Reason::OverProperties | Reason::WouldBeOfPage => Code::Refused(Refusal::WouldBeOfPage),
        Reason::CannotGoThere
        | Reason::CannotJoin(_)
        | Reason::ChangedByOthers
        | Reason::DaysKeepTheirNames
        | Reason::EmptyTemplate(_)
        | Reason::NewerStep { .. }
        | Reason::NoDay
        | Reason::NoHeading
        | Reason::NoName
        | Reason::NameLeftOut
        | Reason::NotAllowed
        | Reason::NotWhole
        | Reason::NothingAbove
        | Reason::NothingToUndo
        | Reason::NothingToRedo
        | Reason::NothingToUndoHere
        | Reason::NothingToRedoHere
        | Reason::StepIsGone
        | Reason::UndoneLater { .. }
        | Reason::SettingsBroken
        | Reason::TakenBack
        | Reason::TemplateIsTaken { .. }
        | Reason::TooLarge => Code::Refused(Refusal::CannotBeDone),
    };
    Failure { candidates, ..Failure::new(code, report::why(&reason)) }
}
