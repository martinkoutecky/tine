//! What the app asks of macOS itself and Tauri has no words for. Empty on other systems. All of it on the main thread, unless it
//! says otherwise.
#![cfg(target_os = "macos")]

use dispatch2::DispatchQueue;
use objc2::ffi::class_addMethod;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, Sel};
use objc2::{ClassType, MainThreadMarker, msg_send, sel};
use objc2_app_kit::{NSApplication, NSApplicationTerminateReply as Reply, NSEvent, NSView};
use objc2_foundation::{NSAppleEventDescriptor, NSAppleEventManager, NSDictionary, NSNumber};
use objc2_foundation::{NSUserDefaults, ns_string};
use objc2_web_kit::WKWebView;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Once, OnceLock};

/// Here it is told that somebody wants to end us.
static WANTED: OnceLock<Sender<()>> = OnceLock::new();
/// The system ends the session and waits for our answer.
static IS_WAITED_FOR: AtomicBool = AtomicBool::new(false);

/// Each time the Dock, another program or the end of the session wants to end us. It is for the app to close its windows then, as the
/// command "Quit" does. tao's delegate knows only `applicationWillTerminate:`, when nothing can be held any more; so its class gets one
/// more method. `None`: nobody will be told.
pub fn asked_to_quit() -> Option<Receiver<()>> {
    let app = NSApplication::sharedApplication(main_thread());
    let delegate = app.delegate()?;
    let (wants, wanted) = channel();
    WANTED.set(wants).ok()?;
    let object: &AnyObject = (*delegate).as_ref();
    let should: extern "C-unwind" fn(&AnyObject, Sel, &AnyObject) -> Reply = should_terminate;
    // SAFETY: the function is what these types say, an unsigned long from an object, a selector and an object; the class is there.
    let is_added = unsafe {
        let should: Imp = std::mem::transmute(should);
        let class = std::ptr::from_ref::<AnyClass>(object.class()).cast_mut();
        class_addMethod(class, sel!(applicationShouldTerminate:), should, c"Q@:@".as_ptr())
    };
    if !is_added.as_bool() {
        return None; // somebody else answers already
    }
    // the application may have noted, when it got its delegate, what that one can answer
    app.setDelegate(None);
    app.setDelegate(Some(&delegate));
    Some(wanted)
}

/// While the answer is "later" the system gives our windows no key and no click. So only the end of the session waits so, as it would
/// be called off by any other answer; the Dock is told "no", and the program ends by itself when its windows have gone.
extern "C-unwind" fn should_terminate(_: &AnyObject, _: Sel, _: &AnyObject) -> Reply {
    let waits = session_ends();
    IS_WAITED_FOR.store(waits, SeqCst);
    let _ = WANTED.get().map(|wants| wants.send(()));
    if waits { Reply::TerminateLater } else { Reply::TerminateCancel }
}

/// The event that is being answered says why, if the user logs out, restarts or shuts down (`kAEQuitReason`, AERegistry.h).
fn session_ends() -> bool {
    const WHY: u32 = u32::from_be_bytes(*b"why?");
    const ALL_PROGRAMS: u32 = u32::from_be_bytes(*b"quia");
    let Some(event) = NSAppleEventManager::sharedAppleEventManager().currentAppleEvent() else { return false };
    // SAFETY: the method takes a code of four letters and gives a descriptor or nothing.
    let why: Option<Retained<NSAppleEventDescriptor>> =
        unsafe { msg_send![&*event, attributeDescriptorForKeyword: WHY] };
    why.is_some_and(|why| why.enumCodeValue() != ALL_PROGRAMS && why.typeCodeValue() != ALL_PROGRAMS)
}

/// `may`: the session may end, and the program ends now. Else somebody has to be asked first, and the system calls it off. From any
/// thread. `false`: the system doesn't wait for an answer.
pub fn session_may_end(may: bool) -> bool {
    let waits = IS_WAITED_FOR.swap(false, SeqCst);
    if waits {
        // not from within tao's own events: the program ends in this call
        DispatchQueue::main().exec_async(move || {
            NSApplication::sharedApplication(main_thread()).replyToApplicationShouldTerminate(may);
        });
    }
    waits
}

