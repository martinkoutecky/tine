//! Rendering, print, static/live/query publication, quick share, and shared render facts.

/// The `<meta>` name by which an exported page tells the window that it is a publication.
/// The window and the share viewer's page get it from here (`wasm_window_constants`).
pub const PUBLISHED_META_NAME: &str = "tine-published";
/// That meta's content in the share viewer's page, where a publication names its snapshot.
pub const QUICK_SHARE_SNAPSHOT: &str = "quick-share:2";

pub mod export_definition;
pub mod ordinal;
pub mod render_facets;
pub mod share_admission;

#[cfg(all(feature = "store", not(target_arch = "wasm32")))]
mod build_graph;
#[cfg(all(feature = "store", not(target_arch = "wasm32")))]
mod output_comments;
#[cfg(all(feature = "store", not(target_arch = "wasm32")))]
pub mod print;
#[cfg(all(feature = "store", not(target_arch = "wasm32")))]
mod publication_options;
#[cfg(all(feature = "store", not(target_arch = "wasm32")))]
mod publication_snapshot;
#[cfg(all(feature = "store", not(target_arch = "wasm32")))]
pub mod publish;
#[cfg(all(feature = "store", not(target_arch = "wasm32")))]
pub mod publish_query;
#[cfg(all(feature = "store", not(target_arch = "wasm32")))]
pub mod quick_share;
#[cfg(all(feature = "store", not(target_arch = "wasm32")))]
mod render;
#[cfg(all(feature = "store", not(target_arch = "wasm32")))]
pub use render::{SheetExport, SheetInput};
