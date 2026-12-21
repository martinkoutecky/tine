//! Which file a page name or a journal day opens: identity decoding
//! ([`identity`]), immutable claims and day index ([`claims`]), sealed targets,
//! rows, proposals, destinations, vacancy and cold listings ([`target`]), and
//! replicated window snapshots ([`NameSnapshot`], [`NameDelta`], [`NameIndex`]).
//!
//! Sealed constructors prevent downstream callers from fabricating rows,
//! days, targets, proposals, destinations, or passing a [`Proposal`] where a
//! file [`PageId`] is required:
//!
//! ```compile_fail,E0423
//! let _ = tine_names::Day(20260101);
//! ```
//!
//! ```compile_fail,E0451
//! fn fabricate_row(target: tine_names::Target, name: String) -> tine_names::Row {
//!     tine_names::Row {
//!         name,
//!         target,
//!         is_journal: false,
//!         day: None,
//!         link: None,
//!         namespace_parent: false,
//!         parent: None,
//!         namespace_day: false,
//!         _sealed: (),
//!     }
//! }
//! ```
//!
//! ```compile_fail,E0308
//! fn open_file(_: &tine_names::PageId) {}
//! fn reject_proposal_as_file(proposal: &tine_names::Proposal) {
//!     open_file(proposal);
//! }
//! ```
//!
//! ```compile_fail,E0451
//! fn fabricate_target() -> tine_names::Target {
//!     tine_names::Target {
//!         day: None,
//!         asks_journal: false,
//!         opened_title: None,
//!         opened_kind: None,
//!         opened_day: None,
//!         diagnostic: None,
//!     }
//! }
//! ```
//!
//! ```compile_fail,E0451
//! fn fabricate_asset_name() -> tine_names::link::AssetName {
//!     tine_names::link::AssetName("photo.png".into())
//! }
//! ```
//!
//! ```compile_fail,E0451
//! fn fabricate_file_reference() -> tine_names::link::FileReference {
//!     tine_names::link::FileReference {
//!         stem_range: 0..1,
//!         page_name: "A".into(),
//!     }
//! }
//! ```
//!
//! ```compile_fail,E0451
//! fn fabricate_substitution() -> tine_names::rename::Substitution<'static> {
//!     tine_names::rename::Substitution {
//!         pages: Default::default(),
//!         keys: Default::default(),
//!         file_name_format: tine_config::FileNameFormat::TripleLowbar,
//!         days: None,
//!     }
//! }
//! ```
//!
//! ```compile_fail,E0423
//! let _ = tine_names::AuthoredId("6512bd43-d9ca-4e3b-9f7a-1a2b3c4d5e6f");
//! ```
mod alias_claims;
pub mod asset_refs;
pub mod claims;
pub mod cm_check;
pub mod file_kind;
pub mod html_sanitize;
pub mod identity;
pub mod inventory;
mod key_fold;
#[cfg(test)]
#[path = "../../tine-text/src/reference_evidence/key_ref_tests.rs"]
mod key_ref_tests;
pub mod link;
mod name_claims;
mod name_publication;
pub mod page_title;
mod real_page_names;
pub mod refs;
pub mod rename;
pub mod target;

pub use alias_claims::AliasClaims;
pub use claims::{Claims, ClaimsOverlay, DayIndex, PhysicalClaims};
pub use identity::{
    ancestors, cli_handle, collision_paths, compare_page_claimants, day, decode_page_name,
    encode_page_name, facet, file, generated_guide, generated_pdf, is_namespace_name,
    namespace_prefixes, persisted_journal, persisted_page, read, read_journal_argument, subject,
    url_has_origin, written, Address, Day, FileId, HighlightName, Identity, Invalid, PageEntry,
    PageId, PageKind,
};
pub use key_fold::fold_file_name;
pub use name_publication::{
    Install, NameDelta, NameDestination, NameEdits, NameIndex, NameSnapshot, ResolvedWire,
    WrittenTarget,
};
pub use real_page_names::{RealPageNames, RealPageOwners};
pub use target::{
    propose, requested_day, validate_claimants, Deletion, IndexedEntries, Inventory,
    LinkDestination, Listing, Operation, Proposal, ProposalOp, Provisional, PublishedSet,
    PublishedTitle, Refusal, Row, Subject, Target,
};
pub use tine_base::key_fold::page_key;
pub use tine_base::key_fold::PageKey;
pub use tine_text::authored::{AuthoredId, IdOperand};
