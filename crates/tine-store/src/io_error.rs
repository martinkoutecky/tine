//! Map store outcomes to I/O errors and decide which conflicts can be retried.

use crate::{Refusal, StoreError, TxOutcome, Why};
use std::io;
use tine_core::text_trace::TraceError;

/// Convert a store operation failure to an I/O error.
pub fn store_error(error: StoreError) -> io::Error {
    match error {
        StoreError::NotFound(_) => io::Error::from(io::ErrorKind::NotFound),
        StoreError::InvalidTarget(message) => io::Error::new(io::ErrorKind::InvalidInput, message),
        StoreError::PageSource(message) => io::Error::new(io::ErrorKind::InvalidInput, message),
        StoreError::StreamSymlink(file) => io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("symlink:{}", file.as_str()),
        ),
        StoreError::Undecodable => crate::not_utf8(),
        StoreError::Unparseable(message) => io::Error::new(io::ErrorKind::InvalidData, message),
        StoreError::TooLarge { .. } => io::Error::new(io::ErrorKind::InvalidData, "file too large"),
        StoreError::Io(error) => error.into(),
        StoreError::Closed => io::Error::new(io::ErrorKind::BrokenPipe, "store closed"),
    }
}

/// An incomplete transaction after disk failure. Its fixed wire family and
/// recovery evidence survive native adapters; ordinary I/O messages need not be
/// exposed. Inspection/display costs O(1)/O(detail bytes), with no graph work.
#[derive(Debug)]
pub enum IncompleteTransaction {
    /// The transaction could not undo all disk changes.
    Rollback(String),
    /// The final disk state could not be published.
    Publication(String),
}
impl std::fmt::Display for IncompleteTransaction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (family, detail) = match self {
            Self::Rollback(detail) => ("rollback-incomplete", detail),
            Self::Publication(detail) => ("publication-incomplete", detail),
        };
        write!(f, "{family}: {detail}")
    }
}
impl std::error::Error for IncompleteTransaction {}

/// A write refused because `logseq/config.edn` could not be read, which keeps
/// the graph read-only ([`Refusal::ConfigUnreadable`]). The
/// refusal's type survives native adapters as the fixed wire family
/// `config-unreadable`, and the read error follows it for logs and the CLI; the
/// window shows its own catalog sentence for the family, never the detail.
/// After a partial operation ([`after_partial`]) it also carries what was
/// already saved, as `config-unreadable-after: <done>` and the detail on the
/// next line, so the window can say both.
/// Inspection/display costs O(1)/O(detail bytes), with no graph work.
#[derive(Debug)]
pub struct ConfigUnreadable {
    /// What was saved before the refusal, if anything.
    pub after: Option<String>,
    /// The underlying config read failure.
    pub detail: String,
}
impl std::fmt::Display for ConfigUnreadable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.after {
            None => write!(f, "config-unreadable: {}", self.detail),
            Some(done) => write!(f, "config-unreadable-after: {done}\n{}", self.detail),
        }
    }
}
impl std::error::Error for ConfigUnreadable {}

/// Preserve a config read problem at the transaction or Settings boundary.
/// The typed family owns its display; conversion performs no I/O, O(1).
pub fn config_unreadable(cause: tine_base::io_error::IoError) -> io::Error {
    io::Error::new(
        cause.kind,
        ConfigUnreadable {
            after: None,
            detail: cause.message,
        },
    )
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
            Err(why_error(why))
        }
    }
}

/// A refusal or failure as the caller's I/O error.
pub fn why_error(why: Why) -> io::Error {
    match why {
        Why::Conflict { .. } => io::Error::new(io::ErrorKind::WouldBlock, "concurrent graph write"),
        Why::Failed(error) => io::Error::new(error.kind, error.message),
        Why::Refused(refusal) => match refusal {
            Refusal::TextRealization(error) => io::Error::new(io::ErrorKind::InvalidData, error),
            Refusal::FileTextRealization { reason, file } => {
                MergeRefused::trace(reason, file.as_str())
            }
            Refusal::ReadOnly(message) | Refusal::InvalidTarget(message) => {
                io::Error::new(io::ErrorKind::InvalidInput, message)
            }
            Refusal::Twin { .. } => io::Error::new(io::ErrorKind::AlreadyExists, "twin page"),
            Refusal::Undecodable => crate::not_utf8(),
            Refusal::ConfigUnreadable(cause) => config_unreadable(cause),
            Refusal::RepeatedFile(_) => {
                io::Error::new(io::ErrorKind::InvalidInput, "repeated file")
            }
            Refusal::Closed => io::Error::new(io::ErrorKind::BrokenPipe, "store closed"),
            Refusal::AssetReferenced => {
                io::Error::new(io::ErrorKind::InvalidInput, AssetReferenced)
            }
            // The rename's or merge's model check (R-RENAME-CHECK), before
            // any write: the reason the rename reports.
            Refusal::ModelCheck { guarantee, file } => CheckRefused {
                guarantee,
                file: file.as_str().to_owned(),
            }
            .error(),
            Refusal::UnreadableOwner { file } => io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "{} cannot be read and may already be this page",
                    file.as_str()
                ),
            ),
        },
    }
}

