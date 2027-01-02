//! Publishing (chapter 15, N11): which pages, drawn by `facts` from a view without the others, with their files, into a folder by
//! `outside::Site`. It is written whole or not at all, and just before it takes its place the graph is asked once more.
use crate::device::{Device, InLanguage};
use crate::windows::Windows;
use crate::words;
use authority::{Connection, News, PageId, Running, Snapshot, Told};
use facts::{
    AllOfIt, Answer, AnswerLabels, AskedQuery, Attachment, Attachments, Clock, Drawn, Found, Lists, NotPublished,
    PrintLabels, Publication, Question, Selected, Site, SiteWords, Whole, ask,
};
use page::{GroupBy, ReadOnly};
use queries::{LeftOut, NotRun, WhyLeftOut};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Error, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime};
use store::outside::{self, NoSite};
use ts_rs::TS;

/// Where it is to lie.
#[derive(Clone, Debug)]
pub(crate) enum Place {
    /// In this folder outside of all graphs.
    Outside(PathBuf),
    /// Of a query: in the graph's own folder for those. `replaces`: also if there is one.
    InGraph { replaces: bool },
}

#[derive(Clone, Debug)]
pub(crate) struct Publishing {
    pub selected: Selected,
    /// The pages he has seen in a list before; if there are others by now, nothing is written.
    pub seen: Option<BTreeSet<PageId>>,
    pub place: Place,
    /// Of the folder, and of the site.
    pub name: String,
    pub comments: bool,
    /// By which the pages were found, if the readers are to see it.
    pub query: Option<String>,
    /// Beside the plain pages goes what makes a reading Tine of them in a browser (`LIVE`).
    pub is_live: bool,
    /// All files that belong to the pages, together, in MiB.
    pub most: u64,
    pub language: InLanguage,
}

/// What came of it, for him who publishes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
pub struct PublishedSite {
    /// The folder with `index.html`.
    pub folder: String,
    pub pages: usize,
    /// Not marked, but the word "public" stands in their first lines.
    pub doubtful: Vec<String>,
    /// Those that weren't in the site that stood there.
    pub new: Vec<String>,
    /// Meant, but marked as private.
    pub private: Vec<String>,
    pub missing: Vec<String>,
    pub too_large: Vec<String>,
}

/// Nothing was written, and what was there is as it was.
#[derive(Debug)]
pub(crate) enum NotDone {
    Not(NotPublished),
    NoSite(PathBuf, NoSite),
    /// The folder in which that of the site was to be made.
    NoParent(PathBuf),
    IsThere(PathBuf),
    TooMuch {
        most: u64,
        file: String,
        size: u64,
    },
    /// Since he saw the list, or again and again while the site was written.
    Changed,
    NoAnswer(Unasked),
    NothingFound,
}

/// Why nobody knows all that the query finds.
#[derive(Debug)]
pub(crate) enum Unasked {
    NotRun(NotRun),
    LeftOut(LeftOut),
    NotAllOfIt,
}

/// What the window's build made for a published site (`ui/vite.config.ts`): ways and bytes. The program has it, and sets it at its start;
/// in tests there is none.
pub type LiveFiles = Vec<(String, Cow<'static, [u8]>)>;
static LIVE: OnceLock<fn() -> LiveFiles> = OnceLock::new();
pub fn publishes_with(files: fn() -> LiveFiles) {
    LIVE.get_or_init(|| files);
}
/// The folder in the site for all that only the live site needs.
const LIVE_IN: &str = "live";
const LIVE_PAGE: &str = "live/index.html";

/// What its worker reads beside the material (ui/src/channel/live/worker.ts).
#[derive(Serialize)]
struct LiveSite<'a> {
    name: &'a str,
    version: &'a str,
    language: InLanguage,
    device: Device,
}

const MIB: u64 = 1 << 20;
/// So much, in MiB, a site's files may take unless he says otherwise: nobody is surprised by a folder that fits on no host.
pub(crate) const USUAL_MOST: u64 = 200;
/// A drawing that stands in a page itself is no larger.
const DRAWN: u64 = 4 * MIB;
const STYLES: [&str; 4] = [
    include_str!("../../../ui/src/shell/look.css"),
    include_str!("../../../ui/src/surface/glass/glass.css"),
    include_str!("../../../ui/src/shell/print.css"),
    include_str!("site.css"),
];

