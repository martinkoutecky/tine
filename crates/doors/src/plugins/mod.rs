//! Plugins (design/23-plugins.md): `engine` and `running` say what runs, `door` what is done with what it says.
mod allowed;
mod door;
mod engine;
pub mod limits;
mod lines;
mod running;
#[cfg(test)]
mod tests;

pub(crate) use allowed::{Allowed, Reach};
pub use door::{Command, Failed, Shown};
pub(crate) use door::{Door, SwitchedOn, Tells};
pub use engine::{Engine, Runs, Said, Says, Why};
pub(crate) use running::{Begun, Heard, Plugins, TheEngine};

/// The processes that Tine has started, its web views' among them. `None`: not told on this system (macOS, Windows: not built).
#[must_use]
pub fn processes() -> Option<Vec<u32>> {
    #[cfg(target_os = "linux")]
    return Some(store::outside::children());
    #[cfg(not(target_os = "linux"))]
    None
}

/// How many bytes a process holds for itself alone. `None`: it has gone, or this system doesn't tell.
#[must_use]
pub fn memory_of(process: u32) -> Option<u64> {
    #[cfg(target_os = "linux")]
    return store::outside::own_memory(process);
    #[cfg(not(target_os = "linux"))]
    let _ = process;
    #[cfg(not(target_os = "linux"))]
    None
}
