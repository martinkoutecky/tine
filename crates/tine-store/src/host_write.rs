//! Feature page writes run as operations on the binding's page host.
//! Every writer needs a running host and uses `operation`.
//! Each refusal's in-scope scenario: `docs/storage-contract.md` I-8, row
//! `tine-store::host_write`.

use crate::io_error::{retry_on_conflict, why_error, CheckRefused, MergeRefused, RealizationError};
use crate::{ApplyRefusal, HostOp, Input, PageHost};
use std::borrow::Cow;
use std::io;
use tine_names::PageId;

#[path = "host_write_messages.gen.rs"]
mod messages;

/// The pages among `files`, for a writer whose key set is its arguments.
pub fn pages<'a>(
    store: &crate::Store,
    files: impl IntoIterator<Item = &'a tine_names::FileId>,
) -> Vec<PageId> {
    files
        .into_iter()
        .filter_map(|file| store.as_page(file))
        .collect()
}

/// The host is busy. Supply the operation's name when the caller knows it.
pub fn busy(operation: Option<&'static str>) -> io::Error {
    io::Error::new(io::ErrorKind::WouldBlock, FeatureRefusal::Busy(operation))
}

/// An unsaved-input diagnostic for the CLI. A graph-wide flush may have
/// no page label. Formats the supplied label without reading the graph.
pub fn unsaved_in_app(page: Option<&str>) -> String {
    std::fmt::from_fn(|f| messages::unsaved_in_app(f, page)).to_string()
}

/// Unsaved input refused a rename; keep the chosen page label for the window.
pub fn rename_unsaved(name: String) -> io::Error {
    io::Error::new(
        io::ErrorKind::WouldBlock,
        FeatureRefusal::RenameUnsaved(name),
    )
}

/// Keep the feature refusal's type for callers that know more about the page.
#[derive(Debug)]
enum FeatureRefusal {
    Replan,
    Busy(Option<&'static str>),
    PlanningBusy(String),
    Unsaved {
        participant: PageId,
        spelling: PageId,
    },
    RenameUnsaved(String),
    DraftFailed(&'static str),
}

impl std::fmt::Display for FeatureRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Replan => f.write_str("concurrent graph write"),
            Self::Busy(operation) => messages::busy(f, *operation),
            Self::PlanningBusy(message) => f.write_str(message),
            Self::Unsaved { spelling, .. } => messages::unsaved(f, spelling.as_str(), false),
            Self::RenameUnsaved(page) => messages::unsaved(f, page, true),
            Self::DraftFailed(what) => write!(
                f,
                "{} could not be recorded; nothing changed.",
                capitalized(what)
            ),
        }
    }
}
impl std::error::Error for FeatureRefusal {}

fn feature_refusal(error: &io::Error) -> Option<&FeatureRefusal> {
    error.get_ref()?.downcast_ref()
}

/// The operation was refused because its draft could not be recorded.
pub fn draft_failed(error: &io::Error) -> bool {
    matches!(feature_refusal(error), Some(FeatureRefusal::DraftFailed(_)))
}

/// The feature operation's own page ID for the refused participant.
pub fn unsaved_page(error: &io::Error) -> Option<&PageId> {
    match feature_refusal(error) {
        Some(FeatureRefusal::Unsaved { participant, .. }) => Some(participant),
        _ => None,
    }
}

/// Contextualize a rename's host refusal. Fetch the page label only when the
/// host reports unsaved input. All other errors pass through.
pub fn rename_refusal(error: io::Error, unsaved: impl FnOnce(&str) -> io::Error) -> io::Error {
    match feature_refusal(&error) {
        Some(FeatureRefusal::Busy(_) | FeatureRefusal::PlanningBusy(_)) => busy(Some("rename")),
        Some(FeatureRefusal::Unsaved { spelling, .. }) => unsaved(spelling.as_str()),
        _ => error,
    }
}

/// Preflight conflicts consume the same bounded retry as admission's Changed.
/// Other Why values keep the refusal mapping of a non-page transaction.
pub fn plan(tx: crate::PagePlan<'_>) -> io::Result<HostOp> {
    tx.plan().map_err(|why| match why {
        crate::Why::Conflict { .. } => {
            io::Error::new(io::ErrorKind::WouldBlock, FeatureRefusal::Replan)
        }
        crate::Why::Failed(error) if error.kind == io::ErrorKind::WouldBlock => {
            io::Error::new(error.kind, FeatureRefusal::PlanningBusy(error.message))
        }
        why => why_error(why),
    })
}

