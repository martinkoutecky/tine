//! Dispatch to the owner crate's read verbs or the app's write and run verbs.

use serde_json::{json, Value};
use tine_config::date::JournalDate;
use tine_names::Resolved;
use tine_store::{Day, PageId, WholeGraph};

use super::debug_log;
use crate::state::GraphSlot;
#[cfg(desktop)]
use tine_owner::verbs::parse;
use tine_owner::verbs::{self, not_found, Diag};
use tine_owner::wire::{ErrorBody, Request};

/// Answer `request` against `slot`'s graph and page host.
pub(crate) fn answer_verb(slot: &GraphSlot, request: &Request) -> Result<Value, ErrorBody> {
    if let Some(answer) = tine_owner::verbs::answer_read(slot, request) {
        return answer;
    }
    let args = &request.args;
    match request.verb.as_str() {
        #[cfg(desktop)]
        "query.export" => {
            let args: tine_owner::query_export::Args = parse(args)?;
            let receipt =
                tine_owner::query_export::publish(&slot.store, args, &crate::cli::bundle())
                    .map_err(|message| ErrorBody::new("refused", message, true))?;
            to_value(&receipt)
        }
        "block.edit" => in_run(slot, args, "tine edit", || {
            super::write::edit_block(slot, args)
        }),
        "block.prop" => in_run(slot, args, "tine prop", || {
            super::properties::prop_block(slot, args)
        }),
        "page.prop" => in_run(slot, args, "tine prop --page", || {
            super::properties::prop_page(slot, args)
        }),
        "block.move" => in_run(slot, args, "tine move", || {
            super::write::move_block(slot, args)
        }),
        "block.delete" => in_run(slot, args, "tine delete", || {
            super::write::delete_block(slot, args)
        }),
        "block.add" => in_run(slot, args, "tine add", || super::add::add_block(slot, args)),
        "page.create" => in_run(slot, args, "tine page create", || {
            super::pages::create_named_page(slot, args)
        }),
        "page.rename" => super::pages::rename_named_page(slot, args),
        "page.delete" => in_run(slot, args, "tine page delete", || {
            super::pages::delete_named_page(slot, args)
        }),
        "ref" | "embed" => in_run(slot, args, "tine block id", || {
            super::pages::block_reference(slot, args, request.verb == "embed")
        }),
        "run.begin" => super::git_run::run_begin(slot),
        "run.show" => super::git_run::run_show(slot, args),
        "run.end" => super::git_run::serialized(|| super::git_run::run_end(slot, args)),
        "run.revert" => super::git_run::serialized(|| super::git_run::run_revert(slot, args)),
        other => Err(ErrorBody::new(
            "unknown-verb",
            format!("this owner does not know `{other}`; it may be an older Tine"),
            false,
        )),
    }
}

/// A write verb, committed to git when its arguments name a run.
fn in_run(
    slot: &GraphSlot,
    args: &Value,
    subject: &str,
    verb: impl FnOnce() -> Result<Value, ErrorBody>,
) -> Result<Value, ErrorBody> {
    let Some(run) = super::git_run::run_of(args)? else {
        return verb();
    };
    // Before the lock too: the exit flush keeps it, so a later write would wait
    // out the process instead of being told.
    refuse_while_quitting(super::git_autocommit::exiting())?;
    // The save and its commits as one step, in save order (CL1).
    super::git_run::serialized(|| {
        refuse_while_quitting(super::git_autocommit::exiting())?;
        super::git_run::check_repository(slot)?;
        super::write::in_run(Some(run), subject, verb)
    })
}

/// A run write that starts once the app is exiting could be cut between its save
/// and its commit, and `tine run revert` would then miss it: `refused:quitting`,
/// nothing saved (threat: quit or crash between the two, audit L9-11).
fn refuse_while_quitting(exiting: bool) -> Result<(), ErrorBody> {
    if exiting {
        return Err(super::write::refused(
            "quitting",
            None,
            "Tine is quitting; nothing was saved. Retry once it has restarted.",
        ));
    }
    Ok(())
}

