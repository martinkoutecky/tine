//! Feature page writes run as operations on the binding's page host.
//! Every writer needs a running host and uses `operation`.
//! Each refusal's in-scope scenario: `docs/storage-contract.md` I-8, row
//! `tine-pagehost::host_write`.

use crate::{ApplyRefusal, PageHost};
use std::borrow::Cow;
use std::io;
use tine_engine::{HostOp, Input};
use tine_names::PageId;
use tine_store::feature_refusal::{capitalized, FeatureRefusal};
use tine_store::io_error::{CheckRefused, MergeRefused, RealizationError};

/// A complete attempt, including rediscovery of participants before any flush.
/// Only the outer budget consumes a change of scope. An inner host retry keeps
/// the original input policy and saved set.
pub struct Attempt(());

impl Attempt {
    /// Exhaustion of rename.
    pub const RENAME: &'static str = "page changed repeatedly during rename";
    /// Exhaustion of rescue.
    pub const RESCUE: &'static str = "page changed repeatedly during rescue";
    /// Exhaustion of merge.
    pub const MERGE: &'static str = "pages changed repeatedly during merge";
    /// Exhaustion of journal trash.
    pub const JOURNAL_TRASH: &'static str = "journal changed repeatedly during trash";
    /// Exhaustion of config.
    pub const CONFIG: &'static str = "config changed repeatedly during update";
    /// Exhaustion of settings.
    pub const SETTINGS: &'static str = "config.edn changed repeatedly during rename";
    /// Exhaustion of css.
    pub const CSS: &'static str = "custom.css changed repeatedly during creation";
    /// Exhaustion of asset.
    pub const ASSET: &'static str = "asset changed repeatedly during trash";
    /// Exhaustion of crop.
    pub const CROP: &'static str = "PDF area image changed repeatedly during save";
    /// Exhaustion of rollback.
    pub const ROLLBACK: &'static str = "PDF area image changed repeatedly during rollback";
    /// Exhaustion of sidecar.
    pub const SIDECAR: &'static str = "highlight sidecar changed repeatedly during update";
    /// Exhaustion of copy.
    pub const COPY: &'static str = "conflict copy changed repeatedly during trash";

    /// Retry a full read and write only on our own stale evidence.
    pub fn run<T>(
        exhausted: &'static str,
        mut f: impl FnMut(&Self) -> io::Result<T>,
    ) -> io::Result<T> {
        retry(exhausted, true, || f(&Self(())).map(Some))
    }

    /// A mismatch at a scope boundary restarts discovery, not the inner host plan.
    pub fn check<T: PartialEq>(&self, before: T, now: T) -> io::Result<()> {
        if before == now {
            Ok(())
        } else {
            Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                FeatureRefusal::Rediscover,
            ))
        }
    }

    /// Commit exactly one non-page change. Only a clean conflict can retry.
    pub fn commit(&self, tx: tine_engine::OneChange<'_>) -> io::Result<()> {
        self.check(true, tine_engine::io_error::commit_retry(tx.commit())?)
    }
}

impl crate::HostInputs {
    /// Compare to the post-walk revision, with live config and inputs checked lazily.
    pub fn reusable(
        &self,
        host: &PageHost,
        store: &tine_store::Store,
        walked: &tine_store::PlanView,
        graph: &tine_store::WholeGraph,
        config: &tine_store::ConfigState,
    ) -> bool {
        store
            .host_seam()
            .matches_view(walked.rev(), graph.rev(), &config.config)
            && host.inputs().is_ok_and(|now| now == *self)
    }
}

// Host write attempts on this thread: the bound a test counts.
#[cfg(any(test, feature = "test-faults"))]
thread_local! {
    /// Number of retry attempts made on this thread.
    pub static ATTEMPTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

// Outer attempts rebuild their scope. A host operation can only replan within it.
fn retry<T>(
    exhausted: &'static str,
    outer: bool,
    mut next: impl FnMut() -> io::Result<Option<T>>,
) -> io::Result<T> {
    use FeatureRefusal::{Rediscover, Replan};
    for _ in 0..4 {
        #[cfg(any(test, feature = "test-faults"))]
        ATTEMPTS.with(|n| n.set(n.get() + 1));
        match next() {
            Ok(Some(value)) => return Ok(value),
            Ok(None) => continue,
            Err(e) => match FeatureRefusal::of(&e) {
                Some(Replan) => continue,
                Some(Rediscover) if outer => continue,
                _ => return Err(e),
            },
        }
    }
    Err(io::Error::new(io::ErrorKind::WouldBlock, exhausted))
}

/// The pages among `files`, for a writer whose key set is its arguments.
pub fn pages<'a>(
    store: &tine_store::Store,
    files: impl IntoIterator<Item = &'a tine_names::FileId>,
) -> Vec<PageId> {
    files
        .into_iter()
        .filter_map(|file| store.as_page(file))
        .collect()
}

