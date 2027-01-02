//! The program: puts the doors and the window together. design/18-doors.md
#![cfg_attr(windows, windows_subsystem = "windows")]

mod ask;
mod cannot;
mod capture_key;
mod graphs;
#[cfg(target_os = "linux")]
mod hand;
mod looks;
#[cfg(target_os = "macos")]
mod menu;
#[cfg(target_os = "linux")]
mod pasted;
mod player;
mod plugins;
mod print;
mod publish;
#[cfg(target_os = "linux")]
mod sign;
mod stream;
mod tray;
mod views;

use ask::{Answer, Means, Question, Questions};
use doors::{
    Begin, Cannot, Closing, Died, File, ForTheApp, FromWindow, Given, Graphs, LinkTo, NoFile, NotYet, OnClipboard,
    Opening, Piece, Planned, Size, Start, ToWindow, Turns, Windows,
};
use graphs::{Own, graphs, of};
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
#[cfg(target_os = "linux")]
use std::time::Duration;
use tauri::http::{Response, StatusCode, header};
use tauri::ipc::{Channel, InvokeBody, Request};
use tauri::{
    AppHandle, DragDropEvent, Manager, RunEvent, Webview, WebviewEvent, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, Window, WindowEvent,
};
use views::Views;

/// So long one whose words are on the clipboard may take to hand them over.
#[cfg(target_os = "linux")]
const ANOTHER_PROGRAM: Duration = Duration::from_secs(2);

/// This web view gets the size that everything has on this device (chapter 18). Readers of PDFs, players and what is printed have
/// their own.
pub(crate) fn sizes(webview: &Webview) {
    let _ = webview.set_zoom(graphs(webview).size());
}

/// For the window that asks, and for the questions that are open: nobody tells those.
#[tauri::command]
fn apply_size(window: Webview) {
    sizes(&window);
    window.app_handle().webviews().iter().filter(|(label, _)| ask::is_one(label)).for_each(|(_, asks)| sizes(asks));
}

#[tauri::command]
fn opened(window: Webview, windows: Own, stream: Channel<ToWindow>) -> Result<Opening, String> {
    let (opening, messages) = windows.opened(window.label()).ok_or("this window was not planned")?;
    given_unseen(&windows, window.label());
    let own = window.clone();
    std::thread::spawn(move || {
        messages.into_iter().try_for_each(|message| match message {
            ToWindow::YourLast { request, .. } => asks_for_the_last(&window, request, &stream),
            ToWindow::Device(device) => {
                looks::grounded(&window.window(), &device.dress);
                stream.send(ToWindow::Device(device))
            }
            message => stream.send(message),
        })
    });
    if windows.is_closing(own.label()) {
        let _ = closes_after_all(&own);
    }
    Ok(opening)
}

