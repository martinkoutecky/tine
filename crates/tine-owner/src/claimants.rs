//! Page claimants for CLI writes, resolved by the store.

use serde_json::json;
use tine_config::date::JournalDate;
use tine_names::{PageId, Resolved};
use tine_names::{PageKind, Request};
use tine_store::{Day, WholeGraph};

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
/// `ambiguous`, naming every file, and nothing is written. In-scope threat:
/// sync delivery or an external editor leaving two files that claim one name
/// (a sync conflict copy, a case twin, a `title::` collision); writing the
/// owner silently edits one twin while the agent never learns of the other.
pub fn resolve_write_page(
    slot: &impl Binding,
    graph: &WholeGraph,
    name: &str,
) -> Result<PageId, ErrorBody> {
    let mut resolved = lookup(slot, graph, name, false);
    if matches!(resolved, Resolved::Absent { .. }) {
        resolved = lookup(slot, graph, name, true);
    }
    if matches!(resolved, Resolved::Absent { .. }) {
        return Err(not_found(format!("no page is named `{name}`")));
    }
    write_target(resolved, name)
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

/// One lookup of `name` in `graph` for a write, counted (`op_counts`).
fn lookup(slot: &impl Binding, graph: &WholeGraph, name: &str, journal: bool) -> Resolved {
    crate::op_counts::count(slot.root_key(), crate::op_counts::Op::Lookup);
    graph.resolve(Request::legacy(name, PageKind::from_journal(journal)))
}

/// Admit the name resolver's sole owner or proposed file for a write.
pub(crate) fn write_target(resolved: Resolved, name: &str) -> Result<PageId, ErrorBody> {
    match resolved {
        Resolved::Existing { id, mut others, .. } if !others.is_empty() => {
            others.insert(0, id);
            Err(several_claimants(name, &others, false))
        }
        Resolved::Alias { owners, .. } if owners.len() > 1 => {
            Err(several_claimants(name, &owners, true))
        }
        Resolved::Alias { mut owners, .. } => {
            Ok(owners.pop().expect("a claimed name has a claimant"))
        }
        Resolved::Existing { id, .. } | Resolved::Absent { id, .. } => Ok(id),
    }
}

/// What `name` names for a command that creates its page when nothing claims
/// it: the claimants the lookup finds, or the id the new page gets. A
/// name that is a date in the graph's journal format, claimed by nothing,
/// creates that day's journal, as the app opens `[[name]]`
/// (`JournalFormat::absent_link_is_journal`, the rule `WholeGraph::link_target`
/// uses; OG files such a name under `journals/`: `transact-file-tx-if-not-exists!`).
/// Any other name creates an ordinary page. A name claimed by an ordinary page
/// of exactly that spelling keeps that page as `resolve`
/// answers it. Cost: one lookup when a page, file or alias claims the name;
/// else the journal format's date check, and for a date one more lookup, of
/// the day's journal.
pub(crate) fn named_page(slot: &impl Binding, graph: &WholeGraph, name: &str) -> Resolved {
    let resolved = lookup(slot, graph, name, false);
    if matches!(resolved, Resolved::Absent { .. })
        && slot
            .store()
            .config()
            .journal_format()
            .absent_link_is_journal(name)
    {
        return lookup(slot, graph, name, true);
    }
    resolved
}

/// The journal file a write to `day` lands in; a day several files claim
/// (a Markdown and an Org file, a sync conflict copy) refuses as a page name
/// does ([`resolve_write_page`]).
pub(crate) fn journal_write_page(
    slot: &impl Binding,
    graph: &WholeGraph,
    day: JournalDate,
) -> Result<PageId, ErrorBody> {
    // Resolve a spelling that names this day. A short-year title can
    // read back as a different century.
    let title = slot
        .store()
        .config()
        .journal_format()
        .identifying_spelling(day);
    if let Resolved::Existing { id, mut others, .. } = lookup(slot, graph, &title, true) {
        if !others.is_empty() {
            others.insert(0, id);
            return Err(several_claimants(&title, &others, false));
        }
    }
    Ok(slot.store().journal_id(Day(day.ordinal_key()), false))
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
