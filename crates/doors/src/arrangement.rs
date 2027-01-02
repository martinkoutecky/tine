//! How the windows of a graph are arranged, and which pages were visited last: kept on this device, in the graph's drawer,
//! so that they are there again after a restart (17, H5). It never travels with the graph.
use crate::Show;
use crate::habits::Habits;
use crate::pdf::PdfPlace;
use crate::windows::Json;
use crate::workspaces::{Lay, Names, Recent, Renamed, Woken, Workspace, Workspaces};
use page::Filters;
use serde::de::IgnoredAny;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};
use store::outside::Own;
use ts_rs::TS;

/// Where it lies in the drawer.
const FILE: &str = "windows";
/// The file is written at most so often.
const PAUSE: Duration = Duration::from_millis(500);

/// One window.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct Arrangement {
    pub left: SideBar,
    pub right: SideBar,
    /// What stands in the right side bar, from top to bottom.
    pub parked: Vec<Parked>,
    /// In the order of the leaves of `areas`; there is always one.
    pub splits: Vec<Split>,
    /// How they share the window: these stand side by side, from left to right.
    #[serde(default)]
    pub areas: Vec<Area>,
    /// The split the user was in last.
    pub here: usize,
    /// That one has the window for itself, for a while.
    #[serde(default)]
    pub filled: bool,
    /// What of the width the first split had in an older Tine, which knew two side by side.
    #[serde(default, skip_serializing)]
    #[ts(skip)]
    share: Option<f64>,
    /// How the lists of references were left that aren't as at first, the one touched last at the end.
    #[serde(default)]
    pub references: Vec<ReferencesOf>,
    /// Last reading places of PDFs opened in this graph, most recent last (never in the graph folder).
    #[serde(default)]
    pub pdfs: Vec<PdfPlace>,
    /// The sections with today that were folded or opened by hand, where no page arranges them.
    #[serde(default)]
    pub today: Vec<SectionLeft>,
    /// What was written in cells of tables and stands nowhere else yet (chapter 09).
    #[serde(default)]
    pub drafts: Vec<DraftLeft>,
    /// What only a later Tine knows. The window hands it back as it came.
    #[serde(flatten)]
    #[ts(skip)]
    later: BTreeMap<String, Json>,
}

/// It is offered again after a start, to be copied.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct DraftLeft {
    /// What its row and its column were called.
    pub row: String,
    pub field: String,
    pub text: String,
}

/// What shows with today (chapter 06), by its key (`page::TodaySection`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct SectionLeft {
    pub section: String,
    pub folded: bool,
}

impl Arrangement {
    /// It is more than one page that one could open again: several, or a way back, or something kept aside.
    fn says_something(&self) -> bool {
        let mut tabs = self.splits.iter().flat_map(|split| &split.tabs);
        let first = tabs.next();
        tabs.next().is_some() || !self.parked.is_empty() || first.is_some_and(|t| t.pinned || t.visits.len() > 1)
    }

    /// As the window can draw it, whoever has written it: an older Tine says nothing of `areas`.
    fn whole(mut self) -> Self {
        let count = self.splits.len();
        if Area::count(&self.areas) != Some(count) {
            self.areas = match self.share {
                Some(first) if count == 2 && (0.1..=0.9).contains(&first) => {
                    vec![Area::split(first), Area::split(1.0 - first)]
                }
                #[allow(clippy::cast_precision_loss)] // of a handful
                _ => vec![Area::split(1.0 / count as f64); count],
            };
        }
        self.here = self.here.min(count.saturating_sub(1));
        self
    }
}