#[tauri::command]
fn said(app: AppHandle, window: Webview, windows: Own, messages: Vec<FromWindow>) -> Result<(), String> {
    for wanted in windows.hear(window.label(), messages) {
        match wanted {
            ForTheApp::OpenWindow(show) => {
                let plan = windows.planned(Begin::With(show));
                makes_a_window(&app, &windows, move |app, windows| open(app, windows, plan, Comes::InFront).map(drop))
            }
            ForTheApp::OpenAddress(address) => {
                let (windows, name) = (windows.0.clone(), window.label().to_owned());
                std::thread::spawn(move || {
                    if doors::leads_to_no_file(&address) || open::that_detached(&address).is_err() {
                        windows.not_opened(&name, address);
                    }
                });
                Ok(())
            }
            ForTheApp::FollowLink(link) => {
                let app = app.clone();
                std::thread::spawn(move || graphs::follows(&app, &link, true)); // the window says why not
                Ok(())
            }
            ForTheApp::PlayFile(file) => {
                let (windows, name) = (windows.0.clone(), window.label().to_owned());
                std::thread::spawn(move || {
                    if windows.media(&file).is_none_or(|path| open::that_detached(path).is_err()) {
                        windows.not_opened(&name, file);
                    }
                });
                Ok(())
            }
            ForTheApp::EditDrawing(file) => {
                let (windows, name) = (windows.0.clone(), window.label().to_owned());
                std::thread::spawn(move || {
                    let Some((path, kind, program)) = windows.drawing(&file) else {
                        return windows.not_opened(&name, file);
                    };
                    let programs = match (&program, kind) {
                        (Some(own), _) => vec![own.into()],
                        (None, doors::DrawingKind::Drawio) => places_of_drawio(),
                        (None, doors::DrawingKind::Excalidraw) => vec![], // it has none of its own for a computer
                    };
                    if !programs.iter().any(|program| starts_with(program, &path)) {
                        windows.drawing_not_opened(&name, file, kind, program);
                    }
                });
                Ok(())
            }
            ForTheApp::OpenFile(file) => {
                let (windows, name) = (windows.0.clone(), window.label().to_owned());
                std::thread::spawn(move || {
                    windows.until_saved(&name, &file);
                    if open::that_detached(&file).is_err() {
                        windows.not_opened(&name, file.display().to_string());
                    }
                });
                Ok(())
            }
            ForTheApp::ShowFile(file) => {
                let folder = file.parent().unwrap_or(&file);
                if !show_in_folder(&file) && open::that_detached(folder).is_err() {
                    windows.not_opened(window.label(), folder.display().to_string());
                }
                Ok(())
            }
            ForTheApp::SaveReport { ticket, save, cancel } => {
                choose_save(&window, "tine-report.txt", &save, &cancel, move |win, path| {
                    of(win, |windows, name| windows.report_path(name, ticket, path));
                });
                Ok(())
            }
            ForTheApp::SaveFile { ticket, name, save, cancel } => {
                choose_save(&window, &name, &save, &cancel, move |win, path| {
                    of(win, |windows, name| windows.save_file_path(name, ticket, path));
                });
                Ok(())
            }
            ForTheApp::Quit => {
                quit(&app);
                Ok(())
            }
            ForTheApp::Close => window.window().destroy(),
            ForTheApp::ToFront(name) => app.get_window(&name).map_or(Ok(()), |window| {
                graphs::comes_forward(&window);
                Ok(())
            }),
            ForTheApp::OpenBox => makes_a_window(&app, &windows, |app, windows| open_box(app, windows, true)),
            ForTheApp::HideBox => hide_box(&app, &windows),
            ForTheApp::EndBoxes => {
                let all = graphs(&app).all();
                all.iter()
                    .filter(|held| held.windows.box_is_hidden())
                    .try_for_each(|held| hide_box(&app, &held.windows))
            }
            ForTheApp::OwnStyles { are_off } => {
                graphs(&app).styles_are_off(are_off);
                Ok(())
            }
            ForTheApp::StylesOfDevice => {
                graphs(&app).styles_of_device_are_other();
                Ok(())
            }
            ForTheApp::CaptureKey => {
                capture_key::holds(&app);
                Ok(())
            }
            ForTheApp::Tray => {
                tray::holds(&app);
                Ok(())
            }
            ForTheApp::MayBeHidden => {
                tray::hides(&window.window());
                Ok(())
            }
            ForTheApp::MustBeSeen => {
                if !window.window().is_visible().unwrap_or(true) {
                    graphs::comes_forward(&window.window());
                }
                Ok(())
            }
        }
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// On Windows no window can be made while the page waits for an answer: both would wait for each other for ever.
fn makes_a_window(
    app: &AppHandle,
    windows: &Arc<Windows>,
    make: impl FnOnce(&AppHandle, &Windows) -> tauri::Result<()> + Send + 'static,
) -> tauri::Result<()> {
    if !cfg!(windows) {
        return make(app, windows);
    }
    let (app, windows) = (app.clone(), windows.clone());
    std::thread::spawn(move || {
        if let Err(e) = make(&app, &windows) {
            eprintln!("tine: a window can't be made: {e}");
        }
    });
    Ok(())
}

#[cfg(target_os = "linux")]
fn choose_save(
    window: &Webview,
    file_name: &str,
    save: &str,
    cancel: &str,
    finish: impl Fn(&Webview, Option<std::path::PathBuf>) + 'static,
) {
    use gtk::prelude::{DialogExt, FileChooserExt, GtkWindowExt, WidgetExt};
    use gtk::{FileChooserAction, FileChooserDialog, ResponseType};
    let Ok(over) = window.window().gtk_window() else {
        return finish(window, None);
    };
    let buttons = [(cancel, ResponseType::Cancel), (save, ResponseType::Accept)];
    let chooser = FileChooserDialog::with_buttons(Some(save), Some(&over), FileChooserAction::Save, &buttons);
    chooser.set_modal(true);
    chooser.set_destroy_with_parent(true);
    chooser.set_do_overwrite_confirmation(true);
    chooser.set_current_name(file_name);
    chooser.set_default_response(ResponseType::Accept);
    let own = window.clone();
    chooser.connect_response(move |chooser, response| {
        let path = if response == ResponseType::Accept { chooser.filename() } else { None };
        finish(&own, path);
        chooser.close();
    });
    chooser.show();
}

#[cfg(not(target_os = "linux"))]
fn choose_save(
    window: &Webview,
    file_name: &str,
    save: &str,
    _: &str,
    finish: impl Fn(&Webview, Option<std::path::PathBuf>) + Send + 'static,
) {
    let mut asked = rfd::AsyncFileDialog::new().set_title(save).set_file_name(file_name);
    // then the system puts it behind a name that he types without it
    if let Some(ends) = Path::new(file_name).extension().and_then(|ends| ends.to_str()) {
        asked = asked.add_filter(ends.to_uppercase(), &[ends]);
    }
    let asked = asked.set_parent(&window.window()).save_file();
    let own = window.clone();
    tauri::async_runtime::spawn(async move {
        let file = asked.await;
        finish(&own, file.map(|file| file.path().to_path_buf()));
    });
}

/// Where draw.io lies if he has not said it: as its own packages put it there (github.com/jgraph/drawio-desktop, and Flathub).
fn places_of_drawio() -> Vec<std::path::PathBuf> {
    if cfg!(target_os = "macos") {
        return vec!["draw.io".into()]; // the name of an app: the system knows where
    }
    if cfg!(target_os = "windows") {
        let under = |folder: &str, rest: &str| std::env::var_os(folder).map(|at| Path::new(&at).join(rest));
        let all = [
            under("ProgramFiles", r"draw.io\draw.io.exe"),
            under("LOCALAPPDATA", r"Programs\draw.io\draw.io.exe"),
            Some("draw.io.exe".into()),
        ];
        return all.into_iter().flatten().collect();
    }
    vec!["drawio".into(), "/var/lib/flatpak/exports/bin/com.jgraph.drawio.desktop".into()]
}

/// Starts this program with this file, without a shell. `false`: there is no such program.
fn starts_with(program: &Path, file: &Path) -> bool {
    // `open` would hand both to `cmd` there, to which % and & in a name mean something
    #[cfg(windows)]
    return std::process::Command::new(program).arg(file).spawn().is_ok();
    #[cfg(not(windows))]
    open::with_detached(file, program.to_string_lossy()).is_ok()
}

/// `false`: nobody here can do that; then its folder has to be enough.
#[cfg(target_os = "linux")]
fn show_in_folder(file: &Path) -> bool {
    use gtk::prelude::ToVariant;
    use gtk::{gio, glib};
    let Ok(address) = glib::filename_to_uri(file, None) else { return false };
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else { return false };
    let asks = (vec![address.as_str()], "").to_variant();
    let (name, path) = ("org.freedesktop.FileManager1", "/org/freedesktop/FileManager1");
    let how = gio::DBusCallFlags::NONE;
    bus.call_sync(Some(name), path, name, "ShowItems", Some(&asks), None, how, 2000, gio::Cancellable::NONE).is_ok()
}
#[cfg(target_os = "macos")]
fn show_in_folder(file: &Path) -> bool {
    std::process::Command::new("open").arg("-R").arg(file).status().is_ok_and(|s| s.success())
}
#[cfg(target_os = "windows")]
fn show_in_folder(file: &Path) -> bool {
    // It wants the quotes around the path alone, and no `/` in it; what it doesn't find it answers with another folder.
    let way: std::path::PathBuf = file.components().collect();
    let asks = format!("/select,\"{}\"", way.display());
    let mut explorer = std::process::Command::new("explorer");
    std::os::windows::process::CommandExt::raw_arg(&mut explorer, asks);
    way.exists() && explorer.spawn().is_ok()
}

/// The pages of our windows come from here.
const OURS: &str =
    if cfg!(any(windows, target_os = "android")) { "http://tauri.localhost" } else { "tauri://localhost" };

/// The answer to an address of `core.file` (N15).
fn answer_with(file: Result<File, NoFile>) -> Response<Vec<u8>> {
    // a drawing (SVG) could run programs and fetch from the net if ever it were opened as a page
    let nothing = "default-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:; sandbox";
    let mut answer = Response::builder()
        .header(header::CONTENT_SECURITY_POLICY, nothing)
        // the kind is what we say, not what the bytes look like
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CACHE_CONTROL, "no-cache")
        .header(header::ACCEPT_RANGES, "bytes")
        // for a page's own script, as the reader of PDFs, which asks for parts
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, OURS)
        .header(header::ACCESS_CONTROL_ALLOW_HEADERS, "range")
        .header(header::ACCESS_CONTROL_EXPOSE_HEADERS, "content-range");
    let bytes = match file {
        Ok(File { kind, bytes, from, size }) => {
            answer = answer.header(header::CONTENT_TYPE, kind);
            if let Some(from) = from {
                let last = from + bytes.len() as u64 - 1;
                let part = format!("bytes {from}-{last}/{size}");
                answer = answer.status(StatusCode::PARTIAL_CONTENT).header(header::CONTENT_RANGE, part);
            }
            bytes
        }
        Err(NoFile::Nothing) => {
            answer = answer.status(StatusCode::NOT_FOUND);
            Vec::new()
        }
        Err(NoFile::Beyond(size)) => {
            let whole = format!("bytes */{size}");
            answer = answer.status(StatusCode::RANGE_NOT_SATISFIABLE).header(header::CONTENT_RANGE, whole);
            Vec::new()
        }
    };
    answer.body(bytes).expect("headers of letters and numbers")
}

