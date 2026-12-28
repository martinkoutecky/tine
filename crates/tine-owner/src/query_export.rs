//! Internal CLI publication verb: the admitted owner runs the shared publisher.
//! The request contains selectors only; frontend assets come from this binary.
use serde::{Deserialize, Serialize};
use tine_render::publish_query::{
    plan_query, publish_query_at, query_request_by_uuid, query_request_inline,
    query_request_on_page, ExportReceipt,
};
use tine_store::{DestinationOccupied, Store};

/// Same-binary owner request; CLI syntax and output remain in `cli`.
#[derive(Deserialize, Serialize)]
pub struct Args {
    #[serde(flatten)]
    pub source: Source,
    pub name: Option<String>,
    pub force: bool,
    #[serde(default)]
    pub no_comments: bool,
    /// The invoking CLI's export clock (its `SOURCE_DATE_EPOCH` or now), so
    /// the owner's own environment never stamps the output.
    pub epoch: i64,
    /// The invoking CLI's attachment limit; `None` uses the publisher's default.
    #[serde(default)]
    pub asset_budget_bytes: Option<u64>,
}

impl Args {
    /// Ask the owner of the graph at `root`, starting one if none runs, to make this export.
    pub fn export_by_owner(&self, root: &std::path::Path) -> Result<ExportReceipt, String> {
        let args = serde_json::to_value(self).map_err(|e| e.to_string())?;
        let mut owner = crate::client::connect(root).map_err(|e| e.to_string())?;
        let reply = owner
            .call(crate::verbs::Verb::QueryExport.name(), args)
            .map_err(|error| error.to_string())?;
        serde_json::from_value(reply).map_err(|e| e.to_string())
    }
}

/// One source, selected by the CLI's mutually exclusive argument group.
#[derive(Deserialize, Serialize)]
#[serde(untagged)]
pub enum Source {
    Uuid { uuid: String },
    Inline { query: String },
    Page { page: String },
}

/// Resolve and review on one planning walk. Confirmation rechecks the fingerprint on a fresh walk.
pub fn publish(
    store: &Store,
    args: Args,
    bundle: &[(String, Vec<u8>)],
) -> Result<ExportReceipt, String> {
    let name = args.name.as_deref();
    let inline_name = name.ok_or("inline --query requires --name");
    if matches!(args.source, Source::Inline { .. }) {
        inline_name?;
    }
    let graph = store.plan_view().map_err(|e| e.to_string())?;
    let mut request = match args.source {
        Source::Uuid { uuid } => query_request_by_uuid(&graph, &uuid, name, args.force),
        Source::Inline { query } => Ok(query_request_inline(query, inline_name?, args.force)),
        Source::Page { page } => {
            let id = crate::verbs::resolve_read_page(&graph, &page).map_err(|e| e.message)?;
            query_request_on_page(&graph, &id, name, args.force)
        }
    }
    .map_err(|e| e.to_string())?;
    if args.no_comments {
        request.include_comments = Some(false);
    }
    request.asset_budget_bytes = args.asset_budget_bytes;
    let plan = plan_query(store, &graph, &request).map_err(|e| e.to_string())?;
    drop(graph);
    DestinationOccupied::refuse(plan.exists, args.force).map_err(|_: DestinationOccupied| {
        format!("output already exists at {}; use --force to replace it (the previous export is kept in recovery)", plan.path)
    })?;
    publish_query_at(store, &request, &plan.fingerprint, bundle, args.epoch)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_occupied_leaf_rule_is_written_once_and_asked_twice() {
        let (cli, _) = include_str!("query_export.rs")
            .split_once("\n#[cfg(test)]\nmod tests {")
            .unwrap();
        for (needle, count) in [
            ("exists", 2), // The plan field and the message.
            ("refuse(", 1),
            ("use --force", 1),
            ("DestinationOccupied::refuse(plan.exists, args.force).map_err(|_: DestinationOccupied|", 1),
        ] {
            assert_eq!(cli.matches(needle).count(), count, "CLI: {needle}");
        }

        let store = include_str!("../../tine-store/src/publish.rs");
        for (needle, count) in [
            ("occupied && !replace", 1),
            ("!replace", 1),
            ("DestinationOccupied(", 1),
            ("Self(())", 1),
            ("refuse(", 2),
            ("DestinationOccupied::refuse(true, replace)", 1),
            (
                "another export occupies the destination; replace it or choose a separate folder",
                1,
            ),
        ] {
            assert_eq!(store.matches(needle).count(), count, "store: {needle}");
        }
        let publisher = include_str!("../../tine-render/src/publish_query.rs");
        assert!(!publisher.contains("DestinationOccupied"));

        let refuse = super::DestinationOccupied::refuse;
        assert!(refuse(true, false).is_err());
        assert!(refuse(true, true).is_ok());
        assert!(refuse(false, false).is_ok());
        assert!(refuse(false, true).is_ok());
    }
}