/// The list of what links to this page (chapter 04).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct ReferencesOf {
    #[ts(as = "page::PageName")]
    pub page: String,
    /// `None`: by how long it is.
    pub folded: Option<bool>,
    /// The pages in it that are folded.
    #[ts(as = "Vec<page::PageName>")]
    pub pages: Vec<String>,
    /// Of a page that has nothing written on it, which could keep them.
    pub filters: Option<Filters>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct SideBar {
    pub open: bool,
    /// In pixels of the page.
    pub width: f64,
    /// The names of the sections that are folded.
    pub folded: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct Parked {
    #[serde(deserialize_with = "or_journal")]
    pub show: Show,
    /// As in `Visit`.
    #[serde(default)]
    pub kept: Option<String>,
    pub folded: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct Split {
    /// There is always one.
    pub tabs: Vec<Tab>,
    pub front: usize,
}

/// A part of the window: one split, or divided again, and then the other way: under a part that stands beside others these stand
/// one below the other, and so on in turns.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct Area {
    /// Of the room of what it stands in; those that stand there together have 1.
    pub share: f64,
    /// None: it is a split.
    pub areas: Vec<Area>,
}

impl Area {
    fn split(share: f64) -> Self {
        Area { share, areas: Vec::new() }
    }

    /// How many splits; `None`: the shares are none that one could draw, or a part stands alone where there should be several.
    fn count(all: &[Area]) -> Option<usize> {
        let whole: f64 = all.iter().map(|area| area.share).sum();
        if all.iter().any(|area| area.share <= 0.0 || area.areas.len() == 1) || (whole - 1.0).abs() > 0.01 {
            return None;
        }
        all.iter().map(|area| if area.areas.is_empty() { Some(1) } else { Area::count(&area.areas) }).sum()
    }
}

/// A tab with its own past.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct Tab {
    /// It stands first, and keeps its page.
    pub pinned: bool,
    /// Under how many others it stands in the column of tabs.
    #[serde(default)]
    pub level: usize,
    /// In that column those under it are not shown.
    #[serde(default)]
    pub folded: bool,
    pub visits: Vec<Visit>,
    /// The visit that is shown; those behind it can be gone forward to.
    pub at: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct Visit {
    #[serde(deserialize_with = "or_journal")]
    pub show: Show,
    /// Where the user was there, once he has left it.
    pub place: Option<Where>,
    /// How a view was left there, in its own words: nobody else reads them (22, O5).
    #[serde(default)]
    pub kept: Option<String>,
}

/// What a later Tine can show and this one doesn't costs one tab, not all of them. (A view it has costs nothing: it is kept.)
fn or_journal<'de, D: Deserializer<'de>>(from: D) -> Result<Show, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Said {
        Known(Show),
        Before(Before),
        Later(IgnoredAny),
    }
    /// As it was called when it was no view yet.
    #[derive(Deserialize)]
    enum Before {
        AllPages,
    }
    Ok(match Said::deserialize(from)? {
        Said::Known(show) => show,
        Said::Before(Before::AllPages) => Show::View { name: "all-pages".into(), about: None },
        Said::Later(_) => Show::Journal,
    })
}

/// Where the user was.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct Where {
    /// The topmost row on the screen.
    pub top: Line,
    /// Pixels of it that are above the edge.
    pub above: f64,
    /// The row with the cursor, and where in its text.
    pub cursor: Option<(Line, usize)>,
}

/// A row, said so that it is found again after a restart, when the blocks have other stamps.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct Line {
    #[ts(as = "page::PageName")]
    pub page: String,
    /// It stands in the foot of that page, a reference: the page it is on.
    #[serde(default)]
    #[ts(as = "Option<page::PageName>")]
    pub from: Option<String>,
    /// The how-manieth of the page's rows it was, or of those of the reference, and the words it had.
    pub row: usize,
    #[ts(type = "Print")]
    pub print: u64,
}

/// The inside of a window, without what the system draws around it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Size {
    pub width: f64,
    pub height: f64,
    pub maximized: bool,
}

/// One window as it is kept.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    pub arrangement: Option<Arrangement>,
    pub size: Option<Size>,
    /// The arrangement has a name.
    #[serde(default)]
    named: Option<Named>,
    /// Up to which number the arrangement has followed what was renamed; `None`: the window has not said anything of it yet.
    #[serde(skip)]
    heard: Option<u64>,
}

/// Which one of `Names` a window has, and the pages visited last in it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Named {
    key: u64,
    recent: Recent,
}

impl Kept {
    /// An arrangement that was put away; `None`: this Tine can't read it.
    pub(crate) fn read(text: &str, is_from_before: bool) -> Option<Arrangement> {
        let kept = Kept { arrangement: serde_json::from_str(text).ok(), ..Kept::default() };
        let kept = if is_from_before { kept.without_stamps() } else { kept };
        kept.arrangement.filter(|all| !all.splits.is_empty()).map(Arrangement::whole)
    }

