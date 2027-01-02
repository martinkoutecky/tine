//! Holding a graph: finding who has it, taking it by turns, listening for commands (N2, N3).
use crate::answers::Questions;
use crate::begun::begins_days;
use crate::commands::{Role, carry_out};
use crate::device::{InLanguage, kept_backups};
use crate::places;
use crate::socket::{self, Socket, Stream};
use crate::wire::{Begun, Code, Failure, Reply, Request, hear, say};
use crate::{Show, ToWindow, Windows, words};
use authority::{AtTheEnd, Closed, NotOpened, Running};
use serde::{Deserialize, Serialize};
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// Who has the graph and does not answer for so long is named to the user; nobody breaks his lock (N3).
pub(crate) const PATIENCE: Duration = Duration::from_secs(10);
/// `tine serve` ends so long after the last command (N2).
const IDLE: Duration = Duration::from_secs(600);
/// So long the files have when the program ends; what is only in the log by then is carried out at the next start (N13).
const FILES: Duration = Duration::from_secs(2);
/// What `tine serve` prints when commands can come.
pub(crate) const READY: &str = "ready";

/// What a start of the program is for.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Wants {
    /// A window, on this if it says so.
    Window(Option<Show>),
    /// The box for captures.
    Box,
    /// To go where a `tine://` link leads; in which graph, only the app finds out (`Graphs::leads`).
    Link(String),
}

/// What is asked for from outside: by another start of the program.
pub struct Wanted {
    /// `None`: a window of the app itself is to come to the front, or the box to be on the graph used last.
    pub graph: Option<PathBuf>,
    pub wants: Wants,
    /// What the desktop has given the other start, so that a window may come to the front for it. Wayland lets none come by itself.
    pub token: Option<String>,
    reply: Sender<Reply>,
}

impl Wanted {
    pub(crate) fn new(graph: Option<PathBuf>, wants: Wants, token: Option<String>, reply: Sender<Reply>) -> Self {
        Wanted { graph, wants, token, reply }
    }

    /// The window is there, or will be; or why it isn't.
    pub fn answered(self, came: Result<(), Failure>) {
        let reply = came.map_or_else(|why| Reply::Done(Err(why)), |()| Reply::Opened);
        let _ = self.reply.send(reply);
    }
}

/// The graph is this process's until it ends or lets it go.
pub struct Held {
    pub windows: Arc<Windows>,
    pub(crate) folder: PathBuf,
    /// By this it is known, wherever it lies.
    pub(crate) drawer: String,
    graph: Running,
    socket: Mutex<Option<Socket>>,
    /// While it can't be saved and has no window, that is said once.
    is_told: AtomicBool,
}

impl Held {
    /// The last window is closed. `None`: everything is in the files, and Tine can end.
    pub fn last_question(&self) -> Option<LastQuestion> {
        self.windows.plugins.pause(); // one that goes on changing would keep it from ever being saved
        let left = self.graph.before_the_end(FILES);
        (!left.is_saved()).then(|| LastQuestion::of(&self.graph, &left, self.windows.language()))
    }

    /// Its answers in the active language: go back, try again, copy the text, end all the same; and what is said when it is copied.
    pub fn words_of_the_last_question(&self) -> [String; 5] {
        let lang = self.windows.language();
        [
            words::closing_back(lang),
            words::closing_again(lang),
            words::closing_copy(lang),
            words::closing_end(lang),
            words::closing_copied(lang),
        ]
    }

    /// It has no window, and is not saved: whoever writes in another graph now is told which pages wait.
    pub fn tells(&self, front: &Windows) {
        if self.is_told.load(Relaxed) {
            return;
        }
        let left = self.graph.at_the_end();
        let pages = left.pages.into_iter().map(|page| page.name).collect();
        if front.tell_front(ToWindow::StillUnsaved { graph: name_of(&self.folder), pages }) {
            self.is_told.store(true, Relaxed);
        }
    }

    /// He is there again.
    pub(crate) fn has_windows_again(&self) {
        self.is_told.store(false, Relaxed);
    }

    /// While he is being asked the drive may have come back.
    pub fn is_saved(&self) -> bool {
        self.graph.at_the_end().is_saved()
    }

    /// The last window is closed: everything is saved, or it is said what could not be.
    pub(crate) fn close(&self) {
        // before the graph is let go: whoever starts now shall wait for it, not talk to one that ends
        self.socket.lock().unwrap_or_else(PoisonError::into_inner).take();
        self.windows.plugins.ends();
        self.windows.diagnostics.finish();
        self.windows.history.close();
        self.windows.styles.are_seen();
        ends(&self.graph, FILES);
    }
}

/// Where nobody can be asked any more it is said in the program's log; all of the text, if it stands nowhere else.
fn ends(graph: &Running, patience: Duration) {
    let Closed::StillUnsaved(left) = graph.close(patience) else { return };
    if left.is_logged && patience.is_zero() {
        // the files were not waited for: whoever has the graph next writes them at once
    } else if left.is_logged {
        for page in left.pages {
            eprintln!("tine: {} is not saved yet ({}); it will be when Tine is opened again", page.name, page.why);
        }
    } else {
        let LastQuestion { question, about, text } = LastQuestion::of(graph, &left, InLanguage::English);
        eprintln!("tine: {question}\n{about}\n\n{text}");
    }
}

