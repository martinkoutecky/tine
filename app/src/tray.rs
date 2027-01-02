//! The icon in the system tray or the menu bar (chapter 19). Who doesn't want one has no thread and no connection for it.
//!
//! What is hidden is asked of the windows themselves, and whether one may be hidden now says its page, who alone knows what waits
//! in it (`ui/src/shell/main.tsx`). No window stays hidden without an icon: all that is hidden or shown again goes through the
//! main thread, where the state of the icon is asked last.
use crate::graphs::{goes_on, graphs};
use doors::{Tray, Wants};
use std::sync::{Mutex, MutexGuard, PoisonError};
use tauri::{AppHandle, Manager, WebviewWindow, Window};

/// In the order of the words of `Graphs::tray`. Not on the main thread.
const ACTS: [fn(&AppHandle); 4] = [shows, hides_all, captures, crate::quit];

fn windows(app: &AppHandle) -> Vec<Window> {
    let names = graphs(app).all().into_iter().flat_map(|held| held.windows.names());
    names.filter_map(|name| app.get_window(&name)).collect()
}
pub(crate) fn is_hidden(window: &Window) -> bool {
    !window.is_visible().unwrap_or(true)
}

fn shows(app: &AppHandle) {
    goes(app, Wants::Window(None));
}
fn captures(app: &AppHandle) {
    goes(app, Wants::Box);
}
fn goes(app: &AppHandle, wants: Wants) {
    if let Err(why) = goes_on(app, wants) {
        eprintln!("tine: not from the tray: {why}");
    }
}
fn hides_all(app: &AppHandle) {
    *was_in() = front(app);
    for held in graphs(app).all() {
        held.windows.names().iter().for_each(|name| held.windows.asks_to_hide(name));
    }
}
/// A press on the icon itself.
fn turns(app: &AppHandle) {
    let is_there = |window: Window| !is_hidden(&window) && !window.is_minimized().unwrap_or(false);
    let all_there = windows(app).into_iter().map(is_there).reduce(|all, one| all && one);
    if all_there == Some(true) { hides_all(app) } else { shows(app) }
}

/// Not on the main thread.
pub(crate) fn any_is_hidden(app: &AppHandle) -> bool {
    windows(app).iter().any(is_hidden)
}
/// This one last: most desktops give the keyboard to the window that has come last, and Wayland lets no program correct that.
/// Not on the main thread of Linux.
pub(crate) fn shows_all(app: &AppHandle, front: Option<&str>) {
    let hidden = windows(app).into_iter().filter(is_hidden);
    let (last, others): (Vec<_>, Vec<_>) = hidden.partition(|window| Some(window.label()) == front);
    others.iter().for_each(unhides);
    #[cfg(target_os = "linux")]
    if !last.is_empty() {
        are_seen(&others);
    }
    last.iter().for_each(unhides);
}
/// On Wayland a window has come when its first picture is there. Waits for that, but not for one that the desktop keeps covered.
#[cfg(target_os = "linux")]
fn are_seen(windows: &[Window]) {
    use gtk::{glib::ControlFlow, prelude::WidgetExtManual};
    let (waits, all_seen) = std::sync::mpsc::channel::<()>();
    for window in windows {
        let (own, waits, has_drawn) = (window.clone(), waits.clone(), std::cell::Cell::new(false));
        let _ = window.run_on_main_thread(move || {
            let Ok(own) = own.gtk_window() else { return };
            own.add_tick_callback(move |_, _| {
                let _until_it_goes = &waits;
                // the second picture is asked for when the first is there
                if has_drawn.replace(true) { ControlFlow::Break } else { ControlFlow::Continue }
            });
        });
    }
    drop(waits);
    let _ = all_seen.recv_timeout(std::time::Duration::from_millis(500));
}
fn needs_no_icon(app: &AppHandle) {
    shows_all(app, front(app).as_deref());
}
fn front(app: &AppHandle) -> Option<String> {
    graphs(app).front().and_then(|windows| windows.front_name())
}
/// The one in front when all were to be hidden: until the last has gone, the desktop gives the keyboard to one after the other.
fn was_in() -> MutexGuard<'static, Option<String>> {
    static WAS_IN: Mutex<Option<String>> = Mutex::new(None);
    WAS_IN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Its page has said that it may be.
