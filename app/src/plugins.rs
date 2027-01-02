//! What runs the plugins (design/23-plugins.md, "Where it runs"): for each one a hidden window (`plugin-N`) with a web view of its own,
//! and that is a process of its own. In its page is a frame behind a lock, in the frame a worker of ours, in that the plugin's.
//! `doors` says what is to run and hears what it says; this here knows nothing of notes.
use doors::plugins::{Engine, Runs, Said, Says, Why, limits, memory_of, processes};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tauri::http::{Response, StatusCode, header};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, Webview, WebviewUrl, WebviewWindowBuilder};

const PREFIX: &str = "plugin-";

pub(crate) fn is_one(label: &str) -> bool {
    label.starts_with(PREFIX)
}

pub(crate) struct Plugins {
    app: AppHandle,
    made: AtomicU32,
    running: Mutex<HashMap<String, Running>>,
}

struct Running {
    program: String,
    /// Locked for as long as the door takes something, so that nothing overtakes it.
    says: Arc<Mutex<Says>>,
    to: To,
    /// The one of its web view. `None`: not begun yet, or this system doesn't tell.
    process: Option<u32>,
}

enum To {
    /// Its page doesn't stand yet; these wait for it.
    Waits(Vec<String>),
    Page(Channel<String>),
}

impl Plugins {
    pub(crate) fn new(app: &AppHandle) -> Arc<Self> {
        Arc::new(Self { app: app.clone(), made: AtomicU32::new(0), running: Mutex::default() })
    }

    fn running(&self) -> MutexGuard<'_, HashMap<String, Running>> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// On Linux on the main thread, so that no other web view can begin between the two looks at the processes; on Windows a window
    /// can't be made there.
    fn begins(self: &Arc<Self>, label: &str) {
        if !self.running().contains_key(label) {
            return; // ended before it began
        }
        let before = processes();
        if let Err(e) = self.window(label) {
            let (own, label) = (self.clone(), label.to_owned());
            std::thread::spawn(move || own.ended(&label, Why::NotBegun(e.to_string())));
            return;
        }
        let process = match (before, processes()) {
            (Some(before), Some(after)) => {
                let new: Vec<u32> = after.into_iter().filter(|process| !before.contains(process)).collect();
                if new.len() != 1 {
                    eprintln!("tine: {new:?} began with {label}, so nobody watches its memory");
                }
                new.first().copied().filter(|_| new.len() == 1)
            }
            _ => None,
        };
        if let Some(running) = self.running().get_mut(label) {
            running.process = process;
        } else {
            self.closes(label);
        }
    }

    fn window(self: &Arc<Self>, label: &str) -> tauri::Result<()> {
        let window = WebviewWindowBuilder::new(&self.app, label, WebviewUrl::App("plugin.html".into()))
            .title("Tine")
            .inner_size(100.0, 100.0)
            .visible(false)
            .focused(false)
            .skip_taskbar(true)
            .build()?;
        #[cfg(target_os = "linux")]
        {
            use webkit2gtk::WebViewExt;
            let (own, label) = (self.clone(), label.to_owned());
            window.with_webview(move |view| {
                view.inner().connect_web_process_terminated(move |_, _| {
                    let (own, label) = (own.clone(), label.clone());
                    std::thread::spawn(move || own.ended(&label, Why::Died)); // a view can't be closed within its own signal
                });
            })?;
        }
        #[cfg(not(target_os = "linux"))]
        let _ = window;
        Ok(())
    }

    fn closes(&self, label: &str) {
        if let Some(window) = self.app.get_window(label) {
            let _ = window.destroy();
        }
    }

    /// It is over without the door having wished it, and the door hears that, behind all that was said before. Waits until the
    /// door has taken it, so never on the main thread.
    fn ended(&self, label: &str, why: Why) {
        let Some(running) = self.running().remove(label) else { return };
        self.closes(label);
        let _ = heard(&running.says).send(Said::Ended(why));
    }

    /// Only while one runs.
    fn watches(self: Arc<Self>) {
        loop {
            std::thread::sleep(limits::LOOK);
            let all: Vec<_> = match &*self.running() {
                none if none.is_empty() => return,
                some => some.iter().filter_map(|(label, one)| Some((label.clone(), one.process?))).collect(),
            };
            for (label, process) in all {
                if memory_of(process).is_some_and(|held| held > limits::MEMORY) {
                    let own = self.clone();
                    std::thread::spawn(move || own.ended(&label, Why::Ate));
                }
            }
        }
    }
}

fn heard(says: &Mutex<Says>) -> MutexGuard<'_, Says> {
    says.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the door holds of one. Dropped: its window goes, and with it the process, whatever it is doing.
