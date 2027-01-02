//! The key that opens the box for captures from any program (chapter 15). On Linux the desktop gives it, if it has the portal
//! `org.freedesktop.portal.GlobalShortcuts`; elsewhere and else the settings say which command to bind to a key.
#[cfg(target_os = "linux")]
use crate::graphs::goes_on;
use crate::graphs::graphs;
use doors::CaptureKey;
#[cfg(target_os = "linux")]
use doors::Wants;
use tauri::AppHandle;

#[cfg(not(target_os = "linux"))]
pub(crate) fn holds(app: &AppHandle) {
    let graphs = graphs(app);
    let is_wanted = graphs.capture_key().is_some();
    graphs.capture_key_is(if is_wanted { CaptureKey::Not(None) } else { CaptureKey::None });
}

/// The one that is set, from now on. The desktop may ask the user first.
#[cfg(target_os = "linux")]
pub(crate) fn holds(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let _one_at_a_time = linux::ASKING.lock();
        linux::ends_the_last();
        let graphs = graphs(&app);
        let Some((key, says)) = graphs.capture_key() else { return graphs.capture_key_is(CaptureKey::None) };
        let own = app.clone();
        let pressed = move || {
            let app = own.clone();
            std::thread::spawn(move || {
                if let Err(why) = goes_on(&app, Wants::Box) {
                    eprintln!("tine: no box for captures: {why}");
                }
            });
        };
        graphs.capture_key_is(linux::asks_for(&key, &says, pressed).unwrap_or_else(CaptureKey::Not));
    });
}

#[cfg(target_os = "linux")]
mod linux {
    use doors::CaptureKey;
    use gtk::gio::{self, BusType, Cancellable, DBusCallFlags, DBusConnection, DBusSignalFlags, SignalSubscription};
    use gtk::glib::{Variant, VariantDict, variant::ObjectPath};
    use gtk::prelude::ToVariant;
    use std::collections::HashMap;
    use std::sync::{Mutex, PoisonError, mpsc};
    use std::time::Duration;

    const DESKTOP: &str = "org.freedesktop.portal.Desktop";
    const PATH: &str = "/org/freedesktop/portal/desktop";
    const SHORTCUTS: &str = "org.freedesktop.portal.GlobalShortcuts";
    /// So long the user may think it over.
    const PATIENCE: Duration = Duration::from_secs(600);

    pub(super) static ASKING: Mutex<()> = Mutex::new(());
    /// The path of the session in which the key holds.
    static HELD: Mutex<Option<(DBusConnection, String, SignalSubscription)>> = Mutex::new(None);

    /// Why not, if the desktop says so.
    type Asked<T> = Result<T, Option<String>>;

    pub(super) fn ends_the_last() {
        let last = HELD.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some((bus, session, _)) = last {
            let _ = call(&bus, &session, "org.freedesktop.portal.Session", "Close", None);
        }
    }

    pub(super) fn asks_for(key: &str, says: &str, pressed: impl Fn() + Send + Sync + 'static) -> Asked<CaptureKey> {
        let bus = gio::bus_get_sync(BusType::Session, Cancellable::NONE).map_err(|_| None)?;
        let token = || format!("tine{}_{}", std::process::id(), gtk::glib::monotonic_time());
        let texts = |all: &[(&'static str, &str)]| -> HashMap<&str, Variant> {
            all.iter().map(|(name, text)| (*name, text.to_variant())).collect()
        };
        let own = token();
        let options = texts(&[("handle_token", &own), ("session_handle_token", &own)]);
        let begun = request(&bus, "CreateSession", &own, &(options,).to_variant())?;
        let session =
            begun.lookup_value("session_handle", None).and_then(|v| v.str().map(str::to_owned)).ok_or(None)?;
        let path = ObjectPath::try_from(session.as_str()).map_err(|_| None)?;
        let own = token();
        let wanted = vec![("capture", texts(&[("description", says), ("preferred_trigger", &as_the_desktop(key))]))];
        let options = texts(&[("handle_token", &own)]);
        request(&bus, "BindShortcuts", &own, &(path, wanted, "", options).to_variant())?;
        let of = session.clone();
        let heard = bus.subscribe_to_signal(
            Some(DESKTOP),
            Some(SHORTCUTS),
            Some("Activated"),
            Some(PATH),
            None,
            DBusSignalFlags::NONE,
            move |signal| {
                if signal.parameters.child_value(0).str() == Some(of.as_str()) {
                    pressed();
                }
            },
        );
        *HELD.lock().unwrap_or_else(PoisonError::into_inner) = Some((bus, session, heard));
        Ok(CaptureKey::Holds)
    }

    /// `Ctrl+Shift+N` is `CTRL+SHIFT+n` there (XDG shortcuts specification).
    fn as_the_desktop(key: &str) -> String {
        let mut parts: Vec<&str> = key.split('+').map(str::trim).collect();
        let last = parts.pop().unwrap_or_default();
        let last = if last.chars().count() == 1 { last.to_lowercase() } else { last.to_owned() };
        let held = parts.iter().map(|part| match part.to_uppercase().as_str() {
            "SUPER" | "META" | "WIN" => "LOGO+".to_owned(),
            other => format!("{other}+"),
        });
        held.chain([last]).collect()
    }

    fn call(bus: &DBusConnection, path: &str, of: &str, method: &str, with: Option<&Variant>) -> Asked<()> {
        let done =
            bus.call_sync(Some(DESKTOP), path, of, method, with, None, DBusCallFlags::NONE, 2000, Cancellable::NONE);
        done.map(drop).map_err(|e| {
            let is_not_there =
                ["UnknownInterface", "UnknownMethod", "ServiceUnknown", "NameHasNoOwner", "NotSupported"];
            let why = e.to_string();
            (!is_not_there.iter().any(|name| why.contains(name))).then_some(why)
        })
    }

    /// The portal answers by a signal, at a path that can be known before.
    fn request(bus: &DBusConnection, method: &str, token: &str, with: &Variant) -> Asked<VariantDict> {
        let own = bus.unique_name().ok_or(None)?;
        let own = own.as_str().trim_start_matches(':').replace('.', "_");
        let (tell, hear) = mpsc::channel();
        let _heard = bus.subscribe_to_signal(
            Some(DESKTOP),
            Some("org.freedesktop.portal.Request"),
            Some("Response"),
            Some(&format!("{PATH}/request/{own}/{token}")),
            None,
            DBusSignalFlags::NONE,
            move |signal| {
                let is_agreed = signal.parameters.child_value(0).get::<u32>() == Some(0);
                let _ = tell.send(is_agreed.then(|| VariantDict::new(Some(&signal.parameters.child_value(1)))));
            },
        );
        call(bus, PATH, SHORTCUTS, method, Some(with))?;
        hear.recv_timeout(PATIENCE).ok().flatten().ok_or(None)
    }

    #[test]
    fn a_key_is_called_as_the_desktop_calls_it() {
        for (ours, there) in [("Ctrl+Shift+N", "CTRL+SHIFT+n"), ("Super+Space", "LOGO+Space"), ("F9", "F9")] {
            assert_eq!(as_the_desktop(ours), there);
        }
    }
}