pub(super) fn internal(diag: Diag, message: impl Into<String>) -> ErrorBody {
    verbs::internal(debug_log, diag, message)
}

#[cfg(desktop)]
fn to_value(value: &impl serde::Serialize) -> Result<Value, ErrorBody> {
    verbs::to_value(debug_log, value)
}

/// The view a read that decides a write takes
/// ([`tine_store::Store::plan_view`]): one stat walk of graph text, so a file another program wrote a moment ago
/// is seen before the watcher publishes it. Counted as a view.
pub(super) fn plan_view(slot: &GraphSlot) -> Result<tine_store::PlanView, ErrorBody> {
    super::op_counts::count(&slot.root_key, super::op_counts::Op::View);
    slot.store.plan_view().map_err(graph_load_failed)
}

pub(super) fn graph_load_failed(e: tine_store::LoadError) -> ErrorBody {
    verbs::graph_load_failed(debug_log, e)
}

/// The page a write names (CLI-DUPNAME, D-20261103-CMA): unlike a read's
/// preferred claimant, a write never chooses among twins. Several files
/// claiming `name` (or several pages declaring it as an alias) refuse
/// `ambiguous`, naming every file, and nothing is written. In-scope threat:
/// sync delivery or an external editor leaving two files that claim one name
/// (a sync conflict copy, a case twin, a `title::` collision); writing the
/// owner silently edits one twin while the agent never learns of the other.
/// `None`: nothing claims the name. The claimants are the store's answer
/// (`Resolved::Existing { id, others, .. }`), never a second computation.
pub(super) fn write_claimant(
    slot: &GraphSlot,
    graph: &WholeGraph,
    name: &str,
) -> Result<Option<PageId>, ErrorBody> {
    let Ok((candidates, alias)) = claimed(slot, graph, name) else {
        return Ok(None);
    };
    Named::Claimed { candidates, alias }.page(name).map(Some)
}

/// A rename's source file ([`write_claimant`]'s rule for files): `None` for
/// a name no file claims, and for an alias, which a rename renames itself,
/// not its owner (model r6 O0: "A is renamable if it is a page ... or an
/// alias").
pub(super) fn rename_source(
    slot: &GraphSlot,
    graph: &WholeGraph,
    name: &str,
) -> Result<Option<PageId>, ErrorBody> {
    match claimed(slot, graph, name) {
        Ok((candidates, false)) => Named::Claimed {
            candidates,
            alias: false,
        }
        .page(name)
        .map(Some),
        Ok((_, true)) | Err(_) => Ok(None),
    }
}

/// The claimants of `name` for a write: as a page, else as a journal day.
fn claimed(
    slot: &GraphSlot,
    graph: &WholeGraph,
    name: &str,
) -> Result<(Vec<PageId>, bool), PageId> {
    match claimants(lookup(slot, graph, name, false)) {
        Err(_) => claimants(lookup(slot, graph, name, true)),
        found => found,
    }
}

/// One lookup of `name` in `graph` for a write, counted (`op_counts`).
fn lookup(slot: &GraphSlot, graph: &WholeGraph, name: &str, journal: bool) -> Resolved {
    super::op_counts::count(&slot.root_key, super::op_counts::Op::Lookup);
    graph.resolve(name, journal)
}

/// The files or alias owners that claim a name, and whether they are alias
/// owners; `Err` with the id a new page would get when nothing does.
fn claimants(resolved: Resolved) -> Result<(Vec<PageId>, bool), PageId> {
    match resolved {
        Resolved::Existing { id, mut others, .. } => {
            others.insert(0, id);
            Ok((others, false))
        }
        Resolved::Alias { owners, .. } => Ok((owners, true)),
        Resolved::Absent { id, .. } => Err(id),
    }
}

