//! Page deletion: by name ([`delete_page_expected`]) and by exact file
//! ([`delete_page_file`]). Both hand the page host one deletion bound to the
//! bytes their check read; the host answers a difference `Stale` (Q-P2b-5),
//! so neither adds a file-removal path. A target their own check finds
//! changed answers `Stale` too, and nothing is deleted.
use std::io;

use tine_names::{Deletion, PageId, PageKind};
use tine_pagehost::{PageHost, PageOperation};
use tine_store::{Area, FileRev, Store, StoreError, WholeGraph};

use super::{error, rewrite_refusal, RewriteBlocked};
use tine_store::io_error::{load_error, store_error};
use tine_store::parsed_text::text_file;
use RewriteBlocked::StaleSource;

/// Delete one named page or journal through the page host (GH #620, STEP3
/// §12, Q-P2b-5). The identity checks run here against a refreshed
/// inventory and a fresh read: twins refuse as ambiguous, a claimant for a
/// confirmed empty view answers `Stale`, and a displayed
/// path that no longer holds the name answers `Stale`, unless a fresh read
/// confirms that file is also absent (external deletion during
/// confirmation), which succeeds without a write; an absent name with no
/// displayed path is a no-op. The host's deletion is bound to the bytes the
/// check read and answers `Stale` if they changed. The window waits for a
/// `Pending` deletion to publish (§4.4). Cost one stat walk of the graph's
/// text files (O(P), [`Store::plan_view`]) plus the file's bytes.
pub fn delete_page_expected(
    store: &Store,
    host: &PageHost,
    session: u64,
    name: &str,
    kind: PageKind,
    expected_path: Option<&str>,
) -> io::Result<PageOperation> {
    let graph = store.plan_view().map_err(load_error)?;
    let target = match delete_target(&graph, name, kind, expected_path) {
        Ok(id) => id,
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
            return Ok(PageOperation::ReadOnly)
        }
        Err(e) if matches!(RewriteBlocked::of(&e), Some(StaleSource { .. })) => {
            return Ok(PageOperation::Stale)
        }
        Err(e) => return Err(e),
    };
    let Some(id) = target else {
        if let Some(path) = expected_path.filter(|path| !path.trim().is_empty()) {
            let file = text_file(store, path)?;
            match store.read(&file, Some(tine_store::PARSE_INPUT_MAX_BYTES)) {
                Err(StoreError::NotFound(_)) => {}
                Err(error) => return Err(store_error(error)),
                Ok(_) => return Ok(PageOperation::Stale),
            }
            // A conflicted draft of the vanished file is kept recoverably
            // before the window discards it (L9 review R1).
            if let Some(page) = store.as_page(&file) {
                return Ok(host.delete(session, &page, None));
            }
        }
        return Ok(PageOperation::Applied);
    };
    let (checked, _) = store
        .read(&id.file(), Some(tine_store::PARSE_INPUT_MAX_BYTES))
        .map_err(store_error)?;
    Ok(host.delete(session, &id, Some(&checked[..])))
}

/// The one page file a delete by `name` takes in `graph`, the rule the
/// desktop's [`delete_page_expected`] and the browser preview's delete share:
/// None for a name no file claims; a name several files claim (a Markdown and
/// an Org page, a day's two journals) refuses as ambiguous, and an
/// expectation (held path or no file) that differs from a unique claimant
/// refuses as a stale target. Cost: one name resolution.
pub fn delete_target(
    graph: &WholeGraph,
    name: &str,
    kind: impl Into<Option<PageKind>>,
    expected_path: Option<&str>,
) -> io::Result<Option<PageId>> {
    // GUIDE_COPY_PREFIX stands for the case-folded Guide namespace.
    let prefix = crate::guide::GUIDE_COPY_PREFIX;
    if tine_names::page_key(name).as_str().starts_with(prefix) && !name.trim().starts_with(prefix) {
        return Err(error(
            io::ErrorKind::PermissionDenied,
            "this page is read-only; nothing changed",
        ));
    }
    let Some(kind) = kind.into() else {
        return super::named_rewrite_target(graph, name);
    };
    let expected_path = expected_path.filter(|path| !path.trim().is_empty());
    let deletion = match kind {
        PageKind::Page => Deletion::ConfirmedPage {
            name,
            expected_path,
        },
        PageKind::Journal => Deletion::ConfirmedJournal {
            name,
            expected_path,
        },
    };
    let dest = graph.names().deletion(&deletion).map_err(rewrite_refusal)?;
    if dest.claimant().is_none() {
        if let Some(path) = expected_path {
            if graph.page(&PageId::from(path.to_owned())).is_some() {
                return Err(StaleSource {
                    file: path.to_owned(),
                }
                .error());
            }
        }
    }
    Ok(dest.claimant().cloned())
}

/// Delete exactly the page file at graph-relative `path`, which the window
/// loaded at `base_rev` (GH #978): the one way to remove a single file of
/// several that claim one name, which a delete by name refuses as ambiguous.
/// It never resolves a name, so claimant order and twin detection are not
/// consulted, and nothing else is written: the remaining claimants keep their
/// bytes. Refusals: a path that is not a page file of this graph
/// (`InvalidInput`; in-scope scenario: a frontend defect or web content
/// passing a path). Bytes whose revision is not `base_rev` answer `Stale`
/// and delete nothing (in-scope scenario: an external editor, a sync
/// delivery or another instance changed the file after the window read it,
/// so the user would delete text they have not seen). A file already
/// gone succeeds without a write, as for a delete by name (GH #620). Cost: one
/// read of the file's bytes, no graph walk.
pub fn delete_page_file(
    store: &Store,
    host: &PageHost,
    session: u64,
    path: &str,
    base_rev: &str,
) -> io::Result<PageOperation> {
    // Any graph text file can claim a page, not only files under the configured pages and journals folders.
    let file = store
        .file_id(Area::Graph, path)
        .map_err(|_| error(io::ErrorKind::InvalidInput, "invalid file path"))?;
    let page = store
        .as_page(&file)
        .ok_or_else(|| error(io::ErrorKind::InvalidInput, "invalid file path"))?;
    match store.read(&file, Some(tine_store::PARSE_INPUT_MAX_BYTES)) {
        // A conflicted draft of the vanished file is kept recoverably.
        Err(StoreError::NotFound(_)) => Ok(host.delete(session, &page, None)),
        Err(error) => Err(store_error(error)),
        Ok((checked, rev)) if rev == FileRev::from(base_rev.to_owned()) => {
            Ok(host.delete(session, &page, Some(&checked[..])))
        }
        Ok(_) => Ok(PageOperation::Stale),
    }
}