/// Of the graph, written by its user for the site (Q-SITE-FILES): nobody reads it here.
const OWN_STYLE: &str = "logseq/export.css";

/// So often a site is written anew because something changed meanwhile.
const ROUNDS: usize = 4;
/// So long a site that goes into the graph waits for the copy before the first write; other commands wait for their files as long.
const PATIENCE: Duration = Duration::from_secs(10);

/// What goes out is as the graph is at the end: before the site takes its place, everything is read once more, and if the graph
/// is not as it was when this began, or a file that stands in the site is another one, it is written anew. `folder`: of the
/// graph. `wish`: what is wanted, by the graph as it is then.
pub(crate) fn publish<E: From<NotDone>>(
    graph: &Running,
    folder: &Path,
    mut wish: impl FnMut() -> Result<Publishing, E>,
) -> Result<PublishedSite, E> {
    reads_afresh(graph)?;
    for _ in 0..ROUNDS {
        let began = graph.snapshot();
        let wanted = wish()?;
        let Some((site, files, published)) = write(graph, &began, folder, &wanted)? else { continue };
        let no_site = |why| NotDone::NoSite(PathBuf::from(&published.folder), why);
        site.flush().map_err(|error| no_site(NoSite::Cannot(error)))?;
        reads_afresh(graph)?;
        let is_same = |(file, then): (&String, &FileThen)| file_now(graph, file) == Some(*then);
        if graph.snapshot().is_as(&began) && files.iter().all(is_same) {
            site.finish().map_err(no_site)?;
            return Ok(published);
        }
    }
    Err(NotDone::Changed.into())
}

/// Its size and its time.
type FileThen = (u64, SystemTime);
type Files = BTreeMap<String, FileThen>;

fn file_now(graph: &Running, file: &str) -> Option<FileThen> {
    graph.part(file, 0, 0).map(|now| (now.size, now.time))
}

/// What `selected` is of the graph, by this moment of it.
fn publication(
    running: &Running,
    graph: &Snapshot,
    selected: &Selected,
    comments: bool,
) -> Result<Publication, NotDone> {
    let no_text = no_text(running);
    AllOfIt { graph, no_text: &no_text }.publication(selected, comments).map_err(NotDone::Not)
}

pub(crate) fn no_text(graph: &Running) -> BTreeSet<PageId> {
    let read_only = graph.standing().read_only.into_iter();
    read_only.filter(|(_, why)| *why == ReadOnly::NoText).map(|(page, _)| page).collect()
}

/// The names of those that don't stand in the site in this folder.
fn new_in(target: &Path, publication: &Publication) -> Vec<String> {
    let there = outside::ways_of_site(target);
    let each = publication.ways().zip(&publication.pages);
    each.filter(|(way, _)| !there.contains(way)).map(|(_, (_, name))| name.clone()).collect()
}

/// Of a query's site only the name counts.
fn target(folder: &Path, place: &Place, name: &str) -> PathBuf {
    match place {
        Place::Outside(parent) => parent.join(name),
        Place::InGraph { .. } => folder.join("published-queries").join(name),
    }
}

