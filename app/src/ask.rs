//! A question of the app's own, in a window of its own: the page that is asked about may hang, or no page is left. It is one
//! for all systems, a small page of ours (`ui/public/ask.js`), as none of them has a box with four answers and with words to be copied.
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, Window};

/// What the names of these windows begin with.
const OURS: &str = "asks-";
/// So long our page may take until it can be answered. The web view that hangs may be the one of all windows.
const PATIENCE: Duration = Duration::from_secs(5);

pub(crate) struct Question {
    /// One of a name is there at a time.
    pub(crate) name: String,
    pub(crate) asks: String,
    pub(crate) about: String,
    pub(crate) answers: Vec<Answer>,
}
pub(crate) struct Answer {
    pub(crate) says: String,
    pub(crate) means: Means,
}
pub(crate) enum Means {
    /// The question is over. Of these the last one counts, too, when its window is closed.
    Is(Box<dyn Fn(&AppHandle) + Send + Sync>),
    /// This text goes onto the clipboard, and then this is said.
    Copies { text: String, then: String },
}

/// Those that are open, by the names of their windows.
#[derive(Default)]
pub(crate) struct Questions {
    open: Mutex<HashMap<String, Question>>,
    asked: AtomicU64,
}

impl Questions {
    fn open(&self) -> MutexGuard<'_, HashMap<String, Question>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }
    fn window_of(&self, name: &str) -> Option<String> {
        self.open().iter().find(|(_, question)| question.name == name).map(|(window, _)| window.clone())
    }
}

pub(crate) fn is_one(window: &str) -> bool {
    window.starts_with(OURS)
}

/// Whether a window with notes is there, or the box for captures.
pub(crate) fn has_windows(app: &AppHandle) -> bool {
    app.windows()
        .keys()
        .any(|name| !is_one(name) && !crate::print::is_print_window(name) && !crate::plugins::is_one(name))
}

/// `over`: the window it is about. Not on the main thread: on Windows no window can be made there while it answers an event
/// (`WebviewWindowBuilder::new`). `false`: it can't be asked.
pub(crate) fn ask(app: &AppHandle, over: Option<&Window>, question: Question) -> bool {
    // who ends the session can press nothing in our windows before he has our answer
    #[cfg(target_os = "macos")]
    mac::session_may_end(false);
    let questions = app.state::<Questions>();
    if let Some(open) = questions.window_of(&question.name).and_then(|window| app.get_window(&window)) {
        return open.set_focus().is_ok();
    }
    let window = format!("{OURS}{}", questions.asked.fetch_add(1, Relaxed));
    let size = crate::graphs(app).size();
    let builder = WebviewWindowBuilder::new(app, &window, WebviewUrl::App("ask.html".into()))
        .browser_accelerator_keys(false)
        .title("Tine")
        .inner_size(560.0 * size, 320.0 * size)
        .minimizable(false)
        .maximizable(false)
        .center()
        .visible(false); // until it can take a key: `shows`
    questions.open().insert(window.clone(), question);
    let builder = match over {
        None => Ok(builder),
        #[cfg(target_os = "linux")]
        Some(over) => over.gtk_window().map(|over| builder.transient_for_raw(&over)),
        #[cfg(target_os = "windows")]
        Some(over) => over.hwnd().map(|over| builder.owner_raw(over)),
        #[cfg(not(any(target_os = "linux", target_os = "windows")))]
        Some(over) => over.ns_window().map(|over| builder.parent_raw(over)),
    };
    let made = builder.and_then(WebviewWindowBuilder::build);
    let Ok(made) = made else {
        questions.open().remove(&window);
        return false;
    };
    crate::sizes(made.as_ref());
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(PATIENCE);
        if app.get_window(&window).is_some_and(|open| !open.is_visible().unwrap_or(false)) {
            asks_by_the_system(&app, window);
        }
    });
    true
}

/// Our page has not come, so a box of the system asks. It has room for two answers: the first that ends the question, and the
/// last, which is meant too when the box is closed.
fn asks_by_the_system(app: &AppHandle, window: String) {
    let open = app.state::<Questions>();
    let open = open.open();
    let Some(question) = open.get(&window) else { return };
    let is_end = |answer: &Answer| matches!(answer.means, Means::Is(_));
    let Some(first) = question.answers.iter().position(is_end) else { return };
    let says = |answer: Option<&Answer>| answer.map(|a| a.says.clone()).unwrap_or_default();
    let words = [question.asks.clone(), question.about.clone()];
    let buttons = [says(question.answers.get(first)), says(question.answers.iter().rfind(|a| is_end(a)))];
    let own = app.clone();
    let answered = move |is_first: bool| {
        std::thread::spawn(move || is_answered(&own, &window, is_first.then_some(first)));
    };
    let _ = app.run_on_main_thread(move || system_box(words, buttons, answered));
}

