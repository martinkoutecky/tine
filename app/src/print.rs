//! Print and PDF, what the app does of it: a hidden window (`print-TICKET`) draws what `doors` has made ready, and the web view's own
//! printing puts it on paper or into a file. Only Linux writes the file without the system's window.
use crate::graphs::{Own, graphs};
use doors::{PrintMargins, PrintOutcome, PrintPayload, PrintRefusal, PrintRequest, PrintStart, PrintTarget, Windows};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Manager, Webview, WebviewUrl, WebviewWindowBuilder};

const PREFIX: &str = "print-";

pub(crate) fn is_print_window(label: &str) -> bool {
    label.starts_with(PREFIX)
}

/// The graph from which this is printed. `None`: it is over.
fn of(app: &AppHandle, ticket: u32) -> Option<Arc<Windows>> {
    graphs(app).all().iter().map(|held| &held.windows).find(|windows| windows.has_print(ticket)).cloned()
}

/// The same for a webview.
pub(crate) fn of_window(app: &AppHandle, label: &str) -> Option<Arc<Windows>> {
    of(app, label.strip_prefix(PREFIX)?.parse().ok()?)
}

pub(crate) fn destroy_all(app: &AppHandle) {
    app.windows().iter().filter(|(label, _)| is_print_window(label)).for_each(|(_, win)| {
        let _ = win.destroy();
    });
}

/// It is over, however it went; whoever comes second with the same ticket changes nothing.
fn ends(app: &AppHandle, ticket: u32, outcome: PrintOutcome) {
    clears(app, ticket, of(app, ticket).and_then(|windows| windows.finish_print(ticket, outcome)));
}

/// `between`: the file that the web view has written.
fn clears(app: &AppHandle, ticket: u32, between: Option<PathBuf>) {
    #[cfg(target_os = "linux")]
    if let Some(path) = between {
        use gtk::gio::{Cancellable, File, prelude::FileExt};
        let _ = File::for_path(&path).delete(Cancellable::NONE);
    }
    #[cfg(not(target_os = "linux"))]
    let _ = between;
    if let Some(win) = app.get_window(&format!("{PREFIX}{ticket}")) {
        let _ = win.destroy();
    }
}

fn sanitize_pdf_name(title: &str) -> String {
    let clean: String = title
        .trim()
        .chars()
        .map(|c| if matches!(c, '/' | '\\' | '\0' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '-' } else { c })
        .collect();
    let stem = clean.trim_matches('.');
    format!("{}.pdf", if stem.is_empty() { "page" } else { stem })
}

#[tauri::command]
pub(crate) async fn print_start(
    app: AppHandle,
    window: Webview,
    windows: Own,
    request: PrintRequest,
) -> Result<PrintStart, ()> {
    let failed = |why: String| Ok(PrintStart::Refused(PrintRefusal::Failed(why)));
    let (wins, origin) = (windows.0.clone(), window.label().to_owned());
    let prepared = match tauri::async_runtime::spawn_blocking(move || wins.prepare_print(&origin, request)).await {
        Ok(Ok(prepared)) => prepared,
        Ok(Err(why)) => return Ok(PrintStart::Refused(why)),
        Err(e) => return failed(e.to_string()),
    };
    let ticket = prepared.ticket;
    if prepared.target == PrintTarget::Pdf && cfg!(target_os = "linux") {
        let (tx, rx) = std::sync::mpsc::channel();
        let (own, name) = (window.clone(), sanitize_pdf_name(&prepared.title));
        let _ = app.run_on_main_thread(move || {
            crate::choose_save(&own, &name, &prepared.save_label, &prepared.cancel_label, move |_, path| {
                let _ = tx.send(path);
            });
        });
        let Ok(Some(chosen)) = tauri::async_runtime::spawn_blocking(move || rx.recv().ok().flatten()).await else {
            windows.cancel_print(ticket);
            return Ok(PrintStart::Cancelled);
        };
        if let Err(why) = windows.set_print_destination(ticket, chosen) {
            windows.cancel_print(ticket);
            return Ok(PrintStart::Refused(why));
        }
    }
    let url = WebviewUrl::App(format!("index.html?print={ticket}").into());
    let builder = WebviewWindowBuilder::new(&app, format!("{PREFIX}{ticket}"), url)
        .title(&prepared.title)
        .inner_size(794.0, 1123.0)
        .visible(false)
        .focused(false)
        .skip_taskbar(true);
    let print_win = match builder.build() {
        Ok(win) => win,
        Err(e) => {
            windows.cancel_print(ticket);
            return failed(e.to_string());
        }
    };
    #[cfg(target_os = "linux")]
    {
        let own = print_win.clone();
        let _ = print_win.with_webview(move |view| {
            use gtk::prelude::WidgetExt;
            use webkit2gtk::{SettingsExt, WebViewExt};
            if let Ok(shell) = own.gtk_window() {
                shell.realize();
            }
            let view = view.inner();
            view.show();
            if let Some(settings) = WebViewExt::settings(&view) {
                settings.set_print_backgrounds(true);
            }
            view.connect_web_process_terminated(move |_, _| ends(&app, ticket, PrintOutcome::Failed(String::new())));
        });
    }
    #[cfg(not(target_os = "linux"))]
    let _ = print_win;
    Ok(PrintStart::Started { ticket })
}