/// All of it, but nobody sees it yet; the files that stand in it, as they were then. `None`: one of them changed meanwhile.
fn write(
    running: &Running,
    graph: &Snapshot,
    folder: &Path,
    wanted: &Publishing,
) -> Result<Option<(outside::Site, Files, PublishedSite)>, NotDone> {
    let Publishing { selected, seen, place, name, comments, query, is_live, most, language } = wanted;
    let publication = publication(running, graph, selected, *comments)?;
    if seen.as_ref().is_some_and(|seen| *seen != publication.pages.iter().map(|(page, _)| *page).collect()) {
        return Err(NotDone::Changed);
    }
    let target = target(folder, place, name);
    let begun = match place {
        Place::Outside(parent) if !parent.is_absolute() || !parent.is_dir() => {
            return Err(NotDone::NoParent(parent.clone()));
        }
        Place::Outside(parent) => outside::site(&crate::places::drawers().unwrap_or_default(), folder, parent, name),
        Place::InGraph { replaces: false } if target.exists() => return Err(NotDone::IsThere(target)),
        Place::InGraph { .. } if !running.is_copied_within(PATIENCE) => {
            return Err(NotDone::NoSite(target, NoSite::Cannot(Error::other(words::diagnostic_not_copied(*language)))));
        }
        Place::InGraph { .. } => outside::site_of_query(folder, name),
    };
    let no_site = |why| NotDone::NoSite(target.clone(), why);
    let failed = |error| NotDone::NoSite(target.clone(), NoSite::Cannot(error));
    let mut written = begun.map_err(no_site)?;
    let words = words_of(*language);
    let clock = Clock { now: Running::now(), since_1970: Running::since_1970 };
    let query = query.as_deref();
    let beside = OfGraph { graph: running, seen: RefCell::default() };
    let has_own_style = matches!(beside.of(OWN_STYLE), Attachment::Copied);
    let comments = *comments;
    let live_files = LIVE.get().filter(|_| *is_live);
    let live = live_files.map(|_| LIVE_PAGE);
    let site = Site { publication: &publication, name, clock, words: &words, comments, query, has_own_style, live };
    let drawn = site.draw(&beside, &mut |way, text| written.put(way, &mut text.as_bytes())).map_err(failed)?;
    written.put(facts::STYLE, &mut style().as_bytes()).map_err(failed)?;
    if let Some(files) = live_files {
        // how Tine is set on this computer is nobody's business
        let device = Device {
            pinyin: *language == InLanguage::Chinese,
            workspaces: false,
            help_button: false,
            ..Device::default()
        };
        let live = LiveSite { name, version: crate::places::VERSION, language: *language, device };
        let json = |what: serde_json::Result<String>| what.expect("it can be written as JSON").into_bytes();
        let own = [
            ("pages.json", json(serde_json::to_string(&drawn.material))),
            ("site.json", json(serde_json::to_string(&live))),
        ];
        let own = own.map(|(way, bytes)| (way.to_owned(), Cow::Owned(bytes)));
        for (way, bytes) in files().into_iter().chain(own) {
            let way = format!("{LIVE_IN}/{way}");
            if way.starts_with(facts::FORMULAS) && !drawn.has_formulas {
                continue;
            }
            let bytes = if way == LIVE_PAGE {
                site.live_page(&String::from_utf8_lossy(&bytes)).into_bytes().into()
            } else {
                bytes
            };
            written.put(&way, &mut &*bytes).map_err(failed)?;
        }
    }

    let seen = beside.seen.into_inner();
    let size = |file: &String| seen.get(file).map_or(0, |(size, _)| *size);
    if drawn.attachments.iter().map(|(file, _)| size(file)).sum::<u64>() > most.saturating_mul(MIB) {
        let (file, _) = drawn.attachments.iter().max_by_key(|(file, _)| size(file)).expect("they are too large");
        return Err(NotDone::TooMuch { most: *most, file: file.clone(), size: size(file).div_ceil(MIB) });
    }
    let own_style = has_own_style.then(|| (OWN_STYLE.to_owned(), facts::OWN_STYLE.to_owned()));
    for (file, way) in drawn.attachments.iter().chain(&own_style) {
        let Some((size, time)) = seen.get(file).copied() else { return Ok(None) };
        let mut from = WholeFile { graph: running, file: file.clone(), size, time, at: 0, piece: vec![] };
        match written.put(way, &mut from) {
            Err(e) if e.kind() == ErrorKind::UnexpectedEof => return Ok(None),
            put => put.map_err(failed)?,
        }
    }
    let new = new_in(&target, &publication);
    let Publication { pages, private, doubtful, .. } = publication;
    let Drawn { missing, too_large, .. } = drawn;
    let (folder, pages) = (target.display().to_string(), pages.len());
    let published = PublishedSite { folder, pages, doubtful, new, private, missing, too_large };
    Ok(Some((written, seen, published)))
}