    /// The blocks have other stamps since the program has started anew.
    fn without_stamps(mut self) -> Self {
        let Some(all) = &mut self.arrangement else { return self };
        let visits = all.splits.iter_mut().flat_map(|s| &mut s.tabs).flat_map(|t| &mut t.visits);
        for show in visits.map(|v| &mut v.show).chain(all.parked.iter_mut().map(|p| &mut p.show)) {
            if let Some(block) = show.block_mut() {
                block.block = None;
            }
        }
        self
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct File {
    windows: Vec<Kept>,
    recent: Vec<String>,
    /// An older Tine has not written it.
    #[serde(default)]
    habits: Habits,
}

/// Of each page, whether it has a file; `None`: it is not known yet.
type HasFile<'a> = &'a dyn Fn(&str) -> Option<bool>;

#[derive(Default)]
struct Now {
    /// By the number of the window.
    windows: BTreeMap<usize, Kept>,
    /// That of all windows without a name.
    recent: Recent,
    habits: Habits,
    /// The program ends: no window that goes is forgotten.
    stays: bool,
    /// All that have a name. Of one that a window has, `windows` tells how it is, and this only how it was put away last.
    names: Names,
    /// `names` is not written yet as it is.
    are_names_new: bool,
    /// What was renamed in this run, by its number.
    renamed: Vec<(u64, Vec<(String, String)>)>,
}

/// What came of the wish to go to another one.
pub(crate) enum Went {
    There,
    /// This window has it.
    IsIn(usize),
    /// It is no more, or this Tine can't read it: nothing has changed.
    Not,
}

impl Now {
    /// What is written in cells only is the window's: it goes along with him.
    fn drafts_of(&mut self, number: usize) -> Vec<DraftLeft> {
        let arrangement = self.windows.get_mut(&number).and_then(|kept| kept.arrangement.as_mut());
        arrangement.map(|all| std::mem::take(&mut all.drafts)).unwrap_or_default()
    }
    /// So they are in the file, whatever happens before the window tells them again.
    fn takes_drafts(&mut self, number: usize, drafts: Vec<DraftLeft>) {
        if let Some(all) = self.windows.get_mut(&number).and_then(|kept| kept.arrangement.as_mut()) {
            all.drafts.extend(drafts);
        }
    }
    fn recent_of(&mut self, number: usize) -> &mut Recent {
        match self.windows.get_mut(&number).and_then(|kept| kept.named.as_mut()) {
            Some(named) => &mut named.recent,
            None => &mut self.recent,
        }
    }
    fn key_of(&self, number: usize) -> Option<u64> {
        Some(self.windows.get(&number)?.named.as_ref()?.key)
    }
    fn whose(&self, key: u64) -> Option<usize> {
        self.windows.keys().copied().find(|number| self.key_of(*number) == Some(key))
    }
    fn last_rename(&self) -> u64 {
        self.renamed.last().map_or(0, |(number, _)| *number)
    }
    fn missed_since(&self, heard: u64) -> Vec<Vec<(String, String)>> {
        self.renamed.iter().filter(|(number, _)| *number > heard).map(|(_, pages)| pages.clone()).collect()
    }
    /// What this window has goes to those without a window. One without a name gets this one, unless there is nothing in it that one
    /// would come back for. Answers with its key.
    fn puts_away(&mut self, number: usize, first: Option<&str>, has_file: HasFile) -> Option<u64> {
        let kept = self.windows.get_mut(&number)?;
        let (named, arrangement, heard) = (kept.named.take(), kept.arrangement.take(), kept.heard.take());
        let (key, mut recent) = match named {
            Some(Named { key, recent }) => (key, recent),
            None if arrangement.as_ref().is_some_and(Arrangement::says_something) => {
                (self.names.begin(first?, Recent::default()), self.recent.clone())
            }
            None => return None,
        };
        recent.notes_files(has_file);
        self.names.get(key)?.recent = recent;
        if let Some((arrangement, heard)) = arrangement.zip(heard) {
            let missed = self.missed_since(heard);
            self.names.lay(key, &arrangement, missed, true);
        } // else the window has not said anything of it since it was woken
        self.are_names_new = true;
        Some(key)
    }
}

/// Those of one graph.
pub(crate) struct Arrangements {
    before: Vec<Kept>,
    now: Arc<Mutex<Now>>,
    changed: mpsc::Sender<()>,
    write: Arc<dyn Fn() + Send + Sync>,
}

impl Arrangements {
    /// What cannot be read counts as nothing.
    pub(crate) fn of(own: Own) -> Self {
        let file = own.remembered(FILE).and_then(|bytes| serde_json::from_slice::<File>(&bytes).ok());
        let File { windows, recent, habits } = file.unwrap_or_default();
        let mut names = Names::read(&own);
        let mut windows: Vec<Kept> = windows.into_iter().map(Kept::without_stamps).collect();
        for kept in &mut windows {
            // the names are written first: one that isn't there was deleted
            kept.named.take_if(|named| names.get(named.key).is_none());
            if let (Some(Named { key, recent }), Some(arrangement)) = (&kept.named, &kept.arrangement) {
                names.lay(*key, arrangement, vec![], false);
                names.get(*key).expect("just found").recent = recent.clone();
            }
        }
        let now = Arc::new(Mutex::new(Now { recent: Recent::of(recent), habits, names, ..Now::default() }));
        let one_at_a_time = Mutex::new(());
        let (of, unopened) = (now.clone(), windows.clone());
        let write: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            let _held = one_at_a_time.lock();
            let (file, names) = {
                let mut now = lock(&of);
                // only the box for captures was opened: at the next start they come all the same
                let is_untouched = now.windows.is_empty();
                let names = std::mem::take(&mut now.are_names_new).then(|| now.names.bytes());
                let file = File {
                    windows: if is_untouched { unopened.clone() } else { now.windows.values().cloned().collect() },
                    recent: now.recent.pages.clone(),
                    habits: now.habits.clone(),
                };
                (file, names)
            };
            // What has gone to sleep stands there before the window tells of another: cut off in between, nothing is lost.
            if names.is_some_and(|bytes| !Names::write(&own, &bytes)) {
                lock(&of).are_names_new = true;
                return;
            }
            let bytes = serde_json::to_vec(&file).expect("it is JSON");
            // Nothing of the user's text hangs on it: with a full disk he has the old arrangement.
            let _ = own.remember(FILE, &bytes);
        });
        let (changed, changes) = mpsc::channel();
        let writes = write.clone();
        let of = now.clone();
        thread::spawn(move || keep_up(&changes, &|| lock(&of).are_names_new, &*writes));
        Arrangements { before: windows, now, changed, write }
    }