/// A piece of a file that the page brings into the graph: its bytes as they are, the rest in headers. The answer comes when it was
/// taken; that of the last piece is the way to the file.
#[tauri::command]
async fn bring(window: Webview, windows: Own, request: Request<'_>) -> Result<Option<String>, String> {
    let said = |name: &str| request.headers().get(name).and_then(|value| value.to_str().ok());
    let bytes = match request.body() {
        InvokeBody::Raw(bytes) => bytes.clone(),
        InvokeBody::Json(_) => return Err("no bytes".into()),
    };
    let piece = Piece {
        number: said("tine-number").and_then(|n| n.parse().ok()).ok_or("no number")?,
        name: said("tine-name").and_then(doors::decoded),
        bytes,
        is_last: said("tine-last").is_some(),
    };
    let (windows, name) = (windows.0.clone(), window.label().to_owned());
    let brought = tauri::async_runtime::spawn_blocking(move || windows.bring(&name, piece));
    brought.await.map_err(|e| e.to_string())?
}

/// What another program would get that pastes now; `selected`: with the middle button, on Linux. Nothing, if it can't be reached.
#[cfg(target_os = "linux")]
#[tauri::command]
async fn clipboard(app: AppHandle, selected: bool) -> Result<String, ()> {
    let (tell, hear) = std::sync::mpsc::channel();
    let ask = move || {
        let which = if selected { gtk::gdk::SELECTION_PRIMARY } else { gtk::gdk::SELECTION_CLIPBOARD };
        gtk::Clipboard::get(&which).request_text(move |_, text| {
            let _ = tell.send(text.unwrap_or_default().to_owned());
        });
    };
    app.run_on_main_thread(ask).map_err(drop)?;
    let text = tauri::async_runtime::spawn_blocking(move || hear.recv_timeout(ANOTHER_PROGRAM).unwrap_or_default());
    text.await.map_err(drop)
}
#[cfg(not(target_os = "linux"))]
#[tauri::command]
fn clipboard(selected: bool) -> String {
    (!selected).then(desk::clipboard::text).flatten().unwrap_or_default()
}

/// Why a paste has brought nothing; the words are those of `Lacks` in `ui/src/channel`.
#[cfg(target_os = "linux")]
#[tauri::command]
async fn clipboard_lacks(app: AppHandle) -> &'static str {
    let (tell, hear) = std::sync::mpsc::channel();
    let ask = move || {
        let kinds = gtk::gdk::Atom::intern("TARGETS");
        gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD).request_contents(&kinds, move |_, said| {
            let _ = tell.send(said.targets().is_some_and(|kinds| !kinds.is_empty()));
        });
    };
    if app.run_on_main_thread(ask).is_err() {
        return "NoAnswer";
    }
    match tauri::async_runtime::spawn_blocking(move || hear.recv_timeout(ANOTHER_PROGRAM)).await {
        Ok(Ok(false)) => "Empty",
        Ok(Ok(true)) => "Unusable",
        _ => "NoAnswer",
    }
}
/// Never "Empty": the system keeps what was copied when its program has gone, so nothing has to come back.
#[cfg(not(target_os = "linux"))]
#[tauri::command]
fn clipboard_lacks() -> &'static str {
    desk::clipboard::text().map_or("NoAnswer", |_| "Unusable")
}

/// A picture of the graph goes onto the clipboard, by its way from the graph's folder. `false`: it can't be had, or not here.
#[cfg(target_os = "linux")]
#[tauri::command]
async fn copy_picture(app: AppHandle, windows: Own, file: String) -> Result<bool, ()> {
    let Some((path, kind)) = windows.picture(&file) else { return Ok(false) };
    let (tell, hear) = std::sync::mpsc::channel();
    let put = move || _ = tell.send(pasted::put(path, kind));
    if app.run_on_main_thread(put).is_err() {
        return Ok(false);
    }
    let is_put = tauri::async_runtime::spawn_blocking(move || hear.recv_timeout(ANOTHER_PROGRAM).unwrap_or(false));
    Ok(is_put.await.unwrap_or(false))
}
#[cfg(target_os = "macos")]
#[tauri::command]
fn copy_picture(windows: Own, file: String) -> bool {
    windows.picture(&file).is_some_and(|(path, _)| desk::clipboard::puts_picture(&path))
}
/// There the page does it (`drawnOnClipboard` in ui/src/channel).
#[cfg(windows)]
#[tauri::command]
fn copy_picture(_file: String) -> bool {
    false
}

/// For a paste while the clipboard is empty: what was cut before Tine was closed.
#[tauri::command]
async fn last_cut(windows: Own) -> Option<String> {
    let windows = windows.0;
    tauri::async_runtime::spawn_blocking(move || windows.last_cut()).await.ok().flatten()
}

/// Where the page itself is shown less of it (`doors::bringing`).
#[cfg(target_os = "linux")]
#[tauri::command]
async fn on_clipboard(window: Webview, windows: Own) -> Result<Option<OnClipboard>, String> {
    let (tell, hear) = std::sync::mpsc::channel();
    let asked = window.run_on_main_thread(move || pasted::ask(move |found| drop(tell.send(found))));
    asked.map_err(|e| e.to_string())?;
    let found = tauri::async_runtime::spawn_blocking(move || hear.recv_timeout(ANOTHER_PROGRAM).ok());
    let Some(pasted::Found { text, html, given }) = found.await.map_err(|e| e.to_string())? else { return Ok(None) };
    Ok(Some(OnClipboard { text, html, files: windows.offer(window.label(), given) }))
}
#[cfg(not(target_os = "linux"))]
#[tauri::command]
async fn on_clipboard() -> Option<OnClipboard> {
    None
}