/// Before anything is chosen: what another program has just made private counts, also where the system told nobody of it.
pub(crate) fn reads_afresh(graph: &Running) -> Result<(), NotDone> {
    /// For all files of a large graph on a slow drive.
    const PATIENCE: Duration = Duration::from_secs(300);
    let Connection { hello, news } = graph.connect_command();
    graph.reread(hello.sender);
    let until = Instant::now() + PATIENCE;
    let read = loop {
        match news.recv_timeout(until.saturating_duration_since(Instant::now())) {
            Ok(News::Accepted(a)) => {
                if let Some(Told::ReadAgain { unread }) = a.told.into_iter().next() {
                    // what they said before may not hold any more
                    let unread = Some(unread).filter(|these| !these.is_empty());
                    break unread.map_or(Ok(()), |these| Err(NotDone::Not(NotPublished::NotRead(these))));
                }
            }
            Ok(_) => {}
            Err(_) => break Err(NotDone::Not(NotPublished::StillReading)),
        }
    };
    graph.gone(hello.sender);
    read
}

/// A file of the graph, read piece by piece, which has to be the same file all the time.
struct WholeFile<'a> {
    graph: &'a Running,
    file: String,
    size: u64,
    time: SystemTime,
    at: u64,
    piece: Vec<u8>,
}

struct OfGraph<'a> {
    graph: &'a Running,
    seen: RefCell<Files>,
}

impl Attachments for OfGraph<'_> {
    fn of(&self, file: &str) -> Attachment {
        let Some(part) = self.graph.part(file, 0, 0) else { return Attachment::Missing };
        self.seen.borrow_mut().insert(file.to_owned(), (part.size, part.time));
        if !file.to_ascii_lowercase().ends_with(".svg") {
            return Attachment::Copied;
        }
        // opened alone it might run something; in a page it can't
        let whole = self.graph.part(file, 0, DRAWN).filter(|whole| whole.size <= DRAWN && whole.time == part.time);
        whole.map_or(Attachment::Missing, |whole| {
            Attachment::Drawn(format!("data:image/svg+xml;base64,{}", in_letters(&whole.bytes)))
        })
    }
}

/// Base64.
fn in_letters(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for three in bytes.chunks(3) {
        let number = (0..3).fold(0, |number, i| number << 8 | usize::from(*three.get(i).unwrap_or(&0)));
        for i in 0..4 {
            let letter = LETTERS[number >> (18 - 6 * i) & 63];
            out.push(if i <= three.len() { letter.into() } else { '=' });
        }
    }
    out
}

/// The window's own, without its letters: those are large, and every system has some; and without its themes, which it takes in
/// (`@import`). By `:of(…)` the window's build tells its parts from each other.
fn style() -> String {
    let all = STYLES.join("\n");
    [("@import", ';'), ("@font-face", '}'), (":of(", ')')].into_iter().fold(all, |all, (from, to)| {
        let mut parts = all.split(from);
        let first = parts.next().unwrap_or_default().to_owned();
        parts.fold(first, |before, part| before + part.split_once(to).map_or("", |(_, behind)| behind))
    })
}