/// Asked when all windows are closed and a page is not in its file, or a text that came off its page is not kept (chapter 12).
pub struct LastQuestion {
    pub question: String,
    /// Which, why, and what becomes of their text if he ends all the same.
    pub about: String,
    /// All of it, to be copied.
    pub text: String,
}

impl LastQuestion {
    fn of(graph: &Running, left: &AtTheEnd, lang: InLanguage) -> LastQuestion {
        let snapshot = graph.snapshot();
        let (mut about, mut text) = (String::new(), String::new());
        for page in &left.pages {
            let why = crate::diagnostics::unsaved(&page.why, lang).1;
            about += &format!("{}\n", words::closing_unsaved_page(lang, &page.name, &why));
            let Some(now) = snapshot.pages.get(page.page) else { continue };
            let plain = || now.row().iter().map(|b| b.whole_text().into_owned() + "\n").collect();
            text += &format!("{}\n\n{}\n", page.name, graph.as_file(now).unwrap_or_else(plain));
        }
        for lost in &left.to_keep {
            let said = String::from_utf8_lossy(&lost.text);
            let begins: String = said.lines().next().unwrap_or_default().chars().take(60).collect();
            let why_not = crate::diagnostics::unsaved(&left.why_not, lang).1;
            about += &format!("{}\n", words::closing_unsaved_text(lang, &begins, &lost.belongs_to, &why_not));
            text += &format!("{}\n\n{said}\n", lost.belongs_to);
        }
        if left.owes_settings {
            about += "logseq/config.edn\n";
        }
        about += &format!("\n{}", if left.is_logged { words::closing_kept(lang) } else { words::closing_lost(lang) });
        LastQuestion { question: words::closing_unsaved(lang), about, text }
    }
}

/// How one calls a graph.
pub(crate) fn name_of(folder: &Path) -> String {
    folder.file_name().map_or_else(|| folder.display().to_string(), |name| name.to_string_lossy().into_owned())
}

/// The app wants to hold the graph itself. `None`: another app has it, and has opened what is wanted.
pub(crate) fn take(
    graph: &Path,
    wants: &Wants,
    want: &Sender<Wanted>,
    windows: impl FnOnce(Running) -> Windows,
) -> Result<Option<Held>, Failure> {
    let until = Instant::now() + PATIENCE;
    loop {
        let address = match open(graph, true)? {
            Ok(running) => {
                let (heard, hears) = mpsc::channel();
                let windows = Arc::new(windows(running.clone()));
                let socket = take_commands(graph, &running, windows.questions(), Role::App(windows.clone()), heard);
                // the lock holds the graph, and no window waits for a socket: only other programs can't speak to it
                let socket = socket.map_err(|why| {
                    let says = words::graph_no_socket(windows.language(), &why.message);
                    windows.tell_now_or_first(None, ToWindow::OfLink { says, link: None });
                });
                let (want, folder) = (want.clone(), graph.to_path_buf());
                thread::spawn(move || {
                    for heard in hears {
                        match heard {
                            Heard::Window { wants, reply } => {
                                drop(want.send(Wanted::new(Some(folder.clone()), wants, None, reply)));
                            }
                            Heard::Stop { reply } => drop(reply.send(Reply::Stopped(false))),
                            Heard::Used => {}
                        }
                    }
                });
                return Ok(Some(Held {
                    windows,
                    folder: graph.to_path_buf(),
                    drawer: store::outside::drawer_of(graph, &drawers()?).unwrap_or_default(),
                    graph: running,
                    socket: Mutex::new(socket.ok()),
                    is_told: AtomicBool::new(false),
                }));
            }
            Err(address) => address,
        };
        if let Some(mut holder) = address.as_deref().and_then(socket::connect) {
            let _ = holder.set_read_timeout(Some(PATIENCE));
            let asked = say(&mut holder, &Request::Window(wants.clone()));
            if let Some(Reply::Opened) = asked.and_then(|()| hear(&mut BufReader::new(holder))).unwrap_or(None) {
                return Ok(None);
            }
        }
        if Instant::now() > until {
            return Err(Failure::new(Code::Busy, "another program has this graph and does not answer"));
        }
        thread::sleep(Duration::from_millis(10)); // it has let go, or not yet said where it listens
    }
}