/// What was offered goes into the graph.
#[tauri::command]
async fn take(window: Webview, windows: Own, offered: u64, number: u64) -> Result<String, String> {
    let (windows, name) = (windows.0.clone(), window.label().to_owned());
    let host = window.window();
    let taken =
        tauri::async_runtime::spawn_blocking(move || windows.take(&name, offered, number, || drop(host.destroy())));
    taken.await.map_err(|e| e.to_string())?
}

/// To be copied for other programs.
#[tauri::command]
fn link_to(windows: Own, to: LinkTo) -> Result<String, String> {
    windows.link_to(to)
}

/// The page is asked what to copy, or is given a paste, as if the key was pressed. By itself it may do the one only while a
/// key is being answered, and the other never. The event "asked" follows when it has done so, also if nothing came of it.
#[tauri::command]
fn asks(window: Webview, what: String) -> Result<(), String> {
    if !["Copy", "Paste", "PasteAsPlainText"].contains(&&*what) {
        return Err(what);
    }
    let own = window.clone();
    let done = move || own.eval("window.dispatchEvent(new Event('asked'))");
    #[cfg(not(target_os = "linux"))]
    let what = match &*what {
        "Copy" => desk::Edit::Copy,
        "Paste" => desk::Edit::Paste,
        _ => desk::Edit::PasteAsPlainText,
    };
    #[cfg(windows)]
    let asked = window.with_webview(move |view| {
        let when_answered = done.clone();
        if desk::view::edits(&view.controller(), what, move || drop(when_answered())).is_err() {
            let _ = done();
        }
    });
    #[cfg(target_os = "linux")]
    let asked = window.with_webview(move |view| {
        use webkit2gtk::WebViewExt;
        view.inner().execute_editing_command(&what);
    });
    #[cfg(target_os = "macos")]
    let asked = window.with_webview(move |view| desk::view::edits(view.inner(), what));
    #[cfg(not(windows))]
    let asked = asked.and_then(|()| done());
    asked.map_err(|e| e.to_string())
}

const FAILS_ONCE: &str = "if (!sessionStorage.failed) { sessionStorage.failed = 1; document.getElementById = () => { throw Error('TINE_TEST_WHITE'); }; }";

/// `sessionStorage.falls = "typed:x reads:y"`: the core falls in `typed` when a letter x comes, then, when it was loaded again, in `reads`
/// at y. It is a real fall: the function is entered with an address where nothing is.
const FALLS: &str = r#"{
  const load = WebAssembly.instantiateStreaming, text = new TextDecoder();
  const guard = (exports) => Object.fromEntries(Object.entries(exports).map(([name, does]) => [name, !name.startsWith("window_") ? does : (...given) => {
    const [next = "", ...rest] = (sessionStorage.falls ?? "").split(" ");
    const [where, word] = next.split(":");
    const says = () => given.some((at, i) => typeof at === "number" && typeof given[i + 1] === "number" && given[i + 1] > 0 && given[i + 1] < 1000 && at > 1000 && at + given[i + 1] <= exports.memory.buffer.byteLength && text.decode(new Uint8Array(exports.memory.buffer, at, given[i + 1])).includes(word));
    if (!where || name !== `window_${where}` || (word && !says())) return does(...given);
    sessionStorage.falls = rest.join(" ");
    return does(0x7ffffff0, ...given.slice(1));
  }]));
  const fitted = (made) => ({ module: made.module, instance: { exports: guard(made.instance.exports) } });
  WebAssembly.instantiateStreaming = async (...given) => fitted(await load.apply(WebAssembly, given));
  const plain = WebAssembly.instantiate;
  WebAssembly.instantiate = async (...given) => { const made = await plain.apply(WebAssembly, given); return made.instance ? fitted(made) : made; };
}"#;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Comes {
    /// It takes the keyboard.
    InFront,
    Behind,
    /// It waits in the tray.
    Hidden,
}

/// Makes a window that is planned.
pub(crate) fn open(app: &AppHandle, windows: &Windows, plan: Planned, comes: Comes) -> tauri::Result<WebviewWindow> {
    let made = build(app, windows, &plan, comes);
    if made.is_err() {
        windows.closed(&plan.name);
    }
    made
}

fn build(app: &AppHandle, windows: &Windows, plan: &Planned, comes: Comes) -> tauri::Result<WebviewWindow> {
    let size = plan.size;
    let builder = WebviewWindowBuilder::new(app, &plan.name, WebviewUrl::default())
        .title(windows.title())
        .focused(comes != Comes::Behind) // on X it would get no keyboard when it is shown
        .visible(comes != Comes::Hidden)
        .inner_size(size.width, size.height)
        .maximized(size.maximized);
    let window = made(looks::worn(app, builder, &graphs(app).dress()))?;
    tray::watches(&window)?;
    if comes == Comes::InFront {
        window.set_focus()?;
    }
    Ok(window)
}

fn made(builder: WebviewWindowBuilder<'_, tauri::Wry, AppHandle>) -> tauri::Result<WebviewWindow> {
    // A button that copies. Since 2.54 WebKitGTK lets it only while somebody has just clicked, and forgets that with each question to
    // the page, as `hand.rs` asks one between the press and its release.
    let builder = builder.enable_clipboard_access().browser_accelerator_keys(false); // F5 would load the page again
    // Elsewhere the page itself is given the files that are dropped on it; for WebKitGTK `on_event` hears of them.
    #[cfg(not(target_os = "linux"))]
    let builder = builder.disable_drag_drop_handler();
    // `TINE_TEST_WHITE=1`: the page of a window fails when it is loaded first.
    let is_to_fail = cfg!(debug_assertions) && std::env::var_os("TINE_TEST_WHITE").is_some();
    let builder = if is_to_fail { builder.initialization_script(FAILS_ONCE) } else { builder };
    // `TINE_TEST_FALLS=1`: the core of a window falls when a test has asked for it there.
    let may_fall = cfg!(debug_assertions) && std::env::var_os("TINE_TEST_FALLS").is_some();
    let builder = if may_fall { builder.initialization_script(FALLS) } else { builder };
    // The page begins below the title bar. By Tauri's default it lies under the bar too, and only WebKit moves what is drawn in it
    // down: a PDF reader or a film, which is placed by the page's own measures, lay too high by the bar's height.
    #[cfg(target_os = "macos")]
    let builder = builder.title_bar_style(tauri::TitleBarStyle::Transparent);
    let window = builder.build()?;
    #[cfg(target_os = "macos")]
    {
        mac::pages_hear_keys_first();
        window.run_on_main_thread(mac::title_bars_look_as_usual)?;
    }
    let webview = window.as_ref();
    sizes(webview);
    compose_in_the_page(webview)?;
    comes_back_when_dead(webview)?;
    #[cfg(windows)]
    closes_by_key(webview)?;
    signs_when_left(webview)?;
    tells_what_is_given(webview)?;
    in_order(webview)?;
    inspectable(webview)?;
    Ok(window)
}

