//! Graph operations over the core. It holds the PDF sidecar format: what
//! `assets/<key>.edn` holds and which bytes a save writes ([`pdf`]), which key
//! a PDF's files use ([`pdf_key`]), and what its `hls__<key>` page holds after
//! a save.
pub mod pdf;
pub mod pdf_key;
