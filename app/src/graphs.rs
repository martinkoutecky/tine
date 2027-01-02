//! Several graphs in one process (N16): which graph a window is of, what the list of graphs asks for, and what follows when a
//! graph has no window any more.
use crate::ask::{self, Answer, Means, Question, has_windows};
use crate::{Comes, close, inspectable, leaves, open, open_box, stays_for_the_copied, tray};
use doors::{Choice, Failure, First, Graphs, Held, LastQuestion, Listed, Opened, Wanted, Wants, Windows};
#[cfg(target_os = "linux")]
use gdkwayland::WaylandDisplay;
#[cfg(target_os = "linux")]
use gtk::glib::object::Cast;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;
use tauri::ipc::{CommandArg, CommandItem, InvokeError};
use tauri::{AppHandle, Manager, State, Webview, WebviewUrl, WebviewWindowBuilder, Window, Wry};

/// The window in which he chooses a graph: it has none.
pub(crate) const CHOICE: &str = "choice";

pub(crate) fn graphs(app: &impl Manager<Wry>) -> Arc<Graphs> {
    app.state::<Arc<Graphs>>().inner().clone()
}

/// With the windows of its graph and its name. `None`: it has just gone.
pub(crate) fn of<T>(window: &Webview, does: impl FnOnce(&Windows, &str) -> T) -> Option<T> {
    graphs(window).of(window.label()).map(|windows| does(&windows, window.label()))
}

/// In a command: the windows of the graph of the one that calls.
pub(crate) struct Own(pub(crate) Arc<Windows>);

impl Deref for Own {
    type Target = Arc<Windows>;
    fn deref(&self) -> &Arc<Windows> {
        &self.0
    }
}
impl<'de> CommandArg<'de, Wry> for Own {
    fn from_command(command: CommandItem<'de, Wry>) -> Result<Self, InvokeError> {
        let window = command.message.webview();
        graphs(&window).of(window.label()).map(Own).ok_or_else(|| InvokeError::from("this window has no graph"))
    }
}

/// Makes the windows, or brings the one in front forward. `instead`: this one closes, as by its frame: so what waits in it goes
/// into its own graph first, also a file that takes long. It has the keyboard until then, so no key of its goes elsewhere.
fn shows(
    app: &AppHandle,
    Opened { windows, planned, is_box }: Opened,
    instead: Option<&Webview>,
) -> Result<bool, String> {
    if is_box {
        return open_box(app, &windows, true).map(|()| false).map_err(|e| e.to_string());
    }
    let is_there = planned.is_empty();
    let mut made = None;
    for plan in planned {
        match open(app, &windows, plan, Comes::Behind) {
            Ok(window) => made = Some(window),
            Err(e) if made.is_none() => return Err(e.to_string()),
            Err(e) => eprintln!("tine: a window can't be made: {e}"),
        }
    }
    let mut closing = false;
    if let Some(window) = instead.filter(|_| !is_there)
        && let Some(own) = graphs(app).of(window.label())
    {
        close(app, &own, window.label());
        closing = true;
    }
    let made: Option<&Webview> = made.as_ref().map(AsRef::as_ref);
    if let Some(window) = made.map(Webview::window).or_else(|| app.get_window(&windows.front_name()?)) {
        tray::shows_all(app, Some(window.label()));
        comes_forward(&window);
    }
    let _ = made.map(Webview::set_focus); // one that was made behind another hasn't got it in its own window
    if let Some(choice) = app.get_window(CHOICE) {
        let _ = choice.destroy();
    }
    is_ready(app, &windows);
    Ok(closing)
}

/// So that the box for captures opens at once.
fn is_ready(app: &AppHandle, windows: &Windows) {
    if windows.keeps_box()
        && let Err(e) = open_box(app, windows, false)
    {
        eprintln!("tine: the box for captures can't be made: {e}");
    }
}

pub(crate) fn comes_forward(window: &Window) {
    tray::unhides(window);
    let _ = window.unminimize();
    let _ = window.set_focusable(true); // one that was made behind another takes no focus on Linux until it is drawn
    let _ = window.set_focus();
}

/// The window he had last, also if it was put away.
#[cfg(target_os = "macos")]
pub(crate) fn front_comes(app: &AppHandle) {
    let front = graphs(app).front().and_then(|windows| app.get_window(&windows.front_name()?));
    tray::shows_all(app, front.as_ref().map(|window| window.label()));
    front.or_else(|| app.get_window(CHOICE)).iter().for_each(comes_forward);
}