/// The box for captures of this graph, over whatever program is in front (chapter 15). `shows`: else it is only made ready.
pub(crate) fn open_box(app: &AppHandle, windows: &Windows, shows: bool) -> tauri::Result<()> {
    if !shows && windows.box_name().is_some() {
        return Ok(());
    }
    let (name, title) = windows.plans_box();
    let window = match app.get_window(&name) {
        Some(window) => window,
        None => build_box(app, &name, title).inspect_err(|_| {
            windows.closed(&name);
        })?,
    };
    if shows {
        window.show()?;
        graphs::comes_forward(&window);
    }
    windows.box_shown(shows);
    Ok(())
}

fn build_box(app: &AppHandle, name: &str, title: String) -> tauri::Result<Window> {
    let builder = WebviewWindowBuilder::new(app, name, WebviewUrl::default())
        .title(title)
        .inner_size(620.0, 340.0)
        .min_inner_size(380.0, 220.0)
        .center()
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false);
    let window = made(looks::worn(app, builder, &graphs(app).dress()))?;
    Ok(AsRef::<Webview>::as_ref(&window).window())
}

/// The program that was in front before has the keyboard again.
fn hide_box(app: &AppHandle, windows: &Windows) -> tauri::Result<()> {
    let Some(window) = windows.box_name().and_then(|name| app.get_window(&name)) else { return Ok(()) };
    windows.box_shown(false);
    if windows.keeps_box() { window.hide() } else { window.destroy() }
}

/// The window is asked for its last words first (N13). Only its own answer ends it, or that its page is dead, or the user, never
/// a time. It is not hidden before: without the focus the web view throws away what is being composed.
#[cfg(target_os = "linux")]
pub(crate) fn close(app: &AppHandle, _: &Windows, name: &str) {
    let Some(window) = app.get_webview(name) else { return };
    let own = window.clone();
    let asked = window.with_webview(move |view| {
        let view = view.inner();
        let Some(windows) = graphs(&own).of(own.label()) else { return drop(own.window().destroy()) };
        put_a_sign(&view, &windows, own.label());
        match windows.ask_to_close(own.label()) {
            Closing::AtOnce => drop(own.window().destroy()),
            Closing::Asked => {}
            Closing::NotYet(question) => ask_whether_to_wait(&own, question),
        }
    });
    if asked.is_err() {
        let _ = window.window().destroy();
    }
}
#[cfg(not(target_os = "linux"))]
pub(crate) fn close(app: &AppHandle, windows: &Windows, name: &str) {
    let Some(window) = app.get_webview(name) else { return };
    let sign = windows.next_sign(name); // not known yet whether it can overtake a key there
    let is_told = window.eval(format!("dispatchEvent(new CustomEvent('sign', {{ detail: {sign} }}))")).is_ok();
    match windows.ask_to_close(name) {
        Closing::NotYet(question) => ask_whether_to_wait(&window, question),
        Closing::Asked if is_told => {}
        _ => drop(window.window().destroy()),
    }
}

/// Behind the last key this window has had by now.
#[cfg(target_os = "linux")]
fn put_a_sign(view: &webkit2gtk::WebView, windows: &Windows, name: &str) {
    use gtk::prelude::WidgetExt;
    // without the keyboard it can have no key that is younger than the sign put behind them when it lost it
    if (view.has_focus() || hand::is_waiting(view))
        && let Some(sign) = sign::new(view, windows.next_sign(name))
        && !hand::waits_behind(view, &sign)
    {
        sign.put();
    }
}

/// The window is asked for its last number behind a sign: only what it is given after that is owed from then on (T3).
#[cfg(target_os = "linux")]
fn asks_for_the_last(window: &Webview, request: u64, stream: &Channel<ToWindow>) -> tauri::Result<()> {
    let (own, stream) = (window.clone(), stream.clone());
    window.with_webview(move |view| {
        of(&own, |windows, name| {
            put_a_sign(&view.inner(), windows, name);
            let _ = stream.send(ToWindow::YourLast { request, sign: windows.is_asked(name) });
        });
    })
}
#[cfg(not(target_os = "linux"))]
fn asks_for_the_last(window: &Webview, request: u64, stream: &Channel<ToWindow>) -> tauri::Result<()> {
    of(window, |windows, name| {
        windows.is_asked(name);
        given_unseen(windows, name);
    });
    stream.send(ToWindow::YourLast { request, sign: 0 })
}

/// Where the app doesn't see what its windows are given, each of them always may owe something.
fn given_unseen(windows: &Windows, name: &str) {
    if cfg!(not(target_os = "linux")) {
        windows.given(name);
    }
}

/// Keys, presses, what is dropped, and what an input method writes by itself, before the web view has it (T3).
#[cfg(target_os = "linux")]
fn tells_what_is_given(window: &Webview) -> tauri::Result<()> {
    use gtk::glib::Propagation;
    use gtk::prelude::WidgetExt;
    use webkit2gtk::{InputMethodContextExt, WebViewExt};
    let own = window.clone();
    window.with_webview(move |view| {
        let view = view.inner();
        let given = move || {
            of(&own, |windows, name| windows.given(name));
        };
        let given = std::rc::Rc::new(given);
        let tells = given.clone();
        view.connect_key_press_event(move |_, _| {
            tells();
            Propagation::Proceed
        });
        let tells = given.clone();
        view.connect_button_press_event(move |_, _| {
            tells();
            Propagation::Proceed
        });
        let tells = given.clone();
        view.connect_button_release_event(move |_, _| {
            tells();
            Propagation::Proceed
        });
        let tells = given.clone();
        view.connect_touch_event(move |_, _| {
            tells();
            Propagation::Proceed
        });
        let tells = given.clone();
        view.connect_drag_drop(move |_, _, _, _, _| {
            tells();
            false
        });
        if let Some(input) = view.input_method_context() {
            input.connect_committed(move |_, _| given());
        }
    })
}
#[cfg(not(target_os = "linux"))]
fn tells_what_is_given(_: &Webview) -> tauri::Result<()> {
    Ok(())
}

/// Keys and presses come to its page in the order of the hand (`hand.rs`).
#[cfg(target_os = "linux")]
fn in_order(window: &Webview) -> tauri::Result<()> {
    let own = window.clone();
    window.with_webview(move |view| hand::watch(&own, &view.inner()))
}
#[cfg(not(target_os = "linux"))]
fn in_order(_: &Webview) -> tauri::Result<()> {
    Ok(())
}

