//! tine-core: parsing, serialization, DTOs and pure evaluators for a
//! Logseq-compatible outliner. Pure Rust, no file I/O (og batch 1: graph files
//! belong to `tine-store`), no GUI dependencies — fully unit
//! testable without the Tauri shell.

pub mod asset_refs;
pub mod block_id;
pub mod cm_check;
#[cfg(test)]
mod config_tests;
pub mod corpus;
pub mod doc;
pub mod export_definition;
pub use tine_outline::outline as outline_kernel;
pub mod html_sanitize;
pub mod link_scheme;
pub mod local_target;
pub mod model;
pub mod org;
mod outline;
pub mod page_properties;
pub mod projection;
pub use lsdoc::markdown_property_line;
#[cfg(test)]
#[path = "../../tine-text/src/reference_evidence/key_ref_tests.rs"]
mod key_ref_tests;
pub mod query;
pub mod query_plan;
#[cfg(test)]
mod reference_evidence_doc_tests;
#[cfg(test)]
#[path = "reference_evidence/name_slot_tests.rs"]
mod reference_evidence_name_slot_tests;
pub mod reference_occurrences;
pub mod refs;
pub mod render_facets;
pub mod search_query;
pub mod template;
pub mod vcs_markers;

/// Re-export the lsdoc parser so the Tauri shell can name its AST types
/// (`tine_core::lsdoc::ast::Block`) without depending on lsdoc directly.
pub use lsdoc;

pub use block_id::BlockId;
pub use corpus::{Corpus, CorpusPage};
pub use doc::{DocBlock, Document};
pub use model::{BlockDto, BlockPreview, GraphMeta, PageDto, RefGroup};

pub mod ordinal;
