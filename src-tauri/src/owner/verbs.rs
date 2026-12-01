//! Dispatch command-line requests to the owner crate and the app's page and run verbs.

use serde_json::Value;

use super::debug_log;
use crate::state::GraphSlot;
#[cfg(desktop)]
use tine_owner::verbs::parse;
use tine_owner::verbs::{self, Diag};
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
            tine_owner::write::edit_block(slot, args)
        }),
        "block.prop" => in_run(slot, args, "tine prop", || {
            tine_owner::properties::prop_block(slot, args)
        }),
        "page.prop" => in_run(slot, args, "tine prop --page", || {
            tine_owner::properties::prop_page(slot, args)
        }),
        "block.move" => in_run(slot, args, "tine move", || {
            tine_owner::write::move_block(slot, args)
        }),
        "block.delete" => in_run(slot, args, "tine delete", || {
            tine_owner::write::delete_block(slot, args)
        }),
        "block.add" => in_run(slot, args, "tine add", || tine_owner::add::add_block(slot, args)),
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
        super::git_run::in_run(Some(run), subject, verb)
    })
}

/// A run write that starts once the app is exiting could be cut between its save
/// and its commit, and `tine run revert` would then miss it: `refused:quitting`,
/// nothing saved (threat: quit or crash between the two, audit L9-11).
fn refuse_while_quitting(exiting: bool) -> Result<(), ErrorBody> {
    if exiting {
        return Err(tine_owner::write::refused(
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

pub(super) fn graph_load_failed(e: tine_store::LoadError) -> ErrorBody {
    verbs::graph_load_failed(debug_log, e)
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
