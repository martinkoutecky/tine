//! A page on paper, or into a PDF, by macOS' own printing. wry's `print` doesn't say when it is over.
use crate::PAPER_MM;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{NSPrintInfo, NSPrintJobSavingURL, NSPrintOperation, NSPrintSaveJob, NSWindow};
use objc2_foundation::{NSCopying, NSObject, NSSize, NSString, NSURL};
use objc2_web_kit::WKWebView;
use std::cell::Cell;
use std::ffi::c_void;
use std::path::Path;

type Done = Box<dyn FnOnce(bool)>;

define_class!(
    // SAFETY: NSObject asks nothing of who inherits from it, and this has no `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Cell<Option<Done>>]
    struct Hears;

    impl Hears {
        #[unsafe(method(printOperationDidRun:success:contextInfo:))]
        fn did_run(&self, _: &NSPrintOperation, success: Bool, _: *mut c_void) {
            if let Some(done) = self.ivars().take() {
                done(success.as_bool());
            }
        }
    }
);

/// `into`: into this file, and nobody is asked; else the system's sheet comes over this window. `done`: whether it was printed or
/// written; he may also have called it off.
/// `page` is a `WKWebView` and `over` an `NSWindow`, both alive, as Tauri gives them; the app itself can't promise it in code.
#[expect(clippy::not_unsafe_ptr_arg_deref)]
pub fn prints(
    page: *mut c_void,
    over: *mut c_void,
    title: &str,
    margin_mm: f64,
    into: Option<&Path>,
    done: impl FnOnce(bool) + 'static,
) -> bool {
    let Some(thread) = MainThreadMarker::new() else { return false };
    // SAFETY: what the caller promises.
    let (page, over) = unsafe { (&*page.cast::<WKWebView>(), &*over.cast::<NSWindow>()) };
    let points = |mm: f64| mm * 72.0 / 25.4;
    let how = NSPrintInfo::sharedPrintInfo().copy(); // what he chose last for other papers stays his
    how.setTopMargin(points(margin_mm));
    how.setBottomMargin(points(margin_mm));
    how.setLeftMargin(points(margin_mm));
    how.setRightMargin(points(margin_mm));
    if let Some(file) = into {
        let Some(file) = file.to_str() else { return false };
        how.setPaperSize(NSSize::new(points(PAPER_MM.0), points(PAPER_MM.1)));
        let file = NSURL::fileURLWithPath(&NSString::from_str(file));
        let file: &AnyObject = &file;
        // SAFETY: under this name the system wants an address of a file.
        unsafe {
            how.setJobDisposition(NSPrintSaveJob);
            how.dictionary().insert(NSPrintJobSavingURL, file);
        }
    }
    // SAFETY: the page lives; the sheet's method is the one above, with its types.
    unsafe {
        let prints = page.printOperationWithPrintInfo(&how);
        prints.setJobTitle(Some(&NSString::from_str(title)));
        prints.setShowsPrintPanel(into.is_none());
        prints.setShowsProgressPanel(into.is_none());
        if let Some(view) = prints.view() {
            view.setFrame(page.bounds()); // it has no size of its own, and would print nothing
        }
        let hears = Hears::alloc(thread).set_ivars(Cell::new(Some(Box::new(done) as Done)));
        let hears: Retained<Hears> = msg_send![super(hears), init];
        prints.runOperationModalForWindow_delegate_didRunSelector_contextInfo(
            over,
            Some(&hears),
            Some(sel!(printOperationDidRun:success:contextInfo:)),
            std::ptr::null_mut(),
        );
        // the operation doesn't keep it; a few bytes for each page printed
        std::mem::forget(hears);
    }
    true
}