/// A failure after part of an operation already completed. The error keeps
/// its kind, which callers branch on, and its message leads with what was
/// saved.
pub fn after_partial(done: &str, error: io::Error) -> io::Error {
    // A config-unreadable refusal keeps its type: the window words it.
    if let Some(refusal) = error
        .get_ref()
        .and_then(|cause| cause.downcast_ref::<ConfigUnreadable>())
    {
        let detail = refusal.detail.clone();
        let after = Some(done.to_owned());
        return io::Error::new(error.kind(), ConfigUnreadable { after, detail });
    }
    let text = error.to_string();
    let mut chars = text.chars();
    let rest: String = chars
        .next()
        .map(|first| first.to_lowercase().chain(chars).collect())
        .unwrap_or_default();
    io::Error::new(error.kind(), format!("{done}, but {rest}"))
}

fn is_conflict(outcome: &TxOutcome) -> bool {
    matches!(outcome, TxOutcome::NotCommitted {
        why: Why::Conflict { .. }, rollback, publication_errors, ..
    } if rollback.undo_failed.is_empty() && publication_errors.is_empty())
}

// `retry_on_conflict` attempts on this thread: the bound a test counts.
#[cfg(any(test, feature = "test-faults"))]
thread_local! {
    /// Number of retry attempts made on this thread.
    pub static ATTEMPTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Try up to four times, retrying whenever the attempt returns `None`.
pub fn retry_on_conflict<T>(
    exhausted: &'static str,
    mut attempt: impl FnMut() -> io::Result<Option<T>>,
) -> io::Result<T> {
    for _ in 0..4 {
        #[cfg(any(test, feature = "test-faults"))]
        ATTEMPTS.with(|n| n.set(n.get() + 1));
        if let Some(value) = attempt()? {
            return Ok(value);
        }
    }
    Err(io::Error::new(io::ErrorKind::WouldBlock, exhausted))
}

/// Interpret a commit as success, retryable conflict, or an I/O error.
pub fn commit_retry(outcome: TxOutcome) -> io::Result<bool> {
    if is_conflict(&outcome) {
        Ok(false)
    } else {
        tx_error(outcome).map(|_| true)
    }
}

/// Convert a graph view load failure to an I/O error.
pub fn load_error(failure: crate::LoadError) -> io::Error {
    match failure {
        crate::LoadError::Failed { reason } => io::Error::new(io::ErrorKind::Other, reason),
        crate::LoadError::Closed => io::Error::new(io::ErrorKind::BrokenPipe, "store closed"),
    }
}

/// A rename or merge the conceptual model's check refused before any write
/// (R-RENAME-CHECK): the file `file` (graph-relative, where it is before the
/// rename) breaks `guarantee`. Carried inside the `io::Error` it returns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckRefused {
    /// The guarantee the rewrite could not meet.
    pub guarantee: crate::Guarantee,
    /// The affected file's graph-relative path.
    pub file: String,
}

impl std::fmt::Display for CheckRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let file = &self.file;
        match self.guarantee {
            crate::Guarantee::P3 => write!(
                f,
                "cannot rename or merge: the next time Tine saves {file}, it would change that file's layout, so this request cannot write it as it is; nothing was renamed or merged; open {file} in the Tine app and save it once, then repeat the request"
            ),
            crate::Guarantee::P2 => write!(
                f,
                "cannot rename or merge: Tine's rewrite of {file} did not read back as intended, so nothing was renamed or merged; this is a bug in Tine, please report it with the page names at https://github.com/martinkoutecky/tine/issues"
            ),
        }
    }
}

impl std::error::Error for CheckRefused {}

impl CheckRefused {
    /// Carry this refusal as an invalid-data error.
    pub fn error(self) -> io::Error {
        io::Error::new(io::ErrorKind::InvalidData, self)
    }

    /// The check's refusal inside a rename's or merge's error, if it is one.
    pub fn of(error: &io::Error) -> Option<&CheckRefused> {
        error.get_ref().and_then(|cause| cause.downcast_ref())
    }
}

/// The file whose rename or merge was refused, retaining the writer's
/// reason for diagnostics. Ordinary limitations have their own explanations;
/// internal writer faults use the P2 explanation.
#[derive(Debug)]
pub struct MergeRefused {
    /// The affected file's graph-relative path.
    pub file: String,
    /// The writer's reason for refusing the rewrite.
    pub reason: RealizationError,
}

