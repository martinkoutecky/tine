//! Graph operations over the core. It holds the PDF sidecar format: what
//! `assets/<key>.edn` holds and which bytes a save writes ([`pdf`]), which key
//! a PDF's files use ([`pdf_key`]), and what its `hls__<key>` page holds after
//! a save.
//! It also holds the asset operations ([`assets`]), the graph stylesheet's
//! creation ([`custom_css`]) and graph verification ([`graph_verification`]),
//! which need the store (feature `store`, on by default).
#[cfg(feature = "store")]
pub mod assets;
#[cfg(feature = "store")]
pub mod custom_css;
#[cfg(feature = "store")]
pub mod graph_verification;
pub mod pdf;
pub mod pdf_key;
#[cfg(test)]
#[path = "../../test-support/temp_dir.rs"]
mod test_support;
