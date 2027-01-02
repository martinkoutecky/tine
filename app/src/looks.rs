//! A window has the dress of this device from its first moment, before its page is there (chapter 17): never bright in the dark.
use doors::{Dress, Look, Theme};
use tauri::webview::Color;
use tauri::{AppHandle, Manager, WebviewWindowBuilder, Window, Wry};

type Builder<'a> = WebviewWindowBuilder<'a, Wry, AppHandle>;

/// The one place of the colours is the window's; here they are read only to know on what ground its first picture will stand.
const TINE: &str = include_str!("../../ui/src/shell/look.css");
const THEMES: &str = include_str!("../../ui/src/shell/themes.css");

pub(crate) fn worn<'a>(app: &AppHandle, builder: Builder<'a>, dress: &Dress) -> Builder<'a> {
    let builder = builder.initialization_script(script(dress));
    match ground(app, dress) {
        Some(ground) => builder.background_color(ground),
        None => builder,
    }
}

/// Runs in the page before anything of it is read.
pub(crate) fn script(dress: &Dress) -> String {
    format!("{}wears({});", include_str!("wears.js"), dress.written())
}

/// What the window and its readers show first where they grow: anew when the look changes, or the system's.
pub(crate) fn grounded(window: &Window, dress: &Dress) {
    let ground = ground(window.app_handle(), dress);
    let _ = window.set_background_color(ground); // the edge that no picture of the page covers yet
    for view in window.webviews().iter().filter(|view| !view.label().starts_with(crate::player::PREFIX)) {
        let _ = view.set_background_color(ground);
    }
}

/// What is seen until the page paints. `None`: how dark the system is can't be known here.
pub(crate) fn ground(app: &AppHandle, dress: &Dress) -> Option<Color> {
    let is_dark = match dress.look {
        Look::Light => false,
        Look::Dark => true,
        Look::AsTheSystem => system_is_dark(app)?,
    };
    let (light, dark) = grounds(&dress.colours)?;
    let made = dress.made.as_ref().and_then(|made| {
        let colours = if is_dark { &made.dark } else { &made.light };
        written_as(colours.get("--ls-primary-background-color")?)
    });
    Some(made.unwrap_or(if is_dark { dark } else { light }))
}

/// Of one made by others those of Tine, which it may have left as they are.
fn grounds(colours: &Theme) -> Option<(Color, Color)> {
    let styles = match colours {
        Theme::Tine | Theme::Made(_) => TINE,
        other => THEMES.split_once(&format!("[data-colours=\"{other:?}\"] {{"))?.1,
    };
    let (light, dark) = styles.split_once("--back: light-dark(")?.1.split_once(')')?.0.split_once(", ")?;
    Some((colour(light)?, colour(dark)?))
}

/// Any plain colour, as a theme may have it. What can be seen through stands on the page's own ground, which isn't known here.
fn written_as(written: &str) -> Option<Color> {
    let Some((_, numbers)) = written.split_once('(') else { return colour(written) };
    let mut numbers =
        numbers.trim_end_matches(')').split([',', '/', ' ']).filter(|part| !part.is_empty()).map(|part| {
            let of = part.strip_suffix('%').map_or(1.0, |_| 2.55);
            Some((part.trim_end_matches('%').parse::<f64>().ok()? * of).round().clamp(0.0, 255.0))
        });
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // it is between 0 and 255
    let mut next = || numbers.next().flatten().map(|n| n as u8);
    Some(Color(next()?, next()?, next()?, 255))
}

/// `#1a1b1e` or `#fff`.
fn colour(written: &str) -> Option<Color> {
    let digits = written.strip_prefix('#')?;
    let value = u32::from_str_radix(digits, 16).ok()?;
    let [red, green, blue] = match digits.len() {
        3 => [value >> 8, value >> 4 & 15, value & 15].map(|one| one * 17),
        6 => [value >> 16, value >> 8 & 255, value & 255],
        _ => return None,
    };
    Some(Color(u8::try_from(red).ok()?, u8::try_from(green).ok()?, u8::try_from(blue).ok()?, 255))
}