/// `tine serve`: holds the graph for commands until the app wants it, or nobody has come for a while.
pub(crate) fn serve(graph: &Path) -> Result<(), Failure> {
    // Half broken it would only stand in the way: whoever asks starts the next one (N3).
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |what| {
        report(what);
        if !authority::is_trying() {
            std::process::abort();
        }
    }));
    let running = open(graph, false)?.map_err(|_| Failure::new(Code::Busy, "another program has this graph"))?;
    let (heard, hears) = mpsc::channel();
    let socket = take_commands(graph, &running, Arc::new(Questions::of(&running)), Role::Serve, heard)?;
    let history = crate::git::Keeper::of(&running, graph, |_| {});
    println!("{READY}");
    let _ = std::io::stdout().flush();
    let end = loop {
        match hears.recv_timeout(IDLE) {
            Ok(Heard::Used) => {}
            Ok(Heard::Window { reply, .. }) => break End::Handed(reply),
            Ok(Heard::Stop { reply }) => break End::Stopped(reply),
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => break End::Idle,
        }
    };
    drop(socket);
    let reply = match end {
        End::Handed(app) => {
            ends(&running, Duration::ZERO); // what is owed goes over with the log (N3)
            Some((app, Reply::Yours))
        }
        End::Stopped(asked) => {
            history.close();
            ends(&running, FILES);
            Some((asked, Reply::Stopped(true)))
        }
        End::Idle => {
            history.close();
            ends(&running, FILES);
            None
        }
    };
    if let Some((to, reply)) = reply {
        let _ = to.send(reply);
        thread::sleep(Duration::from_millis(50)); // for the reply; whoever is cut off connects anew and asks again
    }
    Ok(())
}

/// Why `tine serve` ends.
enum End {
    /// The app takes the graph.
    Handed(Sender<Reply>),
    Stopped(Sender<Reply>),
    Idle,
}

/// `Err` inside: somebody else has it, at this address if he has said one.
fn open(graph: &Path, for_the_app: bool) -> Result<Result<Running, Option<String>>, Failure> {
    let drawers = drawers()?;
    match Running::open(graph, &drawers, for_the_app) {
        Ok(running) => {
            running.keep_backups(kept_backups(&drawers));
            begins_days(&running);
            Ok(Ok(running))
        }
        Err(NotOpened::HeldBy(address)) => Ok(Err(address)),
        Err(NotOpened::NoLocks) => Err(Failure::new(
            Code::NotSafe,
            "nothing can be locked in Tine's folder, so only the app can open the graph",
        )),
        Err(NotOpened::Graph(why)) => Err(Failure::new(Code::NotReached, format!("{}: {}", graph.display(), why))),
        Err(NotOpened::Drawer(why)) => Err(Failure::new(Code::NotReached, format!("{}: {}", drawers.display(), why))),
    }
}

pub(crate) fn drawers() -> Result<std::path::PathBuf, Failure> {
    places::drawers().ok_or_else(|| Failure::new(Code::NotReached, "this account has no home folder"))
}

/// What was heard at the socket besides commands.
enum Heard {
    /// Another start of the program wants a window; `reply` goes back to it.
    Window { wants: Wants, reply: Sender<Reply> },
    /// `tine serve --stop`.
    Stop { reply: Sender<Reply> },
    /// Somebody has commanded something.
    Used,
}

/// Listens at a socket until the process ends, and says in the drawer where.
fn take_commands(
    graph: &Path,
    running: &Running,
    questions: Arc<Questions>,
    role: Role,
    heard: Sender<Heard>,
) -> Result<Socket, Failure> {
    let failed = |e: std::io::Error| Failure::new(Code::NotReached, format!("{}: {e}", graph.display()));
    let socket = Socket::new(&drawers()?).map_err(failed)?;
    let listener = socket.listener.try_clone().map_err(failed)?;
    let (running, folder) = (running.clone(), graph.to_path_buf());
    running.set_address(socket.address().map_err(failed)?);
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (folder, running, questions, role, heard) =
                (folder.clone(), running.clone(), questions.clone(), role.clone(), heard.clone());
            thread::spawn(move || answer(stream, &folder, &running, questions, &role, &heard));
        }
    });
    Ok(socket)
}

fn answer(
    mut stream: Stream,
    folder: &Path,
    running: &Running,
    questions: Arc<Questions>,
    role: &Role,
    heard: &Sender<Heard>,
) {
    let Ok(Some(request)) = stream.try_clone().and_then(|s| hear(&mut BufReader::new(s))) else { return };
    let (reply, replies) = mpsc::channel();
    let (call, again): (_, Option<Begun>) = match request {
        Request::Do(call) => (call, None),
        Request::Again { begun, call } => (call, Some(begun)),
        Request::Window(wants) => return pass_on(stream, heard, Heard::Window { wants, reply }, &replies),
        Request::Start { .. } => return, // to the app's own socket
        Request::Stop => return pass_on(stream, heard, Heard::Stop { reply }, &replies),
    };
    let _ = heard.send(Heard::Used);
    let done = carry_out(folder, running, questions, role.clone(), call, again, &mut |begun| {
        drop(say(&mut stream, &Reply::Begun(begun)))
    });
    // else the connection ends without an answer, and the client asks whoever has the graph next
    if let Some(done) = done {
        let _ = say(&mut stream, &Reply::Done(done));
    }
    let _ = heard.send(Heard::Used);
}

/// What the holder itself has to answer.
fn pass_on(mut stream: Stream, heard: &Sender<Heard>, what: Heard, replies: &Receiver<Reply>) {
    let _ = heard.send(what);
    if let Ok(reply) = replies.recv() {
        let _ = say(&mut stream, &reply);
    }
}