#[cfg(any(test, feature = "test-faults"))]
thread_local! {
    /// Run once on this thread between `operation`'s flush and its first plan (tests only).
    pub static AFTER_FLUSH: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        std::cell::RefCell::new(None);
}

/// A feature's write as one host operation (host-only-writer P2, DESIGN
/// §3.1), planned from the store, under the writer's `input` policy, which
/// the operation carries. `plan` reads and computes the operation, or None
/// when there is nothing to write; the host applies it, and a page that
/// changed since the plan replans, as a store conflict does, `exhausted`
/// after four tries. `what` names the change in messages.
///
/// `Flush` saves the unsaved input of `pages`, the pages the writer expects
/// to touch, before the first plan: store reads answer saved bytes, so a
/// page that exists only as typed input would plan as absent (REVIEW P2). A
/// plan that names a page outside the saved set saves that one too and
/// plans again. `Refuse` saves nothing: unsaved input on a planned page
/// refuses the operation (`apply`). Finding B: no message claims more than
/// its evidence.
pub fn operation(
    host: &PageHost,
    input: Input,
    pages: &[PageId],
    what: &'static str,
    exhausted: &'static str,
    mut plan: impl FnMut() -> io::Result<Option<HostOp>>,
) -> io::Result<()> {
    let fail = |refusal| refusal_error(refusal, what);
    let mut saved: Vec<PageId> = Vec::new();
    if input == Input::Flush {
        host.flush_input(pages).map_err(fail)?;
        saved.extend_from_slice(pages);
    }
    #[cfg(any(test, feature = "test-faults"))]
    if let Some(run) = AFTER_FLUSH.with(|hook| hook.borrow_mut().take()) {
        run();
    }
    retry_on_conflict(exhausted, || {
        let planned = match plan() {
            Err(error) if matches!(feature_refusal(&error), Some(FeatureRefusal::Replan)) => {
                return Ok(None)
            }
            result => result?,
        };
        let Some(mut op) = planned else {
            return Ok(Some(()));
        };
        op.policy = input;
        if input == Input::Flush {
            let unsaved: Vec<PageId> = (op.pages.iter())
                .map(|(page, ..)| page.clone())
                .filter(|page| !saved.contains(page))
                .collect();
            if !unsaved.is_empty() {
                host.flush_input(&unsaved).map_err(fail)?;
                saved.extend(unsaved);
                return Ok(None);
            }
        }
        match host.apply(op) {
            Ok(()) => Ok(Some(())),
            Err(ApplyRefusal::Changed) => Ok(None),
            Err(refusal) => Err(fail(refusal)),
        }
    })
}

fn refusal_error(refusal: ApplyRefusal, what: &'static str) -> io::Error {
    let error = |kind, message: String| io::Error::new(kind, message);
    match refusal {
        // Only an applied operation's pages change; `operation` replans.
        ApplyRefusal::Changed => error(
            io::ErrorKind::WouldBlock,
            format!(
                "{} raced another change; nothing changed.",
                capitalized(what)
            ),
        ),
        ApplyRefusal::Unsaved { participant, spelling } => io::Error::new(
            io::ErrorKind::WouldBlock,
            FeatureRefusal::Unsaved { participant, spelling },
        ),
        // Another operation, a rename or a path lock held the
        // pages past OPERATION_WAIT, or a rename held them past a flush's
        // deadline: not only a rename.
        ApplyRefusal::Busy => busy(Some(what)),
        ApplyRefusal::Refused => error(
            io::ErrorKind::Other,
            format!("Tine could not run {what}; nothing changed."),
        ),
        ApplyRefusal::DraftFailed => io::Error::new(
            io::ErrorKind::Other,
            FeatureRefusal::DraftFailed(what),
        ),
        ApplyRefusal::Unwritten(page) => error(
            io::ErrorKind::WouldBlock,
            format!(
                "“{}” could not be written; {what} finishes once it can be.",
                page.as_str()
            ),
        ),
        ApplyRefusal::Superseded(page) => error(
            io::ErrorKind::Other,
            format!(
                "“{}” changed before {what} finished; your later edit stands.",
                page.as_str()
            ),
        ),
        ApplyRefusal::Uncertain => error(
            io::ErrorKind::TimedOut,
            format!("Couldn't confirm {what} yet; Tine keeps trying to finish it."),
        ),
        ApplyRefusal::SpellingIncomplete => error(
            io::ErrorKind::TimedOut,
            "The file name may already be changed; the text change is not confirmed. Save or discard any pending edits, then open Rename and rename again to the intended name. If the page already shows that name, check its text before retrying. If the page is missing, reopen the graph: Tine finishes the rename when it opens.".into(),
        ),
    }
}

