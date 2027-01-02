//! Tine can't begin on this system. Whoever started it with a press on its picture reads no terminal, so a box of the system says it.
use doors::Cannot;

/// The oldest that has all our pages ask for, as Safari 17.4 and so macOS 14.4 (app/Info.plist).
#[cfg(target_os = "linux")]
const OLDEST: [u32; 2] = [2, 44];

/// What draws our pages is not on this system, or too old. Asked before the first window, as making one fails with less to say.
pub(crate) fn engine() -> Option<Cannot> {
    if cfg!(target_os = "macos") {
        return None; // a part of the system, and app/Info.plist says which system is too old
    }
    let Ok(version) = tauri::webview_version() else { return Some(Cannot::NoEngine) };
    #[cfg(target_os = "linux")]
    {
        let has: Vec<u32> = version.split('.').map_while(|part| part.parse().ok()).collect();
        if !has.is_empty() && has.as_slice() < OLDEST.as_slice() {
            return Some(Cannot::OldEngine { has: version, needs: OLDEST.map(|part| part.to_string()).join(".") });
        }
    }
    drop(version); // on Windows it keeps itself new
    None
}

/// Comes back when he has closed the box.
pub(crate) fn says(why: &Cannot) {
    let [what, about] = why.says();
    eprintln!("tine: {what} {about}");
    #[cfg(target_os = "linux")]
    if gtk::init().is_ok() {
        use gtk::prelude::*;
        use gtk::{ButtonsType, DialogFlags, MessageDialog, MessageType, Window};
        let none = None::<&Window>;
        let told = MessageDialog::new(none, DialogFlags::empty(), MessageType::Error, ButtonsType::Close, &what);
        told.set_title("Tine Next");
        told.set_secondary_text(Some(&about));
        told.run();
    }
    #[cfg(not(target_os = "linux"))]
    {
        let told = rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("Tine Next");
        told.set_description(format!("{what}\n\n{about}")).show();
    }
}
