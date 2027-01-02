//! Keys and the mouse come to a page in the order of the hand (W6). WebKit has two queues, one for keys and composed words and
//! one for the mouse, and an input method is a third; what is in one overtakes the others when the page is busy. Here, where all
//! come in by one way, a key waits until the page has had the click before it, and a click until it has had the keys before it;
//! and a key waits until the input method has answered the one before it.
//! A window can have readers over its page, each a web view of its own (`views.rs`). There is one line for them all: what is for
//! a reader waits until the page has had the keys before it, so none of them goes where the keyboard went after it.
//! Nothing else ever waits, and a wait ends when the page answers, dies or is closed, never by a time. For what is not in order
//! even so, the page has its repairs (`due.ts`, `overtaken.ts`, `typedAfter`).
use crate::graphs::of;
use crate::sign::{self, Sign};
use doors::Windows;
use gtk::gdk::keys::Key;
use gtk::gdk::{Display, Event, EventKey, EventType, Keymap, ModifierType};
use gtk::prelude::{Cast, GtkWindowExt, WidgetExt};
use std::{cell::RefCell, collections::VecDeque, rc::Rc, time::Duration};
use tauri::Webview;
use webkit2gtk::{InputMethodContextExt, LoadEvent, WebView, WebViewExt};

/// So an input method marks a key that it has refused and gives back.
const GIVEN_BACK: ModifierType = ModifierType::MODIFIER_RESERVED_25_MASK;

/// When the user is told that the input method does not answer. That ends no wait: it lets him end it.
const SOON: Duration = Duration::from_millis(300);

/// Some signs are on their way while the next keys are answered; so many are not.
const ENOUGH: u32 = 20;

/// Of so many keys it is known which view had them.
const REMEMBERED: usize = 256;