/// The same as the window gives for paper (ui/src/shell/print.tsx).
fn words_of(language: InLanguage) -> SiteWords {
    let say = |key: &str| words::of_site(language, key).to_owned();
    let each = |of: &str, keys: &[&str]| -> BTreeMap<String, String> {
        keys.iter().map(|key| ((*key).to_owned(), say(&format!("{of}.{key}")))).collect()
    };
    const BOXES: [&str; 10] =
        ["caution", "center", "example", "important", "note", "pinned", "quote", "tip", "verse", "warning"];
    const FIELDS: [&str; 8] = ["Title", "State", "Priority", "Scheduled", "Deadline", "Due", "Tags", "Page"];
    const NOT_RUN: [&str; 5] = ["DoesNotFit", "NotBuilt", "NotKnown", "NotWhole", "TooDeep"];
    const LEFT_OUT: [&str; 5] = ["AsInLogseq", "AsksNothing", "InGroups", "NotBuilt", "SwitchedOff"];
    SiteWords {
        print: PrintLabels {
            comment: say("take.label.comment"),
            resolved: say("take.label.resolved"),
            missing: say("reference.isGone"),
            empty_block: say("block.empty"),
            cycle: say("take.label.cycle"),
            query_title: say("query.title"),
            query_empty: say("query.empty"),
            query_no_results: say("print.label.noResults"),
            hours: say("worked.hours"),
            minutes: say("worked.minutes"),
            answer: AnswerLabels {
                pages: say("seek.ofPages"),
                blocks: say("seek.ofBlocks"),
                count_one: say("query.count.one"),
                count_other: say("query.count.other"),
                sampled: say("query.sampled"),
                not_counted: say("take.label.notCounted"),
                too_many: say("take.label.cutQueries"),
                not_run: say("take.label.queryNotRun"),
                not_run_why: each("queries.NotRun", &NOT_RUN),
                left_out_why: each("queries.LeftOut", &LEFT_OUT),
                filter_off: say("computed.off").replace("{reason}", "").trim().to_owned(),
                digits: language.digits("0123456789"),
                thousands: if language == InLanguage::Persian { "٬" } else { "," }.into(),
            },
            box_names: each("box", &BOXES),
            fields: each("field", &FIELDS),
        },
        favourites: say("site.favourites"),
        journals: say("site.journals"),
        pages: say("site.pages"),
        links_back: say("site.linksBack"),
        query: say("site.query"),
        too_large: say("site.tooLarge"),
        answer_there: say("site.answerThere"),
        live: say("site.live"),
        live_waits: say("site.liveWaits"),
        plain: say("site.plain"),
    }
}

impl Read for WholeFile<'_> {
    fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
        if self.piece.is_empty() && self.at < self.size {
            let is_same = |part: &authority::Part| (part.size, part.time) == (self.size, self.time);
            let part = self.graph.part(&self.file, self.at, crate::files::MOST).filter(is_same);
            let piece = part.map(|part| part.bytes).filter(|bytes| !bytes.is_empty());
            self.piece = piece.ok_or(ErrorKind::UnexpectedEof)?;
            self.at += self.piece.len() as u64;
        }
        let n = into.len().min(self.piece.len());
        into[..n].copy_from_slice(&self.piece[..n]);
        self.piece.drain(..n);
        Ok(n)
    }
}

impl NotDone {
    /// It can't be told whether a page is private. Else something was missing or went wrong.
    pub(crate) fn is_unsure(&self) -> bool {
        matches!(self, NotDone::Not(why) if !matches!(why, NotPublished::Nothing { .. }))
    }

    pub(crate) fn why(&self, language: InLanguage) -> String {
        let shown = |folder: &PathBuf| folder.display().to_string();
        match self {
            NotDone::Not(NotPublished::StillReading) => words::publish_why_still_reading(language),
            NotDone::Not(NotPublished::NotRead(pages)) => words::publish_why_not_read(language, &pages.join(", ")),
            NotDone::Not(NotPublished::NoText(pages)) => words::publish_why_no_text(language, &pages.join(", ")),
            NotDone::Not(NotPublished::SettingsBroken) => words::publish_why_settings_broken(language),
            NotDone::Not(NotPublished::SettingUnclear(entry)) => words::publish_why_setting_unclear(language, entry),
            NotDone::Not(NotPublished::Copies(pages)) => words::publish_why_copies(language, &pages.join(", ")),
            NotDone::Not(NotPublished::Nothing { private: 0 }) => words::publish_why_nothing(language),
            NotDone::Not(NotPublished::Nothing { .. }) => words::publish_why_nothing_private(language),
            NotDone::NoSite(_, NoSite::InAGraph) => words::publish_why_in_a_graph(language),
            NotDone::NoSite(folder, NoSite::NotOurs(Some(file))) => {
                words::publish_why_not_ours(language, &shown(folder), file)
            }
            NotDone::NoSite(folder, NoSite::NotOurs(None)) => words::publish_why_no_folder(language, &shown(folder)),
            NotDone::NoSite(folder, NoSite::OldStays(part)) => {
                words::publish_why_old_stays(language, &shown(&folder.with_file_name(part)))
            }
            NotDone::NoSite(_, NoSite::Busy) => words::publish_why_busy(language),
            NotDone::NoSite(folder, NoSite::Cannot(error)) if error.kind() == ErrorKind::InvalidInput => {
                words::publish_why_no_name(language, &shown(folder))
            }
            NotDone::NoSite(_, NoSite::Cannot(error)) => words::publish_why_failed(language, &error.to_string()),
            NotDone::NoParent(folder) => words::publish_why_no_parent(language, &shown(folder)),
            NotDone::IsThere(folder) => words::publish_why_is_there(language, &shown(folder)),
            NotDone::TooMuch { most, file, size } => {
                words::publish_why_too_much(language, &most.to_string(), file, &size.to_string())
            }
            NotDone::NoAnswer(why) => words::publish_why_no_query_answer(language, &why.said(language)),
            NotDone::NothingFound => words::publish_why_nothing_found(language),
            NotDone::Changed => words::publish_why_changed(language),
        }
    }
}