/// Preflight conflicts consume the same bounded retry as admission's Changed.
/// Other Why values keep the refusal mapping of a non-page transaction.
pub fn plan(tx: tine_engine::PagePlan<'_>) -> io::Result<HostOp> {
    tx.plan().map_err(|why| match why {
        tine_store::Why::Conflict { .. } => {
            io::Error::new(io::ErrorKind::WouldBlock, FeatureRefusal::Replan)
        }
        tine_store::Why::Failed(error) if error.kind == io::ErrorKind::WouldBlock => {
            io::Error::new(error.kind, FeatureRefusal::PlanningBusy(error.message))
        }
        why => std::io::Error::from(why),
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
    operation_with_inputs(host, input, pages, what, exhausted, || {
        plan().map(|op| op.map(|op| (op, None)))
    })
}

/// Variant of [`operation`] carrying an optional [`crate::HostInputs`] guard.
pub fn operation_with_inputs(
    host: &PageHost,
    input: Input,
    pages: &[PageId],
    what: &'static str,
    exhausted: &'static str,
    mut plan: impl FnMut() -> io::Result<Option<(HostOp, Option<crate::HostInputs>)>>,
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
    retry(exhausted, false, || {
        let Some((mut op, inputs)) = plan()? else {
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
        match host.apply_with_inputs(op, inputs) {
            Ok(()) => Ok(Some(())),
            Err(ApplyRefusal::Changed) => Ok(None),
            Err(refusal) => Err(fail(refusal)),
        }
    })
}

/// Canonical recovery guidance when a rename's file-spelling step may already
/// have completed while its text write is unconfirmed (GS1).
pub fn spelling_incomplete(refusal: &ApplyRefusal) -> Option<&'static str> {
    matches!(refusal, ApplyRefusal::SpellingIncomplete).then_some(
        "The file name may already be changed; the text change is not confirmed. Save or discard any pending edits, then open Rename and rename again to the intended name. If the page already shows that name, check its text before retrying. If the page is missing, reopen the graph: Tine finishes the rename when it opens.",
    )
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
        ApplyRefusal::Unsaved {
            participant,
            spelling,
        } => io::Error::new(
            io::ErrorKind::WouldBlock,
            FeatureRefusal::Unsaved {
                participant,
                spelling,
            },
        ),
        // Another operation, a rename or a path lock held the
        // pages past OPERATION_WAIT, or a rename held them past a flush's
        // deadline: not only a rename.
        ApplyRefusal::Busy => FeatureRefusal::busy(Some(what)),
        ApplyRefusal::Refused => error(
            io::ErrorKind::Other,
            format!("Tine could not run {what}; nothing changed."),
        ),
        ApplyRefusal::DraftFailed => {
            io::Error::new(io::ErrorKind::Other, FeatureRefusal::DraftFailed(what))
        }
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
        refusal @ ApplyRefusal::SpellingIncomplete => error(
            io::ErrorKind::TimedOut,
            spelling_incomplete(&refusal).unwrap_or_default().into(),
        ),
    }
}

/// The check that blocked a rewrite, including internal merge writer faults
/// that are presented as a failed P2 check. No page reads.
pub fn rewrite_failure(error: &io::Error) -> Option<Result<Cow<'_, CheckRefused>, &MergeRefused>> {
    if let Some(check) = CheckRefused::of(error) {
        return Some(Ok(Cow::Borrowed(check)));
    }
    let merge = MergeRefused::of(error)?;
    Some(merge.check_refused().map(Cow::Owned).ok_or(merge))
}

/// Why the page host or the read-back check refused a rename or merge, as the
/// window words it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum HostRefusal {
    PageWriteBusy,
    PageWriteUnsaved { page: String },
    CheckRefused(CheckRefused),
    HeaderChildren { file: String },
    HiddenOccurrence { file: String },
    SurvivorIdentity { file: String },
    TitleIdentity { file: String },
    BodyLayout { file: String },
    IndentedBody { file: String },
    DirectiveEscape { file: String },
    AliasSpelling { file: String, alias: String },
}