/// As WebKitGTK decides it for the page.
#[cfg(target_os = "linux")]
fn system_is_dark(app: &AppHandle) -> Option<bool> {
    use gtk::prelude::GtkSettingsExt;
    let (tell, told) = std::sync::mpsc::channel();
    // GTK answers nobody else, and breaks down whoever asks it from another thread
    app.run_on_main_thread(move || {
        let is_dark = gtk::Settings::default().map(|settings| {
            let theme = settings.gtk_theme_name().unwrap_or_default().to_lowercase();
            settings.is_gtk_application_prefer_dark_theme() || theme.ends_with("-dark")
        });
        let _ = tell.send(is_dark);
    })
    .ok()?;
    told.recv().ok()?
}
#[cfg(not(target_os = "linux"))]
fn system_is_dark(_: &AppHandle) -> Option<bool> {
    dark_light::detect().ok().map(|mode| mode == dark_light::Mode::Dark)
}

/// The fonts of this device by their names, and whether each letter of one is as wide as every other.
#[cfg(target_os = "linux")]
#[tauri::command]
pub(crate) async fn fonts(app: AppHandle) -> Vec<(String, bool)> {
    let (tell, told) = std::sync::mpsc::channel();
    let asked = app.run_on_main_thread(move || drop(tell.send(installed())));
    tauri::async_runtime::spawn_blocking(move || asked.ok().and_then(|()| told.recv().ok()).unwrap_or_default())
        .await
        .unwrap_or_default()
}

#[cfg(target_os = "linux")]
fn installed() -> Vec<(String, bool)> {
    use gtk::pango::prelude::FontFamilyExt;
    let Some(context) = gtk::gdk::pango_context_get() else { return vec![] };
    let mut fonts: Vec<_> =
        context.list_families().iter().map(|one| (one.name().to_string(), one.is_monospace())).collect();
    fonts.sort_by_key(|(name, _)| name.to_lowercase());
    fonts
}
#[cfg(not(target_os = "linux"))]
#[tauri::command]
pub(crate) async fn fonts() -> Vec<(String, bool)> {
    tauri::async_runtime::spawn_blocking(installed).await.unwrap_or_default()
}
/// It opens every font there is: never on the main thread.
#[cfg(not(target_os = "linux"))]
fn installed() -> Vec<(String, bool)> {
    let mut all = fontdb::Database::new();
    all.load_system_fonts();
    // the first name is the English one, which a style sheet knows in every language; a Mac hides those with a point
    let named = all.faces().filter_map(|face| Some((face.families.first()?.0.clone(), face.monospaced)));
    let mut fonts: Vec<_> = named.filter(|(name, _)| !name.starts_with('.')).collect();
    fonts.sort_by_cached_key(|(name, _)| name.to_lowercase());
    fonts.dedup_by(|one, before| one.0 == before.0);
    fonts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(target_os = "linux"))]
    #[test]
    fn the_settings_have_fonts_to_offer() {
        let fonts = installed();
        assert!(fonts.iter().any(|(_, is_even)| *is_even) && fonts.iter().any(|(_, is_even)| !is_even), "{fonts:?}");
    }

    #[test]
    fn each_theme_has_its_two_grounds() {
        for colours in [Theme::Tine, Theme::Nord, Theme::Solarized, Theme::Gruvbox, Theme::Soft] {
            let found = grounds(&colours);
            assert!(found.is_some_and(|(light, dark)| light.0 > dark.0), "{colours:?}: {found:?}");
        }
        assert_eq!(written_as("rgba(12, 100%, 0, 0.5)"), Some(Color(12, 255, 0, 255)));
        assert_eq!(grounds(&Theme::Tine), Some((Color(255, 255, 255, 255), Color(0x1a, 0x1b, 0x1e, 255))));
    }
}
