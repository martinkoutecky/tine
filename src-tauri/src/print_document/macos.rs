use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{define_class, msg_send, sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSApplication, NSPrintInfo, NSPrintOperation, NSPrintingPaginationMode, NSWindow,
};
use objc2_foundation::{NSCopying, NSObject, NSPoint, NSRect, NSSize, NSString};
use objc2_web_kit::{WKWebView, WKWebViewConfiguration, WKWebsiteDataStore};

/// The newest request; an older one that has not opened its sheet gives up.
static LATEST: AtomicU64 = AtomicU64::new(0);

thread_local! {
    /// Print web views still loading or behind an open sheet (main thread only).
    static VIEWS: RefCell<HashMap<u64, Retained<WKWebView>>> = RefCell::new(HashMap::new());
    static DONE: RefCell<Option<Retained<PrintDone>>> = const { RefCell::new(None) };
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements and the class has no drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "TinePrintDone"]
    struct PrintDone;

    impl PrintDone {
        #[unsafe(method(printOperationDidRun:success:contextInfo:))]
        fn did_run(&self, _operation: &NSPrintOperation, _success: bool, context: *mut c_void) {
            // Printed, saved or cancelled: the view is no longer needed.
            drop_print_view(context as usize as u64);
        }
    }
);

fn drop_print_view(job: u64) {
    if let Some(view) = VIEWS.with(|views| views.borrow_mut().remove(&job)) {
        view.removeFromSuperview();
    }
}

pub(super) fn retire_print_job() {
    LATEST.fetch_add(1, Ordering::SeqCst);
}

async fn on_main<T: Send + 'static>(
    window: &tauri::WebviewWindow,
    work: impl FnOnce(MainThreadMarker) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let (send, receive) = tokio::sync::oneshot::channel();
    window
        .run_on_main_thread(move || {
            let result = match MainThreadMarker::new() {
                Some(main) => work(main),
                None => Err("not on the main thread".into()),
            };
            let _ = send.send(result);
        })
        .map_err(|error| error.to_string())?;
    receive.await.map_err(|error| error.to_string())?
}

/// The window the user is looking at; the calling window if the app is not in front.
fn print_sheet_window(
    main: MainThreadMarker,
    window: &tauri::WebviewWindow,
) -> Result<Retained<NSWindow>, String> {
    if let Some(key) = NSApplication::sharedApplication(main).keyWindow() {
        return Ok(key);
    }
    let pointer = window.ns_window().map_err(|error| error.to_string())?;
    // SAFETY: Tauri returns its live NSWindow, and this runs on the main thread.
    unsafe { Retained::retain(pointer.cast::<NSWindow>()) }.ok_or_else(|| "no window".into())
}

fn load_print_view(
    main: MainThreadMarker,
    job: u64,
    html: &str,
    window: &tauri::WebviewWindow,
) -> Result<(), String> {
    let content = print_sheet_window(main, window)?
        .contentView()
        .ok_or("no window content")?;
    // SAFETY: plain WebKit/AppKit setup on the main thread.
    let view = unsafe {
        let configuration = WKWebViewConfiguration::new(main);
        configuration.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(main));
        configuration
            .defaultWebpagePreferences()
            .setAllowsContentJavaScript(false);
        // In the window (WebKit prints blank pages otherwise), far off screen.
        let frame = NSRect::new(NSPoint::new(-20_000.0, 0.0), NSSize::new(800.0, 1000.0));
        let view =
            WKWebView::initWithFrame_configuration(WKWebView::alloc(main), frame, &configuration);
        view.loadHTMLString_baseURL(&NSString::from_str(html), None);
        view
    };
    content.addSubview(&view);
    VIEWS.with(|views| views.borrow_mut().insert(job, view));
    Ok(())
}

fn open_print_sheet(
    main: MainThreadMarker,
    job: u64,
    title: &str,
    margin_mm: u32,
    window: &tauri::WebviewWindow,
) -> Result<(), String> {
    let view = VIEWS
        .with(|views| views.borrow().get(&job).cloned())
        .ok_or("the print view is gone")?;
    let host = print_sheet_window(main, window)?;
    let done = DONE.with(|done| {
        done.borrow_mut()
            .get_or_insert_with(|| {
                // SAFETY: NSObject's plain initialiser.
                unsafe { msg_send![PrintDone::alloc(main), init] }
            })
            .clone()
    });
    let info: Retained<NSPrintInfo> = NSPrintInfo::sharedPrintInfo().copy();
    // The same value as the document's `@page` rule: a WebKit that reads the
    // rule takes it over these, an older one only reads these.
    let margin = f64::from(margin_mm.min(50)) * 72.0 / 25.4;
    info.setTopMargin(margin);
    info.setRightMargin(margin);
    info.setBottomMargin(margin);
    info.setLeftMargin(margin);
    info.setHorizontalPagination(NSPrintingPaginationMode::Fit);
    info.setVerticallyCentered(false);
    info.setHorizontallyCentered(false);
    // SAFETY: the operation, its view and the window are used on the main
    // thread; `done` outlives the sheet and implements the selector.
    unsafe {
        let operation = view.printOperationWithPrintInfo(&info);
        operation.setJobTitle(Some(&NSString::from_str(title)));
        // Without a frame the operation's view prints blank pages.
        if let Some(printed) = operation.view() {
            printed.setFrame(view.bounds());
        }
        let done: &AnyObject = &done;
        operation.runOperationModalForWindow_delegate_didRunSelector_contextInfo(
            &host,
            Some(done),
            Some(sel!(printOperationDidRun:success:contextInfo:)),
            job as usize as *mut c_void,
        );
    }
    Ok(())
}

pub(super) async fn print_on_mac(
    html: String,
    title: String,
    margin_mm: u32,
    window: tauri::WebviewWindow,
) -> Result<(), String> {
    let job = LATEST.fetch_add(1, Ordering::SeqCst) + 1;
    let current = move || LATEST.load(Ordering::SeqCst) == job;
    let target = window.clone();
    on_main(&window, move |main| {
        load_print_view(main, job, &html, &target)
    })
    .await?;
    let result = async {
        let mut waited = Duration::ZERO;
        let step = Duration::from_millis(100);
        while current()
            && on_main(&window, move |_| {
                Ok(VIEWS.with(|views| {
                    views
                        .borrow()
                        .get(&job)
                        // SAFETY: a property read on the main thread.
                        .is_some_and(|view| unsafe { view.isLoading() })
                }))
            })
            .await?
        {
            if waited >= Duration::from_secs(30) {
                return Err("the print document did not load".into());
            }
            tokio::time::sleep(step).await;
            waited += step;
        }
        // The embedded fonts and images are decoded after the load ends.
        tokio::time::sleep(Duration::from_millis(500)).await;
        if !current() {
            return Ok(false);
        }
        let target = window.clone();
        on_main(&window, move |main| {
            open_print_sheet(main, job, &title, margin_mm, &target)
        })
        .await
        .map(|()| true)
    }
    .await;
    if !matches!(result, Ok(true)) {
        on_main(&window, move |_| {
            drop_print_view(job);
            Ok(())
        })
        .await?;
    }
    result.map(|_| ())
}
