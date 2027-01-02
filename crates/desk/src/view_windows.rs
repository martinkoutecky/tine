//! What WebView2 does by itself for a key, and refuses to a page that asks.
use crate::Edit;
use webview2_com::CallDevToolsProtocolMethodCompletedHandler as Done;
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller;
use windows::core::{HSTRING, Result, w};

/// As if its key was pressed: a key without a name comes to the page, and with it the command. `done` is called when the page has
/// answered, whatever it did.
pub fn edits(of: &ICoreWebView2Controller, what: Edit, done: impl FnOnce() + 'static) -> Result<()> {
    // Chromium's names, those of its own menu
    let command = match what {
        Edit::Copy => "Copy",
        Edit::Paste => "Paste",
        Edit::PasteAsPlainText => "PasteAndMatchStyle",
    };
    let key = HSTRING::from(format!(r#"{{"type":"rawKeyDown","commands":["{command}"]}}"#));
    let answered = Done::create(Box::new(move |_, _| {
        done();
        Ok(())
    }));
    // SAFETY: the controller lives, and its thread is this one: it is no `Send`.
    unsafe { of.CoreWebView2()?.CallDevToolsProtocolMethod(w!("Input.dispatchKeyEvent"), &key, &answered) }
}
