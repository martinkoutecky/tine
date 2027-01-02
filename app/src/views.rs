//! Child webviews for isolated PDF readers inside a notes window (17, H11; design/24-pdf.md).
//! Child views share placement with player.rs. Tauri capabilities (`app/capabilities/`)
//! enforce which webview label may invoke which command.
use doors::{FromReader, ReaderBounds, ReaderEvent, ToReader};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tauri::ipc::Channel;
#[cfg(desktop)]
use tauri::webview::WebviewBuilder;
use tauri::{AppHandle, Manager, State, Webview};
#[cfg(desktop)]
use tauri::{LogicalPosition, LogicalSize, Rect, WebviewUrl};

/// Prefix of every child PDF reader webview label (bound to the `pdf-*` capability).
const PREFIX: &str = "pdf-";

pub(crate) fn is_reader(label: &str) -> bool {
    label.starts_with(PREFIX)
}

fn is_valid_reader_id(id: &str) -> bool {
    is_reader(id) && id.len() > PREFIX.len() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

#[derive(Default)]
pub(crate) struct Views {
    state: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    /// Notes window label -> channel receiving `ReaderEvent`s.
    owners: HashMap<String, Channel<ReaderEvent>>,
    /// Reader webview label -> its state.
    readers: HashMap<String, Reader>,
    /// The last wish for the keyboard of each notes window, by the page's own count: a call can overtake another.
    turns: HashMap<String, u32>,
    /// Notes window -> the reader that had the keyboard last in it; none: its page had. Each says so when it gets it, and it holds also
    /// while another program is in front. On Linux GTK knows it (`hand.rs`).
    fronts: HashMap<String, String>,
}

struct Reader {
    owner: String,
    to_reader: Option<Channel<ToReader>>,
    queued: Vec<ToReader>,
    /// Identified child `WebKitWebProcess` PID on Linux, if known.
    pid: Option<u32>,
    /// PIDs that existed before this reader was spawned, so we can identify its own PID on Ready.
    before_pids: HashSet<u32>,
}

impl Views {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Clean up registry entries when an owning notes window is destroyed.
    pub(crate) fn owner_closed(&self, owner: &str) {
        let mut inner = self.lock();
        inner.owners.remove(owner);
        inner.readers.retain(|_, r| r.owner != owner);
        inner.turns.remove(owner);
        inner.fronts.remove(owner);
    }

    /// This reader has the keyboard in its window, or the page.
    #[cfg(not(target_os = "linux"))]
    fn comes_to(&self, owner: &str, reader: Option<&str>) {
        let mut inner = self.lock();
        match reader {
            Some(id) => inner.fronts.insert(owner.to_owned(), id.to_owned()),
            None => inner.fronts.remove(owner),
        };
    }

    /// The page that had opened these readers is gone, and the one loaded in its place opens its own.
    pub(crate) fn owner_died(&self, app: &AppHandle, owner: &str) {
        let theirs: Vec<String> =
            self.lock().readers.iter().filter(|(_, r)| r.owner == owner).map(|(id, _)| id.clone()).collect();
        self.owner_closed(owner);
        for reader in theirs.iter().filter_map(|id| app.get_webview(id)) {
            let _ = reader.close();
        }
    }

    /// The notes window in which this webview is: that of a reader, or itself.
    pub(crate) fn owner(&self, webview: &str) -> String {
        self.lock().readers.get(webview).map_or(webview, |reader| &reader.owner).to_owned()
    }

    fn send_to_owner(&self, owner: &str, event: ReaderEvent) {
        if let Some(ch) = self.lock().owners.get(owner).cloned() {
            let _ = ch.send(event);
        }
    }

    fn send_to_reader(&self, owner: &str, id: &str, message: ToReader) {
        let mut inner = self.lock();
        let Some(reader) = inner.readers.get_mut(id).filter(|r| r.owner == owner) else {
            return;
        };
        if let Some(ch) = &reader.to_reader {
            let _ = ch.send(message);
        } else {
            reader.queued.push(message);
        }
    }

    fn owns(&self, owner: &str, id: &str) -> bool {
        self.lock().readers.get(id).is_some_and(|r| r.owner == owner)
    }
}

/// Whether this reader has the keyboard in its window.
#[cfg(target_os = "linux")]
fn has_keyboard(_: &Views, owner: &str, id: &str) -> bool {
    crate::hand::has_focus(owner, id)
}
#[cfg(not(target_os = "linux"))]
fn has_keyboard(views: &Views, owner: &str, id: &str) -> bool {
    views.lock().fronts.get(owner).is_some_and(|front| front == id)
}

/// The keyboard goes to this reader, or to the page.
#[cfg(target_os = "linux")]
fn give_keyboard(page: &Webview, id: Option<&str>) {
    crate::hand::focus(page.label(), id);
}
#[cfg(not(target_os = "linux"))]
fn give_keyboard(page: &Webview, id: Option<&str>) {
    page.state::<Arc<Views>>().comes_to(page.label(), id);
    let reader = id.map(|id| page.app_handle().get_webview(id));
    let _ = reader.unwrap_or_else(|| Some(page.clone())).map(|view| view.set_focus());
}

/// The page of a notes window says it whenever it gets it, as its readers do (`FromReader::Focused`).
#[tauri::command]
pub(crate) fn page_has_keyboard(webview: Webview, views: State<'_, Arc<Views>>) {
    #[cfg(not(target_os = "linux"))]
    views.comes_to(webview.label(), None);
    #[cfg(target_os = "linux")]
    let _ = (webview, views);
}

/// Notes window subscribes to events from its child PDF reader webviews.
#[tauri::command]
pub(crate) fn reader_events(
    webview: Webview,
    views: State<'_, Arc<Views>>,
    stream: Channel<ReaderEvent>,
) -> Result<(), String> {
    views.lock().owners.insert(webview.label().to_owned(), stream);
    Ok(())
}

/// Where that is in the window, which doesn't know how large the page shows everything.
pub(crate) fn in_window(owner: &Webview, bounds: ReaderBounds) -> ReaderBounds {
    let size = crate::graphs::graphs(owner).size();
    ReaderBounds { x: bounds.x * size, y: bounds.y * size, width: bounds.width * size, height: bounds.height * size }
}

/// Creates a child webview for a PDF reader inside the calling notes window.
/// Always `async` so Windows never deadlocks on `add_child`.
#[cfg(desktop)]
#[tauri::command]
pub(crate) async fn reader_open(
    app: AppHandle,
    webview: Webview,
    views: State<'_, Arc<Views>>,
    id: String,
    bounds: ReaderBounds,
    behind: Option<String>,
) -> Result<(), String> {
    let owner = webview.label().to_owned();
    if !is_valid_reader_id(&id) {
        return Err("invalid reader label".into());
    }
    if let Some(ref old) = behind
        && !views.owns(&owner, old)
    {
        return Err("unknown reader".into());
    }
    let before_pids = web_process_pids_apart().await;
    // before it is made: it may be ready before that has returned
    views.lock().readers.insert(
        id.clone(),
        Reader { owner: owner.clone(), to_reader: None, queued: Vec::new(), pid: None, before_pids },
    );
    let builder = WebviewBuilder::new(id.clone(), WebviewUrl::App("pdf.html".into()))
        .browser_accelerator_keys(false)
        .disable_drag_drop_handler()
        .focused(false);
    let bounds = in_window(&webview, bounds);
    let dress = crate::graphs::graphs(&webview).dress();
    let builder = builder.initialization_script(crate::looks::script(&dress));
    let builder = match crate::looks::ground(webview.app_handle(), &dress) {
        Some(ground) => builder.background_color(ground),
        None => builder,
    };
    let pos = LogicalPosition::new(bounds.x, bounds.y);
    let size = LogicalSize::new(bounds.width.max(1.0), bounds.height.max(1.0));
    let made = webview.window().add_child(builder, pos, size);
    let child = match made.and_then(|child| crate::inspectable(&child).map(|()| child)) {
        Ok(child) => child,
        Err(error) => {
            views.lock().readers.remove(&id);
            return Err(error.to_string());
        }
    };
    if !views.owns(&owner, &id) {
        let _ = child.close(); // it was closed before it was there
        return Err("closed".into());
    }
    #[cfg(target_os = "linux")]
    {
        let (views, page, name, is_behind) = (views.inner().clone(), webview.clone(), id.clone(), behind.is_some());
        let _ = child.with_webview(move |w| {
            use gtk::prelude::WidgetExt;
            use webkit2gtk::WebViewExt;
            let view = w.inner();
            if is_behind {
                view.set_opacity(0.0);
            }
            crate::hand::watch_reader(page.label(), &name, &view);
            view.connect_web_process_terminated(move |_, _| {
                if views.lock().readers.remove(&name).is_some() {
                    if has_keyboard(&views, page.label(), &name) {
                        give_keyboard(&page, None);
                    }
                    views.send_to_owner(page.label(), ReaderEvent::Died { id: name.clone() });
                    let dead = page.app_handle().get_webview(&name);
                    // not within its own signal
                    gtk::glib::idle_add_local_once(move || drop(dead.map(|dead| dead.close())));
                }
            });
        });
        if let Some(old) = behind.and_then(|old| app.get_webview(&old)) {
            let _ = old.with_webview(|w| {
                use gtk::prelude::WidgetExt;
                if let Some(win) = w.inner().window() {
                    win.raise();
                }
            });
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = (&app, &behind, &child);
    Ok(())
}

#[cfg(not(desktop))]
#[tauri::command]
pub(crate) async fn reader_open(
    _app: AppHandle,
    _webview: Webview,
    _views: State<'_, Arc<Views>>,
    _id: String,
    _bounds: ReaderBounds,
    _behind: Option<String>,
) -> Result<(), String> {
    Err("child webviews are desktop-only".into())
}

/// Moves and resizes a child reader webview to match its placeholder box in the notes window.
#[tauri::command]
pub(crate) fn reader_place(
    app: AppHandle,
    webview: Webview,
    views: State<'_, Arc<Views>>,
    id: String,
    bounds: ReaderBounds,
) -> Result<(), String> {
    if !views.owns(webview.label(), &id) {
        return Err("unknown reader".into());
    }
    #[cfg(desktop)]
    {
        let child = app.get_webview(&id).ok_or("no such view")?;
        place(&child, in_window(&webview, bounds))
    }
    #[cfg(not(desktop))]
    {
        let _ = (&app, &bounds);
        Err("child webviews are desktop-only".into())
    }
}

pub(crate) fn place(child: &Webview, bounds: ReaderBounds) -> Result<(), String> {
    #[cfg(desktop)]
    {
        child
            .set_bounds(Rect {
                position: LogicalPosition::new(bounds.x, bounds.y).into(),
                size: LogicalSize::new(bounds.width.max(1.0), bounds.height.max(1.0)).into(),
            })
            .map_err(|e| e.to_string())
    }
    #[cfg(not(desktop))]
    {
        let _ = (child, bounds);
        Err("child webviews are desktop-only".into())
    }
}

/// Hides or shows a child reader webview (e.g. while an overlapping dialog or menu is open).
#[tauri::command]
pub(crate) fn reader_visible(
    app: AppHandle,
    webview: Webview,
    views: State<'_, Arc<Views>>,
    id: String,
    shown: bool,
) -> Result<(), String> {
    if !views.owns(webview.label(), &id) {
        return Err("unknown reader".into());
    }
    let child = app.get_webview(&id).ok_or("no such view")?;
    if !shown && has_keyboard(&views, webview.label(), &id) {
        give_keyboard(&webview, None);
    }
    if shown { child.show() } else { child.hide() }.map_err(|e| e.to_string())
}

/// Uncovers a renewed child reader webview prepared behind `replace`, closes `replace`, and transfers focus
/// ONLY if `replace` actually owned keyboard focus at the moment of the swap (17, H11).
#[tauri::command]
pub(crate) fn reader_uncover(
    app: AppHandle,
    webview: Webview,
    views: State<'_, Arc<Views>>,
    id: String,
    replace: Option<String>,
) -> Result<(), String> {
    let owner = webview.label().to_owned();
    if !views.owns(&owner, &id) {
        return Err("unknown reader".into());
    }
    if let Some(ref old_id) = replace
        && !views.owns(&owner, old_id)
    {
        return Err("unknown reader".into());
    }
    let had_focus = replace.as_deref().is_some_and(|old| has_keyboard(&views, &owner, old));
    let child = app.get_webview(&id).ok_or("no such view")?;
    #[cfg(target_os = "linux")]
    child
        .with_webview(|w| {
            use gtk::prelude::WidgetExt;
            let inner = w.inner();
            inner.set_opacity(1.0);
            if let Some(win) = inner.window() {
                win.raise();
            }
        })
        .map_err(|e| e.to_string())?;
    child.show().map_err(|e| e.to_string())?;
    if had_focus {
        give_keyboard(&webview, Some(&id));
        views.send_to_reader(&owner, &id, ToReader::Focus);
    }
    if let Some(old_id) = replace {
        views.lock().readers.remove(&old_id);
        if let Some(old) = app.get_webview(&old_id) {
            let _ = old.close();
        }
    }
    Ok(())
}

/// Closes a child reader webview so WebKitGTK terminates its process and returns its memory.
#[tauri::command]
pub(crate) fn reader_close(
    app: AppHandle,
    webview: Webview,
    views: State<'_, Arc<Views>>,
    id: String,
) -> Result<(), String> {
    let owner = webview.label().to_owned();
    if !views.owns(&owner, &id) {
        return Ok(());
    }
    if has_keyboard(&views, &owner, &id) {
        give_keyboard(&webview, None);
    }
    views.lock().readers.remove(&id);
    app.get_webview(&id).map_or(Ok(()), |child| child.close()).map_err(|e| e.to_string())
}

/// The keyboard goes to this reader, or to the calling page (`None`). `turn`: the page's count of these wishes. The page is done
/// with a key only when this has answered (`ui/src/surface/hand.ts`), so what was typed behind that key goes to the right one.
#[tauri::command]
pub(crate) fn reader_focus(webview: Webview, views: State<'_, Arc<Views>>, id: Option<String>, turn: u32) {
    let owner = webview.label();
    let is_latest = {
        let mut inner = views.lock();
        let last = inner.turns.entry(owner.to_owned()).or_default();
        let is_latest = turn > *last;
        *last = turn.max(*last);
        is_latest
    };
    match id {
        _ if !is_latest => {}
        None => give_keyboard(&webview, None),
        Some(id) if views.owns(owner, &id) => {
            give_keyboard(&webview, Some(&id));
            views.send_to_reader(owner, &id, ToReader::Focus);
        }
        Some(_) => {}
    }
}

/// Sends a typed `ToReader` message from the notes window to its child reader webview.
#[tauri::command]
pub(crate) fn reader_send(
    webview: Webview,
    views: State<'_, Arc<Views>>,
    id: String,
    message: ToReader,
) -> Result<(), String> {
    views.send_to_reader(webview.label(), &id, message);
    Ok(())
}

/// RSS memory in MiB of this reader's child web process (for 700 MB renewal at rest, 17 H11).
#[tauri::command]
pub(crate) async fn reader_memory(webview: Webview, views: State<'_, Arc<Views>>, id: String) -> Result<u64, String> {
    if !views.owns(webview.label(), &id) {
        return Ok(0);
    }
    let pid = views.lock().readers.get(&id).and_then(|r| r.pid);
    let mb = tauri::async_runtime::spawn_blocking(move || measure_reader_mb(pid)).await.map_err(|e| e.to_string())?;
    #[cfg(debug_assertions)]
    if let Some(limit) = std::env::var("TINE_TEST_PDF_RENEW_MB").ok().and_then(|v| v.parse::<u64>().ok()) {
        return Ok(if mb >= limit { mb.max(700) } else { mb.min(699) });
    }
    Ok(mb)
}

/// Called ONLY by a child reader webview (enforced by Tauri's `reader` capability) once its script has loaded.
#[tauri::command]
pub(crate) async fn reader_ready(
    webview: Webview,
    views: State<'_, Arc<Views>>,
    stream: Channel<ToReader>,
) -> Result<(), String> {
    let id = webview.label().to_owned();
    let now_pids = web_process_pids_apart().await;
    let (owner, queued) = {
        let mut inner = views.lock();
        let others: HashSet<u32> = inner.readers.values().filter_map(|reader| reader.pid).collect();
        let Some(reader) = inner.readers.get_mut(&id) else {
            return Err("unknown reader".into());
        };
        // of two that begin together nobody can say whose it is: then it is not measured
        let mut new = now_pids.iter().filter(|pid| !reader.before_pids.contains(pid) && !others.contains(pid));
        reader.pid = new.next().copied().filter(|_| new.next().is_none());
        reader.to_reader = Some(stream.clone());
        (reader.owner.clone(), std::mem::take(&mut reader.queued))
    };
    for msg in queued {
        let _ = stream.send(msg);
    }
    views.send_to_owner(&owner, ReaderEvent::From { id, message: FromReader::Ready });
    Ok(())
}

/// The ONLY command a child PDF reader webview may call to talk to Tine (besides `reader_ready` and `tine-file://`).
#[tauri::command]
pub(crate) fn from_reader(webview: Webview, views: State<'_, Arc<Views>>, message: FromReader) -> Result<(), String> {
    let id = webview.label().to_owned();
    let owner = views.lock().readers.get(&id).map(|r| r.owner.clone());
    if let Some(owner) = owner {
        if message == FromReader::Focused {
            #[cfg(target_os = "linux")]
            return Ok(()); // the page has heard it already, from `hand.rs`
            #[cfg(not(target_os = "linux"))]
            views.comes_to(&owner, Some(&id));
        }
        views.send_to_owner(&owner, ReaderEvent::From { id, message });
    }
    Ok(())
}

/// A program is started for it, so not on a thread that anybody waits for.
async fn web_process_pids_apart() -> HashSet<u32> {
    tauri::async_runtime::spawn_blocking(web_process_pids).await.unwrap_or_default()
}

/// Descendant `WebKitWebProcess` PIDs of this app (Linux/macOS), without `std::fs` or `libc`.
fn web_process_pids() -> HashSet<u32> {
    child_web_processes().into_iter().map(|(pid, _)| pid).collect()
}

/// RSS in MiB; 0 if it is not known which process it is, or that is gone.
fn measure_reader_mb(pid: Option<u32>) -> u64 {
    let rss = pid.and_then(|pid| child_web_processes().into_iter().find(|(p, _)| *p == pid));
    rss.map_or(0, |(_, kb)| kb / 1024)
}

#[cfg(unix)]
fn child_web_processes() -> Vec<(u32, u64)> {
    let Ok(output) = std::process::Command::new("ps").args(["-eo", "pid=,ppid=,rss=,comm="]).output() else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&output.stdout);
    let me = std::process::id();
    let mut table: HashMap<u32, (u32, u64, String)> = HashMap::new();
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let (Some(pid), Some(ppid), Some(rss), Some(comm)) = (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        if let (Ok(pid), Ok(ppid), Ok(rss)) = (pid.parse::<u32>(), ppid.parse::<u32>(), rss.parse::<u64>()) {
            table.insert(pid, (ppid, rss, comm.to_owned()));
        }
    }
    let mut out = Vec::new();
    for (&pid, &(_, rss, ref comm)) in &table {
        if !comm.starts_with("WebKitWeb") {
            continue;
        }
        let mut cur = pid;
        let mut hops = 0;
        while cur != me && cur > 1 && hops < 32 {
            cur = table.get(&cur).map_or(0, |row| row.0);
            hops += 1;
        }
        if cur == me {
            out.push((pid, rss));
        }
    }
    out.sort_by_key(|(pid, _)| *pid);
    out
}

#[cfg(not(unix))]
fn child_web_processes() -> Vec<(u32, u64)> {
    Vec::new()
}