/// His own styles may hide everything, and this question is no page that they reach. The windows come meanwhile.
fn asks_about_styles(app: &AppHandle, windows: &Windows) {
    let Some([asks, about, without, with]) = graphs(app).asks_about_styles() else { return };
    let over = windows.front_name().and_then(|name| app.get_window(&name));
    let without_them = Means::Is(Box::new(|app| graphs(app).styles_are_off(true)));
    let answers =
        vec![Answer { says: without, means: without_them }, Answer { says: with, means: Means::Is(Box::new(|_| ())) }];
    ask::ask(app, over.as_ref(), Question { name: "styles".to_owned(), asks, about, answers });
}

pub(crate) fn begins(app: &AppHandle, first: First) -> tauri::Result<()> {
    match first {
        First::Graph { opened: Opened { windows, is_box: true, .. }, .. } => open_box(app, &windows, true),
        First::Graph { opened: Opened { windows, planned, .. }, in_tray } => {
            let comes = if in_tray { Comes::Hidden } else { Comes::InFront };
            planned.into_iter().try_for_each(|plan| open(app, &windows, plan, comes).map(drop))?;
            let app = app.clone();
            std::thread::spawn(move || {
                asks_about_styles(&app, &windows);
                is_ready(&app, &windows); // no start waits for the drive
            });
            Ok(())
        }
        First::Choice(failed) => {
            app.manage(graphs(app).choice(failed));
            let choice = WebviewWindowBuilder::new(app, CHOICE, WebviewUrl::App("choosing.html".into()))
                .browser_accelerator_keys(false);
            let choice = crate::looks::worn(app, choice, &graphs(app).dress());
            let made = choice.title("Tine Next").inner_size(860.0, 620.0).build()?;
            crate::sizes(made.as_ref());
            crate::place::fits(&made)?;
            inspectable(made.as_ref())
        }
    }
}

/// The next window that is brought forward may come, for this token. On X each may, and hears nothing of tokens.
#[cfg(target_os = "linux")]
pub(crate) fn may_come_forward(token: &str) {
    if let Some(Ok(display)) = gtk::gdk::Display::default().map(|display| display.downcast::<WaylandDisplay>()) {
        display.set_startup_notification_id(token);
    }
}

/// Windows that are asked for from outside; not on the main thread.
pub(crate) fn hears(app: &AppHandle, wanted: impl IntoIterator<Item = Wanted>) {
    for wanted in wanted {
        #[cfg(target_os = "linux")]
        if let Some(token) = wanted.token.clone() {
            let _ = app.run_on_main_thread(move || may_come_forward(&token));
        }
        // who starts Tine again wants back what he doesn't see, and no new window beside it
        let was_hidden = matches!(wanted.wants, Wants::Window(_)) && tray::any_is_hidden(app);
        let came = match (&wanted.graph, &wanted.wants) {
            (_, Wants::Link(link)) => follows(app, link, false),
            (None, wants) => goes_on(app, wants.clone()).map_err(Failure::from),
            (Some(graph), wants) => graphs(app)
                .open(graph, wants.clone(), !was_hidden)
                .and_then(|opened| opened.map_or(Ok(()), |opened| shows(app, opened, None).map(drop)))
                .map_err(Failure::from),
        };
        wanted.answered(came);
    }
}

/// To where a `tine://` link leads. `is_his`: he has pressed it here. Else, while one of our windows has the keyboard, he has not
/// pressed it anywhere: he is writing, and his next letter would go elsewhere. So it is only offered. Not on the main thread.
pub(crate) fn follows(app: &AppHandle, link: &str, is_his: bool) -> Result<(), Failure> {
    let graphs = graphs(app);
    let led = graphs.leads(link); // may take long, so who has the keyboard is asked after it
    let writes_in = app.windows().into_values().find(|window| window.is_focused().unwrap_or(false));
    let writes_in = writes_in.map(|window| window.label().to_owned()).filter(|name| graphs.of(name).is_some());
    let led = led.inspect_err(|why| {
        let hears = writes_in.clone().or_else(|| graphs.front()?.front_name());
        hears.iter().for_each(|window| graphs.is_not_followed(window, why));
        // who has pressed it in a browser sees no window that is behind it
        let behind = hears.filter(|_| writes_in.is_none()).and_then(|window| app.get_window(&window));
        behind.inspect(comes_forward);
    })?;
    if let Some(window) = writes_in.filter(|_| !is_his) {
        graphs.offers(&window, &led, link);
        return Ok(());
    }
    Ok(graphs.goes(led)?.map_or(Ok(()), |opened| shows(app, opened, None).map(drop))?)
}