/// When a page loses the keyboard, to another window or to a reader over it, the input method still has the last keys of it, and
/// later answers for another. So a sign follows them at once, before the web view hears of it.
#[cfg(target_os = "linux")]
fn signs_when_left(window: &Webview) -> tauri::Result<()> {
    use gtk::prelude::WidgetExt;
    let own = window.clone();
    window.with_webview(move |view| {
        view.inner().connect_focus_out_event(move |view, _| {
            if let Some(number) = of(&own, Windows::next_sign)
                && let Some(mut sign) = sign::new(view, number)
                && !hand::waits_behind(view, &sign)
            {
                hand::put(&mut sign);
            }
            gtk::glib::Propagation::Proceed
        });
    })
}
#[cfg(not(target_os = "linux"))]
fn signs_when_left(_: &Webview) -> tauri::Result<()> {
    Ok(())
}

/// The window was asked to close, does not answer, and is asked again (Q55). The page may hang, so the box is none of its own.
fn ask_whether_to_wait(window: &Webview, NotYet { why, about, wait, anyway }: NotYet) {
    let own = window.clone();
    let closes = move |_: &AppHandle| {
        if of(&own, Windows::closes_anyway).unwrap_or(true) {
            let _ = own.window().destroy();
        }
    };
    let answers = vec![
        Answer { says: anyway, means: Means::Is(Box::new(closes)) },
        Answer { says: wait, means: Means::Is(Box::new(|_| {})) },
    ];
    let question = Question { name: silent(window.label()), asks: why, about, answers };
    let over = window.window();
    std::thread::spawn(move || ask::ask(over.app_handle(), Some(&over), question));
}

/// The name of the question about this window.
fn silent(window: &str) -> String {
    format!("silent {window}")
}

/// The page could not be made (`ui/src/shell/begin.ts`): it is white, and no key does anything. It can be closed now as one that
/// has died; and that is asked, or whether to try again.
#[tauri::command]
async fn not_begun(webview: Webview, windows: Own, why: String) -> Result<(), ()> {
    eprintln!("tine: a window could not be made: {why}");
    let died = if windows.died(webview.label()) == Died::Goes { Died::Goes } else { Died::Asks };
    comes_back(&webview, died, &why).map_err(drop)
}

fn ask_whether_again(webview: &Webview, windows: &Windows, why: &str) {
    let window = webview.window();
    let of = |does: fn(&Webview) -> tauri::Result<()>| {
        let webview = webview.clone();
        Means::Is(Box::new(move |_: &AppHandle| drop(does(&webview))))
    };
    let [asks, about, again, close] = windows.words_of_a_white_window(why);
    let answers = vec![
        Answer { says: again, means: of(|w| w.reload()) },
        Answer { says: close, means: of(|w| w.window().destroy()) },
    ];
    ask::ask(window.app_handle(), Some(&window), Question { name: silent(window.label()), asks, about, answers });
}

/// The process of a page can die under it (in the driver of the graphics, without memory). It says no last words: its window
/// goes at once, if that was asked (N13), else the page is loaded again and says what has happened. If it dies again before he
/// has done anything there, he is asked.
#[cfg(target_os = "linux")]
fn comes_back_when_dead(window: &Webview) -> tauri::Result<()> {
    use webkit2gtk::WebViewExt;
    let own = window.clone();
    window.with_webview(move |view| {
        view.inner().connect_web_process_terminated(move |view, how| {
            eprintln!("tine: the process of a page has ended: {how:?}");
            hand::waits_for_the_page(view);
            let died = of(&own, Windows::died).unwrap_or(Died::Goes);
            let _ = comes_back(&own, died, &format!("{how:?}"));
        });
    })
}
#[cfg(windows)]
fn comes_back_when_dead(window: &Webview) -> tauri::Result<()> {
    let own = window.clone();
    window.with_webview(move |view| {
        if let Err(why) = desk::view::when_dead(&view.controller(), move || has_died(&own)) {
            eprintln!("tine: nobody hears of it if the process of a page ends: {why}");
        }
    })
}
#[cfg(windows)]
fn closes_by_key(window: &Webview) -> tauri::Result<()> {
    let own = window.clone();
    window.with_webview(move |view| {
        let closes = move || {
            let window = own.window();
            // when the web view has done with the key
            tauri::async_runtime::spawn(async move { window.close() });
        };
        if let Err(why) = desk::view::when_closed_by_key(&view.controller(), closes) {
            eprintln!("tine: Alt+F4 is left to the web view: {why}");
        }
    })
}
/// All of them are heard at one place (`has_died` in `main`).
#[cfg(target_os = "macos")]
fn comes_back_when_dead(_: &Webview) -> tauri::Result<()> {
    Ok(())
}
#[cfg(not(target_os = "linux"))]
fn has_died(window: &Webview) {
    let own = window.clone();
    // when the web view has done with telling it
    tauri::async_runtime::spawn(async move {
        let app = own.app_handle().clone();
        let _ = app.run_on_main_thread(move || {
            eprintln!("tine: the process of a page has ended");
            // neither a reader nor a plugin is one of its windows
            if let Some(died) = of(&own, Windows::died) {
                let _ = comes_back(&own, died, "");
            }
        });
    });
}

fn comes_back(window: &Webview, died: Died, why: &str) -> tauri::Result<()> {
    window.state::<Arc<views::Views>>().owner_died(window.app_handle(), window.label());
    match died {
        Died::Goes => window.window().destroy(),
        Died::Again => window.reload(),
        Died::Asks => {
            of(window, |windows, _| ask_whether_again(window, windows, why));
            Ok(())
        }
    }
}

/// The core of the page has fallen at this place of our source. What the hand does from now on waits for the page loaded again. Answers
/// with the sign behind all that it did before.
#[tauri::command]
async fn fell(webview: Webview, windows: Own, at: String) -> Result<u32, String> {
    windows.fell(&at);
    #[cfg(target_os = "linux")]
    {
        let (tell, hear) = std::sync::mpsc::channel();
        let asked = webview.with_webview(move |view| {
            let _ = tell.send(hand::waits_for_the_next_page(&view.inner()));
        });
        asked.map_err(|e| e.to_string())?;
        tauri::async_runtime::spawn_blocking(move || hear.recv().unwrap_or(0)).await.map_err(|e| e.to_string())
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = webview;
        Ok(0)
    }
}