    /// Those with names could not be read: true for the first that asks.
    pub(crate) fn tells_unread(&self) -> bool {
        lock(&self.now).names.tells_unread()
    }

    pub(crate) fn of_window(&self, number: usize) -> Option<Arrangement> {
        lock(&self.now).windows.get(&number)?.arrangement.clone().map(Arrangement::whole)
    }

    pub(crate) fn recent(&self, number: usize) -> Vec<String> {
        self.with_recent(number, |pages| pages)
    }
    /// As `with_workspaces`.
    pub(crate) fn with_recent<T>(&self, number: usize, tell: impl FnOnce(Vec<String>) -> T) -> T {
        let mut now = lock(&self.now);
        tell(now.recent_of(number).pages.clone())
    }

    pub(crate) fn set(&self, number: usize, kept: Kept) {
        lock(&self.now).windows.insert(number, kept);
    }

    /// `of`: the one that the window had when it said this, and it had followed what was renamed up to there. What is said of one that
    /// another window has by now, or of none that there is, comes too late.
    pub(crate) fn arranged(&self, number: usize, of: Option<u64>, renames: u64, arrangement: Arrangement) {
        let mut now = lock(&self.now);
        let here = now.key_of(number);
        if here == of {
            let kept = now.windows.entry(number).or_default();
            (kept.arrangement, kept.heard) = (Some(arrangement), Some(renames));
        } else if let Some(key) = of.filter(|key| now.whose(*key).is_none()) {
            let missed = now.missed_since(renames);
            now.names.lay(key, &arrangement, missed, true);
            now.are_names_new = true;
        }
        drop(now);
        let _ = self.changed.send(());
    }

    pub(crate) fn sized(&self, number: usize, size: Size) {
        let mut now = lock(&self.now);
        let before = &mut now.windows.entry(number).or_default().size;
        // The size it had is wanted again when it fills the screen no more.
        *before = Some(match *before {
            Some(before) if size.maximized => Size { maximized: true, ..before },
            _ => size,
        });
        drop(now);
        let _ = self.changed.send(());
    }

    /// In the one that the window had when it said so.
    pub(crate) fn visited(&self, number: usize, of: Option<u64>, page: String) {
        let mut now = lock(&self.now);
        if now.key_of(number) == of {
            now.recent_of(number).visited(page);
        } else if let Some(one) = of.and_then(|key| now.names.get(key)) {
            one.recent.visited(page);
            now.are_names_new = true;
        }
        let _ = self.changed.send(());
    }

    pub(crate) fn deleted(&self, page: &str) {
        self.in_all(|recent| recent.deleted(page));
        lock(&self.now).habits.deleted(page);
    }

    /// Every file has been read: what was deleted since the last time leaves the pages visited last.
    pub(crate) fn all_read(&self, has_file: HasFile) {
        self.in_all(|recent| recent.without_deleted(has_file));
    }

    fn in_all(&self, does: impl Fn(&mut Recent)) {
        let mut now = lock(&self.now);
        let Now { windows, recent, names, .. } = &mut *now;
        let of_windows = windows.values_mut().filter_map(|kept| Some(&mut kept.named.as_mut()?.recent));
        of_windows.chain([recent]).for_each(&does);
        let mut is_new = false;
        for one in names.all() {
            let before = one.recent.clone();
            does(&mut one.recent);
            is_new |= one.recent != before;
        }
        now.are_names_new |= is_new;
        drop(now);
        let _ = self.changed.send(());
    }