/// On the graph that he used last. Without one he has to choose it first. Not on the main thread.
pub(crate) fn goes_on(app: &AppHandle, wants: Wants) -> Result<(), String> {
    if let Some(opened) = graphs(app).open_used(wants)? {
        return shows(app, opened, None).map(drop);
    }
    app.get_window(CHOICE).iter().for_each(comes_forward);
    Ok(())
}

// ---- The list

pub(crate) async fn aside<T: Send + 'static>(
    does: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(does).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) fn choice(choice: State<'_, Choice>) -> Choice {
    choice.inner().clone()
}

#[tauri::command]
pub(crate) async fn graphs_listed(window: Webview) -> Result<Vec<Listed>, String> {
    aside(move || graphs(&window).list(window.label())).await
}

/// `is_new`: in a window beside this one, else instead of it. `was`: the drawer of a graph that he says lies there now.
#[tauri::command]
pub(crate) async fn open_graph(
    window: Webview,
    folder: String,
    is_new: bool,
    was: Option<String>,
) -> Result<bool, String> {
    aside(move || {
        let folder = graphs(&window).chosen(&folder)?;
        if let Some(drawer) = was {
            graphs(&window).has_moved(&drawer, &folder)?;
        }
        goes_to(&window, &folder, is_new)
    })
    .await
}

/// A new one: `name` below the folder `above`.
#[tauri::command]
pub(crate) async fn make_graph(window: Webview, above: String, name: String, is_new: bool) -> Result<bool, String> {
    aside(move || {
        let folder = graphs(&window).make(&above, &name)?;
        goes_to(&window, &folder, is_new)
    })
    .await
}

fn goes_to(window: &Webview, folder: &Path, is_new: bool) -> Result<bool, String> {
    let app = window.app_handle();
    let Some(opened) = graphs(app).open(folder, Wants::Window(None), false)? else { return Ok(false) };
    shows(app, opened, (!is_new).then_some(window))
}

#[tauri::command]
pub(crate) async fn unlist_graph(window: Webview, drawer: String) -> Result<(), String> {
    aside(move || graphs(&window).unlist(&drawer)).await
}

/// Shows this page of the Guide; the folder of the one before, if it is a new one.
#[tauri::command]
pub(crate) async fn open_guide(app: AppHandle, page: Option<String>, afresh: bool) -> Result<Option<String>, String> {
    aside(move || {
        let (opened, before) = graphs(&app).guide(page, afresh)?;
        opened.map_or(Ok(()), |opened| shows(&app, opened, None).map(drop))?;
        Ok(before)
    })
    .await
}

#[tauri::command]
pub(crate) fn show_folder(folder: String) -> Result<(), String> {
    open::that_detached(folder).map_err(|e| e.to_string())
}

/// Where a new graph is offered to be.
#[tauri::command]
pub(crate) fn place_for_graph(window: Webview) -> String {
    graphs(&window).place_for_new(window.label(), window.path().document_dir().ok())
}

/// The system's own box for folders. `None`: nothing was chosen. The page says the words, as it knows the language.
#[tauri::command]
pub(crate) async fn choose_path(
    window: Webview,
    title: String,
    choose: String,
    cancel: String,
    program: bool,
) -> Option<String> {
    let (tell, hear) = std::sync::mpsc::channel();
    let own = window.clone();
    window
        .run_on_main_thread(move || {
            path_box(&own, &title, [&choose, &cancel], program, move |path| drop(tell.send(path)))
        })
        .ok()?;
    let chosen = tauri::async_runtime::spawn_blocking(move || hear.recv().ok().flatten()).await.ok()?;
    chosen.map(|path: PathBuf| path.display().to_string())
}

/// Where the box for a program begins.
const PROGRAMS: &str = if cfg!(target_os = "macos") {
    "/Applications"
} else if cfg!(windows) {
    r"C:\Program Files"
} else {
    "/usr/bin"
};

#[cfg(target_os = "linux")]
fn path_box(
    over: &Webview,
    title: &str,
    [choose, cancel]: [&str; 2],
    program: bool,
    chosen: impl Fn(Option<PathBuf>) + 'static,
) {
    use gtk::prelude::{DialogExt, FileChooserExt, GtkWindowExt, WidgetExt};
    use gtk::{FileChooserAction, FileChooserDialog, ResponseType};
    let buttons = [(cancel, ResponseType::Cancel), (choose, ResponseType::Accept)];
    let over = over.window().gtk_window().ok();
    let what = if program { FileChooserAction::Open } else { FileChooserAction::SelectFolder };
    let chooser = FileChooserDialog::with_buttons(Some(title), over.as_ref(), what, &buttons);
    chooser.set_default_response(ResponseType::Accept);
    if program {
        chooser.set_current_folder(PROGRAMS);
    }
    chooser.set_modal(true);
    chooser.set_destroy_with_parent(true);
    chooser.connect_response(move |chooser, response| {
        chosen(if response == ResponseType::Accept { chooser.filename() } else { None });
        chooser.close();
    });
    chooser.show();
}
#[cfg(not(target_os = "linux"))]
fn path_box(
    over: &Webview,
    title: &str,
    _: [&str; 2],
    program: bool,
    chosen: impl Fn(Option<PathBuf>) + Send + 'static,
) {
    let asks = rfd::AsyncFileDialog::new().set_title(title).set_parent(&over.window());
    tauri::async_runtime::spawn(async move {
        let path = if program { asks.set_directory(PROGRAMS).pick_file().await } else { asks.pick_folder().await };
        chosen(path.map(|path| path.path().to_path_buf()));
    });
}

