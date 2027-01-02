//! What the app asks of the desktop on Windows and macOS alike, and Tauri has no words for: the clipboard, and a page on paper.
//! Empty on other systems. All of it on the main thread.
#[cfg(any(windows, target_os = "macos"))]
pub mod clipboard;
#[cfg(target_os = "macos")]
pub mod paper_mac;
#[cfg(target_os = "macos")]
pub use paper_mac as paper;
#[cfg(windows)]
pub mod paper_windows;
#[cfg(windows)]
pub use paper_windows as paper;
#[cfg(target_os = "macos")]
pub mod view_mac;
#[cfg(target_os = "macos")]
pub use view_mac as view;
#[cfg(windows)]
pub mod view_windows;
#[cfg(windows)]
pub use view_windows as view;

/// What the program itself asks a page for, as the system's own menu would.
#[derive(Clone, Copy)]
pub enum Edit {
    Copy,
    Paste,
    PasteAsPlainText,
}

/// Where a page is printed of which the paper is known: A4, as the page is laid out for it (`ui/src/shell/print-sheet.ts`).
#[cfg(any(windows, target_os = "macos"))]
const PAPER_MM: (f64, f64) = (210.0, 297.0);
