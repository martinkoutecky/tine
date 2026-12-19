//! Query execution result wire shapes ([`QueryResult`], [`AdvancedResult`],
//! query export) beside the query language, registry, statistics and path-ref
//! closure in `tine_query`. Execution lives in `tine-store`.
#![deny(missing_docs)]

use crate::model::RefGroup;
use serde::{Deserialize, Serialize};
use tine_query::ir::{Diagnostic, QueryReport, QueryStatistics};
use tine_query::QueryDialect;

#[cfg(test)]
mod ir_wire_tests;
pub(crate) mod page_names;

/// Result of an advanced (datalog) query run over Tine's recognized clause
/// subset, so the UI shows "ran X; ignored Y" rather than a blunt "unsupported".
///
/// `ran` lists the clause heads that were evaluated; `ignored` lists the ones
/// that were not understood and were DROPPED from the predicate, so when
/// `ignored` is non-empty `groups` answers a different query than the one
/// written (usually a broader one) and must be presented as partial.
/// `supported` is false, and `groups` empty, when no clause was recognized or
/// when the source was refused before parsing (`ignored` then holds
/// `"query-too-large"` or `"query-nesting-too-deep"`).
#[deny(missing_docs)]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct AdvancedResult {
    /// Matched source-page groups.
    pub groups: Vec<RefGroup>,
    /// Recognized clause heads that ran.
    pub ran: Vec<String>,
    /// Unsupported clause heads that were ignored.
    pub ignored: Vec<String>,
    /// Whether at least one supported clause was recognized.
    pub supported: bool,
}

/// One query macro requested by Copy / Export. Its selected subtree is
/// returned without requiring the caller to fetch the entire source page.
#[deny(missing_docs)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct QueryExportSpec {
    /// Caller key returned with the corresponding result.
    pub key: String,
    /// Query expression source.
    pub query: String,
    /// Dialect of `query`: `{{query …}}` is OG text, `{{tine-query …}}` is TQL.
    /// Absent means OG (older callers).
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(as = "Option<_>", optional))]
    pub dialect: QueryDialect,
}

/// A single query macro's bounded, hierarchy-preserving export projection.
#[deny(missing_docs)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct QueryExportResult {
    /// Caller key from the request.
    pub key: String,
    /// Projected source-page groups.
    pub groups: Vec<RefGroup>,
    /// Number of roots shown.
    pub shown: usize,
    /// Total matching roots before truncation.
    pub total: usize,
    /// Nodes omitted by the node or byte budget, including a root that did not
    /// fit and a selected root absent when hydrated.
    pub omitted_nodes: usize,
}

/// All query macros in one export session share the same construction budget.
#[deny(missing_docs)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct QueryExportBatch {
    /// Results for evaluated query specs, in request order.
    pub results: Vec<QueryExportResult>,
    /// Accepted query specs beyond the 64-query processing cap are not evaluated. The caller
    /// renders an explicit truncation note rather than silently expanding them
    /// through an unbounded sequence of independent requests.
    pub omitted_queries: usize,
}

/// One `@page` result row. Needs no document load (K16).
#[allow(missing_docs)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageRow {
    /// Physical graph-relative owner path. Display names are not unique.
    pub path: String,
    pub name: String,
    pub kind: tine_names::PageKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub journal_day: Option<i64>,
    /// Authored page properties, in source order and original spelling.
    #[serde(default)]
    pub properties: Vec<(String, String)>,
}

/// The anchor-specific result rows (SPEC §7.1, K16).
#[allow(missing_docs)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "anchor", rename_all = "snake_case")]
pub enum QueryRows {
    Block { groups: Vec<crate::model::RefGroup> },
    Page { pages: Vec<PageRow> },
}

#[allow(missing_docs)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryResult {
    #[serde(flatten)]
    pub rows: QueryRows,
    #[serde(default)]
    pub diagnostics: Vec<Diagnostic>,
    pub report: QueryReport,
    pub total: usize,
    /// Exact complete stored match count when the producer proved one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub matched_total: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub statistics: Option<QueryStatistics>,
    pub exceeded: bool,
    /// The local day (`yyyymmdd`) the answer's relative dates were resolved
    /// against, present only when the query reads one
    /// (`ResolvedQuery::reads_today`). A caller still showing it after the
    /// local date moves re-asks; an answer without it is day-independent
    /// (card hB3Lv8). Stamped per call by the store's IR run, outside its
    /// memo. In memory only: no serializer writes it (memo checkpoint, quick
    /// share snapshot, CLI payload); the app's `query_run` command carries it
    /// to the frontend beside the result.
    #[serde(skip)]
    pub as_of_day: Option<i64>,
}