/// What the hand has done to one window.
struct Line {
    window: Webview,
    /// The page with the notes. "The page" is always this one.
    view: WebView,
    readers: Vec<Reader>,
    /// Which of them had the keyboard last.
    front: WebView,
    /// Which of them had the last key: what an input method gives back is for this one, wherever the keyboard is by then.
    typed_in: WebView,
    /// The last keys and which of them had each.
    had: VecDeque<(Event, WebView)>,
    waiting: VecDeque<Event>,
    waits: Option<Wait>,
    /// No page has been in it yet.
    is_blank: bool,
    /// Keys, or a press, a release or a drag, were given that the page has perhaps not had yet.
    keys: bool,
    mouse: bool,
    /// The last key for the page may bring the keyboard to a reader. The next one waits until it has.
    moves: bool,
    /// The last press given was single. If a double one follows, WebKit has left it out.
    is_single: bool,
    /// The user has been told that the input method does not answer.
    is_told: bool,
    /// The input method gives back the signs behind keys. One that keeps them can't be waited for, until one comes back.
    answers: bool,
    /// So many keys it has taken into a word, and no sign of them has come back.
    kept: u32,
    /// The user has gone on without its answer, so it may have several keys at once. When it ends, ibus gives them back in any order.
    has_many: bool,
    /// The presses it may have, in the order of the hand, and whether each is back.
    has: Vec<(Event, bool)>,
    /// What it has given back of those, until what was pressed before is here.
    back: Vec<Event>,
    /// The sign behind all that it has: when that is back, nothing from before is to come.
    last: Option<u32>,
    /// It has written since it last gave something back: so it lives, answers in order, and has taken what is not back.
    has_taken: bool,
    /// So many of those that wait were given back while there was no page: they come before the others.
    late: usize,
    /// A word is being composed.
    is_in_word: bool,
    /// Counts what was given, for the signs behind keys.
    given: u32,
    /// Counts the waits, so that a clock and a late answer know whether their own still lasts.
    count: u32,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Wait {
    /// The page is not there yet.
    Begin,
    /// Its core has fallen, and another page is to come. It still gets what was given to it, up to this sign.
    Fallen(u32),
    /// For the sign of this number behind the last key, which is still with the input method.
    InputMethod(u32),
    /// The same, and nothing more: the next key goes to the input method when this one is back or in a word.
    Key(u32),
    Page,
}
type Shared = Rc<RefCell<Line>>;

#[derive(Clone)]
struct Reader {
    name: String,
    view: WebView,
}
thread_local!(static LINES: RefCell<Vec<Shared>> = const { RefCell::new(Vec::new()) });

pub(crate) fn begin() {
    Event::set_handler(Some(comes));
}

pub(crate) fn watch(window: &Webview, view: &WebView) {
    let line = Line {
        window: window.clone(),
        view: view.clone(),
        readers: Vec::new(),
        front: view.clone(),
        typed_in: view.clone(),
        had: VecDeque::new(),
        waiting: VecDeque::new(),
        waits: Some(Wait::Begin), // a window has the keyboard long before it has its page
        is_blank: true,
        keys: false,
        mouse: false,
        moves: false,
        is_single: false,
        is_told: false,
        answers: true,
        kept: 0,
        has_many: false,
        has: Vec::new(),
        back: Vec::new(),
        last: None,
        has_taken: false,
        late: 0,
        is_in_word: false,
        given: 0,
        count: 0,
    };
    let line = Rc::new(RefCell::new(line));
    hears_input_method(&line, view);
    comes_back_to_its_view(&line, view);
    goes_on_with_the_page(&line, view);
    LINES.with_borrow_mut(|lines| lines.push(line.clone()));
    let own = view.clone();
    view.connect_destroy(move |_| LINES.with_borrow_mut(|lines| lines.retain(|l| l.borrow().view != own)));
}

fn line_named(window: &str) -> Option<Shared> {
    LINES.with_borrow(|lines| lines.iter().find(|l| l.borrow().window.label() == window).cloned())
}

/// From now on this view is a reader of that window. Until now it was nobody's, and if it took the keyboard when it was made, that
/// goes back.
pub(crate) fn watch_reader(window: &str, name: &str, view: &WebView) {
    let Some(line) = line_named(window) else { return };
    line.borrow_mut().readers.push(Reader { name: name.to_owned(), view: view.clone() });
    let front = line.borrow().front.clone();
    if is_focused(view) {
        front.grab_focus();
    }
    hears_input_method(&line, view);
    let (page, says) = (line.borrow().view.clone(), format!("{name:?}"));
    view.connect_focus_in_event(move |_, _| {
        asks(&page, &format!("dispatchEvent(new CustomEvent('reader-focus', {{ detail: {says} }}))"), || ());
        gtk::glib::Propagation::Proceed
    });
    let own = view.clone();
    view.connect_destroy(move |_| {
        let mut now = line.borrow_mut();
        now.readers.retain(|reader| reader.view != own);
        now.had.retain(|(_, view)| *view != own);
        let page = now.view.clone();
        if now.front == own {
            now.front = page.clone();
        }
        if now.typed_in == own {
            now.typed_in = page;
            drop(now);
            has_answered(&line); // nobody else will
        }
    });
}

/// The keyboard goes to this reader, or to the page.
pub(crate) fn focus(window: &str, reader: Option<&str>) {
    if let (Some(line), Some(view)) = (line_named(window), view_of(window, reader)) {
        line.borrow_mut().front = view.clone();
        view.grab_focus();
    }
}
pub(crate) fn has_focus(window: &str, reader: &str) -> bool {
    view_of(window, Some(reader)).is_some_and(|view| is_focused(&view))
}
fn view_of(window: &str, reader: Option<&str>) -> Option<WebView> {
    let line = line_named(window)?;
    let now = line.borrow();
    match reader {
        None => Some(now.view.clone()),
        Some(name) => now.readers.iter().find(|r| r.name == name).map(|r| r.view.clone()),
    }
}

/// In its window, whether or not that is in front.
fn is_focused(view: &WebView) -> bool {
    let window = view.toplevel().and_then(|top| top.downcast::<gtk::Window>().ok());
    window.and_then(|window| window.focused_widget()).is_some_and(|focused| focused == *view)
}

/// A key that a page has not used WebKit gives to the window once more, and lets the next key that this view gets pass by unread,
/// as it takes that for the same one. The window gives it to the view with the keyboard. If that is another by now, a key too many
/// comes there, and one is lost here when the keyboard is back.
fn comes_back_to_its_view(line: &Shared, view: &WebView) {
    let Some(window) = view.toplevel() else { return };
    let line = line.clone();
    let goes_back = move |key: &EventKey| {
        let had =
            line.borrow().had.iter().rev().find(|(event, _)| is_same_key(event, key)).map(|(_, view)| view.clone());
        match had {
            Some(view) if !is_focused(&view) => {
                view.event(key);
                gtk::glib::Propagation::Stop
            }
            _ => gtk::glib::Propagation::Proceed,
        }
    };
    let released = goes_back.clone();
    window.connect_key_press_event(move |_, key| goes_back(key));
    window.connect_key_release_event(move |_, key| released(key));
}
fn is_same_key(one: &Event, other: &EventKey) -> bool {
    let of = |key: &EventKey| (key.event_type(), key.time(), key.keyval(), key.hardware_keycode());
    one.downcast_ref::<EventKey>().is_some_and(|one| of(one) == of(other))
}

impl Line {
    fn has_given(&mut self, event: &Event, view: &WebView) {
        self.had.push_back((event.clone(), view.clone()));
        if self.had.len() > REMEMBERED {
            self.had.pop_front();
        }
        if self.has_many && event.event_type() == EventType::KeyPress {
            self.has.push((event.clone(), false));
        }
    }
}

fn hears_input_method(line: &Shared, view: &WebView) {
    let own = line.clone();
    view.connect_focus_in_event(move |view, _| {
        own.borrow_mut().front = view.clone();
        gtk::glib::Propagation::Proceed
    });
    if let Some(input) = view.input_method_context() {
        let one = line.clone();
        input.connect_preedit_started(move |_| one.borrow_mut().is_in_word = true);
        let one = line.clone();
        input.connect_preedit_finished(move |_| one.borrow_mut().is_in_word = false);
        let one = line.clone();
        input.connect_preedit_changed(move |_| {
            let mut now = one.borrow_mut();
            now.has_taken |= now.is_in_word;
            drop(now);
            has_written(&one);
        });
        let one = line.clone();
        input.connect_committed(move |_, _| {
            one.borrow_mut().has_taken = true;
            has_written(&one);
        });
    }
    let line = line.clone();
    view.connect_key_release_event(move |_, key| {
        let Some(sign) = sign::of(key) else { return gtk::glib::Propagation::Proceed };
        // there is no input method, or it has given it back
        (line.borrow_mut().answers, line.borrow_mut().kept) = (true, 0);
        match sign {
            // one that comes late says nothing of the key that is waited for now
            Sign::BehindKey(number) => {
                let is_it = matches!(line.borrow().waits, Some(Wait::Key(key)) if sign::has_come(number, key));
                if is_it {
                    has_answered(&line);
                }
                // straight, without the input method: what it has given back before is among our events by now
                let is_last = line.borrow().last.is_some_and(|last| sign::has_come(number, last));
                if is_last {
                    gives_back(&line);
                }
                gtk::glib::Propagation::Stop
            }
            Sign::ForPage(number) => {
                line.borrow_mut().has_sign(number);
                gtk::glib::Propagation::Proceed
            }
        }
    });
}

/// What comes before its page is there waits for it, and is not lost.
pub(crate) fn waits_for_the_page(view: &WebView) {
    let Some(line) = line_with(view) else { return };
    line.borrow_mut().begins_to_wait(Wait::Begin);
}

/// The same for a page whose core has fallen. It still gets what it was given before, and answers this sign when it has all.
pub(crate) fn waits_for_the_next_page(view: &WebView) -> u32 {
    let Some(line) = line_with(view) else { return 0 };
    if !line.borrow().answers {
        line.borrow_mut().begins_to_wait(Wait::Begin);
        return 0;
    }
    let number = of(&line.borrow().window, Windows::next_sign).unwrap_or(0);
    line.borrow_mut().begins_to_wait(Wait::Fallen(number));
    if let Some(mut sign) = sign::new(view, number) {
        put(&mut sign);
    }
    // what the input method has not answered by then it may still give back: that is kept for the next page
    let goes_on = move || {
        let mut now = line.borrow_mut();
        if matches!(now.waits, Some(Wait::Fallen(awaited)) if awaited == number) {
            now.waits = Some(Wait::Begin);
            let _ = now.window.eval("dispatchEvent(new Event('nomore'))");
        }
        gtk::glib::ControlFlow::Break
    };
    gtk::glib::timeout_add_local_full(SOON, gtk::glib::Priority::LOW, goes_on);
    number
}

/// There will be no other page: this one has the keys again.
pub(crate) fn waits_no_more(view: &WebView) {
    let Some(line) = line_with(view) else { return };
    line.borrow_mut().waits = None;
    go_on(&line);
}

fn goes_on_with_the_page(line: &Shared, view: &WebView) {
    let line = line.clone();
    view.connect_load_changed(move |view, event| {
        if event != LoadEvent::Finished {
            return;
        }
        let line = line.clone();
        // the page before, which is empty, is done with loading as well, and answers with an error when it goes
        let begun = "while (!window.hand?.begins()) await new Promise((come) => setTimeout(come, 10))";
        view.call_async_javascript_function(begun, None, None, None, None::<&gtk::gio::Cancellable>, move |done| {
            if done.is_ok() && matches!(line.borrow().waits, Some(Wait::Begin)) {
                let mut now = line.borrow_mut();
                (now.waits, now.late, now.is_blank) = (None, 0, false);
                drop(now);
                go_on(&line);
            }
        });
    });
}

/// The input method has written something. If it composes now, it has taken the last key into the word. But a word that ends
/// says nothing of the key: that may still be given back, behind the word, so only its sign counts. Unless the sign of the key
/// before has not come back either: they are answered in their order, so this input method keeps them.
fn has_written(line: &Shared) {
    if !line.borrow().back.is_empty() {
        gives_back(line);
    }
    let (own, count) = (line.clone(), line.borrow().count);
    // when it has written all, and what it had given back before is here
    let looks = move || {
        let mut now = own.borrow_mut();
        if matches!(now.waits, Some(Wait::Key(_))) && now.count == count && (now.is_in_word || now.kept > 0) {
            now.kept += 1;
            now.answers &= now.kept < ENOUGH;
            drop(now);
            has_answered(&own);
        }
        gtk::glib::ControlFlow::Break
    };
    gtk::glib::idle_add_local_full(gtk::glib::Priority::HIGH_IDLE, looks);
}

/// It has done with the key that was given last.
fn has_answered(line: &Shared) {
    let mut now = line.borrow_mut();
    if !matches!(now.waits, Some(Wait::Key(_))) {
        return;
    }
    now.waits = None;
    now.says(false);
    if !now.waiting.is_empty() {
        let line = line.clone();
        // not within its own answer
        let goes_on = move || (go_on(&line), gtk::glib::ControlFlow::Break).1;
        gtk::glib::idle_add_local_full(gtk::glib::Priority::HIGH, goes_on);
    }
}

impl Line {
    /// Whatever was waited for before, its answer counts no more.
    fn begins_to_wait(&mut self, wait: Wait) {
        (self.waits, self.keys, self.mouse, self.moves) = (Some(wait), false, false, false);
        self.count += 1;
        self.says(false);
    }

