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
    match graph
        .names()
        .destination(&tine_names::Operation::CliWrite { name })
    {
        Ok(dest) => dest
            .existing()
            .cloned()
            .ok_or_else(|| not_found(format!("no page is named `{name}`"))),
        Err(tine_names::Refusal::AmbiguousClaimants(ids)) => {
            Err(several_claimants(name, &ids, false))
        }
        Err(tine_names::Refusal::AmbiguousAliases(owners)) => {
            Err(several_claimants(name, &owners, true))
        }
        Err(tine_names::Refusal::NotFound) => Err(not_found(format!("no page is named `{name}`"))),
        Err(other) => Err(refused("store", None, other.to_string())),
    }
}

/// The rewrite owner's file selection in the CLI's reply vocabulary.
pub fn named_rewrite_page(graph: &WholeGraph, name: &str) -> Result<Option<PageId>, ErrorBody> {
    let error = match named_rewrite_target(graph, name) {
        Ok(page) => return Ok(page),
        Err(error) => error,
    };
    let Some(RewriteBlocked::DuplicateFiles { files }) = RewriteBlocked::of(&error) else {
        return Err(refused("store", None, error.to_string()));
    };
    let mut body = ErrorBody::new("ambiguous", error.to_string(), false);
    body.detail = Some(json!({ "admitted": false, "candidates": files }));
    Err(body)
}

/// Admit the name resolver's sole owner or proposed file for a write.
pub(crate) fn write_target(target: Target<'_>, name: &str) -> Result<PageId, ErrorBody> {
    if target.is_existing() && !target.alternates().is_empty() {
        return Err(several_claimants(name, &target.all_claimants(), false));
    }
    if target.is_alias() {
        let owners = target.alias_owners();
        if owners.len() > 1 {
            return Err(several_claimants(name, owners, true));
        }
        return Ok(owners[0].clone());
    }
    target
        .file_or_proposed_path()
        .cloned()
        .ok_or_else(|| not_found(format!("no page is named `{name}`")))
}

/// What `name` names for a command that creates its page when nothing claims it.
pub(crate) fn named_page(slot: &impl Binding, graph: &WholeGraph, name: &str) -> Target<'static> {
    crate::op_counts::count(slot.root_key(), crate::op_counts::Op::Lookup);
    let resolved = graph.resolve(&tine_names::persisted_page(name));
    if resolved.is_absent()
        && slot
            .store()
            .config()
            .journal_format()
            .absent_link_is_journal(name)
    {
        crate::op_counts::count(slot.root_key(), crate::op_counts::Op::Lookup);
        return graph
            .resolve(&tine_names::persisted_journal(name))
            .into_owned();
    }
    resolved.into_owned()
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
