//! Extend Tauri's default macOS menu with a plain-text paste in Edit (both entry
//! methods use the frontend's shared plain-text paste action, never WebKit's
//! rich paste) and a Close Window item that also reaches Quick Capture.

// Desktop unit builds also type-check the wiring on Linux/Windows, without
// needing a display or pretending to execute AppKit.
#[cfg(any(target_os = "macos", all(test, desktop)))]
mod macos {
    use tauri::{menu::MenuItem, Emitter, EventTarget, Manager};

    const ITEM: &str = "tine-paste-plain";
    const CLOSE_ITEM: &str = "tine-close-window";

    #[derive(Debug, PartialEq)]
    enum Close {
        /// Quick Capture is borderless, where AppKit ignores `performClose:`;
        /// only `close()` reaches its close-request handlers.
        QuickCapture,
        /// `performClose:` to the first responder, as the predefined item does.
        FirstResponder,
    }

    /// What the Close Window item does while the Tine window `focused` is in
    /// front; `None` for any other menu event.
    fn close_action(id: &str, focused: Option<&str>) -> Option<Close> {
        (id == CLOSE_ITEM).then(|| match focused {
            Some("capture") => Close::QuickCapture,
            _ => Close::FirstResponder,
        })
    }

    fn paste_target(
        event: &tauri::menu::MenuEvent,
        focused: impl FnOnce() -> Option<String>,
    ) -> Option<EventTarget> {
        if event.id().as_ref() != ITEM {
            return None;
        }
        focused().map(EventTarget::webview_window)
    }

    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub(crate) fn install(app: &tauri::App) -> tauri::Result<()> {
        let Some(menu) = app.menu() else {
            return Ok(());
        };
        // Tauri 2.12's default menu names this submenu "Edit" (it has no id).
        // Keep the rest of that native menu, including standard responder actions.
        for item in menu.items()? {
            if let Some(edit) = item.as_submenu() {
                if edit.text()? != "Edit" {
                    continue;
                }
                let locale = crate::i18n_shell::resolved_locale(
                    crate::settings::read_settings_value(app.handle()).as_ref(),
                );
                let paste = MenuItem::with_id(
                    app,
                    ITEM,
                    crate::i18n_shell::shell_text(&locale, "shell-edit-paste-match-style"),
                    true,
                    Some("Cmd+Shift+V"),
                )?;
                edit.insert(&paste, 6)?; // immediately after ordinary Paste
                break;
            }
        }
        // The predefined Close Window item (File and Window menus) can only send
        // `performClose:`, so an ordinary item takes its place.
        for item in menu.items()? {
            let Some(submenu) = item.as_submenu() else {
                continue;
            };
            for (position, item) in submenu.items()?.iter().enumerate() {
                let Some(predefined) = item.as_predefined_menuitem() else {
                    continue;
                };
                let text = predefined.text()?;
                if text != "Close Window" {
                    continue;
                }
                let close = MenuItem::with_id(app, CLOSE_ITEM, text, true, Some("Cmd+W"))?;
                submenu.remove_at(position)?;
                submenu.insert(&close, position)?;
            }
        }
        app.on_menu_event(|app, event| {
            let focused = app
                .webview_windows()
                .into_values()
                .find(|window| window.is_focused().unwrap_or(false))
                .map(|window| window.label().to_string());
            match close_action(event.id().as_ref(), focused.as_deref()) {
                Some(Close::QuickCapture) => {
                    if let Some(window) = app.get_webview_window("capture") {
                        if let Err(error) = window.close() {
                            crate::debug::diag_private("close-menu", error.to_string());
                        }
                    }
                }
                Some(Close::FirstResponder) => {
                    #[cfg(target_os = "macos")]
                    perform_close();
                }
                None => {}
            }
            if let Some(target) = paste_target(&event, || focused) {
                if let Err(error) =
                    app.emit_to(target, crate::event_surface::EDITOR_PASTE_PLAIN, ())
                {
                    crate::debug::diag_private("paste-menu", error.to_string());
                }
            }
        });
        Ok(())
    }

    #[cfg(target_os = "macos")]
    fn perform_close() {
        use objc2::{sel, MainThreadMarker};
        use objc2_app_kit::NSApplication;
        // Menu events arrive on the main thread.
        if let Some(main_thread) = MainThreadMarker::new() {
            let app = NSApplication::sharedApplication(main_thread);
            // SAFETY: `performClose:` accepts any sender, none included.
            unsafe { app.sendAction_to_from(sel!(performClose:), None, None) };
        }
    }

    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub(crate) fn relabel(app: &tauri::AppHandle, locale: &str) {
        let app_handle = app.clone();
        let label = crate::i18n_shell::shell_text(locale, "shell-edit-paste-match-style");
        let _ = app.run_on_main_thread(move || {
            if let Some(menu) = app_handle.menu() {
                for item in menu.items().unwrap_or_default() {
                    if let Some(edit) = item.as_submenu() {
                        if let Some(item) = edit.get(ITEM) {
                            if let Some(item) = item.as_menuitem() {
                                let _ = item.set_text(label);
                            }
                        }
                    }
                }
            }
        });
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use tauri::menu::MenuEvent;

        #[test]
        fn menu_paste_targets_one_focused_graph_and_never_broadcasts() {
            let event = MenuEvent { id: ITEM.into() };
            assert_eq!(
                paste_target(&event, || Some("graph-b".into())),
                Some(EventTarget::webview_window("graph-b")),
            );
            assert_eq!(paste_target(&event, || None), None);
            let other = MenuEvent {
                id: "other-menu-item".into(),
            };
            assert_eq!(
                paste_target(&other, || panic!("unrelated menu event")),
                None
            );
        }

        #[test]
        fn menu_close_asks_quick_capture_to_close_and_leaves_the_rest_to_appkit() {
            assert_eq!(
                close_action(CLOSE_ITEM, Some("capture")),
                Some(Close::QuickCapture)
            );
            // A graph window, and the About panel (no Tine window focused).
            for focused in [Some("main"), Some("graph-1"), None] {
                assert_eq!(
                    close_action(CLOSE_ITEM, focused),
                    Some(Close::FirstResponder),
                    "{focused:?}"
                );
            }
            assert_eq!(close_action(ITEM, Some("capture")), None);
        }
    }
}

#[cfg(target_os = "macos")]
pub(crate) use macos::{install, relabel};