    /// These pages have the second name now. Every window says so, one after the other, and the first is enough. Answers with the
    /// pages visited last in this one.
    pub(crate) fn renamed(&self, number: usize, times: u64, pages: &Renamed) -> Vec<String> {
        let mut now = lock(&self.now);
        if times > now.last_rename() {
            now.renamed.push((times, pages.to_vec()));
            now.habits.renamed(pages);
            now.recent.renamed(pages);
            now.windows.values_mut().filter_map(|kept| kept.named.as_mut()).for_each(|n| n.recent.renamed(pages));
            now.names.renamed(pages);
            now.are_names_new = true;
            let _ = self.changed.send(());
        }
        now.recent_of(number).pages.clone()
    }

    // --- those with a name

    pub(crate) fn workspaces(&self, number: usize) -> Workspaces {
        self.with_workspaces(number, |all| all)
    }
    /// `tell` is called before anything can change, so what is said last is what is so.
    pub(crate) fn with_workspaces<T>(&self, number: usize, tell: impl FnOnce(Workspaces) -> T) -> T {
        let now = lock(&self.now);
        let all = now.names.iter().map(|one| Workspace {
            key: one.key,
            name: one.name.clone(),
            is_open: now.whose(one.key).is_some(),
        });
        tell(Workspaces { here: now.key_of(number), all: all.collect() })
    }

    /// What is open in this window has a name from now on.
    pub(crate) fn named(&self, number: usize, name: &str) {
        let mut now = lock(&self.now);
        if let Some(key) = now.key_of(number) {
            now.names.rename(key, name);
        } else {
            let recent = now.recent.clone();
            let key = now.names.begin(name, recent.clone());
            let kept = now.windows.entry(number).or_default();
            kept.named = Some(Named { key, recent });
            if let (Some(arrangement), Some(heard)) = (kept.arrangement.clone(), kept.heard) {
                let missed = now.missed_since(heard);
                now.names.lay(key, &arrangement, missed, true);
            }
        }
        self.names_are_new(now);
    }

    pub(crate) fn rename_workspace(&self, key: u64, name: &str) {
        let mut now = lock(&self.now);
        now.names.rename(key, name);
        self.names_are_new(now);
    }

    /// If a window has it, what is open there stays, and the pages visited there are the latest of those without a name.
    pub(crate) fn delete_workspace(&self, key: u64) {
        let mut now = lock(&self.now);
        now.names.delete(key);
        let kept = now.whose(key).and_then(|number| now.windows.get_mut(&number));
        if let Some(Named { recent, .. }) = kept.and_then(|kept| kept.named.take()) {
            recent.pages.into_iter().rev().for_each(|page| now.recent.visited(page));
        }
        self.names_are_new(now);
    }

    /// Another one, empty.
    pub(crate) fn begin_workspace(
        &self,
        number: usize,
        name: &str,
        first: &str,
        has_file: HasFile,
        tell: impl FnOnce(Woken),
    ) {
        let mut now = lock(&self.now);
        let drafts = now.drafts_of(number);
        let left = now.puts_away(number, Some(first), has_file);
        let key = now.names.begin(name, Recent::default());
        let kept = now.windows.entry(number).or_default();
        kept.named = Some(Named { key, recent: Recent::default() });
        now.takes_drafts(number, drafts);
        let renames = now.last_rename();
        tell(Woken { key, left, arrangement: None, is_from_before: false, renamed: vec![], renames, recent: vec![] });
        self.names_are_new(now);
    }

    /// `tell` is called before anything else can be told that window of what was renamed.
    pub(crate) fn go(&self, number: usize, to: u64, first: &str, has_file: HasFile, tell: impl FnOnce(Woken)) -> Went {
        let mut now = lock(&self.now);
        if let Some(other) = now.whose(to) {
            return if other == number { Went::There } else { Went::IsIn(other) };
        }
        let Some(Lay { arrangement, is_from_before, renamed, mut recent }) = now.names.wake(to) else {
            return Went::Not;
        };
        recent.without_deleted(has_file);
        let drafts = now.drafts_of(number);
        let left = now.puts_away(number, Some(first), has_file);
        now.names.get(to).expect("just found").recent = recent.clone();
        // it is this one before the window goes on with the other
        let pages = recent.pages.clone();
        let kept = now.windows.entry(number).or_default();
        (kept.named, kept.arrangement) = (Some(Named { key: to, recent }), arrangement.clone());
        now.takes_drafts(number, drafts);
        let renames = now.last_rename();
        tell(Woken { key: to, left, arrangement, is_from_before, renamed, renames, recent: pages });
        self.names_are_new(now);
        Went::There
    }

