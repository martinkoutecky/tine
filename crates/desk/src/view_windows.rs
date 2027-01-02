//! What WebView2 does by itself for a key, and refuses to a page that asks.
use crate::Edit;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_KEY_EVENT_KIND, COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN, COREWEBVIEW2_PROCESS_FAILED_KIND,
    COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED, ICoreWebView2Controller,
};
use webview2_com::{
    AcceleratorKeyPressedEventHandler as Pressed, CallDevToolsProtocolMethodCompletedHandler as Done,
    ProcessFailedEventHandler as Failed,
};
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

/// Each time the process of its page has died; the view itself lives and can load one again.
pub fn when_dead(of: &ICoreWebView2Controller, mut says: impl FnMut() + 'static) -> Result<()> {
    let failed = Failed::create(Box::new(move |_, about| {
        let mut what = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
        // SAFETY: both live as long as this call.
        about.map(|about| unsafe { about.ProcessFailedKind(&raw mut what) }).transpose()?;
        if what == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
            says();
        }
        Ok(())
    }));
    let mut number = 0; // to take it back by, which nobody does
    // SAFETY: as above.
    unsafe { of.CoreWebView2()?.add_ProcessFailed(&failed, &raw mut number) }
}

/// Alt+F4, before the page has it. The web view gives it back to the window by itself, but not in one that was opened from another.
pub fn when_closed_by_key(of: &ICoreWebView2Controller, mut says: impl FnMut() + 'static) -> Result<()> {
    const F4: u32 = 0x73;
    let pressed = Pressed::create(Box::new(move |_, key| {
        let Some(key) = key else { return Ok(()) };
        let (mut how, mut which) = (COREWEBVIEW2_KEY_EVENT_KIND::default(), 0);
        // SAFETY: it lives as long as this call.
        unsafe {
            key.KeyEventKind(&raw mut how)?;
            key.VirtualKey(&raw mut which)?;
            if how == COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN && which == F4 {
                key.SetHandled(true)?;
                says();
            }
        }
        Ok(())
    }));
    let mut number = 0;
    // SAFETY: the controller lives, and its thread is this one: it is no `Send`.
    unsafe { of.add_AcceleratorKeyPressed(&pressed, &raw mut number) }
}