/// It has left what it still had to do for that page, or could not (`has_left`). `is_further`: that is less than was left for it. Whether it is to load that page now:
/// it does so itself, as an answer that its page no longer hears is asked for once more. `false`: he is asked first.
#[tauri::command]
fn comes_again(
    webview: Webview,
    windows: Own,
    has_left: bool,
    is_further: bool,
    at: String,
    files: Vec<(u64, u64)>,
) -> Result<bool, String> {
    let left = windows.is_left(webview.label(), has_left, is_further, &files);
    if left == Died::Again {
        webview.state::<Arc<views::Views>>().owner_died(webview.app_handle(), webview.label());
        return Ok(true);
    }
    #[cfg(target_os = "linux")]
    webview.with_webview(|view| hand::waits_no_more(&view.inner())).map_err(|e| e.to_string())?;
    comes_back(&webview, left, &at).map_err(|e| e.to_string())?;
    Ok(false)
}

/// It was to be closed when its core fell, and takes in first what was left for it.
#[cfg(target_os = "linux")]
fn closes_after_all(window: &Webview) -> tauri::Result<()> {
    let own = window.clone();
    window.with_webview(move |view| {
        of(&own, |windows, name| {
            put_a_sign(&view.inner(), windows, name);
            windows.ask_again_to_close(name);
        });
    })
}
#[cfg(not(target_os = "linux"))]
fn closes_after_all(window: &Webview) -> tauri::Result<()> {
    of(window, Windows::ask_again_to_close);
    Ok(())
}

fn size_of(window: &Window) -> tauri::Result<Size> {
    let size = window.inner_size()?.to_logical::<f64>(window.scale_factor()?);
    Ok(Size { width: size.width, height: size.height, maximized: window.is_maximized()? })
}

/// Tauri turns off on Linux that a word shows in the page while the keyboard composes it.
#[cfg(target_os = "linux")]
fn compose_in_the_page(window: &Webview) -> tauri::Result<()> {
    use webkit2gtk::{InputMethodContextExt, WebViewExt};
    window.with_webview(|view| {
        if let Some(input) = view.inner().input_method_context() {
            input.set_enable_preedit(true);
        }
    })
}
#[cfg(not(target_os = "linux"))]
fn compose_in_the_page(_: &Webview) -> tauri::Result<()> {
    Ok(())
}

/// With `TINE_NEXT_INSPECT` set, WebKit's inspector reads the page: the tests in the real app run on the very file that is
/// given to people. Without it nothing is opened.
#[cfg(target_os = "linux")]
pub(crate) fn inspectable(window: &Webview) -> tauri::Result<()> {
    use webkit2gtk::{SettingsExt, WebViewExt};
    if std::env::var_os("TINE_NEXT_INSPECT").is_none() {
        return Ok(());
    }
    window.with_webview(|view| {
        if let Some(settings) = WebViewExt::settings(&view.inner()) {
            settings.set_enable_developer_extras(true);
        }
    })
}
#[cfg(not(target_os = "linux"))]
pub(crate) fn inspectable(_: &Webview) -> tauri::Result<()> {
    Ok(())
}

/// The windows of all graphs.
pub(crate) fn quit(app: &AppHandle) {
    print::destroy_all(app);
    graphs::ends_the_choice(app);
    for held in graphs(app).all() {
        held.windows.quit().iter().for_each(|name| close(app, &held.windows, name));
    }
}

/// The program ends now.
pub(crate) fn leaves(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    if mac::session_may_end(true) {
        return;
    }
    app.exit(0);
}

/// What a program has copied goes with it. So this one stays, unseen and without the graph, until another one has taken the
/// clipboard over or something else is copied: that text may stand nowhere else.
#[cfg(target_os = "linux")]
pub(crate) fn stays_for_the_copied(app: &AppHandle) {
    fn is_ours() -> bool {
        let owner = gtk::gdk::selection_owner_get(&gtk::gdk::SELECTION_CLIPBOARD);
        owner.is_some_and(|w| w.window_type() != gtk::gdk::WindowType::Foreign)
    }
    let own = app.clone();
    let _ = app.run_on_main_thread(move || {
        if !is_ours() {
            return leaves(&own);
        }
        // `owner-change` is not told on Wayland; that ours is gone is told everywhere
        gtk::gdk::Event::set_handler(Some(move |event: &mut gtk::gdk::Event| {
            gtk::main_do_event(event);
            if event.event_type() == gtk::gdk::EventType::SelectionClear && !is_ours() {
                leaves(&own);
            }
        }));
    });
}

/// Elsewhere the system itself has what was copied.
#[cfg(not(target_os = "linux"))]
pub(crate) fn stays_for_the_copied(app: &AppHandle) {
    leaves(app);
}

fn on_event(app: &AppHandle, all: &Graphs, views: &Views, event: RunEvent) {
    match event {
        RunEvent::WindowEvent { ref label, event: WindowEvent::Destroyed, .. } if print::is_print_window(label) => {
            print::is_closed(app, label);
        }
        RunEvent::WindowEvent { ref label, .. } if print::is_print_window(label) || plugins::is_one(label) => {}
        RunEvent::WindowEvent { label, event: WindowEvent::CloseRequested { api, .. }, .. } => {
            if ask::is_one(&label) {
                api.prevent_close();
                return ask::is_closed(app, label);
            }
            if let Some(windows) = all.of(&label) {
                api.prevent_close();
                close(app, &windows, &label);
            }
        }
        RunEvent::WindowEvent { label, event: WindowEvent::Resized(_), .. } => {
            if let Some(windows) = all.of(&label)
                && let Some(Ok(size)) = app.get_window(&label).as_ref().map(size_of)
            {
                windows.sized(&label, size);
            }
            #[cfg(not(target_os = "linux"))]
            if app.get_window(&label).is_some_and(|window| window.is_minimized().unwrap_or(false)) {
                all.minimized(&label);
            }
        }
        // GTK counts as the page does at its first size, whatever the type says
        RunEvent::WindowEvent {
            label, event: WindowEvent::DragDrop(DragDropEvent::Drop { paths, position }), ..
        }
        | RunEvent::WebviewEvent {
            label,
            event: WebviewEvent::DragDrop(DragDropEvent::Drop { paths, position }),
            ..
        } if !views::is_reader(&label) && !label.starts_with(player::PREFIX) => {
            let files = paths.into_iter().filter(|path| path.is_absolute()).map(Given::File); // else an address of the web
            let size = all.size();
            if let Some(windows) = all.of(&label) {
                windows.dropped(&label, (position.x / size, position.y / size), files.collect());
            }
        }
        RunEvent::WindowEvent { label, event: WindowEvent::ThemeChanged(_), .. } => {
            if let Some(window) = app.get_window(&label) {
                looks::grounded(&window, &all.dress());
            }
        }
        RunEvent::WindowEvent { label, event: WindowEvent::Focused(true), .. } => {
            // one that was hidden meanwhile is told late
            if !app.get_window(&label).is_some_and(|window| tray::is_hidden(&window)) {
                all.focused(&label);
            }
        }
        RunEvent::WindowEvent { label, event: WindowEvent::Destroyed, .. } => {
            app.state::<stream::Streams>().closed(&label);
            views.owner_closed(&label);
            if let Some(windows) = all.of(&label) {
                if windows.closed(&label) {
                    let _ = hide_box(app, &windows); // it was ready behind this one
                }
                graphs::ends(app.clone());
            }
            ask::is_over(app, &silent(&label));
        }
        // a press on its picture in the Dock
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { has_visible_windows: false, .. } => graphs::front_comes(app),
        RunEvent::ExitRequested { api, code: None, .. } => {
            api.prevent_exit();
            graphs::ends(app.clone());
        }
        RunEvent::Exit => all.close(),
        _ => {}
    }
}