impl HostRefusal {
    /// No page reads.
    pub fn of(error: &io::Error) -> Option<Self> {
        use RealizationError as M;
        match FeatureRefusal::of(error) {
            Some(FeatureRefusal::Busy(Some("rename"))) => return Some(Self::PageWriteBusy),
            Some(FeatureRefusal::RenameUnsaved(page)) => {
                return Some(Self::PageWriteUnsaved { page: page.clone() })
            }
            _ => {}
        }
        let merge = match rewrite_failure(error)? {
            Ok(check) => return Some(Self::CheckRefused(check.into_owned())),
            Err(merge) => merge,
        };
        let file = merge.file.clone();
        Some(match &merge.reason {
            M::HeaderChildren => Self::HeaderChildren { file },
            M::HiddenOccurrence => Self::HiddenOccurrence { file },
            M::SurvivorIdentity => Self::SurvivorIdentity { file },
            M::BodyLaw => Self::BodyLayout { file },
            M::IndentedBody => Self::IndentedBody { file },
            M::DirectiveEscape => Self::DirectiveEscape { file },
            M::MissingNativeNameRange { declaration } => Self::AliasSpelling {
                file,
                alias: declaration.clone(),
            },
            M::Trace(tine_text::text_trace::TraceError::TitleIdentity) => {
                Self::TitleIdentity { file }
            }
            M::Trace(_) | M::FusedLineEnding => return None,
        })
    }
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
        let err = FeatureRefusal::rename_refusal(
            refusal_error(ApplyRefusal::Busy, "the rename"),
            |_| unreachable!(),
        );
        assert_eq!(err.kind(), io::ErrorKind::WouldBlock);
        assert_eq!(
            err.to_string(),
            "Tine is still finishing another change to these pages, so the rename did not start. Try again in a moment."
        );
        assert_eq!(HostRefusal::of(&err), Some(HostRefusal::PageWriteBusy));
        assert_eq!(refusal_error(ApplyRefusal::Busy, "the merge").to_string(),
            "Tine is still finishing another change to these pages, so the merge did not start. Try again in a moment.");
    }

    #[test]
    fn unsaved_renamed_page_names_the_operation_in_the_shared_retry_message() {
        let err = FeatureRefusal::rename_unsaved("Draft".to_owned());
        assert_eq!(err.kind(), io::ErrorKind::WouldBlock);
        assert_eq!(
            err.to_string(),
            "“Draft” has changes Tine could not save. Save or discard them, then try the rename again."
        );
        assert_eq!(
            HostRefusal::of(&err),
            Some(HostRefusal::PageWriteUnsaved {
                page: "Draft".into()
            })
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
        assert_eq!(FeatureRefusal::unsaved_page(&error), Some(&participant));
        assert_eq!(
            error.to_string(),
            "“pages/alias/Plan.md” has changes Tine could not save. Save or discard them, then try again."
        );
    }

    #[test]
    fn attempt_and_operation_do_not_retry_ordinary_would_block_or_planning_busy() {
        use std::sync::Arc;

        // Plain WouldBlock must never be retried by Attempt::run.
        ATTEMPTS.with(|n| n.set(0));
        let err = Attempt::run(Attempt::CONFIG, |_| -> io::Result<()> {
            Err(io::Error::new(io::ErrorKind::WouldBlock, "ordinary busy"))
        })
        .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::WouldBlock);
        assert_eq!(err.to_string(), "ordinary busy");
        assert_eq!(ATTEMPTS.with(|n| n.get()), 1);

        // Typed Busy and PlanningBusy must not retry either.
        ATTEMPTS.with(|n| n.set(0));
        let err = Attempt::run(Attempt::RENAME, |_| -> io::Result<()> {
            Err(FeatureRefusal::busy(Some("rename")))
        })
        .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::WouldBlock);
        assert_eq!(ATTEMPTS.with(|n| n.get()), 1);

        ATTEMPTS.with(|n| n.set(0));
        let err = Attempt::run(Attempt::SIDECAR, |_| -> io::Result<()> {
            Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                FeatureRefusal::PlanningBusy("planning busy".into()),
            ))
        })
        .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::WouldBlock);
        assert_eq!(err.to_string(), "planning busy");
        assert_eq!(ATTEMPTS.with(|n| n.get()), 1);

        // Inside host_write::operation, neither plain WouldBlock nor Rediscover retries.
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("graph");
        std::fs::create_dir_all(root.join("pages")).unwrap();
        let store = Arc::new(
            tine_store::Store::open(&root, Default::default())
                .unwrap()
                .0,
        );
        store.whole_graph().unwrap();
        let app = tempfile::tempdir().unwrap();
        let host = PageHost::start_for_tests(&store, app.path()).unwrap();

        ATTEMPTS.with(|n| n.set(0));
        let err = operation(
            &host,
            Input::Refuse,
            &[],
            "the test",
            Attempt::RENAME,
            || Err(io::Error::new(io::ErrorKind::WouldBlock, "ordinary busy")),
        )
        .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::WouldBlock);
        assert_eq!(err.to_string(), "ordinary busy");
        assert_eq!(ATTEMPTS.with(|n| n.get()), 1);

        ATTEMPTS.with(|n| n.set(0));
        let err = operation(
            &host,
            Input::Refuse,
            &[],
            "the test",
            Attempt::RENAME,
            || {
                Attempt(()).check(1, 2)?;
                Ok(None)
            },
        )
        .unwrap_err();
        assert!(matches!(
            FeatureRefusal::of(&err),
            Some(FeatureRefusal::Rediscover)
        ));
        assert_eq!(ATTEMPTS.with(|n| n.get()), 1);

        drop(host);
        store.close();
    }

    #[test]
    fn attempt_commit_retries_staged_non_page_conflict_and_exhausts_cleanly() {
        use tine_engine::WriteEngine;

        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("graph");
        std::fs::create_dir_all(root.join("assets")).unwrap();
        std::fs::write(root.join("assets/note.txt"), b"v0").unwrap();
        let store = tine_store::Store::open(&root, Default::default())
            .unwrap()
            .0;
        let id = store.file_id(tine_store::Area::Assets, "note.txt").unwrap();

        // Single staged non-page conflict: retries once and commits on try 2.
        let mut raced = false;
        ATTEMPTS.with(|n| n.set(0));
        Attempt::run(Attempt::ASSET, |attempt| {
            let (_, rev) = store.read(&id, None).unwrap();
            let tx = store.transaction(None).replace(&id, rev, b"ours".to_vec());
            if !raced {
                raced = true;
                std::fs::write(root.join("assets/note.txt"), b"external").unwrap();
            }
            attempt.commit(tx)
        })
        .unwrap();
        assert_eq!(ATTEMPTS.with(|n| n.get()), 2);
        assert_eq!(
            std::fs::read(root.join("assets/note.txt")).unwrap(),
            b"ours"
        );

        // Four consecutive clean conflicts exhaust with WouldBlock and exact text.
        let mut step = 0usize;
        ATTEMPTS.with(|n| n.set(0));
        let err = Attempt::run(Attempt::ASSET, |attempt| {
            let (_, rev) = store.read(&id, None).unwrap();
            let tx = store.transaction(None).replace(&id, rev, b"never".to_vec());
            step += 1;
            std::fs::write(root.join("assets/note.txt"), format!("ext{step}")).unwrap();
            attempt.commit(tx)
        })
        .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::WouldBlock);
        assert_eq!(err.to_string(), Attempt::ASSET);
        assert_eq!(ATTEMPTS.with(|n| n.get()), 4);
        assert_eq!(
            std::fs::read(root.join("assets/note.txt")).unwrap(),
            b"ext4"
        );
        store.close();
    }

    #[test]
    fn inner_operation_exhaustion_does_not_restart_outer_attempt() {
        use std::sync::Arc;
        use tine_engine::WriteEngine;

        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("graph");
        std::fs::create_dir_all(root.join("pages")).unwrap();
        std::fs::write(root.join("pages/a.md"), "- body\n").unwrap();
        let store = Arc::new(
            tine_store::Store::open(&root, Default::default())
                .unwrap()
                .0,
        );
        store.whole_graph().unwrap();
        let app = tempfile::tempdir().unwrap();
        let host = PageHost::start_for_tests(&store, app.path()).unwrap();
        let id = store.file_id(tine_store::Area::Pages, "a.md").unwrap();
        let stale = tine_store::FileRev::from_bytes(b"- stale\n");

        let mut outer_runs = 0usize;
        let mut inner_plans = 0usize;
        ATTEMPTS.with(|n| n.set(0));
        let err = Attempt::run(Attempt::RENAME, |_attempt| {
            outer_runs += 1;
            operation(
                &host,
                Input::Refuse,
                &[],
                "the rename",
                Attempt::RENAME,
                || {
                    inner_plans += 1;
                    let mut tx = store.page_plan(Some(tine_store::EditKind::DeletePage));
                    tx.trash(&id, stale.clone(), tine_engine::TrashIf::Any);
                    plan(tx).map(Some)
                },
            )
        })
        .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::WouldBlock);
        assert_eq!(err.to_string(), Attempt::RENAME);
        assert_eq!(outer_runs, 1, "inner exhaustion must not restart outer");
        assert_eq!(inner_plans, 4, "inner operation tries four times");
        assert_eq!(ATTEMPTS.with(|n| n.get()), 1 + 4);
        assert_eq!(
            std::fs::read_to_string(root.join("pages/a.md")).unwrap(),
            "- body\n"
        );

        drop(host);
        store.close();
    }
}