    fn names_are_new(&self, mut now: MutexGuard<'_, Now>) {
        now.are_names_new = true;
        drop(now);
        let _ = self.changed.send(());
    }

    /// Of the names found for these words he took this one.
    pub(crate) fn chose(&self, typed: &str, name: String) {
        lock(&self.now).habits.chose(typed, name);
        let _ = self.changed.send(());
    }

    pub(crate) fn habits_for(&self, typed: &str) -> Vec<String> {
        lock(&self.now).habits.for_words(typed)
    }

    pub(crate) fn forget_habits(&self) {
        lock(&self.now).habits = Habits::default();
        let _ = self.changed.send(());
    }

    pub(crate) fn stay(&self) {
        lock(&self.now).stays = true;
    }

    /// The windows there were last, to be opened again: at the start those of the time before.
    pub(crate) fn begins(&self) -> Vec<Kept> {
        let mut now = lock(&self.now);
        now.stays = false;
        let last = std::mem::take(&mut now.windows);
        if last.is_empty() { arranged(self.before.clone()) } else { arranged(last.into_values()) }
    }

    /// The last one stays, to be there at the next start; of the others only what has a name.
    pub(crate) fn closed(&self, number: usize, last: bool, has_file: HasFile) {
        {
            let mut now = lock(&self.now);
            if !last && !now.stays {
                now.puts_away(number, None, has_file);
                now.windows.remove(&number);
            }
        }
        (self.write)();
    }
}

fn lock(now: &Mutex<Now>) -> MutexGuard<'_, Now> {
    now.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A window that was closed before it had shown anything is none to come back, unless its name was made for it.
fn arranged(windows: impl IntoIterator<Item = Kept>) -> Vec<Kept> {
    windows.into_iter().filter(|kept| kept.arrangement.is_some() || kept.named.is_some()).collect()
}

/// At once what concerns a name; all else, which comes with each step, after a pause.
fn keep_up(changes: &Receiver<()>, is_urgent: &dyn Fn() -> bool, write: &dyn Fn()) {
    while changes.recv().is_ok() {
        let until = Instant::now() + PAUSE;
        while !is_urgent() && changes.recv_timeout(until.saturating_duration_since(Instant::now())).is_ok() {}
        while changes.try_recv().is_ok() {}
        write();
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_types, clippy::disallowed_methods)] // what other versions have written has other shapes; and a folder to try in
mod tests {
    use super::*;
    use crate::{About, Zoomed};
    use serde_json::{Value as Json, json};

    fn read(shown: &[Json], parked: &Json) -> Arrangement {
        let tabs: Vec<Json> = shown.iter().map(|v| json!({"pinned": false, "visits": [v], "at": 0})).collect();
        let bar = json!({"open": true, "width": 240.0, "folded": []});
        let arrangement = json!({
            "left": bar, "right": bar, "parked": [parked],
            "splits": [{"tabs": tabs, "front": 0}], "here": 0, "share": 0.5,
        });
        again(&json!({"arrangement": arrangement, "size": null}))
    }
    fn again(kept: &Json) -> Arrangement {
        serde_json::from_str::<Kept>(&kept.to_string()).unwrap().without_stamps().arrangement.unwrap()
    }
    fn beans(block: Option<authority::BlockId>) -> Zoomed {
        Zoomed { page: "Garden".into(), nth: 3, print: 7, id: None, words: "beans".into(), block }
    }

    /// A block has another stamp after a restart, which may be that of another block; and a tab of a later Tine is a tab.
    #[test]
    fn what_was_shown_is_read_again() {
        let block = json!({"page": "Garden", "nth": 3, "print": 7, "words": "beans", "block": 12});
        let shown = [
            json!({"show": {"Block": block}, "place": null}),
            json!({"show": {"Query": "later"}, "place": null}),
            json!({"show": "AllPages", "place": null}),
            json!({"show": {"View": {"name": "map", "about": {"Block": block}}}, "place": null, "kept": "x 3"}),
        ];
        let all = read(&shown, &json!({"show": "AllPages", "folded": true}));
        let shown: Vec<&Show> = all.splits[0].tabs.iter().map(|t| &t.visits[0].show).collect();
        let all_pages = Show::View { name: "all-pages".into(), about: None };
        let map = Show::View { name: "map".into(), about: Some(About::Block(beans(None))) };
        assert_eq!(shown, [&Show::Block(beans(None)), &Show::Journal, &all_pages, &map]);
        assert_eq!(all.splits[0].tabs[3].visits[0].kept.as_deref(), Some("x 3"));
        assert_eq!(all.parked[0].show, all_pages);
    }

