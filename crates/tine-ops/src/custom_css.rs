//! The graph stylesheet `logseq/custom.css`: its one reader, its creation for
//! Settings -> Appearance -> "Edit custom.css" (GH #610) and the in-app
//! editor's save.

use std::io;
use tine_store::WriteEngine;

use tine_names::FileId;
use tine_store::{Area, Content, FileRev, Store, StoreError};

use tine_store::io_error::{commit_retry, retry_on_conflict, store_error};

/// What a newly created `logseq/custom.css` holds: comments only, so Logseq and
/// Tine both read it as an empty stylesheet.
const CUSTOM_CSS_STARTER: &str = "/* Your Tine stylesheet. It loads after every theme and wins over it, and\n   changes apply as soon as you save. The stable variables are listed in the\n   Guide page \"Customize Tine's look\".\n\n   Example (remove the comment markers to try it):\n   :root { --tine-embed-bg: transparent; }\n*/\n";

fn stylesheet_id(store: &Store) -> io::Result<FileId> {
    store.file_id(Area::Meta, "custom.css").map_err(store_error)
}

/// The text of `logseq/custom.css` and its revision; empty text and no
/// revision only for a missing file. Read/UTF-8/size failures propagate:
/// callers apply no CSS and report once per graph open. Cost O(custom.css
/// bytes), capped by PARSE_INPUT_MAX_BYTES.
pub fn read_graph_stylesheet(store: &Store) -> io::Result<(String, Option<FileRev>)> {
    match tine_store::parsed_text::read(store, &stylesheet_id(store)?) {
        Ok((text, rev)) => Ok((text, Some(rev))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok((String::new(), None)),
        Err(error) => Err(error),
    }
}

/// Save the in-app editor's `text` through one guarded write: a replace of
/// revision `base`, or a no-replace create without one. Any outcome but a
/// commit is refused, never retried. Returns the new revision. O(text bytes).
pub fn save_graph_stylesheet(
    store: &Store,
    text: String,
    base: Option<FileRev>,
) -> io::Result<FileRev> {
    if text.len() as u64 > tine_store::PARSE_INPUT_MAX_BYTES {
        return Err(io::Error::other("stylesheet is too large"));
    }
    let id = stylesheet_id(store)?;
    let next = FileRev::from_bytes(text.as_bytes());
    let tx = store.transaction(None);
    let tx = match base {
        Some(rev) => tx.replace(&id, rev, text.into_bytes()),
        None => tx.create(&id, Content::Bytes(text.into_bytes())),
    };
    match tx.commit() {
        tine_store::TxOutcome::Committed { .. } => Ok(next),
        _ => Err(io::Error::other("CSS save refused: the file changed or could not be written. Reload the disk version before retrying.")),
    }
}

/// The validated OS path of `logseq/custom.css`, creating the file with a short
/// commented starter through one guarded no-replace transaction when it is
/// missing. An existing file is never read, rewritten or size-checked: a user
/// must be able to open an oversized or unreadable stylesheet to repair it.
/// A concurrent creation retries and finds the file. A directory or other
/// non-file at that path is refused. Cost O(path components) plus one small
/// write when creating.
pub fn ensure_custom_css(store: &Store) -> io::Result<std::path::PathBuf> {
    let id = stylesheet_id(store)?;
    let path = store.path_for_os_handoff(&id, false).map_err(store_error)?;
    retry_on_conflict("custom.css changed repeatedly during creation", || {
        // A zero-byte limit reads nothing: an empty file is `Ok`, a larger one
        // is `TooLarge` (still a regular file), a directory is `InvalidTarget`.
        match store.read(&id, Some(0)) {
            Ok(_) | Err(StoreError::TooLarge { .. }) => return Ok(Some(())),
            Err(StoreError::NotFound(_)) => {}
            Err(StoreError::InvalidTarget(_)) => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    // Refusal table: docs/contracts/theme-tokens.md, "a directory, not a file".
                    "logseq/custom.css is not a regular file; not editing it",
                ));
            }
            Err(error) => return Err(store_error(error)),
        }
        let tx = store.transaction(None);
        let tx = tx.create(&id, Content::Bytes(CUSTOM_CSS_STARTER.as_bytes().to_vec()));
        Ok(commit_retry(tx.commit())?.then_some(()))
    })?;
    Ok(path)
}