impl Unasked {
    fn said(&self, language: InLanguage) -> String {
        let say = |key: String, part: &str| words::of_site(language, &key).replace("{part}", part);
        match self {
            Unasked::NotRun(NotRun { part, why }) => say(format!("queries.NotRun.{why:?}"), part),
            Unasked::LeftOut(LeftOut { part, why }) => say(format!("queries.LeftOut.{why:?}"), part),
            Unasked::NotAllOfIt => words::publish_why_not_all_of_it(language),
        }
    }
}

// --- from a window

/// Which pages, as he who publishes chooses them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PublishChoice {
    /// Only those it finds, or on which it finds something; the site is kept in the graph's folder then.
    pub query: Option<Box<AskedQuery>>,
    /// All that are not marked as private.
    pub all: bool,
    pub comments: bool,
    /// Its readers see the query, too.
    pub shows_query: bool,
}

/// To be seen before anything is written.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
pub struct ToPublish {
    pub pages: Vec<PageId>,
    /// The names of those that aren't in the website which stands there.
    pub new: Vec<String>,
    /// Not marked, but the word "public" stands in their first lines.
    pub doubtful: Vec<String>,
    /// Marked as private.
    pub private: Vec<String>,
}

/// In the folder `above` a folder of this name; all files that belong to the pages take up to `most` MiB.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SitePlace {
    pub above: String,
    pub name: String,
    #[ts(type = "number")]
    pub most: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PublishRequest {
    pub choice: PublishChoice,
    /// The pages he has seen in the list; if there are others by now, nothing is written.
    pub seen: Vec<PageId>,
    /// Of a query's site only the name counts, and the size.
    pub place: SitePlace,
    /// A query's site of this name, if there is one.
    pub replaces: bool,
}

fn place_of(choice: &PublishChoice, place: &SitePlace, replaces: bool) -> Place {
    if choice.query.is_some() { Place::InGraph { replaces } } else { Place::Outside(PathBuf::from(&place.above)) }
}

/// Where it lies in the drawer of the graph.
const PLACE: &str = "published";

/// The pages that a query finds, or on which the blocks stand that it finds. Only if all of it was run and all of them are
/// known: else more would be published than was asked for, or less.
pub(crate) fn found_in(answer: Answer) -> Result<BTreeSet<PageId>, NotDone> {
    if let Some(part) = answer.left_out.iter().find(|part| part.why != WhyLeftOut::InGroups) {
        return Err(NotDone::NoAnswer(Unasked::LeftOut(part.clone())));
    }
    if answer.whole != Whole::Yes || answer.more > 0 {
        return Err(NotDone::NoAnswer(Unasked::NotAllOfIt));
    }
    let pages: BTreeSet<PageId> = match answer.rows {
        Found::NotRun(this) => return Err(NotDone::NoAnswer(Unasked::NotRun(this))),
        Found::Blocks(sections) => sections.into_iter().map(|section| section.page).collect(),
        Found::Names(names) => names.into_iter().filter_map(|name| name.page).collect(),
        _ => BTreeSet::new(),
    };
    if pages.is_empty() { Err(NotDone::NothingFound) } else { Ok(pages) }
}

