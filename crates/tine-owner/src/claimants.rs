//! Page claimants for CLI writes, resolved by the store.

use serde_json::json;
use tine_names::{Day, PageId, Target};
use tine_store::WholeGraph;

use crate::verbs::{graph_load_failed, not_found, Binding};
use crate::wire::ErrorBody;
use crate::write::refused;
use tine_ops::pages::{named_rewrite_target, RewriteBlocked};

/// The view a read that decides a write takes
/// ([`tine_store::Store::plan_view`]): one stat walk of graph text, so a file another program wrote a moment ago
/// is seen before the watcher publishes it. Counted as a view.
pub fn plan_view(slot: &impl Binding) -> Result<tine_store::PlanView, ErrorBody> {
    crate::op_counts::count(slot.root_key(), crate::op_counts::Op::View);
    slot.store()
        .plan_view()
        .map_err(|e| graph_load_failed(slot.log(), e))
}

pub(crate) fn destination_error(name: &str, refusal: tine_names::Refusal) -> ErrorBody {
    match refusal {
        tine_names::Refusal::AmbiguousClaimants(ids) => several_claimants(name, &ids, false),
        tine_names::Refusal::AmbiguousAliases(owners) => several_claimants(name, &owners, true),
        tine_names::Refusal::NotFound => not_found(format!("no page is named `{name}`")),
        other => refused("store", None, other.to_string()),
    }
}

/// The claimant of a name for a write that needs an existing page. Unlike a
/// read's preferred claimant, a write never chooses among twins. Several files
/// claiming `name` (or several pages declaring it as an alias) refuse
/// `ambiguous`, naming every file, and nothing is written.
pub fn resolve_write_page(
    slot: &impl Binding,
    graph: &WholeGraph,
    name: &str,
) -> Result<PageId, ErrorBody> {
    crate::op_counts::count(slot.root_key(), crate::op_counts::Op::Lookup);
    let dest = graph
        .names()
        .destination(&tine_names::Operation::CliWrite { name })
        .map_err(|r| destination_error(name, r))?;
    dest.file()
        .cloned()
        .ok_or_else(|| not_found(format!("no page is named `{name}`")))
}

/// The rewrite owner's file selection in the CLI's reply vocabulary.
pub fn named_rewrite_page(graph: &WholeGraph, name: &str) -> Result<Option<PageId>, ErrorBody> {
    named_rewrite_target(graph, name).map_err(target_error)
}

/// Map a target-selection I/O error into the CLI's reply vocabulary.
pub(crate) fn target_error(error: std::io::Error) -> ErrorBody {
    if error.kind() == std::io::ErrorKind::PermissionDenied {
        return refused("read-only", None, error.to_string());
    }
    let Some(RewriteBlocked::DuplicateFiles { files }) = RewriteBlocked::of(&error) else {
        return refused("store", None, error.to_string());
    };
    let mut body = ErrorBody::new("ambiguous", error.to_string(), false);
    body.detail = Some(json!({ "admitted": false, "candidates": files }));
    body
}

/// What `name` names for a command that creates its page when nothing claims it.
pub(crate) fn resolve_write_or_create(
    slot: &impl Binding,
    graph: &WholeGraph,
    name: &str,
) -> Result<Target, tine_names::Refusal> {
    crate::op_counts::count(slot.root_key(), crate::op_counts::Op::Lookup);
    graph
        .names()
        .destination(&tine_names::Operation::CliWriteOrCreate { name })
}

/// The journal file a write to `day` lands in; a day several files claim
/// refuses as a page name does ([`resolve_write_page`]).
pub(crate) fn journal_write_page(
    slot: &impl Binding,
    graph: &WholeGraph,
    day: Day,
) -> Result<PageId, ErrorBody> {
    crate::op_counts::count(slot.root_key(), crate::op_counts::Op::Lookup);
    match graph
        .names()
        .destination(&tine_names::Operation::CliJournalWrite { day })
    {
        Ok(_) => Ok(slot.store().day_file_or_proposal(day)),
        Err(tine_names::Refusal::AmbiguousClaimants(ids)) => {
            let title = slot
                .store()
                .config()
                .journal_format()
                .identifying_spelling(day.date());
            Err(several_claimants(&title, &ids, false))
        }
        Err(other) => Err(refused("store", None, other.to_string())),
    }
}

/// The refusal of a write whose page name several files (or alias owners)
/// claim: every file in the message and in `detail.candidates`.
fn several_claimants(name: &str, candidates: &[PageId], alias: bool) -> ErrorBody {
    let files = candidates.iter().map(PageId::as_str).collect::<Vec<_>>();
    let message = if alias {
        format!(
            "`{name}` is an alias of {} pages ({}); name one of them and try again",
            files.len(),
            files.join(", ")
        )
    } else {
        format!(
            "{} files claim the page `{name}` ({}); resolve the duplicate in the app (merge them, or rename or remove one file), then retry",
            files.len(),
            files.join(", ")
        )
    };
    let mut body = ErrorBody::new("ambiguous", message, false);
    body.detail = Some(json!({ "admitted": false, "candidates": files }));
    body
}
