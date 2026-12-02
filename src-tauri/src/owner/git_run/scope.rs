//! The run scope: which git run the current write verb belongs to, and the hooks a write calls inside it.

use serde_json::{json, Value};
use tine_names::PageId;

use super::{check_page, commit_write, reason_of, RunCtx};
use crate::state::GraphSlot;
use tine_owner::wire::ErrorBody;

thread_local! {
    /// The git run the current write verb belongs to (set by the verb
    /// dispatcher for the duration of one verb), with the verb's commit subject.
    static RUN: std::cell::RefCell<Option<(RunCtx, String)>> =
        const { std::cell::RefCell::new(None) };
}

/// A run write that starts once the app is exiting could be cut between its save
/// and its commit, and `tine run revert` would then miss it: `refused:quitting`,
/// nothing saved (threat: quit or crash between the two, audit L9-11).
pub(super) fn refuse_while_quitting(exiting: bool) -> Result<(), ErrorBody> {
    if exiting {
        return Err(tine_owner::write::refused(
            "quitting",
            None,
            "Tine is quitting; nothing was saved. Retry once it has restarted.",
        ));
    }
    Ok(())
}

/// Run `verb` with its writes committed to the graph's git repository as
/// part of `run`.
pub(in crate::owner) fn in_run<T>(
    run: Option<RunCtx>,
    subject: &str,
    verb: impl FnOnce() -> T,
) -> T {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            RUN.with(|r| r.borrow_mut().take());
        }
    }
    RUN.with(|r| *r.borrow_mut() = run.map(|run| (run, subject.to_string())));
    let _reset = Reset;
    verb()
}

/// Commit a successful write when it belongs to a run. A commit that fails
/// does not undo the saved write: the reply says so under `git`.
pub(in crate::owner) fn commit_if_in_run(
    slot: &GraphSlot,
    page: &PageId,
    old: Option<&[u8]>,
    new: Option<&[u8]>,
    reply: &mut Value,
) {
    let Some((run, subject)) = RUN.with(|r| r.borrow().clone()) else {
        return;
    };
    let git = match commit_write(slot, &run, page, &subject, old, new) {
        Ok(done) => done.to_json(),
        Err(error) => json!({
            "committed": false,
            "error": reason_of(&error),
            "message": error.message,
        }),
    };
    if let Some(reply) = reply.as_object_mut() {
        reply.insert("git".into(), git);
    }
}

pub(in crate::owner) fn before_write(slot: &GraphSlot, page: &PageId) -> Result<(), ErrorBody> {
    if RUN.with(|r| r.borrow().is_some()) {
        check_page(slot, page)?;
    }
    Ok(())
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
        assert_eq!(reason_of(&error), "refused:quitting");
    }
}