/// A refusal is a sentence in the window's language.
impl Windows {
    pub fn to_publish(&self, choice: PublishChoice, place: SitePlace) -> Result<ToPublish, String> {
        let found = self
            .selected(&choice)
            .and_then(|selected| publication(&self.graph, &self.graph.snapshot(), &selected, choice.comments));
        let found = found.map_err(|why| self.says(&why))?;
        let new = new_in(&target(&self.folder, &place_of(&choice, &place, false), &place.name), &found);
        let Publication { pages, private, doubtful, .. } = found;
        Ok(ToPublish { pages: pages.into_iter().map(|(page, _)| page).collect(), new, doubtful, private })
    }

    fn selected(&self, choice: &PublishChoice) -> Result<Selected, NotDone> {
        let Some(query) = &choice.query else {
            return Ok(if choice.all { Selected::All } else { Selected::AsMarked });
        };
        let graph = self.graph.snapshot();
        if graph.reading {
            return Err(NotDone::Not(NotPublished::StillReading));
        }
        let mut query = query.clone();
        // rows that stay only because he writes in them, half of an answer, or groups are not what it finds
        (query.half, query.stays) = (None, vec![]);
        query.looks.blocks.group = Some(GroupBy::Nothing);
        query.looks.pages.group = Some(GroupBy::Nothing);
        let clock = Clock { now: Running::now(), since_1970: Running::since_1970 };
        let question = Question::Query(*query);
        found_in(ask(&graph, clock, &mut Lists::default(), &question, usize::MAX)).map(Selected::These)
    }

    /// Where it was published last from this device; before that, nowhere yet, by the graph's name.
    pub fn published_last(&self) -> SitePlace {
        let last = self.graph.own().remembered(PLACE).and_then(|bytes| serde_json::from_slice(&bytes).ok());
        let name = || self.folder.file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        last.unwrap_or_else(|| SitePlace { above: String::new(), name: name(), most: USUAL_MOST })
    }

    /// Not on the thread of the windows: with many pages it takes a while.
    pub fn publish(&self, request: PublishRequest) -> Result<PublishedSite, String> {
        let PublishRequest { choice, seen, place, replaces } = request;
        let wish = || {
            Ok(Publishing {
                selected: self.selected(&choice)?,
                seen: Some(seen.iter().copied().collect()),
                place: place_of(&choice, &place, replaces),
                name: place.name.clone(),
                comments: choice.comments,
                query: choice.query.as_ref().filter(|_| choice.shows_query).map(|query| query.text.clone()),
                is_live: true,
                most: place.most,
                language: self.device.now().spoken(),
            })
        };
        let done = publish(&self.graph, &self.folder, wish).map_err(|why: NotDone| self.says(&why))?;
        // else he has to say it once more the next time
        if choice.query.is_none() {
            let _ = self.graph.own().remember(PLACE, &serde_json::to_vec(&place).expect("it is JSON"));
        }
        Ok(done)
    }