#[cfg(target_os = "macos")]
fn on_a_mac(app: &AppHandle) {
    /// So long the end of the session waits for our windows, which take no key and no click meanwhile. Then it is called off, and he
    /// sees what holds them.
    const WAITS: std::time::Duration = std::time::Duration::from_secs(10);
    mac::writes_as_typed();
    let Some(wanted) = mac::asked_to_quit() else {
        return eprintln!("tine: Quit in the Dock will end the program without a question");
    };
    let app = app.clone();
    std::thread::spawn(move || {
        for () in wanted {
            if ask::is_asking(&app) {
                mac::session_may_end(false);
            }
            let own = app.clone();
            let _ = app.run_on_main_thread(move || quit(&own));
            std::thread::spawn(|| {
                std::thread::sleep(WAITS);
                mac::session_may_end(false);
            });
        }
    });
}

/// The window's files among other things. They stand in the program once, as this stands here once.
fn context() -> tauri::Context {
    tauri::generate_context!()
}

fn main() -> ExitCode {
    doors::publishes_with(publish::live_files);
    let (all, first) = match doors::start(std::env::args().skip(1), cannot::engine) {
        Start::Done(code) => return code,
        Start::Cannot(why) => {
            cannot::says(&why);
            return ExitCode::FAILURE;
        }
        Start::App(all, first) => (all, first),
    };
    // Two: one for each core costs memory (18 MB with twelve). So no command may wait in one: that goes to `spawn_blocking`.
    let two = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build();
    let two = two.expect("two threads can be started");
    tauri::async_runtime::set(two.handle().clone());
    let turns = Arc::new(Turns::default());
    let views = Arc::new(Views::default());
    let seen = views.clone();
    let builder = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let builder = builder
        .menu(menu::bar)
        .on_menu_event(|app, event| menu::chosen(app, &event))
        .on_web_content_process_terminate(has_died);
    let app = builder
        .manage(all.clone())
        .manage(views.clone())
        .manage(stream::Streams::default())
        .manage(Questions::default())
        .invoke_handler(tauri::generate_handler![
            apply_size,
            ask::answers,
            ask::asked,
            ask::shows,
            asks,
            bring,
            clipboard,
            clipboard_lacks,
            comes_again,
            copy_picture,
            fell,
            graphs::choice,
            graphs::choose_path,
            graphs::graphs_listed,
            looks::fonts,
            graphs::open_guide,
            graphs::make_graph,
            graphs::open_graph,
            graphs::place_for_graph,
            graphs::show_folder,
            graphs::unlist_graph,
            last_cut,
            not_begun,
            on_clipboard,
            opened,
            print::print_data,
            print::print_failed,
            print::print_over,
            print::print_ready,
            link_to,
            print::print_start,
            publish::publish_site,
            publish::published_last,
            publish::to_publish,
            said,
            take,
            views::page_has_keyboard,
            views::reader_events,
            stream::media_route,
            player::player_open,
            player::player_change,
            plugins::plugin_ready,
            plugins::plugin_says,
            views::reader_open,
            views::reader_place,
            views::reader_visible,
            views::reader_uncover,
            views::reader_close,
            views::reader_focus,
            views::reader_send,
            views::reader_memory,
            views::reader_ready,
            views::from_reader,
        ])
        .register_asynchronous_uri_scheme_protocol("tine-file", move |context, request, answer| {
            if context.webview_label().starts_with(player::PREFIX) {
                answer.respond(answer_with(Err(NoFile::Nothing)));
                return;
            }
            let window = context.webview_label();
            let windows = print::of_window(context.app_handle(), window)
                .or_else(|| graphs(context.app_handle()).of(&seen.owner(window)));
            let range = request.headers().get(header::RANGE).and_then(|value| value.to_str().ok()).map(str::to_owned);
            let address = request.uri().path_and_query().map(ToString::to_string).unwrap_or_default();
            let Some(mut asked) = turns.take(window, (address, range, answer)) else { return };
            let (turns, window) = (turns.clone(), window.to_owned());
            std::thread::spawn(move || {
                loop {
                    let (address, range, answer) = asked;
                    let file = windows
                        .as_ref()
                        .map_or(Err(NoFile::Nothing), |windows| windows.file(&address, range.as_deref()));
                    answer.respond(answer_with(file));
                    let Some(next) = turns.next(&window) else { return };
                    asked = next;
                }
            });
        })
        .register_uri_scheme_protocol("tine-plugin", |context, _| plugins::frame(context.webview_label()))
        .setup(move |app| {
            #[cfg(target_os = "macos")]
            on_a_mac(app.handle());
            #[cfg(target_os = "linux")]
            hand::begin();
            if let Err(e) = graphs::begins(app.handle(), first) {
                cannot::says(&Cannot::Window(e.to_string()));
                graphs(app.handle()).close();
                std::process::exit(1); // given back, tauri would make a panic of it
            }
            capture_key::holds(app.handle());
            if graphs(app.handle()).had_tray() {
                tray::holds(app.handle());
            }
            let plugins = plugins::Plugins::new(app.handle());
            app.manage(plugins.clone());
            graphs(app.handle()).run_plugins_with(Arc::new(plugins::WebViews(plugins)));
            Ok(())
        })
        .build(context());
    let app = match app {
        Ok(app) => app,
        Err(e) => {
            cannot::says(&Cannot::Window(e.to_string()));
            all.close();
            return ExitCode::FAILURE;
        }
    };
    let handle = app.handle().clone();
    if let Some(wanted) = all.wanted() {
        std::thread::spawn(move || graphs::hears(&handle, wanted));
    }
    app.run(move |app, event| on_event(app, &all, &views, event));
    ExitCode::SUCCESS
}
