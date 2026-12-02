//! Graph operations over the core. It holds the PDF sidecar format: what
//! `assets/<key>.edn` holds and which bytes a save writes ([`pdf`]), which key
//! a PDF's files use ([`pdf_key`]), and what its `hls__<key>` page holds after
//! a save.
//! It also holds the asset operations ([`assets`]), the `config.edn` edits
//! ([`config`]), the graph stylesheet's read, creation and save
//! ([`custom_css`]), graph verification ([`graph_verification`]) and
//! the PDF operation ([`pdf_graph`]: reads, area images, highlight saves),
//! the Guide's graph creation and copy ([`guide`]), the journal operations ([`journals`]: today's file,
//! the filename migration, reading and trashing one journal file) and the configured template found
//! from files ([`templates`]), and page rename planning and execution, merge,
//! deletion and file rescue ([`pages`]),
//! which need the store (feature `store`, on by default).
#[cfg(feature = "store")]
pub mod assets;
#[cfg(feature = "store")]
pub mod config;
#[cfg(feature = "store")]
pub mod custom_css;
#[cfg(feature = "store")]
pub mod graph_verification;
#[cfg(feature = "store")]
pub mod guide;
#[cfg(feature = "store")]
pub mod journals;
#[cfg(feature = "store")]
pub mod pages;
pub mod pdf;
#[cfg(feature = "store")]
pub mod pdf_graph;
pub mod pdf_key;
#[cfg(feature = "store")]
pub mod templates;
#[cfg(test)]
mod test_host;
#[cfg(test)]
#[path = "../../test-support/temp_dir.rs"]
mod test_support;
#[cfg(test)]
use test_host::test_host;
#[cfg(test)]
use tine_store as store_crate;
#[cfg(test)]
#[path = "../../tine-store/src/test_host_writer.rs"]
mod test_host_writer;