/// What a name means to a command that creates its page when nothing claims
/// it (`add --page`, `page create`): [`named_page`].
pub(super) enum Named {
    /// The files, or alias owners, that claim the name ([`write_claimant`]'s).
    Claimed {
        candidates: Vec<PageId>,
        alias: bool,
    },
    /// Nothing claims it: the id the page created by this name gets.
    New(PageId),
}

impl Named {
    /// The page a write to this name lands in; several claimants refuse
    /// `ambiguous` (CLI-DUPNAME).
    pub(super) fn page(self, name: &str) -> Result<PageId, ErrorBody> {
        match self {
            Named::New(id) => Ok(id),
            Named::Claimed {
                mut candidates,
                alias,
            } => {
                if candidates.len() > 1 {
                    return Err(several_claimants(name, &candidates, alias));
                }
                Ok(candidates.pop().expect("a claimed name has a claimant"))
            }
        }
    }
}

/// What `name` names for a command that creates its page when nothing claims
/// it: the claimants [`write_claimant`] finds, or the id the new page gets. A
/// name that is a date in the graph's journal format, claimed by nothing,
/// creates that day's journal, as the app opens `[[name]]`
/// (`JournalFormat::absent_link_is_journal`, the rule `WholeGraph::link_target`
/// uses; OG files such a name under `journals/`: `transact-file-tx-if-not-exists!`).
/// Any other name creates an ordinary page. A name claimed by an ordinary page
/// of exactly that spelling keeps that page (D-20261107-KD), as `resolve`
/// answers it. Cost: one lookup when a page, file or alias claims the name;
/// else the journal format's date check, and for a date one more lookup, of
/// the day's journal.
pub(super) fn named_page(slot: &GraphSlot, graph: &WholeGraph, name: &str) -> Named {
    let id = match claimants(lookup(slot, graph, name, false)) {
        Ok((candidates, alias)) => return Named::Claimed { candidates, alias },
        Err(id) => id,
    };
    if !slot
        .store
        .config()
        .journal_format()
        .absent_link_is_journal(name)
    {
        return Named::New(id);
    }
    match claimants(lookup(slot, graph, name, true)) {
        Ok((candidates, alias)) => Named::Claimed { candidates, alias },
        Err(day) => Named::New(day),
    }
}

/// [`write_claimant`] for a write that needs an existing page.
pub(super) fn resolve_write_page(
    slot: &GraphSlot,
    graph: &WholeGraph,
    name: &str,
) -> Result<PageId, ErrorBody> {
    write_claimant(slot, graph, name)?
        .ok_or_else(|| not_found(format!("no page is named `{name}`")))
}

/// The journal file a write to `day` lands in; a day several files claim
/// (a Markdown and an Org file, a sync conflict copy) refuses as a page name
/// does ([`write_claimant`]).
pub(super) fn journal_write_page(
    slot: &GraphSlot,
    graph: &WholeGraph,
    day: JournalDate,
) -> Result<PageId, ErrorBody> {
    // Looked up by a spelling that names this day alone: under a year-less
    // title format the title is a label several days share (K SPEC §2.1).
    let title = slot
        .store
        .config()
        .journal_format()
        .identifying_spelling(day);
    if let Resolved::Existing { id, mut others, .. } = lookup(slot, graph, &title, true) {
        if !others.is_empty() {
            others.insert(0, id);
            return Err(several_claimants(&title, &others, false));
        }
    }
    Ok(slot.store.journal_id(Day(day.ordinal_key()), false))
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

#[cfg(test)]
mod quitting_tests {
    use super::*;

    // L9-11: the verb is what saves, so a refusal here means no save and no
    // missing commit. Flipping the real EXITING flag would poison this process.
    #[test]
    fn a_run_write_is_refused_as_quitting_only_once_the_app_exits() {
        assert!(refuse_while_quitting(false).is_ok());
        let error = refuse_while_quitting(true).unwrap_err();
        assert_eq!(super::super::git_run::reason_of(&error), "refused:quitting");
    }
}