    /// What a later Tine's view is about is not understood, and not lost: written and read as often as one likes, by this one
    /// and then by one that knows it.
    #[test]
    fn what_only_a_later_tine_knows_is_kept() {
        let about = json!({"File": {"at": ["a.pdf", 3, 0.5, null, true]}});
        let parked = json!({"show": {"View": {"name": "pdf", "about": about}}, "folded": false, "kept": "page 7"});
        let mut all = read(&[json!({"show": "Journal", "place": null})], &parked);
        for _ in 0..2 {
            let Show::View { name, about: Some(About::Later(text)) } = &all.parked[0].show else { panic!("{all:?}") };
            assert_eq!((name.as_str(), all.parked[0].kept.as_deref()), ("pdf", Some("page 7")));
            assert_eq!(serde_json::from_str::<Json>(text).unwrap(), about);
            all = again(&json!({"arrangement": all, "size": null}));
        }
        let known = json!({"View": {"name": "map", "about": {"Later": "{\"Page\":\"Oak\"}"}}});
        let all = read(&[json!({"show": known, "place": null})], &parked);
        let oak = Show::View { name: "map".into(), about: Some(About::Page("Oak".into())) };
        assert_eq!(all.splits[0].tabs[0].visits[0].show, oak);
    }

    /// Two side by side with a share is all that an older Tine wrote; what doesn't fit together is drawn in equal parts.
    #[test]
    fn how_the_splits_stand_is_read_whoever_wrote_it() {
        let bar = json!({"open": true, "width": 240.0, "folded": []});
        let split =
            json!({"tabs": [{"pinned": false, "visits": [{"show": "Journal", "place": null}], "at": 0}], "front": 0});
        let of = |count: usize, more: Json| {
            let mut all =
                json!({"left": bar, "right": bar, "parked": [], "splits": vec![split.clone(); count], "here": 1});
            all.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            again(&json!({"arrangement": all, "size": null})).whole()
        };
        let shares = |all: &Arrangement| all.areas.iter().map(|area| area.share).collect::<Vec<_>>();
        assert_eq!(shares(&of(2, json!({"share": 0.25}))), [0.25, 0.75]);
        assert_eq!(shares(&of(2, json!({"share": 7.0}))), [0.5, 0.5]);
        assert_eq!(shares(&of(1, json!({"share": 0.25}))), [1.0]);
        assert_eq!(of(1, json!({"share": 0.25})).here, 0);

        let leaf = |share: f64| json!({"share": share, "areas": []});
        let areas = json!([leaf(0.4), {"share": 0.6, "areas": [leaf(0.3), leaf(0.7)]}]);
        let all = of(3, json!({"areas": areas, "filled": true}));
        assert_eq!((serde_json::to_value(&all.areas).unwrap(), all.filled), (areas.clone(), true));
        let all = again(&json!({"arrangement": all, "size": null})).whole();
        assert_eq!(serde_json::to_value(&all.areas).unwrap(), areas);
        assert_eq!(shares(&of(2, json!({"areas": areas}))), [0.5, 0.5]); // another number of splits
        assert_eq!(shares(&of(2, json!({"areas": [leaf(1.5), leaf(-0.5)]}))), [0.5, 0.5]);
    }

    // --- those with a name

