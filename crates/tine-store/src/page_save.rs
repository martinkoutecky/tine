//! What a guarded write answers when it does not write ([`Why`], [`Refusal`]),
//! and the one page serializer with its admission checks: the desktop's saves
//! (the write engine, through `write_door`) and a memory graph's
//! ([`crate::WholeGraph::submit_page`]) both ask here.

use std::io;
use std::path::Path;

use tine_base::io_error::IoError;
use tine_index::model::PageDto;
use tine_names::{FileId, PageId};
use tine_text::doc::Document;

use crate::FileRev;

/// Reason a transaction did not commit.
#[derive(Debug)]
pub enum Why {
    /// An expected revision did not match the disk state. `disk: None` means
    /// the file disappeared; do not recreate it without a new user decision.
    Conflict {
        /// File whose guard failed.
        file: FileId,
        /// Current revision, or `None` if absent.
        disk: Option<FileRev>,
    },
    /// A step was refused by policy or validation.
    Refused(Refusal),
    /// An I/O operation failed.
    Failed(IoError),
}

/// A transaction step rejected without authorization to overwrite user data.
#[derive(Debug)]
pub enum Refusal {
    /// Malformed writer evidence could lose imported/externally edited text.
    TextRealization(tine_text::text_trace::TraceError),
    /// A preflight text failure with the on-disk input file preserved.
    FileTextRealization {
        /// The writer's exact certificate failure.
        reason: tine_text::text_trace::TraceError,
        /// The input file, before any move.
        file: FileId,
    },
    /// Source page cannot be round-tripped safely; reason is for display.
    ReadOnly(String),
    /// Invalid or unsafe destination or page content; reason is for display.
    InvalidTarget(String),
    /// Another page file claims the same name or journal day.
    Twin {
        /// Existing claimant.
        existing: PageId,
    },
    /// Page bytes are not UTF-8.
    Undecodable,
    /// `logseq/config.edn` could not be read when the graph last loaded it
    /// (not UTF-8, too large to parse, or an undownloaded iCloud
    /// placeholder), so the graph is read-only: its `:file/name-format` is
    /// unknown and a page file would be written under another name. The
    /// cause is the read error, for diagnostics and logs, never for display.
    /// Fixing or replacing config.edn lifts it. Every transaction is refused
    /// with this before anything changes (`PagePlan::config_write_failure`).
    ConfigUnreadable(IoError),
    /// A name-only page creation was refused because a graph-text file Tine
    /// cannot read (`file`) could already be that page
    /// (R-CREATE-UNREADABLE-OWNER, docs/storage-contract.md).
    UnreadableOwner {
        /// The unreadable file or directory that could own the name.
        file: FileId,
    },
    /// A transaction named the same file more than once. Editing a page and
    /// moving that same file require separate transactions.
    RepeatedFile(FileId),
    /// The store was closed before commit.
    Closed,
    /// An orphan-only asset trash found the published graph still references
    /// the asset. The asset is kept; callers report this as a normal outcome
    /// (the block edit that dropped one reference stands), not as a failure.
    AssetReferenced,
    /// A rename's or merge's file `file` fails the conceptual model's check
    /// (R-RENAME-CHECK, docs/storage-contract.md): `P2`, it would not read as
    /// the plan intends or not sit where it should (a writer defect); `P3`,
    /// Tine's own save would rewrite its bytes (malformed input: content an
    /// external editor, a sync delivery or an import wrote that Tine's save
    /// normalizes). Nothing is written.
    ModelCheck {
        /// The promise the file breaks.
        guarantee: Guarantee,
        /// The file, at the path it has before the rename.
        file: FileId,
    },
}

/// Which promise a refused step breaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Guarantee {
    /// The new file does not read as the plan intends, or is at the wrong
    /// path: a writer bug.
    P2,
    /// Tine's own save of the new bytes would rewrite them.
    P3,
}

/// The refusal of every page write while `config`'s read has a problem
/// (`ConfigUnreadable`): the graph's settings are unknown, so no write may
/// assume the defaults. The desktop transaction's admission and a memory
/// graph's submit ([`crate::WholeGraph::submit_page`]) both ask here.
pub fn config_write_failure(config: &crate::ConfigState) -> Option<Why> {
    (config.problem.clone()).map(|problem| Why::Refused(Refusal::ConfigUnreadable(problem)))
}

/// The refusal of page bytes that failed the parse-input checks with `error`.
pub fn content_refusal(error: io::Error) -> Why {
    if error
        .get_ref()
        .and_then(|inner| inner.downcast_ref::<crate::model::NotUtf8>())
        .is_some()
    {
        return Why::Refused(Refusal::Undecodable);
    }
    Why::Refused(Refusal::InvalidTarget(format!(
        "page content cannot be parsed safely: {error}"
    )))
}

/// Whether a page save of `doc` is admitted at `file` (`is_page`: the file
/// is a page path): a Guide page is ephemeral. The one answer for the desktop's
/// page saves and a memory graph's ([`crate::WholeGraph::submit_page`]).
pub fn page_save_target(
    doc: &PageDto,
    is_page: impl FnOnce() -> bool,
    file: &FileId,
) -> Result<(), Why> {
    if doc.guide {
        return Err(Why::Refused(Refusal::InvalidTarget(
            "Guide pages are ephemeral".into(),
        )));
    }
    if !is_page() {
        return Err(Why::Refused(Refusal::InvalidTarget(file.as_str().into())));
    }
    Ok(())
}

/// What the document being saved was typed on.
#[derive(Clone, Copy)]
pub enum TypedOn<'a> {
    /// The bytes it replaces, or an earlier text of that file; the page with
    /// those bytes that it was edited from, when the caller holds it.
    Old(Option<&'a Document>),
    /// No file, although it replaces one ("Keep mine" for text typed on a page
    /// that showed none): the file lends its layout and is not compared as the
    /// text that was edited.
    NoFile,
}

impl<'a> From<Option<&'a Document>> for TypedOn<'a> {
    fn from(page: Option<&'a Document>) -> Self {
        TypedOn::Old(page)
    }
}

/// The bytes `doc` becomes at `path` of `graph` over `old`
/// ([`PagePlan::serialize_page_at`]): the one page serializer, for the
/// desktop's saves and a memory graph's.
pub(crate) fn serialize_page_at(
    graph: &crate::model::Graph,
    path: &Path,
    doc: &PageDto,
    old: Option<&[u8]>,
    typed_on: TypedOn<'_>,
    resolving: bool,
) -> Result<(Vec<u8>, (Document, bool)), Why> {
    use crate::model::unchanged_save::{guarded_save, Guard};
    let prepare = |text: Option<&str>| graph.prepare_page_bytes(doc, path, text, typed_on);
    guarded_save(old, path, resolving, prepare).map_err(|guard| match guard {
        Guard::Content(error) => content_refusal(error),
        Guard::Markers(why) => Why::Refused(Refusal::ReadOnly(why)),
        Guard::Prepare(error) => {
            if error.kind() == io::ErrorKind::PermissionDenied
                || error
                    .get_ref()
                    .is_some_and(|inner| inner.is::<crate::model::ParserPanicked>())
            {
                Why::Refused(Refusal::ReadOnly(error.to_string()))
            } else {
                Why::Failed(error.into())
            }
        }
    })
}
