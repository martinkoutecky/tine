//! What a web view does by itself for the system's menu, and refuses to a page that asks.
use crate::Edit;
use objc2::msg_send;
use objc2::runtime::AnyObject;
use objc2_web_kit::WKWebView;
use std::ffi::c_void;

/// `page` is a `WKWebView` that lives, as Tauri gives it. What is sent to the page after this comes there after it.
#[expect(clippy::not_unsafe_ptr_arg_deref)]
pub fn edits(page: *mut c_void, what: Edit) {
    let nobody: Option<&AnyObject> = None;
    // SAFETY: what the caller promises; the three take the sender, which may be nobody, and give nothing.
    unsafe {
        let page = &*page.cast::<WKWebView>();
        match what {
            Edit::Copy => msg_send![page, copy: nobody],
            Edit::Paste => msg_send![page, paste: nobody],
            Edit::PasteAsPlainText => msg_send![page, pasteAsPlainText: nobody],
        }
    }
}