pub(crate) fn hides(window: &Window) {
    let own = window.clone();
    let _ = window.run_on_main_thread(move || {
        if !graphs(&own).has_tray() {
            return;
        }
        #[cfg(target_os = "linux")]
        if let Ok(own) = own.gtk_window() {
            use gtk::prelude::{GtkWindowExt, WidgetExt};
            own.hide();
            own.deiconify(); // else it comes back minimised
        }
        #[cfg(not(target_os = "linux"))]
        let _ = own.hide();
        let app = own.app_handle();
        if windows(app).iter().all(is_hidden)
            && let Some(front) = was_in().take()
        {
            graphs(app).focused(&front);
        }
    });
}

/// On Linux by GTK itself: the one of `Window` waits for its turn, and a window that is still hidden then can't be brought forward; and
/// it would show what is hidden within the window, a reader of PDFs in a tab behind.
pub(crate) fn unhides(window: &Window) {
    #[cfg(target_os = "linux")]
    {
        let own = window.clone();
        let _ = window.run_on_main_thread(move || {
            use gtk::prelude::WidgetExt;
            match own.gtk_window() {
                Ok(own) if own.is_visible() => {}
                Ok(own) if own.is_realized() => own.show(),
                Ok(own) => own.show_all(),
                Err(_) => {}
            }
        });
    }
    #[cfg(not(target_os = "linux"))]
    if is_hidden(window) {
        let _ = window.show().and_then(|()| window.unminimize());
    }
}

/// Whether it is minimised Linux tells only here, and Wayland nowhere.
#[cfg(target_os = "linux")]
pub(crate) fn watches(window: &WebviewWindow) -> tauri::Result<()> {
    use gtk::gdk::WindowState;
    use gtk::prelude::WidgetExt;
    let own = window.clone();
    window.run_on_main_thread(move || {
        let Ok(gtk) = own.gtk_window() else { return };
        gtk.connect_window_state_event(move |_, event| {
            if (event.changed_mask() & event.new_window_state()).contains(WindowState::ICONIFIED) {
                graphs(&own).minimized(own.label());
            }
            gtk::glib::Propagation::Proceed
        });
    })
}
#[cfg(not(target_os = "linux"))]
pub(crate) fn watches(_: &WebviewWindow) -> tauri::Result<()> {
    Ok(())
}

pub(crate) use icon::{goes_away, holds};

#[cfg(target_os = "linux")]
mod icon {
    use super::{ACTS, AppHandle, Tray, graphs, needs_no_icon, turns};
    use gtk::glib::object::Cast;
    use ksni::menu::StandardItem;
    use ksni::{Error, Handle, MenuItem, TextDirection, TrayMethods};
    use std::sync::{Mutex, PoisonError};
    use tauri::async_runtime::block_on;

    static HELD: Mutex<Option<Handle<Icon>>> = Mutex::new(None);

    struct Icon {
        app: AppHandle,
        words: [String; 4],
        is_mirrored: bool,
        stands: Tray,
    }

    /// As the settings want it from now on. On the main thread.
    pub(crate) fn holds(app: &AppHandle) {
        let app = app.clone();
        let display = gtk::gdk::Display::default();
        let sees_minimized = display.is_none_or(|display| display.downcast::<gdkwayland::WaylandDisplay>().is_err());
        std::thread::spawn(move || {
            let mut held = HELD.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(last) = held.take() {
                block_on(last.shutdown());
            }
            let Some((words, is_mirrored)) = graphs(&app).tray() else { return is_now(&app, Tray::None) };
            let stands = Tray::Stands { sees_minimized };
            is_now(&app, stands); // until it is said that it doesn't
            let icon = Icon { app: app.clone(), words, is_mirrored, stands };
            match block_on(icon.assume_sni_available(true).spawn()) {
                Ok(icon) => *held = Some(icon),
                Err(why) => {
                    eprintln!("tine: no icon in the tray: {why}");
                    is_now(&app, Tray::Not);
                }
            }
        });
    }

    pub(crate) fn goes_away(_: &AppHandle) {
        if let Some(icon) = HELD.lock().unwrap_or_else(PoisonError::into_inner).take() {
            block_on(icon.shutdown());
        }
    }

    fn is_now(app: &AppHandle, now: Tray) {
        graphs(app).tray_is(now);
        if !graphs(app).has_tray() {
            needs_no_icon(app);
        }
    }