/// The check that blocked a rewrite, including internal merge writer faults
/// that are presented as a failed P2 check. No page reads.
pub fn rewrite_check(error: &io::Error) -> Option<Cow<'_, CheckRefused>> {
    CheckRefused::of(error)
        .map(Cow::Borrowed)
        .or_else(|| MergeRefused::of(error)?.check_refused().map(Cow::Owned))
}

/// Store rewrite refusal data for the window's localized explanation.
/// The adapter owns the reply envelope. No page reads.
pub fn rewrite_refusal(error: &io::Error) -> Option<serde_json::Value> {
    use serde_json::json;
    use RealizationError as M;
    match feature_refusal(error) {
        Some(FeatureRefusal::Busy(Some("rename"))) => {
            return Some(json!({"kind": "pageWriteBusy"}))
        }
        Some(FeatureRefusal::RenameUnsaved(page)) => {
            return Some(json!({"kind": "pageWriteUnsaved", "page": page}));
        }
        _ => {}
    }
    if let Some(check) = rewrite_check(error) {
        return Some(json!({
            "kind": "checkRefused", "guarantee": check.guarantee, "file": check.file
        }));
    }
    let merge = MergeRefused::of(error)?;
    let kind = match &merge.reason {
        M::HeaderChildren => "headerChildren",
        M::HiddenOccurrence => "hiddenOccurrence",
        M::SurvivorIdentity => "survivorIdentity",
        M::BodyLaw => "bodyLayout",
        M::IndentedBody => "indentedBody",
        M::DirectiveEscape => "directiveEscape",
        M::MissingNativeNameRange { declaration } => {
            return Some(
                json!({"kind": "aliasSpelling", "file": merge.file, "alias": declaration}),
            );
        }
        M::Trace(tine_core::text_trace::TraceError::TitleIdentity) => "titleIdentity",
        M::Trace(_) | M::FusedLineEnding => return None,
    };
    Some(json!({"kind": kind, "file": merge.file}))
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn incomplete_spelling_reports_entry_first_changes_and_an_ordinary_retry() {
        let err = refusal_error(ApplyRefusal::SpellingIncomplete, "the rename");
        let message = err.to_string();
        assert!(message.contains("file name may already be changed"));
        assert!(message.contains("text change is not confirmed"));
        assert!(message.contains("rename again to the intended name"));
        assert!(!message.contains("nothing changed"));
        assert!(!message.contains("keeps trying"));
        // A case-sensitive rename still has a drafted entry operation.
        let ordinary = refusal_error(ApplyRefusal::Uncertain, "the rename");
        assert!(ordinary
            .to_string()
            .contains("Tine keeps trying to finish it"));
    }

    #[test]
    fn busy_host_rename_uses_the_shared_retry_message() {
        let err = rename_refusal(
            refusal_error(ApplyRefusal::Busy, "the rename"),
            |_| unreachable!(),
        );
        assert_eq!(err.kind(), io::ErrorKind::WouldBlock);
        assert_eq!(
            err.to_string(),
            "Tine is still finishing another change to these pages, so the rename did not start. Try again in a moment."
        );
        assert_eq!(
            rewrite_refusal(&err),
            Some(serde_json::json!({"kind": "pageWriteBusy"}))
        );
        assert_eq!(refusal_error(ApplyRefusal::Busy, "the merge").to_string(),
            "Tine is still finishing another change to these pages, so the merge did not start. Try again in a moment.");
    }

    #[test]
    fn unsaved_renamed_page_names_the_operation_in_the_shared_retry_message() {
        let err = rename_unsaved("Draft".to_owned());
        assert_eq!(err.kind(), io::ErrorKind::WouldBlock);
        assert_eq!(
            err.to_string(),
            "“Draft” has changes Tine could not save. Save or discard them, then try the rename again."
        );
        assert_eq!(
            rewrite_refusal(&err),
            Some(serde_json::json!({"kind": "pageWriteUnsaved", "page": "Draft"}))
        );
    }

    #[test]
    fn unsaved_input_exposes_the_participant_and_displays_the_live_spelling() {
        let participant = PageId::from("pages/Plan.md");
        let error = refusal_error(
            ApplyRefusal::Unsaved {
                participant: participant.clone(),
                spelling: PageId::from("pages/alias/Plan.md"),
            },
            "the merge",
        );
        assert_eq!(error.kind(), io::ErrorKind::WouldBlock);
        assert_eq!(unsaved_page(&error), Some(&participant));
        assert_eq!(
            error.to_string(),
            "“pages/alias/Plan.md” has changes Tine could not save. Save or discard them, then try again."
        );
    }
}
