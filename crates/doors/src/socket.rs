//! Where the holder of a graph listens: a socket in a folder that only this account can enter (N2).
use std::io::{Error, ErrorKind, Result};
use std::path::{Path, PathBuf};

#[cfg(unix)]
pub(crate) use std::os::unix::net::{UnixListener as Listener, UnixStream as Stream};
/// Windows has them too, since 2018; the standard library doesn't yet.
#[cfg(windows)]
pub(crate) use uds_windows::{UnixListener as Listener, UnixStream as Stream};

pub(crate) struct Socket {
    pub listener: Listener,
    place: PathBuf,
}

impl Socket {
    /// Under a name nobody has had, and a short one: of a socket's whole path Linux and Windows take 107 bytes, Apple 103.
    pub(crate) fn new(drawers: &Path) -> Result<Self> {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        let name = format!("{:x}-{:x}", std::process::id(), now.as_nanos());
        let place = store::outside::socket_folder(crate::places::OURS, drawers)?.join(name);
        let listener = Listener::bind(&place).map_err(|e| match e.kind() {
            ErrorKind::InvalidInput => Error::new(e.kind(), crate::words::refused_socket_path()),
            kind => Error::new(kind, format!("{}: {e}", place.display())),
        })?;
        Ok(Socket { listener, place })
    }

    /// Where the app listens for its other starts on this screen; whoever comes first has it. `None`: it is had already.
    pub(crate) fn of_the_app(drawers: &Path) -> Option<Self> {
        let place = place_of_the_app(drawers).ok()?;
        if Stream::connect(&place).is_ok() {
            return None;
        }
        let _ = store::outside::remove_socket(&place); // of one that has died
        Some(Socket { listener: Listener::bind(&place).ok()?, place })
    }

    /// What is written into the drawer.
    pub(crate) fn address(&self) -> Result<&str> {
        self.place.to_str().ok_or(Error::new(ErrorKind::InvalidInput, "the socket's folder has no readable name"))
    }
}

impl Drop for Socket {
    fn drop(&mut self) {
        let _ = store::outside::remove_socket(&self.place);
    }
}

/// The app that runs on this screen.
pub(crate) fn app(drawers: &Path) -> Option<Stream> {
    Stream::connect(place_of_the_app(drawers).ok()?).ok()
}

/// A window can only be made where the app is: so the screen is in the name.
fn place_of_the_app(drawers: &Path) -> Result<PathBuf> {
    let screen =
        ["WAYLAND_DISPLAY", "DISPLAY"].iter().find_map(|name| std::env::var(name).ok().filter(|v| !v.is_empty()));
    let screen: String = screen.unwrap_or_default().chars().rev().take(20).filter(|c| c.is_alphanumeric()).collect();
    Ok(store::outside::socket_folder(crate::places::OURS, drawers)?.join(format!("app{screen}")))
}

/// `None`: nobody listens there any more.
pub(crate) fn connect(address: &str) -> Option<Stream> {
    Stream::connect(address).ok()
}