impl MergeRefused {
    /// Carry a text-trace refusal with the affected file's path.
    pub fn trace(reason: tine_core::text_trace::TraceError, file: &str) -> io::Error {
        io::Error::new(
            io::ErrorKind::InvalidData,
            Self {
                file: file.into(),
                reason: RealizationError::Trace(reason),
            },
        )
    }

    /// A refusal before merging files; preparation may have saved pending edits.
    pub fn of(error: &io::Error) -> Option<&Self> {
        error.get_ref().and_then(|cause| cause.downcast_ref())
    }

    /// An internal writer fault; ordinary limitations and model refusals have
    /// their own explanations.
    /// O(file path bytes), no I/O; names the input the user can inspect.
    pub fn check_refused(&self) -> Option<CheckRefused> {
        use RealizationError as M;
        match self.reason {
            M::HeaderChildren
            | M::HiddenOccurrence
            | M::SurvivorIdentity
            | M::BodyLaw
            | M::IndentedBody
            | M::DirectiveEscape
            | M::MissingNativeNameRange { .. }
            | M::Trace(tine_core::text_trace::TraceError::TitleIdentity) => None,
            M::Trace(_) | M::FusedLineEnding => Some(CheckRefused {
                guarantee: crate::Guarantee::P2,
                file: self.file.clone(),
            }),
        }
    }
}

impl std::fmt::Display for MergeRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Some(check) = self.check_refused() {
            return check.fmt(f);
        }
        use RealizationError as M;
        let file = &self.file;
        match &self.reason {
            M::HeaderChildren => write!(f, "cannot merge: blocks under the header in {file} would lose their parent; move them out from under the header and try again; nothing was merged"),
            M::HiddenOccurrence => write!(f, "cannot merge: references in the page properties of {file} would stop working in the merged page; move those references into ordinary blocks and try again; nothing was merged"),
            M::SurvivorIdentity => write!(f, "cannot merge: the title in the first block of {file} would give the remaining page a different name; save that file once with its intended page title and try again; nothing was merged"),
            M::Trace(tine_core::text_trace::TraceError::TitleIdentity) => write!(f, "cannot rename or merge: changing the references inside the title of {file} would give the page a different name; edit that title so its references do not name the page being renamed, then try again; nothing was renamed or merged"),
            M::BodyLaw => write!(f, "cannot merge: Tine cannot preserve the block structure of {file} when joining the files; align the top-level blocks with the left edge in that file, save it and try again; nothing was merged"),
            M::IndentedBody => write!(f, "cannot merge: the first block of {file} is indented, so Tine cannot keep its blocks at the top level when joining the files; align the top-level blocks with the left edge in that file, save it and try again; nothing was merged"),
            M::DirectiveEscape => write!(f, "cannot merge: {file} contains a #+END_QUOTE line outside a quote, which would end the merged page's quote early; move that line into a quote or remove it in that file, then try again; nothing was merged"),
            M::MissingNativeNameRange { declaration } => write!(f, "cannot merge: Tine cannot move the alias declaration “{declaration}” in {file} without losing its spelling; replace that declaration with plain alias names separated by commas in that file, save it and try again; nothing was merged"),
            _ => unreachable!("writer faults use the check explanation"),
        }
    }
}
impl std::error::Error for MergeRefused {}

/// A merge refused before any write. `HeaderChildren`, `HiddenOccurrence`
/// (`leftoverReference`) and `SurvivorIdentity` are the model's refusals; the
/// others are the writer's checks that its bytes read as O6 says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RealizationError {
    /// The reference rewrite failed its text-trace check.
    Trace(TraceError),
    /// The combined page would change the block structure.
    BodyLaw,
    /// The first block's indentation would change its position in the outline.
    IndentedBody,
    /// Blocks under the source header would lose their parent.
    HeaderChildren,
    /// A reference in the source page properties would stop working.
    HiddenOccurrence,
    /// The combined page would give the survivor a different name.
    SurvivorIdentity,
    /// A source directive would end the combined page's quote early.
    DirectiveEscape,
    /// Joining the input bytes would fuse two line endings.
    FusedLineEnding,
    /// An alias declaration has no source range the writer can move.
    MissingNativeNameRange {
        /// The unmovable declaration's text.
        declaration: String,
    },
}
impl std::fmt::Display for RealizationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if matches!(self, Self::MissingNativeNameRange { .. }) {
            f.write_str("F-LINK")
        } else {
            write!(f, "merge realization: {self:?}")
        }
    }
}
impl std::error::Error for RealizationError {}
impl From<TraceError> for RealizationError {
    fn from(error: TraceError) -> Self {
        Self::Trace(error)
    }
}

/// The file was kept because the graph still references it.
#[derive(Debug)]
pub struct AssetReferenced;
impl std::fmt::Display for AssetReferenced {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("asset is still referenced")
    }
}
impl std::error::Error for AssetReferenced {}

#[cfg(test)]
#[path = "io_error_tests.rs"]
mod tests;
