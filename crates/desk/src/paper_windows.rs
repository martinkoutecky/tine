//! A page into a PDF, written by WebView2 itself.
use crate::PAPER_MM;
use std::path::Path;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2_2, ICoreWebView2_7, ICoreWebView2Controller, ICoreWebView2Environment6,
};
use webview2_com::PrintToPdfCompletedHandler as Done;
use windows::core::{HSTRING, Interface, Result};

/// `done`: whether it is written.
pub fn into_file(
    of: &ICoreWebView2Controller,
    file: &Path,
    margin_mm: f64,
    done: impl FnOnce(bool) + 'static,
) -> Result<()> {
    let inches = |mm: f64| mm / 25.4;
    // SAFETY: the controller lives, and its thread is this one: it is no `Send`.
    unsafe {
        let view = of.CoreWebView2()?;
        let environment: ICoreWebView2Environment6 = view.cast::<ICoreWebView2_2>()?.Environment()?.cast()?;
        let how = environment.CreatePrintSettings()?;
        how.SetPageWidth(inches(PAPER_MM.0))?;
        how.SetPageHeight(inches(PAPER_MM.1))?;
        how.SetMarginTop(inches(margin_mm))?;
        how.SetMarginBottom(inches(margin_mm))?;
        how.SetMarginLeft(inches(margin_mm))?;
        how.SetMarginRight(inches(margin_mm))?;
        how.SetShouldPrintBackgrounds(true)?;
        how.SetShouldPrintHeaderAndFooter(false)?;
        let answered = Done::create(Box::new(move |went, is_written| {
            done(went.is_ok() && is_written);
            Ok(())
        }));
        view.cast::<ICoreWebView2_7>()?.PrintToPdf(&HSTRING::from(file), &how, &answered)
    }
}
