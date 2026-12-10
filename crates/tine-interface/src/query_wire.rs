//! The graph-backed query command wire for desktop and browser. Parsing
//! admits the source before looking up its generation's registry. Runs use
//! the store's construction and response bounds.

use std::sync::Arc;

use tine_query::ir::{ExecutionContext, ExplainEmptyResult, Query, RegistrySnapshot, ViewSettings};

use tine_core::query::registry::Registry;
use tine_core::query::wire_parse::{parse_query_pair, ParsedQuery, QueryTextDialect};
use tine_core::query::QueryResult;
use tine_store::{Cancel, IrAnswer, IrRequest, Served, WholeGraph};

/// O(source bytes); refuse before parsing or acquiring the registry.
pub fn validate_query_source(query: &str) -> Result<(), String> {
    if !tine_query::query_source_within_limit(query) {
        return Err(format!(
            "query-too-large: query source is {} bytes (limit: {} bytes)",
            query.len(),
            tine_query::QUERY_SOURCE_MAX_BYTES
        ));
    }
    if !tine_query::query_nesting_within_limit(query) {
        return Err("query-nesting-too-deep: query nesting exceeds the parser limit".into());
    }
    Ok(())
}

/// A run stopped by its flag (the binding was revoked: graph switch or
/// close) answers this, never a partial result.
pub const QUERY_CANCELLED: &str = "query-cancelled: the graph was closed or switched";

pub fn registry(graph: &WholeGraph) -> Result<Arc<Registry>, String> {
    // The registry request never checks its flag: it is built once per
    // generation and shared.
    match graph.query_ir(IrRequest::Registry, &Cancel::default()) {
        Ok(Some(IrAnswer::Registry(registry))) => Ok(registry),
        Ok(_) => Err("query-registry: unexpected answer".into()),
        Err(error) => Err(error.to_string()),
    }
}

pub fn registry_wire(graph: &WholeGraph) -> Result<Served<RegistrySnapshot>, String> {
    registry(graph).map(|registry| graph.served(registry.snapshot()))
}

pub fn parse(
    graph: &WholeGraph,
    text: &str,
    dialect: QueryTextDialect,
    block_properties: &[(String, String)],
) -> Result<ParsedQuery, String> {
    validate_query_source(text)?;
    Ok(parse_query_pair(
        text,
        dialect,
        block_properties,
        &*registry(graph)?,
    ))
}

/// `query_run`'s answer on the wire: the result plus, for a day-relative
/// query, the day it was resolved for (`QueryResult::as_of_day`, card hB3Lv8),
/// which the result's own serde form never writes.
#[derive(serde::Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct QueryRunAnswer {
    #[serde(flatten)]
    result: QueryResult,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    as_of_day: Option<i64>,
}

pub fn run(
    graph: &WholeGraph,
    query: &Query,
    view: &ViewSettings,
    context: &ExecutionContext,
    cancel: &Cancel,
) -> Result<QueryResult, String> {
    match graph.query_ir(
        IrRequest::Run {
            query,
            view,
            context,
        },
        cancel,
    ) {
        Ok(Some(answer)) => QueryResult::try_from(answer),
        Ok(None) => Err(QUERY_CANCELLED.into()),
        Err(error) => Err(error.to_string()),
    }
}

/// Execute one IR query and include the resolution day for relative dates.
pub fn run_wire(
    graph: &WholeGraph,
    query: &Query,
    view: &ViewSettings,
    context: &ExecutionContext,
    cancel: &Cancel,
) -> Result<Served<QueryRunAnswer>, String> {
    run(graph, query, view, context, cancel).map(|result| graph.served(run_answer(result)))
}

fn run_answer(result: QueryResult) -> QueryRunAnswer {
    QueryRunAnswer {
        as_of_day: result.as_of_day,
        result,
    }
}

/// GH #715: the "Pages tagged with" rows of a page or alias name
/// (`IrRequest::TaggedPages`), under `query_run`'s bounds. The desktop's
/// `tagged_pages` command and the browser core's answer.
pub fn tagged_pages(
    graph: &WholeGraph,
    name: &str,
    cancel: &Cancel,
) -> Result<Served<QueryResult>, String> {
    match graph.query_ir(IrRequest::TaggedPages { name }, cancel) {
        Ok(Some(answer)) => QueryResult::try_from(answer).map(|answer| graph.served(answer)),
        Ok(None) => Err(QUERY_CANCELLED.into()),
        Err(error) => Err(error.to_string()),
    }
}

/// SPEC §7.1 `query_explain_empty` (N19): one row per root conjunct with its
/// count alone and without it. The desktop's command and the browser core's
/// answer. Cost O(conjuncts × (P + B)); not memoized.
pub fn explain_empty(
    graph: &WholeGraph,
    query: &Query,
    context: &ExecutionContext,
    cancel: &Cancel,
) -> Result<ExplainEmptyResult, String> {
    match graph.query_ir(IrRequest::ExplainEmpty { query, context }, cancel) {
        Ok(Some(IrAnswer::ExplainEmpty(explained))) => Ok(explained),
        Ok(None) => Err(QUERY_CANCELLED.into()),
        Ok(_) => Err("query-explain-empty: unexpected answer".into()),
        Err(error) => Err(error.to_string()),
    }
}
