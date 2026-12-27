//! A transaction's outcome as the caller's I/O error.
use crate::TxOutcome;
use std::io;
use tine_store::io_error::IncompleteTransaction;
use tine_store::Why;

pub(crate) fn planning_busy() -> io::Error {
    crate::feature_refusal::FeatureRefusal::busy(None)
}

/// Preserve the original transaction refusal and every rollback/publication
/// failure location so callers can inspect disk before retrying.
pub fn tx_error(outcome: TxOutcome) -> io::Result<Vec<crate::StepResult>> {
    match outcome {
        TxOutcome::Committed { steps, .. } => Ok(steps),
        TxOutcome::PublicationIncomplete { files, .. } => Err(io::Error::other(IncompleteTransaction::Publication(format!(
            "disk write applied but final state could not be published for {}; inspect disk before retrying",
            <[&str]>::join(&files.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ", ")
        )))),
        TxOutcome::Overtaken { file, disk } => Err(io::Error::new(
            io::ErrorKind::WouldBlock,
            format!(
                "another program {} {} at the same moment, so Tine's version is not in it",
                if disk.is_some() { "wrote" } else { "removed" },
                file.as_str()
            ),
        )),
        TxOutcome::NotCommitted { why, rollback, publication_errors, .. } => {
            if !rollback.undo_failed.is_empty() {
                let failed: Vec<String> = rollback
                    .undo_failed
                    .iter()
                    .map(|(file, error)| {
                        format!("{} ({:?}: {})", file.as_str(), error.kind, error.message)
                    })
                    .collect();
                let failed = <[String]>::join(&failed, ", ");
                let recovery: Vec<&str> = rollback
                    .kept_external
                    .iter()
                    .filter_map(|(_, location)| location.as_ref())
                    .map(|file| file.as_str())
                    .collect();
                let recovery = <[&str]>::join(&recovery, ", ");
                let publication = if publication_errors.is_empty() {
                    String::new()
                } else {
                    format!(
                        "; publication failed for {}",
                        <[String]>::join(&publication_errors
                            .iter()
                            .map(|(file, error)| format!("{} ({:?}: {})", file.as_str(), error.kind, error.message))
                            .collect::<Vec<_>>(), ", ")
                    )
                };
                return Err(io::Error::other(IncompleteTransaction::Rollback(format!(
                    "undo failed for {failed}; recovery: {recovery}{publication}; original: {why:?}; inspect disk before retrying"
                ))));
            }
            if !publication_errors.is_empty() {
                return Err(io::Error::other(IncompleteTransaction::Publication(format!(
                    "transaction refused ({why:?}); final state could not be published for {}; inspect disk before retrying",
                    <[String]>::join(&publication_errors
                        .iter()
                        .map(|(file, error)| format!("{} ({:?}: {})", file.as_str(), error.kind, error.message))
                        .collect::<Vec<_>>(), ", ")
                ))));
            }
            Err(std::io::Error::from(why))
        }
    }
}

fn is_conflict(outcome: &TxOutcome) -> bool {
    matches!(outcome, TxOutcome::NotCommitted {
        why: Why::Conflict { .. }, rollback, publication_errors, ..
    } if rollback.undo_failed.is_empty() && publication_errors.is_empty())
        // A file that is gone is no version to start again from: a retry would
        // take the reader's empty default for its text (`config.edn`).
        || matches!(outcome, TxOutcome::Overtaken { disk: Some(_), .. })
}

/// Interpret a commit as success, retryable conflict, or an I/O error.
pub fn commit_retry(outcome: TxOutcome) -> io::Result<bool> {
    if is_conflict(&outcome) {
        Ok(false)
    } else {
        tx_error(outcome).map(|_| true)
    }
}