#[tauri::command]
pub(crate) fn print_data(app: AppHandle, ticket: u32) -> Option<PrintPayload> {
    of(&app, ticket)?.print_payload(ticket)
}

#[tauri::command]
pub(crate) fn print_failed(app: AppHandle, ticket: u32, why: String) {
    ends(&app, ticket, PrintOutcome::Failed(why));
}

#[tauri::command]
pub(crate) fn print_ready(app: AppHandle, ticket: u32) {
    let win = app.get_webview(&format!("{PREFIX}{ticket}"));
    let (Some((origin, margins, between)), Some(win)) =
        (of(&app, ticket).and_then(|windows| windows.print_job(ticket)), win)
    else {
        return ends(&app, ticket, PrintOutcome::Failed(String::new()));
    };
    if let Err(e) = prints(&app, &win, ticket, origin, margins, between) {
        ends(&app, ticket, PrintOutcome::Failed(e.to_string()));
    }
}

/// `between`: into this file, and no window asks; else the system's window asks for the printer.
#[cfg(target_os = "linux")]
fn prints(
    app: &AppHandle,
    win: &Webview,
    ticket: u32,
    origin: String,
    margins: PrintMargins,
    between: Option<PathBuf>,
) -> tauri::Result<()> {
    use gtk::{PageSetup, PrintSettings, Unit, glib};
    use std::cell::RefCell;
    use std::rc::Rc;
    use webkit2gtk::{PrintOperation, PrintOperationExt, PrintOperationResponse};
    let app = app.clone();
    win.with_webview(move |view| {
        let op = PrintOperation::new(&view.inner());
        let setup = PageSetup::new();
        let mm = margins.mm();
        setup.set_top_margin(mm, Unit::Mm);
        setup.set_bottom_margin(mm, Unit::Mm);
        setup.set_left_margin(mm, Unit::Mm);
        setup.set_right_margin(mm, Unit::Mm);
        op.set_page_setup(&setup);
        let lives = Rc::new(RefCell::new(Some(op.clone()))); // until it says that it is over
        let (own, held) = (app.clone(), lives.clone());
        op.connect_failed(move |_, why| {
            held.take();
            ends(&own, ticket, PrintOutcome::Failed(why.to_string()));
        });
        let (own, held, is_file) = (app.clone(), lives.clone(), between.is_some());
        op.connect_finished(move |_| {
            held.take();
            if !is_file {
                return ends(&own, ticket, PrintOutcome::Printed);
            }
            let own = own.clone();
            tauri::async_runtime::spawn_blocking(move || {
                let between = of(&own, ticket).and_then(|windows| windows.commit_pdf(ticket));
                let on = own.clone();
                let _ = own.run_on_main_thread(move || clears(&on, ticket, between));
            });
        });
        if let Some(uri) = between.and_then(|path| glib::filename_to_uri(path, None).ok()) {
            let settings = PrintSettings::new();
            settings.set_printer(glib::dgettext(Some("gtk30"), "Print to File").as_str());
            settings.set("output-file-format", Some("pdf"));
            settings.set("output-uri", Some(uri.as_str()));
            op.set_print_settings(&settings);
            return op.print();
        }
        let over = app.get_window(&origin).and_then(|w| w.gtk_window().ok());
        if op.run_dialog(over.as_ref()) == PrintOperationResponse::Cancel {
            lives.take();
            ends(&app, ticket, PrintOutcome::Cancelled);
        }
    })
}

#[cfg(not(target_os = "linux"))]
fn prints(
    app: &AppHandle,
    win: &Webview,
    ticket: u32,
    _: String,
    _: PrintMargins,
    _: Option<PathBuf>,
) -> tauri::Result<()> {
    win.print()?;
    ends(app, ticket, PrintOutcome::Printed);
    Ok(())
}