struct Held {
    label: String,
    plugins: Arc<Plugins>,
}

pub(crate) struct WebViews(pub(crate) Arc<Plugins>);

impl Engine for WebViews {
    fn start(&self, program: &str, says: Says) -> Box<dyn Runs> {
        let plugins = self.0.clone();
        let label = format!("{PREFIX}{}", plugins.made.fetch_add(1, Relaxed));
        let says = Arc::new(Mutex::new(says));
        let program = program.to_owned();
        let one = Running { program, says, to: To::Waits(vec![]), process: None };
        let is_first = {
            let mut running = plugins.running();
            running.insert(label.clone(), one);
            running.len() == 1
        };
        if is_first {
            let own = plugins.clone();
            std::thread::spawn(move || own.watches());
        }
        let (own, name) = (plugins.clone(), label.clone());
        let begins = move || own.begins(&name);
        #[cfg(target_os = "linux")]
        let _ = plugins.app.run_on_main_thread(begins);
        #[cfg(not(target_os = "linux"))]
        std::thread::spawn(begins);
        Box::new(Held { label, plugins })
    }
}

impl Runs for Held {
    fn hears(&self, line: &str) {
        match self.plugins.running().get_mut(&self.label).map(|one| &mut one.to) {
            Some(To::Waits(lines)) => lines.push(line.to_owned()),
            Some(To::Page(page)) => drop(page.send(line.to_owned())),
            None => {} // it has ended, and the door hears of it
        }
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        if self.plugins.running().remove(&self.label).is_some() {
            self.plugins.closes(&self.label);
        }
    }
}

/// The page stands. `None`: it was ended meanwhile.
#[tauri::command]
pub(crate) fn plugin_ready(window: Webview, stream: Channel<String>) -> Option<String> {
    let plugins = window.state::<Arc<Plugins>>();
    let mut running = plugins.running();
    let one = running.get_mut(window.label())?;
    if let To::Waits(lines) = std::mem::replace(&mut one.to, To::Page(stream.clone())) {
        lines.into_iter().for_each(|line| drop(stream.send(line)));
    }
    Some(std::mem::take(&mut one.program))
}

/// Answers when the door has taken all of it: only then comes the next. `said`: lines, and `None` when it is through with its
/// beginning or with a line.
#[tauri::command]
pub(crate) async fn plugin_says(
    window: Webview,
    said: Vec<Option<String>>,
    fault: Option<String>,
    failed: Option<String>,
) -> Result<(), ()> {
    let plugins = window.state::<Arc<Plugins>>().inner().clone();
    let Some(says) = plugins.running().get(window.label()).map(|one| one.says.clone()) else {
        return Ok(());
    };
    let takes = move || {
        let says = heard(&says);
        let lines = said.into_iter().map(|one| one.map_or(Said::DoneWith, Said::Line));
        let _ = lines.chain(fault.map(Said::Fault)).try_for_each(|one| says.send(one));
        drop(says);
        if let Some(why) = failed {
            plugins.ended(window.label(), Why::NotBegun(why));
        }
    };
    tauri::async_runtime::spawn_blocking(takes).await.map_err(drop)
}

/// The lock of the frame: nothing may be loaded from anywhere; only workers made in it run.
const LOCK: &str = "default-src 'none'; script-src 'nonce-tine' blob: 'wasm-unsafe-eval'; worker-src blob:; base-uri 'none'; \
                    form-action 'none'; sandbox allow-scripts";

/// The frame, for these windows alone, and nothing else.
pub(crate) fn frame(asks: &str) -> Response<Vec<u8>> {
    if !is_one(asks) {
        return Response::builder().status(StatusCode::NOT_FOUND).body(vec![]).expect("a number");
    }
    // `TINE_TEST_PLUGINS_LOCK=none`: no lock at all; `frame`: that of the frame alone. So a test sees that its ways out are some.
    let lock = if cfg!(debug_assertions) {
        std::env::var("TINE_TEST_PLUGINS_LOCK").unwrap_or_default()
    } else {
        String::new()
    };
    let header = if lock == "none" { "sandbox allow-scripts" } else { LOCK };
    let page = include_str!("plugins/frame.html")
        .replace("STRIPS", if lock.is_empty() { "true" } else { "false" })
        .replace("BATCH", &limits::BATCH.to_string())
        .replace("LINE", &limits::LINE.to_string());
    Response::builder()
        .header(header::CONTENT_SECURITY_POLICY, header)
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .body(page.into_bytes())
        .expect("headers of letters and numbers")
}