    fn says(&self, why: &NotDone) -> String {
        why.why(self.device.now().spoken())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_style_asks_for_nothing_from_elsewhere() {
        let style = style();
        assert!(
            style.contains("body.site") && !["@font-face", "@import", ":of("].iter().any(|one| style.contains(one))
        );
        for address in style.split("url(").skip(1) {
            assert!(address.starts_with("\"data:"), "{}", &address[..40]);
        }
    }

    /// What is changed while the site is written doesn't get out, and what was there stays.
    #[test]
    #[allow(clippy::disallowed_methods, clippy::disallowed_types)] // the test plays the other program
    fn a_change_meanwhile_is_noticed() {
        use std::fs;
        let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos();
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../target/test-publish/{since}"));
        let (folder, out) = (root.join("graph"), root.join("out"));
        for one in ["graph/pages", "graph/assets", "out"] {
            fs::create_dir_all(root.join(one)).unwrap();
        }
        let wanted = Publishing {
            selected: Selected::AsMarked,
            seen: None,
            place: Place::Outside(out.clone()),
            name: "site".into(),
            comments: true,
            query: None,
            is_live: false,
            most: USUAL_MOST,
            language: InLanguage::English,
        };
        let page = "public:: true\n\n- a long line that says much\n- ![](../assets/a.png) ![](../assets/b.svg)\n";
        for (file, text) in [("pages/A.md", page), ("pages/B.md", page), ("assets/a.png", "a"), ("assets/b.svg", "b")] {
            fs::write(folder.join(file), text).unwrap();
        }
        let graph = Running::open(&folder, &root.join("own"), false).unwrap();
        let publishes = |does: &dyn Fn(usize)| {
            let mut round = 0;
            publish(&graph, &folder, || {
                round += 1;
                does(round);
                Ok::<_, NotDone>(wanted.clone())
            })
        };
        let first = publishes(&|_| {}).unwrap();
        assert_eq!((first.pages, first.missing), (2, vec![]));
        assert_eq!(first.new, ["A", "B"]);
        // whatever changes when it has begun: it is as it is at the end
        let says = |way: &str| fs::read_to_string(out.join("site").join(way)).unwrap_or_default();
        fs::create_dir_all(folder.join("logseq")).unwrap();
        for (file, text, way) in [
            ("assets/a.png", "another", "assets/a.png"),
            (
                "pages/B.md",
                "public:: true\n\n- {{m}} ![](../assets/a.png) and a line that is no shorter than before, by far",
                "pages/B.html",
            ),
            ("logseq/export.css", "p { color: another }", "export.css"),
            ("logseq/config.edn", "{:macros {\"m\" \"another\"}}", "pages/B.html"),
        ] {
            let change = |round| {
                if round == 1 {
                    fs::write(folder.join(file), text).unwrap()
                }
            };
            assert!(publishes(&change).unwrap().new.is_empty());
            assert!(says(way).contains("another") || file == "pages/B.md" && says(way).contains("{{m}}"), "{file}");
        }
        assert!(says("pages/A.html").contains("href=\"../export.css\""));
        let private = |round| {
            if round == 1 {
                fs::write(folder.join("pages/A.md"), "public:: false\n\n- x").unwrap()
            }
        };
        assert_eq!(publishes(&private).unwrap().pages, 1);
        assert_eq!(says("pages/A.html"), "");
        // a file that has become shorter is believed only after a while (`store`): none but the one above
        let writes = |file: &str, text: String| fs::write(folder.join(file), text + &" much".repeat(40)).unwrap();
        // it doesn't come to rest, or can't be read any more: what was there stays
        let stood = says("pages/B.html");
        let always = |round| writes("pages/B.md", format!("public:: true\n\n- {round}"));
        assert!(matches!(publishes(&always), Err(NotDone::Changed)));
        let breaks = |_| writes("logseq/config.edn", "{:hidden [".to_owned());
        assert!(matches!(publishes(&breaks), Err(NotDone::Not(NotPublished::SettingsBroken))));
        assert_eq!(says("pages/B.html"), stood);
        assert_eq!(fs::read_dir(&out).unwrap().count(), 1, "nothing else is left there");
        graph.close(Duration::from_secs(10));
    }

    /// No part of it can be trusted, and it may say anywhere that it is private.
    #[test]
    #[allow(clippy::disallowed_methods, clippy::disallowed_types)]
    fn a_page_that_is_no_text_is_told() {
        let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos();
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../target/test-publish/{since}-text"));
        std::fs::create_dir_all(root.join("graph/pages")).unwrap();
        std::fs::write(root.join("graph/pages/A.md"), b"public:: true\n\n- a\n- \xff\n").unwrap();
        std::fs::write(root.join("graph/pages/B.md"), "public:: true\n\n- \u{fffd} from elsewhere\n").unwrap();
        let graph = Running::open(&root.join("graph"), &root.join("own"), false).unwrap();
        reads_afresh(&graph).unwrap();
        let not = publication(&graph, &graph.snapshot(), &Selected::AsMarked, true).unwrap_err();
        assert!(matches!(not, NotDone::Not(NotPublished::NoText(these)) if these == ["A"]));
        graph.close(Duration::from_secs(10));
    }

    #[test]
    fn bytes_in_letters() {
        for (bytes, letters) in [("", ""), ("M", "TQ=="), ("Ma", "TWE="), ("Man", "TWFu"), ("Many", "TWFueQ==")] {
            assert_eq!(in_letters(bytes.as_bytes()), letters);
        }
    }

    #[test]
    fn each_word_is_there_in_each_language() {
        for language in [InLanguage::English, InLanguage::Chinese, InLanguage::Persian] {
            assert!(!words_of(language).links_back.is_empty());
        }
    }
}
