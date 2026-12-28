//! The query language (master 0.6.983+ model, og lane Q1):
//!
//! - [`ir`] — the one query IR every dialect lowers to;
//! - [`parse`] (re-exported here) — the ONE text → IR entry for every input
//!   shape (`{{query}}` OG DSL, `{{tine-query}}` TQL, advanced datalog) and
//!   the execution-time binding [`resolve_for_execution`];
//! - [`print`] — IR → text for either dialect; [`macro_text`] — macro
//!   argument scanning; [`macro_dialect`] and [`begin_query_payload`] — authored
//!   query entry points; [`query_edn`] — the advanced-query EDN reader;
//! - [`view`], [`sort`], [`text`] — pure view, ordering and LIKE helpers;
//! - the source limits every evaluator admits a query under.
//!
//! Everything here is pure: no graph walk, no store, no SQL. Costs are
//! O(source length) for parsing and printing. The one read of the graph's
//! index the language makes goes through [`IndexRead`]. Evaluation lives in
//! `tine-store`.
#![deny(missing_docs)]

#[allow(missing_docs)]
mod advanced_patterns;
pub mod advanced_sort;
#[cfg(test)]
mod advanced_sort_tests;
#[allow(missing_docs)]
pub mod atom;
mod begin_query;
#[cfg(test)]
mod columns_resolution_tests;
#[allow(missing_docs)]
mod date_token;
#[cfg(test)]
mod grouping_resolution_tests;
#[allow(missing_docs)]
pub mod ir;
#[cfg(test)]
mod language_tests;
pub use begin_query::{begin_query_payload, BEGIN_QUERY_CLOSER, BEGIN_QUERY_OPENER};
mod macro_extent;
pub use macro_extent::{query_macro_extent, MacroExtent};
pub use macro_extent::{query_macro_extents, FormFamily};
#[cfg(test)]
mod macro_extents_tests;
mod macro_names;
pub use macro_names::macro_dialect;
#[allow(missing_docs)]
pub mod macro_text;
#[allow(missing_docs)]
pub mod og;
pub mod page_names;
#[allow(missing_docs)]
mod parse;
#[cfg(test)]
mod parse_tests;
pub mod path_refs;
#[allow(missing_docs)]
pub mod print;
#[allow(missing_docs)]
pub mod query_edn;
#[allow(missing_docs)]
pub mod registry;
#[allow(missing_docs)]
mod relations;
#[allow(missing_docs)]
pub mod search_query;
#[allow(missing_docs)]
pub mod sort;
pub mod statistics;
#[allow(missing_docs)]
pub mod text;
#[allow(missing_docs)]
pub mod tql;
mod tql_scan;
#[allow(missing_docs)]
pub mod view;
#[allow(missing_docs)]
pub mod wire_parse;

use date_token::is_timestamp_token;
pub use date_token::{resolve_date_token, resolve_timestamp_token};
pub use parse::*;
use tine_config::date::{JournalFormat, RelativeDate, MAX_DATE_OFFSET_YEARS};

/// The graph index as the language reads it: property suggestions and the
/// graph's journal date format.
pub trait IndexRead {
    /// Known property keys near `ident`, best first, written as `prop('…')`.
    fn suggestions(&self, ident: &str) -> Vec<String>;

    /// The graph's journal date format, if known.
    fn journal_format(&self) -> Option<&JournalFormat> {
        None
    }
}

/// No index yet: no suggestions.
impl IndexRead for () {
    fn suggestions(&self, _ident: &str) -> Vec<String> {
        Vec::new()
    }
}

/// Only the graph's journal date format, no suggestions: what an executed
/// query reads without building the property registry (I-13/I-25).
impl IndexRead for JournalFormat {
    fn suggestions(&self, _ident: &str) -> Vec<String> {
        Vec::new()
    }

    fn journal_format(&self) -> Option<&JournalFormat> {
        Some(self)
    }
}

/// Maximum query source length accepted by evaluators, in UTF-8 bytes.
pub const QUERY_SOURCE_MAX_BYTES: usize = 64 * 1024;
/// Maximum parenthesis depth either query parser accepts, matching the
/// document parser's 128-level input ceiling.
const QUERY_NESTING_MAX: usize = 128;

/// Reason a query source cannot enter an evaluator or cache.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceRefusal {
    /// UTF-8 source exceeds the byte limit.
    TooLarge,
    /// Boolean parentheses exceed the parser depth limit.
    TooDeep,
}

impl SourceRefusal {
    /// What a published page says in the query's place.
    pub fn published_message(self) -> String {
        match self {
            SourceRefusal::TooLarge => format!(
                "Query source exceeds the {} KiB publication limit.",
                QUERY_SOURCE_MAX_BYTES / 1024
            ),
            SourceRefusal::TooDeep => "Query nesting is too deep to publish safely.".into(),
        }
    }
}

/// Admit a query before parsing or storing its source in a cache key.
pub fn admit_source(source: &str) -> Result<(), SourceRefusal> {
    if !query_source_within_limit(source) {
        Err(SourceRefusal::TooLarge)
    } else if !query_nesting_within_limit(source) {
        Err(SourceRefusal::TooDeep)
    } else {
        Ok(())
    }
}

/// Whether `source` fits the shared byte limit.
pub fn query_source_within_limit(source: &str) -> bool {
    source.len() <= QUERY_SOURCE_MAX_BYTES
}

/// Iterative, string/comment-aware guard before either recursive DSL parser.
/// Count parentheses because those are the only delimiters that construct
/// recursive predicates; brackets/braces are scanned iteratively as data.
pub fn query_nesting_within_limit(source: &str) -> bool {
    let semicolon_comments = is_advanced(source);
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    let mut in_comment = false;
    for byte in source.bytes() {
        if in_comment {
            if byte == b'\n' {
                in_comment = false;
            }
            continue;
        }
        if in_string {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_string = false;
            }
            continue;
        }
        match byte {
            b';' if semicolon_comments => in_comment = true,
            b'"' => in_string = true,
            b'(' => {
                depth = depth.saturating_add(1);
                if depth > QUERY_NESTING_MAX {
                    return false;
                }
            }
            b')' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    true
}

/// Whether a `{{query}}` form is datalog: a `:find`/`:where` token outside
/// an OG string or a `[[page]]` ref. This is the ONE answerer (I-12): it is
/// the §7.1 macro discriminator (`parse::advanced_form`) itself, so the OG
/// parser, [`query_nesting_within_limit`]'s comment rule and query export
/// cannot disagree with the macro reader (`{{query "meeting :where"}}` was
/// refused as datalog by a second, substring answerer; og C3 L02).
/// No size check. O(source length).
pub fn is_advanced(query_src: &str) -> bool {
    parse::advanced_form(query_src)
}