// ---- The end of a graph, and of the program

/// He has let something go that is not saved: what he has copied may stand nowhere else, so it outlives the program.
static KEEPS_THE_COPIED: AtomicBool = AtomicBool::new(false);

/// How often it is looked whether what is waited for is over.
const STILL: Duration = Duration::from_millis(500);

/// He quits before he has chosen a graph.
pub(crate) fn ends_the_choice(app: &AppHandle) {
    match app.get_window(CHOICE) {
        Some(choice) => drop(choice.destroy()),
        None if graphs(app).all().is_empty() => ends(app.clone()),
        None => {}
    }
}

/// A window has gone. A graph without one is let go when it is saved: while he works in another graph it is waited for that, and
/// he is told; with the last window of all, he is asked (chapter 12). When all are let go the program ends. When the system ends
/// the session it doesn't ask us.
pub(crate) fn ends(app: AppHandle) {
    let graphs = graphs(&app);
    if !graphs.begins_to_end() {
        return;
    }
    std::thread::spawn(move || {
        loop {
            for held in graphs.without_windows() {
                match held.last_question() {
                    None => graphs.lets_go(&held),
                    Some(question) if !has_windows(&app) && held.windows.is_empty() => {
                        return ask_whether_to_end(&app, &held, question);
                    }
                    Some(_) => drop(graphs.front().map(|front| held.tells(&front))),
                }
            }
            if !has_windows(&app) && graphs.is_over() {
                if !KEEPS_THE_COPIED.load(Relaxed) {
                    return leaves(&app);
                }
                tray::goes_away(&app);
                return stays_for_the_copied(&app);
            }
            if graphs.without_windows().is_empty() {
                graphs.ends_not_yet();
                // one may have gone at this moment
                let is_over = || graphs.without_windows().is_empty() && (has_windows(&app) || !graphs.all().is_empty());
                if is_over() || !graphs.begins_to_end() {
                    return;
                }
            }
            std::thread::sleep(STILL);
        }
    });
}

fn ask_whether_to_end(app: &AppHandle, held: &Arc<Held>, LastQuestion { question, about, text }: LastQuestion) {
    let [back, again, copy, anyway, copied] = held.words_of_the_last_question();
    let is_open = Arc::new(AtomicBool::new(true));
    let is = |says: String, does: fn(&AppHandle, &Arc<Held>)| {
        let (held, is_open) = (held.clone(), is_open.clone());
        let means = move |app: &AppHandle| {
            if is_open.swap(false, Relaxed) {
                graphs(app).ends_not_yet();
                does(app, &held);
            }
        };
        Answer { says, means: Means::Is(Box::new(means)) }
    };
    let answers = vec![
        is(anyway, |app, held| {
            KEEPS_THE_COPIED.store(true, Relaxed);
            let (app, held) = (app.clone(), held.clone());
            std::thread::spawn(move || {
                graphs(&app).lets_go(&held);
                ends(app); // another one may wait for its question
            });
        }),
        Answer { says: copy, means: Means::Copies { text, then: copied } },
        is(again, |app, _| ends(app.clone())),
        is(back, |app, held| {
            for begin in held.windows.begins() {
                let _ = open(app, &held.windows, held.windows.planned(begin), Comes::InFront);
            }
        }),
    ];
    let name = "unsaved";
    if !ask::ask(app, None, Question { name: name.to_owned(), asks: question, about, answers }) {
        return leaves(app); // the program's log says it (`Held::close`)
    }
    while is_open.load(Relaxed) {
        // it goes by itself when everything is saved after all, or a window is there again
        if (held.is_saved() || has_windows(app)) && is_open.swap(false, Relaxed) {
            ask::is_over(app, name);
            graphs(app).ends_not_yet();
            ends(app.clone());
        }
        std::thread::sleep(STILL);
    }
}