    impl Icon {
        /// `token`: with it a window may come forward on Wayland.
        fn does(&self, act: fn(&AppHandle), token: Option<String>) {
            let app = self.app.clone();
            std::thread::spawn(move || {
                if let Some(token) = token {
                    let _ = app.run_on_main_thread(move || crate::graphs::may_come_forward(&token));
                }
                act(&app);
            });
        }
    }

    impl ksni::Tray for Icon {
        fn id(&self) -> String {
            self.app.config().identifier.clone()
        }
        fn title(&self) -> String {
            self.app.package_info().name.clone()
        }
        fn icon_pixmap(&self) -> Vec<ksni::Icon> {
            let icon = self.app.default_window_icon().map(|icon| ksni::Icon {
                width: icon.width().cast_signed(),
                height: icon.height().cast_signed(),
                data: icon.rgba().chunks_exact(4).flat_map(|p| [p[3], p[0], p[1], p[2]]).collect(),
            });
            Vec::from_iter(icon)
        }
        fn text_direction(&self) -> TextDirection {
            if self.is_mirrored { TextDirection::RightToLeft } else { TextDirection::LeftToRight }
        }
        fn activate(&mut self, _: i32, _: i32, token: Option<String>) {
            self.does(turns, token);
        }
        fn menu(&self) -> Vec<MenuItem<Self>> {
            let items = self.words.iter().zip(ACTS).map(|(label, act)| {
                let activate = Box::new(move |icon: &mut Self, token| icon.does(act, token));
                StandardItem { label: label.clone(), activate, ..StandardItem::default() }.into()
            });
            items.collect()
        }
        fn tray_available(&self) {
            is_now(&self.app, self.stands);
        }
        fn tray_unavailable(&self, _: Error) -> bool {
            is_now(&self.app, Tray::Not);
            true // it may come, or come again
        }
    }
}

/// Compiled for Windows and macOS, and never tried there.
#[cfg(not(target_os = "linux"))]
mod icon {
    use super::{ACTS, AppHandle, Tray, graphs, needs_no_icon, turns};
    use tauri::menu::{Menu, MenuItem};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

    const ID: &str = "tray";

    /// As the settings want it from now on. On the main thread.
    pub(crate) fn holds(app: &AppHandle) {
        let app = app.clone();
        std::thread::spawn(move || {
            let words = graphs(&app).tray();
            let own = app.clone();
            let _ = app.run_on_main_thread(move || {
                goes_away(&own);
                let now = match words.map(|(words, _)| stands(&own, &words)) {
                    None => Tray::None,
                    Some(Ok(())) => Tray::Stands { sees_minimized: true },
                    Some(Err(why)) => {
                        eprintln!("tine: no icon in the tray: {why}");
                        Tray::Not
                    }
                };
                graphs(&own).tray_is(now);
                if !graphs(&own).has_tray() {
                    needs_no_icon(&own);
                }
            });
        });
    }

    pub(crate) fn goes_away(app: &AppHandle) {
        let _ = app.remove_tray_by_id(ID);
    }

    fn does(app: &AppHandle, act: fn(&AppHandle)) {
        let app = app.clone();
        std::thread::spawn(move || act(&app));
    }

    fn stands(app: &AppHandle, words: &[String]) -> tauri::Result<()> {
        let menu = Menu::new(app)?;
        for (at, word) in words.iter().enumerate() {
            menu.append(&MenuItem::with_id(app, format!("{ID}{at}"), word, true, None::<&str>)?)?;
        }
        let mut icon = TrayIconBuilder::with_id(ID)
            .menu(&menu)
            .tooltip(&app.package_info().name)
            .show_menu_on_left_click(cfg!(target_os = "macos"))
            .on_menu_event(|app, event| {
                let at = event.id().as_ref().strip_prefix(ID).and_then(|at| at.parse::<usize>().ok());
                at.and_then(|at| ACTS.get(at)).into_iter().for_each(|act| does(app, *act));
            })
            .on_tray_icon_event(|icon, event| {
                let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event
                else {
                    return;
                };
                if !cfg!(target_os = "macos") {
                    does(icon.app_handle(), turns);
                }
            });
        if let Some(own) = app.default_window_icon() {
            icon = icon.icon(own.clone());
        }
        icon.build(app).map(drop)
    }
}
