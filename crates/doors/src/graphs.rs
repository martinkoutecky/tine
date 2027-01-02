//! The graphs that this process has open, each with an authority of its own (N16), and those that are listed to be opened.
use crate::commands::desk::until_read;
use crate::device::{DeviceSettings, Dress, InLanguage, Told, listed_graphs};
use crate::holder::{self, Held, PATIENCE, Wanted, Wants, drawers, name_of};
use crate::links::{TineLink, graph_id};
use crate::plugins::{Engine, TheEngine};
use crate::socket::{self, Socket};
use crate::windows::{About, Begin, CaptureKey, OfAll, Planned, Show, ToWindow, Tray, Windows, is_box};
use crate::wire::{Code, Failure, Reply, Request, hear, say};
use crate::{guide, words};
use authority::{BlockId, Page, Snapshot};
use page::{Answer, GivenId};
use serde::Serialize;
use std::io::{BufReader, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Instant;
use store::outside;
use ts_rs::TS;

type Open = Mutex<Vec<Arc<Held>>>;

pub struct Graphs {
    drawers: PathBuf,
    began: Instant,
    debug: bool,
    /// The one in which he was last stands last.
    open: Arc<Open>,
    /// A graph is opened, gets its windows or is let go: so none goes that somebody has just found open.
    one_at_a_time: Mutex<()>,
    of_all: OfAll,
    want: Sender<Wanted>,
    wanted: Mutex<Option<Receiver<Wanted>>>,
    /// Where other starts of the app are heard. Gone when nothing is opened here any more.
    socket: Mutex<Option<Socket>>,
    is_over: AtomicBool,
    is_ending: AtomicBool,
    /// Inside Linux on Windows, and he was told so: if he names it once more, it is opened.
    warned: Mutex<Option<PathBuf>>,
}

/// Windows to be made on this graph. None: it has some, and the one in front is to come forward.
pub struct Opened {
    pub windows: Arc<Windows>,
    pub planned: Vec<Planned>,
    /// Nothing of that, but its box for captures is to be seen.
    pub is_box: bool,
}

/// Where a link leads: what it names is there.
pub struct Led {
    folder: PathBuf,
    wants: Wants,
    /// The cursor goes to it.
    block: Option<BlockId>,
    /// In his words.
    pub says: String,
}

/// What the app begins with.
pub enum First {
    /// `in_tray`: its windows are made, and not shown.
    Graph { opened: Opened, in_tray: bool },
    /// Nobody knows on which: a window in which he chooses one. The graph that was open last, and why it can't be, if so.
    Choice(Option<(String, String)>),
}

/// A graph in the list.
#[derive(Clone, Debug, Serialize, TS)]
pub struct Listed {
    pub drawer: String,
    pub name: String,
    pub folder: String,
    pub stands: Stands,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
pub enum Stands {
    /// Open in the window that asks.
    Here,
    /// In another one.
    Open,
    Closed,
    /// It can't be opened, and why.
    Missing(String),
}

/// What the window for choosing begins with.
#[derive(Clone, Debug, Serialize, TS)]
pub struct Choice {
    pub language: InLanguage,
    /// The graph that was open last, and why it can't be opened.
    pub failed: Option<(String, String)>,
}

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `graph`: the one that he named. `None`: an app that runs already has taken it over.
pub(crate) fn start(graph: Option<&Path>, debug: bool, wants: Wants) -> Result<Option<(Graphs, First)>, Failure> {
    let drawers = drawers()?;
    if let Some(answer) = handed_over(&drawers, graph, &wants) {
        return answer.map(|()| None);
    }
    let graphs = Graphs::new(drawers, debug);
    if let Wants::Link(link) = &wants {
        return match graphs.leads(link).and_then(|led| graphs.goes(led)) {
            Ok(opened) => Ok(opened.map(|opened| (graphs, First::Graph { opened, in_tray: false }))),
            // whoever presses a link in a browser sees no more of this program than its windows
            Err(why) => {
                eprint!("{}", why.as_text());
                Ok(graphs.used_last(Wants::Window(None), Some(why.message)))
            }
        };
    }
    if let Some(graph) = graph {
        let in_tray = graphs.starts_in_tray(&wants);
        let opened = graphs.takes(graph, wants, None, true)?;
        return Ok(opened.map(|opened| (graphs, First::Graph { opened, in_tray })));
    }
    Ok(graphs.used_last(wants, None))
}

/// `None`: no app runs on this screen.
fn handed_over(drawers: &Path, graph: Option<&Path>, wants: &Wants) -> Option<Result<(), Failure>> {
    let mut app = socket::app(drawers)?;
    // a large graph may take longer than any patience, and the app says when it can't be opened
    let token = std::env::var("XDG_ACTIVATION_TOKEN").ok();
    say(&mut app, &Request::Start { graph: graph.map(Path::to_path_buf), wants: wants.clone(), token }).ok()?;
    match hear(&mut BufReader::new(app)).ok()?? {
        Reply::Opened => Some(Ok(())),
        Reply::Done(Err(why)) if why.code == Code::Busy => None, // it is just closing, or we shall see ourselves
        Reply::Done(Err(why)) => Some(Err(why)),
        _ => None, // it ends just now
    }
}

impl Graphs {
    fn new(drawers: PathBuf, debug: bool) -> Self {
        let open: Arc<Open> = Arc::default();
        let all = open.clone();
        let device = DeviceSettings::of(drawers.clone(), move |told: Told| {
            let all = lock(&all).clone();
            all.iter().for_each(|held| held.windows.device_is(&told));
        });
        let (want, wanted) = mpsc::channel();
        let socket = Socket::of_the_app(&drawers);
        if let Some(listener) = socket.as_ref().and_then(|socket| socket.listener.try_clone().ok()) {
            let want = want.clone();
            thread::spawn(move || {
                for mut stream in listener.incoming().flatten() {
                    let want = want.clone();
                    thread::spawn(move || {
                        let _ = stream.set_read_timeout(Some(PATIENCE));
                        let asked = stream.try_clone().and_then(|stream| hear(&mut BufReader::new(stream)));
                        let Ok(Some(Request::Start { graph, wants, token })) = asked else { return };
                        let (reply, replies) = mpsc::channel();
                        let _ = want.send(Wanted::new(graph, wants, token, reply));
                        if let Ok(reply) = replies.recv() {
                            let _ = say(&mut stream, &reply);
                        }
                    });
                }
            });
        }
        Graphs {
            drawers,
            began: Instant::now(),
            debug,
            open,
            one_at_a_time: Mutex::default(),
            of_all: OfAll {
                device: Arc::new(device),
                ever: Arc::default(),
                engine: TheEngine::default(),
                unstyled: Arc::default(),
            },
            want,
            wanted: Mutex::new(Some(wanted)),
            socket: Mutex::new(socket),
            is_over: AtomicBool::new(false),
            is_ending: AtomicBool::new(false),
            warned: Mutex::default(),
        }
    }

    /// The app stands, and plugins can run from now on, those of graphs that are open already too.
    pub fn run_plugins_with(&self, engine: Arc<dyn Engine>) {
        let _ = self.of_all.engine.set(engine);
        self.all().iter().for_each(|held| held.windows.plugins.runs_now());
    }

    /// To begin with the graph that was used last, or to have him choose. `says`: why a link was not followed.
    fn used_last(self, wants: Wants, says: Option<String>) -> Option<(Graphs, First)> {
        let last = match self.listed() {
            Ok(all) => all.into_iter().next(),
            Err(why) => return Some((self, First::Choice(Some((String::new(), why))))),
        };
        let Some(last) = last else {
            return Some((self, First::Choice(says.map(|why| (String::new(), why)))));
        };
        let in_tray = says.is_none() && self.starts_in_tray(&wants);
        let opened = match last.stands {
            Stands::Missing(why) => Err(why),
            _ => self.open(Path::new(&last.folder), wants, true),
        };
        match opened {
            Ok(opened) => opened.map(|opened| {
                if let Some(says) = says {
                    opened.windows.begins_with(Some(ToWindow::OfLink { says, link: None }));
                }
                (self, First::Graph { opened, in_tray })
            }),
            Err(why) => Some((self, First::Choice(Some((last.folder, why))))),
        }
    }

    /// How large everything is on this device; 1: as at first.
    pub fn size(&self) -> f64 {
        f64::from(self.of_all.device.now().size) / 100.0
    }

    /// The styles he has written himself, in every graph, until Tine is started again (chapter 17).
    pub fn styles_are_off(&self, are_off: bool) {
        self.of_all.unstyled.store(are_off, Relaxed);
        self.all().iter().for_each(|held| held.windows.styles_are_switched());
    }
    /// He has written others for this device.
    pub fn styles_of_device_are_other(&self) {
        self.all().iter().for_each(|held| held.windows.styles_of_device_are_other());
    }

    /// Tine was ended just before this start and had such styles, so he may have seen nothing because of them: the question, about
    /// what, and its answers, without them and with them. `None`: there is nothing to ask.
    pub fn asks_about_styles(&self) -> Option<[String; 4]> {
        let lang = self.of_all.device.now().spoken();
        let may = self.all().iter().any(|held| held.windows.styles.may_lock_out());
        may.then(|| {
            let (without, with) = (words::plain_start_without(lang), words::plain_start_with(lang));
            [words::plain_start_ask(lang), words::plain_start_about(lang), without, with]
        })
    }

    /// The windows that are asked for from outside; to be taken once.
    pub fn wanted(&self) -> Option<Receiver<Wanted>> {
        lock(&self.wanted).take()
    }

    /// The windows of the graph to which this one belongs.
    pub fn of(&self, window: &str) -> Option<Arc<Windows>> {
        lock(&self.open).iter().map(|held| &held.windows).find(|windows| windows.has(window)).cloned()
    }

    /// The window has the keyboard now. A box for captures stands over what he is in.
    pub fn focused(&self, window: &str) {
        let mut open = lock(&self.open);
        if let Some(at) = open.iter().position(|held| held.windows.has(window) && !is_box(window)) {
            let held = open.remove(at);
            held.windows.focused(window);
            if at < open.len() {
                self.of_all.device.is_used(held.drawer.clone(), false);
            }
            open.push(held);
        }
    }

    /// Those of the graph in which he was last.
    pub fn front(&self) -> Option<Arc<Windows>> {
        lock(&self.open).iter().rev().map(|held| &held.windows).find(|windows| !windows.is_empty()).cloned()
    }

    pub fn all(&self) -> Vec<Arc<Held>> {
        lock(&self.open).clone()
    }

    /// Those whose last window has gone.
    pub fn without_windows(&self) -> Vec<Arc<Held>> {
        self.all().into_iter().filter(|held| held.windows.is_empty()).collect()
    }

    /// Answers whether nothing else was seeing to the ends already.
    pub fn begins_to_end(&self) -> bool {
        !self.is_ending.swap(true, Relaxed)
    }
    pub fn ends_not_yet(&self) {
        self.is_ending.store(false, Relaxed);
    }

    /// Unless it has a window again. Takes as long as the drive does.
    pub fn lets_go(&self, held: &Arc<Held>) {
        let _one = lock(&self.one_at_a_time);
        if held.windows.is_empty() {
            lock(&self.open).retain(|other| !Arc::ptr_eq(other, held));
            held.close();
        }
    }

    /// Whether no graph is open. Then none is opened here any more: another start does it by itself.
    pub fn is_over(&self) -> bool {
        let _one = lock(&self.one_at_a_time);
        let is_over = lock(&self.open).is_empty();
        if is_over {
            self.is_over.store(true, Relaxed);
            drop(lock(&self.socket).take());
        }
        is_over
    }

    /// The process ends.
    pub fn close(&self) {
        let all = std::mem::take(&mut *lock(&self.open));
        all.iter().for_each(|held| held.close());
    }

    /// Opens a graph, or finds that it is open. `is_new`: with one more window then. `None`: another app has it, and shows it.
    pub fn open(&self, folder: &Path, wants: Wants, is_new: bool) -> Result<Option<Opened>, String> {
        self.takes(folder, wants, None, is_new).map_err(|why| why.message)
    }

    /// Where a `tine://` link leads (chapter 16). Any page of the web can hold one: it is only looked up, in the graphs in his
    /// list. Takes as long as reading the graph does, if that is not open. `Err`: nowhere, and nothing was changed.
    pub fn leads(&self, link: &str) -> Result<Led, Failure> {
        let lang = self.of_all.device.now().spoken();
        let none = |why: String| Failure::new(Code::NotFound, why);
        let link = TineLink::parse(link).ok_or_else(|| Failure::new(Code::BadArgs, words::link_malformed(lang)))?;
        let led = |folder: PathBuf, show, says| Led { folder, wants: Wants::Window(show), block: None, says };
        Ok(match link {
            TineLink::Graph(id) => {
                let folder = self.graph_with(&id)?;
                let says = name_of(&folder);
                led(folder, None, says)
            }
            TineLink::Today => led(self.used()?, Some(Show::Journal), words::link_today(lang)),
            TineLink::Capture => Led { wants: Wants::Box, ..led(self.used()?, None, words::capture_name(lang)) },
            TineLink::Search(text) => {
                let says = words::link_search(lang, &short(&text));
                let asks = page::SearchFor::Words(page::Refined { all: text, ..Default::default() });
                let looks = page::Looks { pages_too: Some(page::PagesBy::Name), ..Default::default() };
                let about = Some(About::Search(Box::new(page::Search { asks, looks, here: None })));
                led(self.used()?, Some(Show::View { name: "search".into(), about }), says)
            }
            TineLink::Page { name, graph } => {
                let folder = graph.map_or_else(|| self.used(), |id| self.graph_with(&id))?;
                let found = self.looks_in(&folder, |graph| {
                    let Answer::Is(page) = graph.directory.page_named(&name) else { return None };
                    let page = graph.pages.get(page?).filter(|page| page.file.is_some() || page::has_words(page))?;
                    Some(name_in(graph, page))
                })?;
                let name = found.ok_or_else(|| none(words::link_no_page(lang, &short(&name))))?;
                let says = short(&name);
                led(folder, Some(Show::Page(name)), says)
            }
            TineLink::Block(id) => {
                let mut found = vec![];
                for folder in self.may_have(&id) {
                    let there = self.looks_in(&folder, |graph| {
                        let Answer::Is(who) = graph.directory.who_has(&id, &graph.pages) else { return None };
                        let (page, block) = who?;
                        Some((name_in(graph, graph.pages.get(page)?), block))
                    })?;
                    found.extend(there.map(|there| (folder, there)));
                }
                let (folder, (page, block)) = only(found, |(folder, _)| folder).map_err(|all| {
                    all.iter().flatten().for_each(|folder| self.closes_unseen(Path::new(folder)));
                    all.map_or_else(|| none(words::link_no_block(lang)), |all| several(lang, all))
                })?;
                let says = short(&page);
                Led { block: Some(block), ..led(folder, Some(Show::Page(page)), says) }
            }
        })
    }

    /// There. `None`: another app has the graph, and shows it.
    pub fn goes(&self, Led { folder, wants, block, .. }: Led) -> Result<Option<Opened>, Failure> {
        self.takes(&folder, wants, block, false)
    }

    /// He has not pressed the link, and is writing in this window: it is offered to him there, and nothing moves.
    pub fn offers(&self, window: &str, led: &Led, link: &str) {
        let says = words::link_came(self.of_all.device.now().spoken(), &led.says);
        self.says_of_link(window, says, Some(link.to_owned()));
        self.closes_unseen(&led.folder);
    }

    /// One that was only looked into.
    fn closes_unseen(&self, folder: &Path) {
        let unseen = self.held(folder).filter(|held| held.windows.is_empty() && held.last_question().is_none());
        unseen.inspect(|held| self.lets_go(held));
    }

    pub fn is_not_followed(&self, window: &str, why: &Failure) {
        self.says_of_link(window, why.message.clone(), None);
    }

    fn says_of_link(&self, window: &str, says: String, link: Option<String>) {
        if let Some(windows) = self.of(window) {
            windows.tell_now_or_first(Some(window), ToWindow::OfLink { says, link });
        }
    }

    fn held(&self, folder: &Path) -> Option<Arc<Held>> {
        let place = true_place(folder);
        self.all().into_iter().find(|held| true_place(&held.folder) == place)
    }

    /// What is found there when all of it is read. One that was closed is so again if there is nothing.
    fn looks_in<T>(&self, folder: &Path, finds: impl Fn(&Snapshot) -> Option<T>) -> Result<Option<T>, Failure> {
        let was_open = self.held(folder).is_some();
        let held = self.holds(folder, &Wants::Window(None))?;
        let Some(held) = held else {
            return Err(Failure::new(Code::NotReached, words::link_elsewhere(self.of_all.device.now().spoken())));
        };
        // "busy" would say to the other start of the program that no app runs here
        let found =
            until_read(&held.windows.graph).map(|graph| finds(&graph)).map_err(|why| Failure::from(why.message));
        if !was_open && !matches!(found, Ok(Some(_))) {
            self.lets_go(&held);
        }
        found
    }

    /// For links that name no graph: that in front, else the one used last. Never the Guide.
    fn used(&self) -> Result<PathBuf, Failure> {
        let last = || Ok(self.listed()?.into_iter().next().map(|graph| graph.folder.into()));
        let none = || Failure::new(Code::NotFound, words::link_no_last_graph(self.of_all.device.now().spoken()));
        self.in_front(false)
            .map_or_else(last, |folder| Ok(Some(folder)))
            .map_err(|why: String| Failure::from(why))?
            .ok_or_else(none)
    }

    fn in_front(&self, or_guide: bool) -> Option<PathBuf> {
        let is_one =
            |held: &&Arc<Held>| !(held.windows.is_empty() || !or_guide && guide::is_one(&self.drawers, &held.folder));
        self.all().iter().rev().find(is_one).map(|held| held.folder.clone())
    }

    /// Those in his list that are there, and whether they are open here.
    fn there(&self) -> impl Iterator<Item = (PathBuf, bool)> {
        self.of_all.device.with_what_is_wished(); // one that was just opened is to be there
        let listed = self.listed().unwrap_or_default().into_iter();
        listed.filter(|graph| !matches!(graph.stands, Stands::Missing(_))).map(|graph| {
            let folder = PathBuf::from(graph.folder);
            let is_open = self.held(&folder).is_some();
            (folder, is_open)
        })
    }

    fn graph_with(&self, id: &GivenId) -> Result<PathBuf, Failure> {
        let lang = self.of_all.device.now().spoken();
        let is_it = |folder: &PathBuf| {
            let file = outside::file_in(folder, "logseq/tine-graph-id");
            file.and_then(|file| outside::part(&file, 0, 128).ok()).and_then(|part| graph_id(&part.bytes)).as_ref()
                == Some(id)
        };
        let found = self.there().map(|(folder, _)| folder).filter(is_it).collect();
        only(found, |folder| folder).map_err(|all| {
            all.map_or_else(|| Failure::new(Code::NotFound, words::link_no_graph(lang)), |all| several(lang, all))
        })
    }

    /// The graphs to look for this block in: those that are open, if one of them has it, else those with a file that says so.
    fn may_have(&self, id: &GivenId) -> Vec<PathBuf> {
        let (open, closed): (Vec<_>, Vec<_>) = self.there().partition(|(_, is_open)| *is_open);
        let has = |folder: &PathBuf| {
            matches!(
                self.looks_in(folder, |graph| match graph.directory.who_has(id, &graph.pages) {
                    Answer::Is(who) => who,
                    Answer::NotYet => None,
                }),
                Ok(Some(_))
            )
        };
        let open: Vec<PathBuf> = open.into_iter().map(|(folder, _)| folder).filter(has).collect();
        if !open.is_empty() {
            return open;
        }
        closed.into_iter().map(|(folder, _)| folder).filter(|folder| files_give(folder, id)).collect()
    }

    /// The same on the graph that he used last. Nothing is captured into the Guide; and for a capture none has to be open.
    /// `None`: also if he has to choose one first.
    pub fn open_used(&self, wants: Wants) -> Result<Option<Opened>, String> {
        let is_box = matches!(wants, Wants::Box);
        let folder = match self.in_front(!is_box) {
            None if is_box => self.listed()?.into_iter().next().map(|graph| graph.folder.into()),
            here => here,
        };
        folder.map_or(Ok(None), |folder: PathBuf| self.open(&folder, wants, false))
    }

    /// The key that is to open the box from any program; and what the desktop may call that. `None`: none is wanted. Takes as
    /// long as the drive does.
    pub fn capture_key(&self) -> Option<(String, String)> {
        let device = self.of_all.device.with_what_is_wished();
        let says = words::capture_name(device.spoken());
        (!device.capture_key.is_empty()).then_some((device.capture_key, says))
    }

    pub fn capture_key_is(&self, now: CaptureKey) {
        self.of_all.device.key_is(now.clone());
        self.all().iter().for_each(|held| held.windows.capture_key_is(&now));
    }

    /// Whoever wants to see something at once sees it.
    fn starts_in_tray(&self, wants: &Wants) -> bool {
        let device = self.of_all.device.now();
        device.tray && device.starts_in_tray && matches!(wants, Wants::Window(None))
    }

    /// Whether an icon in the tray was wanted when Tine began; costs nothing.
    pub fn had_tray(&self) -> bool {
        self.of_all.device.now().tray
    }

    /// What stands in the menu of the icon in the tray, in the order of its acts, and whether that is read from the right.
    /// `None`: none is wanted. Takes as long as the drive does.
    pub fn tray(&self) -> Option<([String; 4], bool)> {
        let device = self.of_all.device.with_what_is_wished();
        let lang = device.spoken();
        let says = [
            words::tray_menu_show(lang),
            words::tray_menu_hide(lang),
            words::capture_name(lang),
            words::tray_menu_quit(lang),
        ];
        device.tray.then_some((says, lang == InLanguage::Persian))
    }

    pub fn tray_is(&self, now: Tray) {
        self.of_all.device.tray_is(now);
        self.all().iter().for_each(|held| held.windows.tray_is(now));
    }

    /// Whether what is hidden can be had back.
    pub fn has_tray(&self) -> bool {
        matches!(self.of_all.device.tray(), Tray::Stands { .. })
    }

    /// A window was minimised.
    pub fn minimized(&self, window: &str) {
        if self.has_tray()
            && self.of_all.device.now().tray_minimized
            && let Some(windows) = self.of(window)
        {
            windows.asks_to_hide(window);
        }
    }

    /// An authority for it, if none is there yet. `None`: another app has it, and has opened what is wanted.
    fn holds(&self, folder: &Path, wants: &Wants) -> Result<Option<Arc<Held>>, Failure> {
        let _one = lock(&self.one_at_a_time);
        self.holds_now(folder, wants)
    }
    /// The same, when nothing else is opened or let go meanwhile.
    fn holds_now(&self, folder: &Path, wants: &Wants) -> Result<Option<Arc<Held>>, Failure> {
        if self.is_over.load(Relaxed) {
            return Err(Failure::new(Code::Busy, "Tine is just closing"));
        }
        if let Some(held) = self.held(folder) {
            return Ok(Some(held));
        }
        self.stands_apart(folder, &true_place(folder))?;
        let of_all = self.of_all.clone();
        let windows = |running| {
            let began = if self.all().is_empty() { self.began } else { Instant::now() };
            Windows::at_launch(running, folder, self.drawers.clone(), began, self.debug, of_all)
        };
        let Some(held) = holder::take(folder, wants, &self.want, windows)? else { return Ok(None) };
        let held = Arc::new(held);
        lock(&self.open).push(held.clone());
        Ok(Some(held))
    }

    /// `block`: the cursor to it.
    fn takes(
        &self,
        folder: &Path,
        wants: Wants,
        block: Option<BlockId>,
        is_new: bool,
    ) -> Result<Option<Opened>, Failure> {
        let _one = lock(&self.one_at_a_time);
        let Some(held) = self.holds_now(folder, &wants)? else { return Ok(None) };
        if held.windows.is_empty() {
            held.has_windows_again();
        }
        let windows = held.windows.clone();
        let Wants::Window(show) = wants else {
            windows.plans_box();
            return Ok(Some(Opened { windows, planned: vec![], is_box: true }));
        };
        let begin = if windows.front_name().is_none() {
            windows.begins_with(show.map(|show| ToWindow::Go(show, block)));
            windows.begins()
        } else if is_new {
            vec![Begin::With(show.unwrap_or(Show::Journal))]
        } else {
            if let Some(show) = show {
                windows.tell_now_or_first(None, ToWindow::Go(show, block));
            }
            vec![]
        };
        if !guide::is_one(&self.drawers, &held.folder) {
            self.of_all.device.is_used(held.drawer.clone(), true);
        }
        let planned = begin.into_iter().map(|begin| windows.planned(begin)).collect();
        Ok(Some(Opened { windows, planned, is_box: false }))
    }

    /// Two graphs, one within the other, would both write the same files (chapter 10).
    fn stands_apart(&self, folder: &Path, place: &Path) -> Result<(), String> {
        let lang = self.of_all.device.now().spoken();
        let ours = self.all().into_iter().map(|held| held.folder.clone());
        let others = outside::graphs(&self.drawers).unwrap_or_default().into_iter().map(|graph| {
            let is_held = move || {
                graph.address.as_deref().and_then(socket::connect).is_some()
                    || outside::is_held(&self.drawers, &graph.drawer) // an app that has no socket
            };
            (graph.folder, Box::new(is_held) as Box<dyn Fn() -> bool>)
        });
        for (other, is_open) in ours.map(|folder| (folder, Box::new(|| true) as Box<dyn Fn() -> bool>)).chain(others) {
            let there = true_place(&other);
            let (is_within, is_around) = (place.starts_with(&there), there.starts_with(place));
            if there != place && (is_within || is_around) && is_open() {
                let (folder, other) = (folder.display().to_string(), other.display().to_string());
                return Err(if is_within {
                    words::graph_within(lang, &folder, &other)
                } else {
                    words::graph_around(lang, &folder, &other)
                });
            }
        }
        Ok(())
    }

    /// The graphs that were open here and not taken off the list, the last one first.
    fn listed(&self) -> Result<Vec<Listed>, String> {
        let lang = self.of_all.device.now().spoken();
        let listed = listed_graphs(&self.drawers)?;
        let mut there = outside::graphs(&self.drawers).map_err(|e| e.to_string())?;
        let place = |drawer: String| {
            let graph = there.swap_remove(there.iter().position(|graph| graph.drawer == drawer)?);
            let stands = why_not(lang, &graph).map_or(Stands::Closed, Stands::Missing);
            Some(Listed { drawer, name: name_of(&graph.folder), folder: graph.folder.display().to_string(), stands })
        };
        Ok(listed.into_iter().filter_map(place).collect())
    }

    /// `window`: that which asks.
    pub fn list(&self, window: &str) -> Result<Vec<Listed>, String> {
        self.of_all.device.with_what_is_wished(); // one that was just opened is to be there
        let mut listed = self.listed()?;
        for held in self.all().iter().filter(|held| !held.windows.is_empty()) {
            if let Some(graph) = listed.iter_mut().find(|graph| graph.drawer == held.drawer) {
                graph.stands = if held.windows.has(window) { Stands::Here } else { Stands::Open };
            }
        }
        Ok(listed)
    }

    /// Takes a graph off the list. Nothing of it is touched, nor of what Tine keeps for it.
    pub fn unlist(&self, drawer: &str) -> Result<(), String> {
        self.of_all.device.unlist(drawer.to_owned())
    }

    pub fn dress(&self) -> Dress {
        self.of_all.device.now().dress
    }

    pub fn choice(&self, failed: Option<(String, String)>) -> Choice {
        let device = self.of_all.device.now();
        Choice { language: device.spoken(), failed }
    }

    /// He says that the graph of this drawer lies here now: all that Tine keeps for it comes along, also what is not saved yet.
    /// If it can't be that one, nothing is opened, and it stays in the list: he has to know that something may wait there.
    pub fn has_moved(&self, drawer: &str, folder: &Path) -> Result<(), String> {
        let lang = self.of_all.device.now().spoken();
        let folder_said = folder.display().to_string();
        match outside::has_moved(&self.drawers, drawer, folder) {
            Ok(true) => Ok(()),
            Ok(false) => Err(words::graph_not_that_one(lang, &folder_said)),
            Err(e) => Err(words::graph_unread(lang, &folder_said, &e.to_string())),
        }
    }

    /// The folder that he has named or chosen, if it can be a graph. One that is open has its window, wherever it is now.
    pub fn chosen(&self, folder: &str) -> Result<PathBuf, String> {
        let lang = self.of_all.device.now().spoken();
        let named = named(lang, folder)?;
        let place = true_place(&named);
        if self.all().iter().any(|held| true_place(&held.folder) == place) {
            return Ok(named);
        }
        let named = with_notes(lang, named)?;
        let is_known = || outside::graphs(&self.drawers).is_ok_and(|all| all.iter().any(|one| one.folder == named));
        if is_inside_linux(&named) && !is_known() {
            let warned = lock(&self.warned).replace(named.clone());
            if warned.as_ref() != Some(&named) {
                return Err(words::graph_inside_linux(lang, &named.display().to_string()));
            }
        }
        Ok(named)
    }

    /// Where the folder of a new graph is offered: beside the one that is open, else with his `documents`, whose place the system says.
    pub fn place_for_new(&self, window: &str, documents: Option<PathBuf>) -> String {
        let held = self.all().into_iter().find(|held| held.windows.has(window));
        let beside = held.and_then(|held| held.folder.parent().map(Path::to_path_buf));
        let documents = documents.filter(|folder| folder.is_dir());
        beside.or(documents).or_else(home).map(|folder| folder.display().to_string()).unwrap_or_default()
    }

    /// Makes a graph with nothing in it, and answers with its folder.
    pub fn make(&self, above: &str, name: &str) -> Result<PathBuf, String> {
        let lang = self.of_all.device.now().spoken();
        let above = named(lang, above)?;
        if !page::is_folder_name(name) {
            return Err(words::graph_bad_name(lang));
        }
        let folder = above.join(name);
        self.stands_apart(&folder, &true_place(&above).join(name))?;
        outside::new_graph(&folder).map_err(|e| match e.kind() {
            ErrorKind::AlreadyExists => words::graph_name_taken(lang, &folder.display().to_string()),
            ErrorKind::NotFound => words::graph_no_folder(lang, &above.display().to_string()),
            _ => words::graph_not_made(lang, &folder.display().to_string(), &e.to_string()),
        })?;
        Ok(folder)
    }

    /// Shows this page of the Guide, in the window it has or a new one. `afresh`: of a new Guide; the folder of the one before.
    pub fn guide(&self, page: Option<String>, afresh: bool) -> Result<(Option<Opened>, Option<String>), String> {
        let (folder, before) = guide::ready(&self.drawers, afresh).map_err(|e| e.to_string())?;
        let shows = Show::Page(page.unwrap_or_else(|| guide::FIRST.into()));
        let opened = self.open(&folder, Wants::Window(Some(shows)), false)?;
        Ok((opened, before.map(|folder| folder.display().to_string())))
    }
}

/// By which it is opened: a `title::` goes before the name of the file.
fn name_in(graph: &Snapshot, page: &Page) -> String {
    graph.directory.name_of(page.id).unwrap_or(&page.name).to_owned()
}

/// The one that was found. `Err`: none, or the folders of several.
fn only<T>(mut found: Vec<T>, folder: impl Fn(&T) -> &PathBuf) -> Result<T, Option<Vec<String>>> {
    if found.len() > 1 {
        return Err(Some(found.iter().map(|one| folder(one).display().to_string()).collect()));
    }
    found.pop().ok_or(None)
}

/// A copied folder has the same ids. Which is meant nobody knows, so none is opened.
fn several(lang: InLanguage, candidates: Vec<String>) -> Failure {
    Failure { candidates, ..Failure::new(Code::Ambiguous, words::link_several(lang)) }
}

/// A name as a notice can hold it: the link that it came with is a stranger's.
fn short(name: &str) -> String {
    const LETTERS: usize = 80;
    let end = name.char_indices().nth(LETTERS).map(|(at, _)| at);
    end.map_or_else(|| name.to_owned(), |end| format!("{}…", &name[..end]))
}

/// Does a page's file give a block this id? So that a graph isn't opened for nothing; only its directory knows.
fn files_give(folder: &Path, id: &GivenId) -> bool {
    use std::io::Read;
    let settings = page::Settings::default();
    let gives = |file: &Path| {
        let mut bytes = vec![];
        if outside::file(file).and_then(|mut file| file.read_to_end(&mut bytes)).is_err() {
            return false;
        }
        page::seems_to_give(&String::from_utf8_lossy(&bytes), id)
    };
    let mut folders = vec![String::new()];
    while let Some(within) = folders.pop() {
        for entry in folder.join(&within).read_dir().into_iter().flatten().flatten() {
            let (way, Ok(kind)) = (format!("{within}{}", entry.file_name().to_string_lossy()), entry.file_type())
            else {
                continue;
            };
            if kind.is_dir() && settings.is_page(&format!("{way}/a.md")) {
                folders.push(way + "/");
            } else if kind.is_file() && settings.is_page(&way) && gives(&entry.path()) {
                return true;
            }
        }
    }
    false
}

/// A folder as he has typed it, or as "Copy as path" of Windows gives it: in quotes, which no name there can have.
fn named(lang: InLanguage, folder: &str) -> Result<PathBuf, String> {
    let quoted = if cfg!(windows) { '"' } else { ' ' };
    match folder.trim().trim_matches(quoted) {
        "" => Err(words::graph_which(lang)),
        folder => {
            let below = folder.strip_prefix("~/").and_then(|below| Some(home()?.join(below)));
            std::path::absolute(below.unwrap_or_else(|| folder.into())).map_err(|e| e.to_string())
        }
    }
}

/// By the way in that Windows has to the files of its Linux. What writes there does not hear of Tine's lock.
fn is_inside_linux(folder: &Path) -> bool {
    let named = folder.to_string_lossy().to_lowercase();
    let at = named.strip_prefix(r"\\?\unc\").or_else(|| named.strip_prefix(r"\\")).unwrap_or_default();
    at.starts_with(r"wsl.localhost\") || at.starts_with(r"wsl$\")
}

#[test]
fn what_lies_inside_linux() {
    for there in [r"\\wsl.localhost\Ubuntu\home\me", r"\\wsl$\Debian\notes", r"\\?\UNC\WSL.localhost\Ubuntu\x"] {
        assert!(is_inside_linux(Path::new(there)), "{there}");
    }
    for elsewhere in [r"C:\wsl$\notes", r"\\server\wsl$\notes", "/home/me/wsl$", r"D:\notes"] {
        assert!(!is_inside_linux(Path::new(elsewhere)), "{elsewhere}");
    }
}

fn home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

/// Behind all links; of a folder that isn't there, as it was named.
fn true_place(folder: &Path) -> PathBuf {
    folder.canonicalize().unwrap_or_else(|_| folder.to_path_buf())
}

/// Why this graph can't be opened, as far as can be seen from outside.
fn why_not(lang: InLanguage, outside::Place { folder, is_there, .. }: &outside::Place) -> Option<String> {
    match is_there {
        Ok(true) => None,
        Ok(false) => Some(words::graph_another(lang)),
        Err(e) if e.kind() == ErrorKind::NotFound && folder.parent().is_some_and(Path::exists) => {
            Some(words::graph_gone(lang))
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Some(words::graph_no_drive(lang)),
        Err(e) if e.kind() == ErrorKind::PermissionDenied => Some(words::graph_not_allowed(lang)),
        Err(e) => Some(e.to_string()),
    }
}

/// If there are notes in it that Tine can read, or nothing at all. Changes nothing.
fn with_notes(lang: InLanguage, folder: PathBuf) -> Result<PathBuf, String> {
    let shown = folder.display().to_string();
    if !folder.exists() {
        return Err(words::graph_no_folder(lang, &shown));
    }
    let unread = |e: std::io::Error| words::graph_unread(lang, &shown, &e.to_string());
    if folder.read_dir().map_err(unread)?.next().is_none() {
        return Ok(folder);
    }
    if ["db.sqlite", "logseq/db.sqlite"].iter().any(|file| folder.join(file).is_file()) {
        return Err(words::graph_database(lang, &shown));
    }
    match has_notes(&folder) {
        Ok(true) => Ok(folder),
        Ok(false) => Err(words::graph_no_notes(lang, &shown)),
        Err(e) => Err(unread(e)),
    }
}

/// Looks no further than the first. An error: there is none where one could look.
fn has_notes(folder: &Path) -> std::io::Result<bool> {
    if ["logseq/config.edn", "pages", "journals"].iter().any(|name| folder.join(name).exists()) {
        return Ok(true);
    }
    let (mut folders, mut unread) = (vec![folder.to_path_buf()], None);
    while let Some(folder) = folders.pop() {
        let entries = match folder.read_dir() {
            Ok(entries) => entries,
            Err(e) => {
                unread = Some(e);
                continue;
            }
        };
        for entry in entries.flatten().filter(|entry| !entry.file_name().to_string_lossy().starts_with('.')) {
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => folders.push(entry.path()),
                Ok(kind) if kind.is_file() => {
                    let ending = entry.path().extension().map(|e| e.to_ascii_lowercase());
                    if ending.is_some_and(|e| ["md", "markdown", "org"].iter().any(|note| e == *note)) {
                        return Ok(true);
                    }
                }
                _ => {} // links are no pages (questions.md)
            }
        }
    }
    unread.map_or(Ok(false), Err)
}