    fn has_sign(&mut self, back: u32) {
        if matches!(self.waits, Some(Wait::Fallen(number)) if sign::has_come(back, number)) {
            self.waits = Some(Wait::Begin);
        }
        if matches!(self.waits, Some(Wait::InputMethod(number)) if sign::has_come(back, number)) {
            self.waits = Some(Wait::Page);
            self.says(false);
        }
    }

    fn has_felt(&self) -> bool {
        self.waiting.iter().any(|event| is_felt(event.event_type()))
    }

    /// Whether the input method does not answer.
    fn says(&mut self, is_silent: bool) {
        if self.is_told != is_silent {
            self.is_told = is_silent;
            let _ = self.window.eval(format!("dispatchEvent(new CustomEvent('silent', {{ detail: {is_silent} }}))"));
        }
    }
}

const fn is_key(kind: EventType) -> bool {
    matches!(kind, EventType::KeyPress | EventType::KeyRelease)
}
const fn is_press(kind: EventType) -> bool {
    matches!(kind, EventType::ButtonPress | EventType::DoubleButtonPress | EventType::TripleButtonPress)
}
/// He notices when it waits.
const fn is_felt(kind: EventType) -> bool {
    is_press(kind) || matches!(kind, EventType::KeyPress)
}
const fn is_mouse(kind: EventType) -> bool {
    is_press(kind) || matches!(kind, EventType::ButtonRelease | EventType::MotionNotify)
}

/// Whether something that the hand has done to this page still waits here.
pub(crate) fn is_waiting(view: &WebView) -> bool {
    LINES.with_borrow(|lines| lines.iter().any(|l| l.borrow().view == *view && !l.borrow().waiting.is_empty()))
}

/// Behind all that the hand has done to this page, also what still waits here. False: nothing does.
pub(crate) fn waits_behind(view: &WebView, sign: &Event) -> bool {
    let Some(line) = line_with(view) else { return false };
    let mut now = line.borrow_mut();
    let must_wait = !now.waiting.is_empty();
    if must_wait {
        now.waiting.push_back(sign.clone());
    }
    must_wait
}

fn line_with(view: &WebView) -> Option<Shared> {
    LINES.with_borrow(|lines| lines.iter().find(|l| l.borrow().view == *view).cloned())
}
fn line_of(event: &mut Event) -> Option<Shared> {
    let top = gtk::event_widget(event)?.toplevel()?;
    LINES.with_borrow(|lines| lines.iter().find(|l| l.borrow().view.toplevel().as_ref() == Some(&top)).cloned())
}

/// What a page has by itself: what writes, selects and moves. Every other key can be a command, and which one the window knows, with the
/// keys that the user chose.
fn is_of_reader(event: &Event) -> bool {
    use gtk::gdk::keys::constants as k;
    let Some(key) = event.downcast_ref::<EventKey>() else {
        return true;
    };
    let (state, sign) = (key.state(), latin(key));
    if key.is_modifier() {
        return true;
    }
    if state.intersects(ModifierType::MOD1_MASK | ModifierType::META_MASK) || (k::F1..=k::F35).contains(&sign) {
        return false;
    }
    !state.contains(ModifierType::CONTROL_MASK)
        || matches!(sign, k::z | k::Left | k::Right | k::Home | k::End)
        || !state.contains(ModifierType::SHIFT_MASK)
            && matches!(sign, k::a | k::c | k::x | k::v | k::y | k::BackSpace | k::Delete | k::Insert)
}

/// It can be a command, or presses a button or a line of a list that does one.
fn can_move(event: &Event) -> bool {
    use gtk::gdk::keys::constants as k;
    let Some(key) = event.downcast_ref::<EventKey>() else { return false };
    !is_of_reader(event) || matches!(key.keyval(), k::Return | k::KP_Enter | k::Escape | k::Tab | k::ISO_Left_Tab)
}

/// The sign on the key, by its place if that is no Latin letter, as `nameOf` has it in ui/src/surface/glass/keys.ts.
fn latin(key: &EventKey) -> Key {
    let of_ours = |sign: Key| sign.to_unicode().is_none_or(|letter| letter.is_ascii());
    let sign = key.keyval();
    if of_ours(sign) {
        return sign.to_lower();
    }
    let map = Display::default().and_then(|display| Keymap::for_display(&display));
    let all = map.map(|map| map.entries_for_keycode(key.hardware_keycode().into())).unwrap_or_default();
    all.into_iter().map(|(_, sign)| Key::from(sign)).find(|sign| of_ours(*sign)).unwrap_or(sign).to_lower()
}

fn comes(event: &mut Event) {
    sign::says_meta(event);
    let kind = event.event_type();
    let is_of_hand = is_key(kind) || is_mouse(kind);
    // a menu or a list of the system's has the hand now: its keys and clicks are not for the page
    let is_grabbed = gtk::grab_get_current().is_some_and(|w| w.downcast_ref::<WebView>().is_none());
    let line = if is_of_hand && !is_grabbed { line_of(event) } else { None };
    let Some(line) = line else {
        return gtk::main_do_event(event);
    };
    let is_back = is_key(kind) && event.state().is_some_and(|s| s.contains(GIVEN_BACK));
    if is_back && line.borrow().has_many {
        return gather(&line, event);
    }
    if sign::is_one(event) {
        return put(event);
    }
    if is_back {
        // what the input method gives back belongs before all that waits here
        let mut now = line.borrow_mut();
        let view = now.typed_in.clone();
        if matches!(now.waits, Some(Wait::Begin)) && view == now.view {
            let late = now.late;
            now.waiting.insert(late, event.clone());
            now.late += 1;
            return;
        }
        drop(now);
        view.event(event); // the usual way of a key would end at the one that has the keyboard now
        if kind == EventType::KeyPress {
            has_answered(&line);
        }
        return;
    }
    if line.borrow().is_blank && is_mouse(kind) {
        return gtk::main_do_event(event); // it was meant for nothing that he saw
    }
    if line.borrow().waits.is_none() && line.borrow().waiting.is_empty() {
        return give(&line, event);
    }
    let mut now = line.borrow_mut();
    of(&now.window, |windows, name| windows.given(name)); // it is as good as given: an Undo elsewhere asks for it (T3)
    let may_be_enough = now.is_told && kind == EventType::ButtonPress;
    let last = now.waiting.back().map(Event::event_type);
    // GDK tells a double press as a single and a double one; WebKit looks for that in GDK's own queue, where they are no more
    let is_same = last == Some(kind) && kind == EventType::MotionNotify
        || last == Some(EventType::ButtonPress) && is_press(kind) && kind != EventType::ButtonPress;
    if is_same {
        now.waiting.pop_back();
    }
    let is_first = is_felt(kind) && !now.has_felt();
    now.waiting.push_back(event.clone());
    if matches!(now.waits, Some(Wait::Key(_))) && is_first {
        drop(now);
        return tell_if_silent(&line);
    }
    drop(now);
    if may_be_enough {
        goes_on_if_he_says_so(&line, event);
    }
}

/// The input method does not answer, and he presses the notice that says so: he decides, and all goes on without it. Any other
/// press is the next thing he does, and waits like all else: he may not even have seen the notice.
fn goes_on_if_he_says_so(line: &Shared, press: &Event) {
    let (page, count) = (line.borrow().view.clone(), line.borrow().count);
    let is_on_page = gtk::event_widget(&mut press.clone()).is_some_and(|widget| widget == page);
    let Some((x, y)) = press.coords().filter(|_| is_on_page) else { return };
    let line = line.clone();
    let asks = format!("if (!hand.isToGoOn({x}, {y})) throw 0");
    page.call_async_javascript_function(&asks, None, None, None, None::<&gtk::gio::Cancellable>, move |said| {
        let mut now = line.borrow_mut();
        if said.is_err() || now.count != count || !matches!(now.waits, Some(Wait::InputMethod(_) | Wait::Key(_))) {
            return;
        }
        if matches!(now.waits, Some(Wait::Key(_))) {
            let last = now.had.iter().rev().find(|(had, _)| had.event_type() == EventType::KeyPress);
            now.has = last.map(|(had, _)| (had.clone(), false)).into_iter().collect();
        }
        (now.answers, now.has_many, now.has_taken) = (false, true, false); // he is not to be asked at each click
        (now.waits, now.keys, now.mouse, now.moves) = (None, false, false, false);
        let all = std::mem::take(&mut now.waiting);
        now.is_told = false; // the page takes the notice away when it has that press itself: else it would fall on what stands below
        drop(now);
        for mut event in all {
            if sign::is_one(&event) {
                put(&mut event);
            } else {
                let reader = reader_of(&line, &mut event);
                if is_key(event.event_type()) {
                    let mut now = line.borrow_mut();
                    let view = reader.unwrap_or_else(|| now.view.clone());
                    now.has_given(&event, &view);
                }
                gtk::main_do_event(&mut event);
            }
        }
    });
}

/// The page gets them in the order they were pressed in, and behind them the signs, which say that all before them have come. Who
/// gives one back may still have some from before it, or have taken them into a word: a sign put behind them all tells.
fn gather(line: &Shared, event: &Event) {
    let mut now = line.borrow_mut();
    now.back.push(event.clone());
    let sign = event.downcast_ref::<EventKey>().and_then(sign::of);
    let is_last =
        matches!((sign, now.last), (Some(Sign::BehindKey(number)), Some(last)) if sign::has_come(number, last));
    if let Some(had) = now.has.iter_mut().find(|(had, _)| event.downcast_ref().is_some_and(|key| is_same_key(had, key)))
    {
        had.1 = true;
    }
    if is_last || now.has_taken || now.has_all_before() {
        drop(now);
        return gives_back(line);
    }
    if now.last.is_some() {
        return;
    }
    now.given = now.given.wrapping_add(1);
    let number = now.given;
    now.last = Some(number);
    let behind = sign::behind_key(&now.front, number);
    drop(now);
    match behind {
        Some(mut sign) => put(&mut sign),
        None => gives_back(line),
    }
}

impl Line {
    /// Of what has come back; a sign is behind all.
    fn has_all_before(&self) -> bool {
        let has_sign = self.back.iter().any(sign::is_one);
        let end = if has_sign { Some(self.has.len()) } else { self.has.iter().rposition(|(_, is_back)| *is_back) };
        self.has.iter().take(end.unwrap_or(0)).all(|(_, is_back)| *is_back)
    }
}

fn gives_back(line: &Shared) {
    let line = line.clone();
    // when all that is among our events has come
    let gives = move || {
        let mut now = line.borrow_mut();
        let mut all = std::mem::take(&mut now.back);
        (now.last, now.has_taken) = (None, false);
        let done = now.has.iter().rposition(|(_, is_back)| *is_back).map_or(0, |last| last + 1);
        now.has.drain(..done);
        let place = |event: &Event| {
            let key = event.downcast_ref::<EventKey>().filter(|key| sign::of(key).is_none());
            key.map_or(usize::MAX, |key| now.had.iter().rposition(|(had, _)| is_same_key(had, key)).unwrap_or(0))
        };
        all.sort_by_cached_key(place);
        let view = now.typed_in.clone();
        drop(now);
        for mut event in all {
            if sign::is_one(&event) {
                put(&mut event);
            } else {
                view.event(&event);
            }
        }
        gtk::glib::ControlFlow::Break
    };
    gtk::glib::idle_add_local_full(gtk::glib::Priority::HIGH_IDLE, gives);
}

/// A sign goes to the view it was made for. If that has the keyboard, by the usual way: there the input method takes it, behind the
/// keys that it still has. That way ends at the one with the keyboard, so for another, and when it has come back, straight.
pub(crate) fn put(sign: &mut Event) {
    let is_back = sign.state().is_some_and(|s| s.contains(GIVEN_BACK));
    match gtk::event_widget(sign).and_then(|widget| widget.downcast::<WebView>().ok()) {
        Some(view) if is_back || !is_focused(&view) => {
            view.event(sign);
        }
        _ => gtk::main_do_event(sign),
    }
}

/// The reader it is for, `None`: the page. A key is for the one with the keyboard; a command typed in a reader brings that to the
/// page, and so does a key when none of ours has it, as while a reader comes or goes.
fn reader_of(line: &Shared, event: &mut Event) -> Option<WebView> {
    let kind = event.event_type();
    let (page, readers) = (line.borrow().view.clone(), line.borrow().readers.clone());
    if !is_key(kind) {
        let widget = gtk::event_widget(event)?;
        return readers.into_iter().map(|r| r.view).find(|view| widget == *view);
    }
    let reader = readers.into_iter().map(|r| r.view).find(is_focused);
    if kind == EventType::KeyPress && reader.as_ref().map_or(!is_focused(&page), |_| !is_of_reader(event)) {
        page.grab_focus();
        return None;
    }
    reader
}

/// Gives it to the page, or lets it wait for what the page has not had yet.
fn give(line: &Shared, event: &mut Event) {
    if sign::is_one(event) {
        return put(event);
    }
    let kind = event.event_type();
    if kind == EventType::KeyPress && !line.borrow().back.is_empty() {
        gives_back(line); // also if the input method keeps the sign that was to tell
    }
    let reader = reader_of(line, event);
    let mut now = line.borrow_mut();
    let is_key_for_page = kind == EventType::KeyPress && reader.is_none();
    let is_for_mouse = is_key_for_page && now.mouse;
    let is_behind_keys = if is_key_for_page { now.moves } else { is_felt(kind) && now.keys };
    let must_wait = is_for_mouse || is_behind_keys && now.answers;
    if must_wait {
        now.waiting.push_front(event.clone());
        drop(now);
        return if is_for_mouse { wait_for_mouse(line) } else { wait_for_keys(line) };
    }
    now.keys |= is_key_for_page;
    if is_key_for_page {
        now.moves = !now.readers.is_empty() && can_move(event);
    }
    let mut expects = false;
    if reader.is_none() {
        let is_drag =
            kind == EventType::MotionNotify && event.state().is_some_and(|s| s.contains(ModifierType::BUTTON1_MASK));
        now.mouse |= is_drag || is_mouse(kind) && kind != EventType::MotionNotify;
        let is_left_out = is_press(kind) && kind != EventType::ButtonPress && now.is_single;
        expects = is_mouse(kind) && kind != EventType::MotionNotify && !is_left_out;
        now.is_single = kind == EventType::ButtonPress;
    }
    let page = now.view.clone();
    // without its answers a click is given at once, and a sign asks whether they come again
    let asks_again = is_press(kind) && now.keys;
    now.keys &= !asks_again;
    now.given = now.given.wrapping_add(1);
    let number = now.given;
    let given_to = reader.unwrap_or_else(|| page.clone());
    if is_key(kind) {
        now.has_given(event, &given_to);
    }
    let behind = if kind == EventType::KeyPress {
        now.typed_in = given_to;
        sign::behind_key(&now.typed_in, number)
    } else if asks_again {
        sign::behind_key(&page, number)
    } else {
        None
    };
    let waits = behind.is_some() && !asks_again && now.answers;
    if waits {
        (now.waits, now.has_many) = (Some(Wait::Key(number)), false);
        now.has.clear();
        now.count += 1;
    }
    drop(now);
    if expects {
        asks(&page, "hand.expect()", || ()); // before it, else the page has it and still waits for it
    }
    gtk::main_do_event(event);
    if let Some(mut sign) = behind {
        put(&mut sign);
    }
}

fn wait_for_mouse(line: &Shared) {
    let view = {
        let mut now = line.borrow_mut();
        (now.waits, now.mouse) = (Some(Wait::Page), false);
        now.count += 1;
        now.view.clone()
    };
    waits(line, &view, "hand.mouse()");
}

fn wait_for_keys(line: &Shared) {
    let (view, number) = {
        let mut now = line.borrow_mut();
        let number = of(&now.window, Windows::next_sign).unwrap_or(0);
        (now.waits, now.keys, now.moves) = (Some(Wait::InputMethod(number)), false, false);
        now.count += 1;
        (now.view.clone(), number)
    };
    tell_if_silent(line);
    if let Some(mut sign) = sign::new(&view, number) {
        put(&mut sign);
    }
    waits(line, &view, &format!("hand.sign({number})"));
}

fn tell_if_silent(line: &Shared) {
    let (line, count) = (line.clone(), line.borrow().count);
    // last of all, when no event is left that came before he could see it
    let tells = move || {
        let mut now = line.borrow_mut();
        if matches!(now.waits, Some(Wait::InputMethod(_) | Wait::Key(_))) && now.count == count {
            now.says(true);
        }
        gtk::glib::ControlFlow::Break
    };
    gtk::glib::timeout_add_local_full(SOON, gtk::glib::Priority::LOW, tells);
}

fn waits(line: &Shared, view: &WebView, what: &str) {
    let (line, count) = (line.clone(), line.borrow().count);
    asks(view, what, move || {
        let mut now = line.borrow_mut();
        if now.waits.is_none() || now.count != count {
            return; // the user has ended it
        }
        now.waits = None;
        now.says(false);
        drop(now);
        go_on(&line);
    });
}

fn go_on(line: &Shared) {
    while line.borrow().waits.is_none() {
        let next = line.borrow_mut().waiting.pop_front();
        let Some(mut event) = next else { return };
        give(line, &mut event);
    }
    let is_behind_key = matches!(line.borrow().waits, Some(Wait::Key(_))) && line.borrow().has_felt();
    if is_behind_key {
        tell_if_silent(line);
    }
}

/// `then` also when the page has died.
fn asks(view: &WebView, what: &str, then: impl FnOnce() + 'static) {
    let body = format!("return {what}");
    view.call_async_javascript_function(&body, None, None, None, None::<&gtk::gio::Cancellable>, move |_| then());
}
