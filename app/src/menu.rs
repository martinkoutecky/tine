//! The menu bar of a Mac. What the system does by itself is its own entry; all else is a command of the window, by its name. A key
//! is heard by the page first and comes here only if that did nothing with it (WebKit's `performKeyEquivalent:`).
use tauri::menu::{AboutMetadata, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem as Own, Submenu};
use tauri::{AppHandle, Manager, Wry};

const QUIT: &str = "window/quit";

pub(crate) fn bar(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let about = AboutMetadata { version: Some(app.package_info().version.to_string()), ..Default::default() };
    let line = &Own::separator(app)?;
    // with no key: which one it has is the page's to say, as he may have set another
    let does = |command: &str, says: &str| MenuItem::with_id(app, command, says, true, None::<&str>);
    let menu = |name: &str, entries: &[&dyn IsMenuItem<Wry>]| Submenu::with_items(app, name, true, entries);
    let ours = menu(
        "Tine Next",
        &[
            &Own::about(app, Some("About Tine Next"), Some(about))?,
            line,
            &does("ui/toggle-settings", "Settings…")?,
            line,
            &Own::services(app, None)?,
            line,
            &Own::hide(app, Some("Hide Tine Next"))?,
            &Own::hide_others(app, None)?,
            &Own::show_all(app, None)?,
            line,
            &MenuItem::with_id(app, QUIT, "Quit Tine Next", true, Some("Cmd+Q"))?,
        ],
    )?;
    let file = menu(
        "File",
        &[
            &does("window/new", "New Window")?,
            &does("tab/new", "New Tab")?,
            &does("graph/switch", "Open Graph…")?,
            line,
            &does("tab/close", "Close Tab")?,
            &MenuItem::with_id(app, CLOSE, "Close Window", true, Some("Cmd+Shift+W"))?,
        ],
    )?;
    let edit = menu(
        "Edit",
        &[
            &does("editor/undo", "Undo")?,
            &does("editor/redo", "Redo")?,
            line,
            &Own::cut(app, None)?,
            &Own::copy(app, None)?,
            &Own::paste(app, None)?,
            &Own::select_all(app, None)?,
            line,
            &does("go/electron-find-in-page", "Find…")?,
            &does("go/search", "Search the Graph…")?,
        ],
    )?;
    let view = menu(
        "View",
        &[
            &does("ui/zoom-in", "Larger")?,
            &does("ui/zoom-out", "Smaller")?,
            &does("ui/zoom-reset", "Normal Size")?,
            line,
            &Own::fullscreen(app, None)?,
        ],
    )?;
    let window = Submenu::with_id_and_items(
        app,
        tauri::menu::WINDOW_SUBMENU_ID,
        "Window",
        true,
        &[
            &Own::minimize(app, None)?,
            &Own::maximize(app, Some("Zoom"))?,
            line,
            &does("tab/next", "Next Tab")?,
            &does("tab/previous", "Previous Tab")?,
            line,
            &Own::bring_all_to_front(app, None)?,
        ],
    )?;
    let help = Submenu::with_id_and_items(
        app,
        tauri::menu::HELP_SUBMENU_ID,
        "Help",
        true,
        &[&does("help/guide", "Tine Guide")?, &does("help/keys", "Keyboard Shortcuts")?],
    )?;
    Menu::with_items(app, &[&ours, &file, &edit, &view, &window, &help])
}

/// Our own: the window asks for its last words as by its red button.
const CLOSE: &str = "close-window";

/// A question that is open, or the choice of a graph, has no commands; there only closing and quitting mean something.
pub(crate) fn chosen(app: &AppHandle, event: &MenuEvent) {
    let command = event.id().as_ref();
    if command == QUIT {
        return crate::quit(app);
    }
    let Some(window) = app.windows().into_values().find(|window| window.is_focused().unwrap_or(false)) else { return };
    let is_ours = crate::graphs::graphs(app).of(window.label()).is_some();
    if command == CLOSE || (command == "tab/close" && !is_ours) {
        let _ = window.close();
    } else if is_ours && let Some(page) = app.get_webview(window.label()) {
        let _ = page.eval(format!("document.dispatchEvent(new CustomEvent('menu', {{ detail: '{command}' }}))"));
    }
}