/// The page hears each key first, and the menu bar only of one with which the page did nothing. wry keeps every key with Cmd from a page
/// that it has made as a child of its window, as all of ours are (`unstable` in Cargo.toml): its `performKeyEquivalent:` says "not
/// mine". In its place comes WebKit's own, which asks the page and sends the key again if that left it
/// (`WebViewImpl::performKeyEquivalent`, `doneWithKeyEvent`). When the first page is there.
pub fn pages_hear_keys_first() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let key = sel!(performKeyEquivalent:);
        let is_wrys = |class: &AnyClass| {
            class.superclass() == Some(WKWebView::class())
                && class.name().to_bytes().windows(10).any(|w| w == b"WryWebView")
        };
        let all = AnyClass::classes();
        let Some(method) = all.iter().find(|class| is_wrys(class)).and_then(|class| class.instance_method(key)) else {
            return eprintln!("tine: the pages hear no keys with Cmd: wry's view isn't found");
        };
        let hears: extern "C-unwind" fn(&NSView, Sel, &NSEvent) -> Bool = hears_first;
        // SAFETY: the function takes and gives what the method does, and wry's own class is the only one that has this method.
        unsafe { method.set_implementation(std::mem::transmute::<_, Imp>(hears)) };
        let around = AnyClass::get(c"TaoView").and_then(|class| class.instance_method(sel!(doCommandBySelector:)));
        let Some(method) = around else {
            return eprintln!("tine: the menu bar gets no key that a page leaves: tao's view isn't found");
        };
        let passes: extern "C-unwind" fn(&NSView, Sel, Sel) = passes_on;
        // SAFETY: as above; the method is tao's own, which does nothing.
        unsafe { method.set_implementation(std::mem::transmute::<_, Imp>(passes)) };
    });
}

extern "C-unwind" fn hears_first(view: &NSView, _: Sel, key: &NSEvent) -> Bool {
    // SAFETY: it is a web view, and its superclass has this method.
    let is_done: bool = unsafe { msg_send![super(view, WKWebView::class()), performKeyEquivalent: key] };
    if is_done {
        return Bool::YES;
    }
    // WebKit says no to the one with the keyboard only when its page has had the key
    let has_keyboard = view.window().and_then(|window| window.firstResponder());
    if has_keyboard.is_none_or(|one| !std::ptr::addr_eq(Retained::as_ptr(&one), view)) {
        return Bool::NO;
    }
    let menu = NSApplication::sharedApplication(main_thread()).mainMenu();
    Bool::new(menu.is_some_and(|menu| menu.performKeyEquivalent(key)))
}

/// With a key that means nothing to the system's text, as most with Cmd, WebKit asks the views above whether one of them takes it
/// (`noop:`), and sends the key again only when nobody does (`WebViewImpl::executeSavedCommandBySelector`). tao's view, in which ours
/// lie, hears every such question and answers none, so that the key was lost. This one is passed on, as a view does by itself.
extern "C-unwind" fn passes_on(view: &NSView, _: Sel, command: Sel) {
    if command == sel!(noop:) {
        // SAFETY: it is a view, and that class has this method.
        unsafe { msg_send![super(view, NSView::class()), doCommandBySelector: command] }
    }
}

/// Tauri has the page begin below the title bar only together with a bar that shows the window's own ground. On the main thread.
pub fn title_bars_look_as_usual() {
    for window in &NSApplication::sharedApplication(main_thread()).windows() {
        window.setTitlebarAppearsTransparent(false);
    }
}

/// The web view takes over from the system that `--` and `"` become other signs and that words are corrected while one types. In notes,
/// queries and code they have to stay as they are typed. Only what holds unless he has set something else for this program.
/// Before the first web view.
pub fn writes_as_typed() {
    let no = NSNumber::new_bool(false);
    let no: &AnyObject = &no;
    let names = [
        ns_string!("WebAutomaticQuoteSubstitutionEnabled"),
        ns_string!("WebAutomaticDashSubstitutionEnabled"),
        ns_string!("WebAutomaticSpellingCorrectionEnabled"),
    ];
    // SAFETY: each of the three is a yes or no.
    unsafe { NSUserDefaults::standardUserDefaults().registerDefaults(&NSDictionary::from_slices(&names, &[no; 3])) };
}

fn main_thread() -> MainThreadMarker {
    MainThreadMarker::new().expect("Cocoa is asked on the main thread")
}
