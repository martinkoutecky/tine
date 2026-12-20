//! Shared graph command and event payloads for desktop, browser and owner verbs.
pub use tine_interface_macros::{command, commands};

pub const NATIVE_INTEGRATIONS_PLUGIN: &str = "native-integrations";

#[cfg(feature = "ts")]
mod command_types;
#[cfg(feature = "ts")]
pub use command_types::{render_ipc, CommandSig, EventSig, ExtraType};

pub mod config_problem;
pub mod graph_change_wire;
pub mod graph_read_wire;
pub mod inventory_wire;
pub mod journals;
pub mod page_read_wire;
pub mod query_error_wire;
pub mod query_wire;
