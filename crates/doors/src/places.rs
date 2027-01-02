//! Where things lie on this device.
use std::env::var_os;
use std::path::PathBuf;

/// The name of the app for the system (app/tauri.conf.json). Every folder of ours outside a graph has it in its name, so
/// that the installed Tine and this one share nothing (Q27).
pub(crate) const OURS: &str = "net.tine.next";
/// The program's file (app/Cargo.toml), as one calls it.
pub(crate) const PROGRAM: &str = "tine-next";
pub(crate) use authority::VERSION;

/// Tine's own folder of this account, with a drawer for each graph (01).
pub(crate) fn drawers() -> Option<PathBuf> {
    let folder = |name: &str| var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let shared = if cfg!(windows) {
        folder("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        folder("HOME").map(|home| home.join("Library/Application Support"))
    } else {
        folder("XDG_DATA_HOME").or_else(|| folder("HOME").map(|home| home.join(".local/share")))
    };
    shared.map(|folder| folder.join(OURS))
}