#[cfg(target_os = "linux")]
fn system_box([asks, about]: [String; 2], [first, last]: [String; 2], answered: impl FnOnce(bool) + 'static) {
    use gtk::prelude::*;
    use gtk::{ButtonsType, DialogFlags, MessageDialog, MessageType, ResponseType, Window};
    let asked =
        MessageDialog::new(None::<&Window>, DialogFlags::empty(), MessageType::Question, ButtonsType::None, &asks);
    asked.set_title("Tine");
    asked.set_secondary_text(Some(&about));
    asked.add_button(&first, ResponseType::Accept);
    asked.add_button(&last, ResponseType::Cancel);
    asked.set_default_response(ResponseType::Cancel);
    let answered = std::cell::Cell::new(Some(answered));
    asked.connect_response(move |asked, answer| {
        answered.take().into_iter().for_each(|answered| answered(answer == ResponseType::Accept));
        asked.close();
    });
    asked.show_all();
    asked.present();
}
#[cfg(not(target_os = "linux"))]
fn system_box([asks, about]: [String; 2], [first, last]: [String; 2], answered: impl FnOnce(bool) + Send + 'static) {
    use rfd::{AsyncMessageDialog, MessageButtons, MessageDialogResult};
    let buttons = MessageButtons::OkCancelCustom(first.clone(), last);
    let asked = AsyncMessageDialog::new().set_title(asks).set_description(about).set_buttons(buttons).show();
    tauri::async_runtime::spawn(async move {
        let answer = asked.await;
        answered(answer == MessageDialogResult::Ok || answer == MessageDialogResult::Custom(first));
    });
}

/// One is open.
#[cfg(target_os = "macos")]
pub(crate) fn is_asking(app: &AppHandle) -> bool {
    !app.state::<Questions>().open().is_empty()
}

/// It is over without an answer.
pub(crate) fn is_over(app: &AppHandle, name: &str) {
    let questions = app.state::<Questions>();
    if let Some(window) = questions.window_of(name) {
        questions.open().remove(&window);
        goes(app, &window);
    }
}

fn goes(app: &AppHandle, window: &str) {
    if let Some(open) = app.get_window(window) {
        let _ = open.destroy();
    }
}

/// The answer of this number was pressed; `None`: the window was closed.
fn is_answered(app: &AppHandle, window: &str, number: Option<usize>) {
    let Some(question) = app.state::<Questions>().open().remove(window) else { return };
    let ends = |answer: &&Answer| matches!(answer.means, Means::Is(_));
    let answer = match number {
        Some(number) => question.answers.get(number),
        None => question.answers.iter().rfind(ends),
    };
    // first what it means: with the last window the app would begin to end
    if let Some(Answer { means: Means::Is(does), .. }) = answer {
        does(app);
    }
    goes(app, window);
}

/// What is asked, about what, and what each answer says; of one that copies, the text and what is said then.
type Asked = (String, String, Vec<(String, Option<(String, String)>)>);

#[tauri::command]
pub(crate) fn asked(window: WebviewWindow, questions: State<'_, Questions>) -> Option<Asked> {
    let open = questions.open();
    let question = open.get(window.label())?;
    let answers = question.answers.iter().map(|answer| match &answer.means {
        Means::Is(_) => (answer.says.clone(), None),
        Means::Copies { text, then } => (answer.says.clone(), Some((text.clone(), then.clone()))),
    });
    Some((question.asks.clone(), question.about.clone(), answers.collect()))
}

/// The page has its buttons, and one of them the focus: no key is lost from now on.
#[tauri::command]
pub(crate) fn shows(window: WebviewWindow) {
    if cfg!(debug_assertions) && std::env::var_os("TINE_TEST_QUESTION_HANGS").is_some() {
        return;
    }
    let _ = window.show().and_then(|()| window.set_focus());
}

#[tauri::command]
pub(crate) async fn answers(window: WebviewWindow, _questions: State<'_, Questions>, number: usize) -> Result<(), ()> {
    is_answered(window.app_handle(), window.label(), Some(number));
    Ok(())
}

pub(crate) fn is_closed(app: &AppHandle, window: String) {
    let app = app.clone();
    std::thread::spawn(move || is_answered(&app, &window, None));
}
