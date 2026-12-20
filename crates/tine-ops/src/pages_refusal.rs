//! Typed context for a merge refusal, and the ordinary unchanged save used by
//! the interface's explicit save-then-rename helper (D-20261116-P3H).
use super::*;
use tine_engine::WriteEngine;
use tine_store::io_error::{store_error, MergeRefused};
use tine_store::parsed_text::text_file;

/// Pre-write refusals shared by name renames and physical file merges.
/// The file context and legal next step survive both window and CLI boundaries;
/// formatting costs O(message bytes) and performs no I/O.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum RewriteBlocked {
    /// O3: the confirmed survivor no longer owns the requested name.
    StaleMerge { file: String },
    /// Imported or synced content exceeds the reader's safe domain.
    Unindexed { file: String },
    /// O4: the Org save cannot preserve this file's content.
    ReadOnlyOrg { file: String },
    /// O4: a merge pair must use one format.
    DifferentFormats { source: String, target: String },
    /// O4: neither merge member may contain conflict markers.
    MergeConflictMarkers { file: String },
    /// File merge needs two different physical files.
    SameFile { file: String },
    /// External changes invalidated the source selection.
    StaleSource { file: String },
    /// O4: more than one physical file claims the selected source page.
    DuplicateFiles { files: Vec<String> },
}

impl RewriteBlocked {
    pub(super) fn error(self) -> io::Error {
        let kind = match self {
            Self::DuplicateFiles { .. } => io::ErrorKind::AlreadyExists,
            Self::DifferentFormats { .. } | Self::SameFile { .. } => io::ErrorKind::InvalidInput,
            Self::Unindexed { .. } | Self::MergeConflictMarkers { .. } => {
                io::ErrorKind::InvalidData
            }
            Self::StaleMerge { .. } | Self::StaleSource { .. } => io::ErrorKind::NotFound,
            Self::ReadOnlyOrg { .. } => io::ErrorKind::PermissionDenied,
        };
        io::Error::new(kind, self)
    }

    /// This boundary's refusal before renaming or merging files.
    pub fn of(error: &io::Error) -> Option<&Self> {
        error.get_ref().and_then(|cause| cause.downcast_ref())
    }
}

impl std::fmt::Display for RewriteBlocked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::StaleMerge { file } => write!(f, "cannot merge: {file} no longer holds the name you chose; start the rename again to choose the remaining page"),
            Self::Unindexed { file } => write!(f, "cannot rename or merge: Tine cannot read {file} safely; repair its encoding or simplify the file in another editor, then try again"),
            Self::ReadOnlyOrg { file } => write!(f, "cannot rename or merge: Tine cannot save {file} without changing its content; edit it in another Org editor or move the notes into a new page, then try again"),
            Self::DifferentFormats { source, target } => write!(f, "cannot merge: {source} and {target} use different formats; move the notes into pages with the same format, then try again"),
            Self::MergeConflictMarkers { file } => write!(f, "cannot merge: resolve the conflict markers in {file}, then try again; nothing was merged"),
            Self::SameFile { file } => write!(f, "cannot merge: {file} is both the source and the remaining file; choose two different files"),
            Self::StaleSource { file } => write!(f, "cannot rename: {file} no longer identifies the page you chose; reopen the page and start the rename again"),
            Self::DuplicateFiles { files } => write!(f, "these files claim the same page: {}; merge one file into the other or remove one (open it from Conflicts, Page name conflicts, and choose “Delete file” in its page menu), then try again", files.iter().map(|f| format!("“{f}”")).collect::<Vec<_>>().join(", ")),
        }
    }
}
impl std::error::Error for RewriteBlocked {}

pub(super) fn rewrite_refusal(refusal: tine_names::Refusal) -> io::Error {
    match refusal {
        tine_names::Refusal::AmbiguousClaimants(ids) => {
            let mut files: Vec<_> = ids.into_iter().map(|id| id.as_str().to_owned()).collect();
            files.sort_unstable();
            RewriteBlocked::DuplicateFiles { files }.error()
        }
        tine_names::Refusal::StaleExpectedPath { expected, actual } => {
            RewriteBlocked::StaleSource {
                file: expected
                    .or(actual)
                    .map(|id| id.as_str().to_owned())
                    .unwrap_or_default(),
            }
            .error()
        }
        other => error(io::ErrorKind::InvalidInput, &other.to_string()),
    }
}

pub(super) fn realization_refused(
    failure: merge_payload::RealizationFailure,
    src: &PageId,
    dst: &PageId,
) -> io::Error {
    let file = match failure.part {
        merge_payload::MergePart::Source => src,
        merge_payload::MergePart::Survivor | merge_payload::MergePart::Output => dst,
    };
    io::Error::new(
        io::ErrorKind::InvalidData,
        MergeRefused {
            file: file.as_str().into(),
            reason: failure.reason,
        },
    )
}

/// Refuse unsaved input only on pages the rename would rewrite.
pub(super) fn unsaved_error(graph: &tine_store::WholeGraph, path: &str) -> io::Error {
    let inventory = graph.inventory(tine_store::InventoryScope::All);
    let name = inventory
        .0
        .iter()
        .find(|entry| physical(&entry.target).iter().any(|id| id.as_str() == path))
        .map_or(path, |entry| entry.name.as_str());
    tine_store::feature_refusal::rename_unsaved(name.to_owned())
}

/// Save exactly `path` without an edit, using the normal save preparation and
/// the page host's guarded publication. Pending input is flushed first; the
/// saved revision is read afterwards and guards the transaction. A failure
/// prevents the caller's subsequent rename. Cost: one page read and one save,
/// plus the host's flush of pending input on that page; no graph walk.
pub fn save_page_unchanged(store: &Store, host: &PageHost, path: &str) -> io::Result<()> {
    let file = text_file(store, path)?;
    let page = store
        .as_page(&file)
        .ok_or_else(|| error(io::ErrorKind::InvalidInput, "invalid page path"))?;
    tine_pagehost::host_write::operation(
        host,
        Input::Flush,
        std::slice::from_ref(&page),
        "the save",
        "page changed repeatedly during save",
        || {
            let parsed = store.page(&page).map_err(store_error)?;
            let mut tx = store.page_plan(Some(tine_store::EditKind::SaveBlock));
            tx.save_page(
                &[tine_store::EditKind::SaveBlock],
                &page,
                tine_store::SaveBase::Existing(parsed.rev),
                &parsed.doc,
            );
            tine_pagehost::host_write::plan(tx).map(Some)
        },
    )
}