    fn shows(pages: &[&str]) -> Arrangement {
        let shown: Vec<Json> = pages.iter().map(|p| json!({"show": {"Page": p}, "place": null})).collect();
        read(&shown, &json!({"show": {"Page": pages[0]}, "folded": true}))
    }
    fn pages(all: &Arrangement) -> Vec<String> {
        let of = |tab: &Tab| match &tab.visits[0].show {
            Show::Page(name) => name.clone(),
            other => format!("{other:?}"),
        };
        all.splits[0].tabs.iter().map(of).collect()
    }
    fn two(all: &[(&str, &str)]) -> Vec<(String, String)> {
        all.iter().map(|(old, new)| ((*old).into(), (*new).into())).collect()
    }
    fn has_all(_: &str) -> Option<bool> {
        Some(true)
    }
    fn goes(all: &Arrangements, number: usize, to: u64) -> Option<Woken> {
        let mut woken = None;
        all.go(number, to, "Default", &has_all, |it| woken = Some(it));
        woken
    }
    #[test]
    fn each_is_as_it_was_left_and_follows_each_rename_once() {
        let folder = std::env::temp_dir().join(format!("tine-names-{}", store::outside::new_id()));
        let (graph, drawers) = (folder.join("graph"), folder.join("drawers"));
        [&graph, &drawers].into_iter().for_each(|made| std::fs::create_dir_all(made).unwrap());
        let running = authority::Running::open(&graph, &drawers, true).unwrap();
        let own = running.own().clone();
        let all = Arrangements::of(own.clone());
        all.arranged(1, None, 0, shows(&["A", "B"]));
        all.visited(1, None, "A".into());
        all.named(1, "Writing");
        let mut admin = None;
        all.begin_workspace(1, "Admin", "Default", &has_all, |it| admin = Some(it));
        let (writing, admin) = (admin.as_ref().unwrap().left.unwrap(), admin.unwrap().key);
        assert_eq!(all.recent(1), [""; 0], "a new one has been nowhere");
        // the letters before the change are told a moment later
        all.arranged(1, Some(writing), 0, shows(&["A", "B", "C"]));
        for number in [1, 2, 3] {
            all.renamed(number, 1, &two(&[("A", "A/B"), ("A/B", "A/B/B")])); // each window says so
        }
        all.renamed(1, 2, &two(&[("B", "D")]));
        all.arranged(1, Some(admin), 2, shows(&["X"]));
        let woken = goes(&all, 1, writing).unwrap();
        assert_eq!(pages(woken.arrangement.as_ref().unwrap()), ["A", "B", "C"]);
        assert_eq!(woken.renamed, [two(&[("A", "A/B"), ("A/B", "A/B/B")]), two(&[("B", "D")])]);
        assert_eq!((woken.recent, woken.left, woken.renames), (vec!["A/B".to_owned()], Some(admin), 2));
        // what comes too late of one that another window has changes nothing
        assert!(goes(&all, 2, admin).is_some());
        all.arranged(1, Some(admin), 2, shows(&["late"]));
        assert_eq!(pages(&all.of_window(2).unwrap()), ["X"]);
        assert!(matches!(all.go(1, admin, "", &has_all, |_| panic!("it is in the other")), Went::IsIn(2)));
        // after a start each is there again, asleep or not
        all.arranged(1, Some(writing), 2, shows(&["A/B"]));
        all.closed(2, false, &has_all);
        let all = Arrangements::of(own);
        assert_eq!(all.begins().len(), 1);
        let names = all.workspaces(1).all;
        assert_eq!(names.iter().map(|one| one.name.as_str()).collect::<Vec<_>>(), ["Admin", "Writing"]);
        assert!(goes(&all, 7, admin).unwrap().is_from_before);
    }

    #[test]
    fn what_was_deleted_while_it_slept_is_not_among_the_last_pages() {
        let all = Arrangements::of(Own::default());
        all.arranged(1, None, 0, shows(&["A", "B"]));
        ["linked only", "gone", "stays"].into_iter().for_each(|page| all.visited(1, None, page.into()));
        all.begin_workspace(1, "Admin", "Default", &|page| Some(page != "linked only"), |_| ());
        let key = all.workspaces(1).all[1].key;
        let mut recent = vec![];
        all.go(1, key, "Default", &|page| Some(page == "stays"), |woken| recent = woken.recent);
        assert_eq!(recent, ["stays", "linked only"]);
    }

    #[test]
    fn one_without_a_name_is_kept_only_if_there_is_something_in_it() {
        let all = Arrangements::of(Own::default());
        all.named(9, "Writing");
        let writing = all.workspaces(9).here.unwrap();
        all.closed(9, false, &has_all);
        all.arranged(
            1,
            None,
            0,
            again(&json!({"arrangement": serde_json::to_value(shows(&["A", "B"])).unwrap(), "size": null})),
        );
        let default = goes(&all, 1, writing).unwrap().left.unwrap();
        let mut one = shows(&["A"]);
        one.parked.clear();
        all.arranged(2, None, 0, one);
        assert_eq!(goes(&all, 2, default).unwrap().left, None, "one page and nothing behind it");
        assert_eq!(all.workspaces(1).all.iter().find(|one| one.key == default).unwrap().name, "Default");
        all.delete_workspace(writing);
        assert_eq!((all.workspaces(1).here, all.workspaces(1).all.len()), (None, 1));
        assert!(matches!(all.go(1, writing, "Default", &has_all, |_| ()), Went::Not));
    }

    #[test]
    fn what_a_later_tine_has_written_stays() {
        let mut all = serde_json::to_value(shows(&["A"])).unwrap();
        all.as_object_mut().unwrap().insert("map".into(), json!({"zoom": [1, 2.5, null, "x"]}));
        let text = serde_json::to_string(&all).unwrap();
        let read = Kept::read(&text, true).unwrap();
        assert_eq!(serde_json::to_value(&read).unwrap()["map"], all["map"]);
    }
}
