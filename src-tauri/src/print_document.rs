//! The system print dialog for a finished print document, on macOS.
//!
//! WKWebView ignores `window.print()`, so there the window hands the document
//! to this module, which loads it into a web view of its own and opens the
//! print sheet, from which the user saves a PDF. That web view has JavaScript
//! off, no script message handlers, no URL schemes and no base URL, so the
//! printed document has no way to reach Tine. Linux and Windows print the
//! window's hidden frame and never call these commands.

#[cfg(target_os = "macos")]
mod macos;

/// Open the system print sheet for `html`, a self-contained document. Resolves
/// once the sheet is up (what the user does there is not reported: cancelling
/// is no error), or as soon as [`cancel_print_document`] or a newer call has
/// retired this one. `title` names the job, hence the suggested file name.
#[tine_interface::command]
pub(crate) async fn print_document(
    html: String,
    title: String,
    margin_mm: u32,
    window: tauri::WebviewWindow,
) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        macos::print_on_mac(html, title, margin_mm, window).await
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (html, title, margin_mm, window);
        Err("this system prints from the window".into())
    }
}

/// Retire a document that has not reached its print sheet yet.
#[tine_interface::command]
pub(crate) fn cancel_print_document() {
    #[cfg(target_os = "macos")]
    macos::retire_print_job();
}
