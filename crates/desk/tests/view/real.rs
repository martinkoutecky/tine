use std::borrow::Cow;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoop, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget};
use tao::window::{Window, WindowBuilder};
use wry::http::Response;
use wry::{WebView, WebViewBuilder};

/// It asks for a copy and a paste as `ui/src/surface/clipboard.ts` does. Each answer begins with the name of the step.
const WRITES: &str = r#"<!doctype html><meta charset=utf-8><textarea id=field></textarea><script>
const says = (what) => window.ipc.postMessage(what);
document.addEventListener("beforecopy", (e) => e.preventDefault());
document.addEventListener("copy", (e) => {
  e.preventDefault();
  e.clipboardData.setData("text/plain", "from the page ž");
  e.clipboardData.setData("application/x-tine-blocks", "1 2");
});
document.addEventListener("paste", (e) => {
  e.preventDefault();
  says(`pasted|${e.clipboardData.getData("text/plain")}|${e.clipboardData.getData("application/x-tine-blocks")}`);
});
const copied = async () => {
  if (/Win/.test(navigator.platform)) await navigator.clipboard.readText().catch((e) => says(`failed|${e}`));
  says("copied|");
};
addEventListener("load", () => (field.focus(), says("ready|")));
</script>"#;
const PAPER: &str = "<!doctype html><meta charset=utf-8><style>@page{margin:18mm}</style><h1>Ž 中文</h1><div style='height:3000px'>long</div><p>end</p>
<script>addEventListener('load', () => window.ipc.postMessage('paper|'))</script>";

#[derive(Debug)]
enum Heard {
    Page(String),
    /// What the app was asked to do in the page is done.
    #[cfg(windows)]
    Answered,
    Written(bool),
}

struct Seen {
    writes: (Window, WebView),
    /// Never shown, as in the app.
    paper: Option<(Window, WebView)>,
    file: PathBuf,
}

fn page(
    on: &EventLoopWindowTarget<Heard>,
    tell: &EventLoopProxy<Heard>,
    html: &'static str,
    is_shown: bool,
) -> (Window, WebView) {
    let window = WindowBuilder::new().with_visible(is_shown).build(on).expect("a window");
    let tell = tell.clone();
    // an address of its own, as the app has: to a page without one the clipboard is not given
    let address = if cfg!(windows) { "http://tine.localhost/" } else { "tine://localhost/" };
    let view = WebViewBuilder::new()
        .with_custom_protocol("tine".into(), move |_, _| {
            Response::builder().header("content-type", "text/html").body(Cow::from(html.as_bytes())).expect("an answer")
        })
        .with_ipc_handler(move |said| drop(tell.send_event(Heard::Page(said.into_body()))))
        .with_clipboard(true)
        .with_url(address)
        .build(&window)
        .expect("a web view");
    (window, view)
}

pub(crate) fn runs() {
    let events: EventLoop<Heard> = EventLoopBuilder::with_user_event().build();
    let tell = events.create_proxy();
    let mut seen: Option<Seen> = None;
    let begun = Instant::now();
    let mut step = "the page is loaded";
    events.run(move |event, on, flow| {
        *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(500));
        assert!(begun.elapsed() < Duration::from_secs(90), "nothing came of it: {step}");
        match event {
            Event::NewEvents(StartCause::Init) => {
                let file = std::env::temp_dir().join(format!("tine-desk-{}.pdf", std::process::id()));
                let writes = page(on, &tell, WRITES, true);
                writes.0.set_focus();
                let _ = writes.1.focus();
                seen = Some(Seen { writes, paper: None, file });
            }
            Event::UserEvent(heard) => {
                let seen = seen.as_mut().expect("there since the start");
                println!("{step}: {heard:?}");
                if let Some(next) = goes_on(seen, &heard, on, &tell) {
                    step = next;
                } else {
                    *flow = ControlFlow::Exit;
                }
            }
            _ => {}
        }
    });
}

/// What is waited for next; `None`: all is done.
fn goes_on(
    seen: &mut Seen,
    heard: &Heard,
    on: &EventLoopWindowTarget<Heard>,
    tell: &EventLoopProxy<Heard>,
) -> Option<&'static str> {
    let Seen { writes: (_window, view), paper, file } = seen;
    #[cfg(not(windows))]
    let _ = view;
    match heard {
        #[cfg(windows)]
        Heard::Page(said) if said == "ready|" => {
            arboard::Clipboard::new().and_then(|mut c| c.set_text("from elsewhere")).expect("the clipboard");
            asks(view, desk::Edit::Paste, || ());
            Some("a paste that the program asks for")
        }
        #[cfg(windows)]
        Heard::Page(said) if said == "pasted|from elsewhere|" => {
            let tell = tell.clone();
            asks(view, desk::Edit::Copy, move || drop(tell.send_event(Heard::Answered)));
            Some("a copy that the program asks for")
        }
        #[cfg(windows)]
        Heard::Answered => {
            view.evaluate_script("copied()").expect("a script");
            Some("the page knows that the system has it")
        }
        #[cfg(windows)]
        Heard::Page(said) if said == "copied|" => {
            assert_eq!(desk::clipboard::text().as_deref(), Some("from the page ž"), "another program gets it by now");
            asks(view, desk::Edit::Paste, || ());
            Some("the type of our own comes through")
        }
        #[cfg(windows)]
        Heard::Page(said) if said == "pasted|from the page ž|1 2" => {
            *paper = Some(page(on, tell, PAPER, false));
            Some("the page for the paper is loaded")
        }
        // a Mac's copy and paste are the system's own menu, which a test has not
        #[cfg(target_os = "macos")]
        Heard::Page(said) if said == "ready|" => {
            *paper = Some(page(on, tell, PAPER, false));
            Some("the page for the paper is loaded")
        }
        Heard::Page(said) if said == "paper|" => {
            let (_, sheet) = paper.as_ref().expect("it has just spoken");
            let tell = tell.clone();
            let done = move |is_written| drop(tell.send_event(Heard::Written(is_written)));
            #[cfg(windows)]
            {
                use wry::WebViewExtWindows;
                desk::paper::into_file(&sheet.controller(), file, 18.0, done).expect("WebView2 takes it");
            }
            #[cfg(target_os = "macos")]
            {
                use tao::platform::macos::WindowExtMacOS;
                use wry::WebViewExtMacOS;
                let sheet = sheet.webview();
                let sheet = std::ptr::from_ref(&*sheet).cast_mut().cast();
                assert!(desk::paper::prints(sheet, _window.ns_window(), "A page", 18.0, Some(file), done));
            }
            Some("the file is written")
        }
        Heard::Written(is_written) => {
            assert!(is_written, "the system says that it is not");
            let bytes = std::fs::read(&*file).expect("the file");
            println!("a PDF of {} bytes", bytes.len());
            assert!(bytes.starts_with(b"%PDF-") && bytes.len() > 1000);
            let _ = std::fs::remove_file(&*file);
            None
        }
        Heard::Page(other) => panic!("not expected: {other}"),
    }
}

#[cfg(windows)]
fn asks(view: &WebView, what: desk::Edit, done: impl FnOnce() + 'static) {
    use wry::WebViewExtWindows;
    desk::view::edits(&view.controller(), what, done).expect("WebView2 takes it");
}
