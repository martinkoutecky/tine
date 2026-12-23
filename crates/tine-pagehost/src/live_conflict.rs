//! Concord live-draft conflicts (og family 8e): an editor draft whose ordinary
//! guarded save was refused because the file changed on disk. The review
//! compares the draft ("mine") with the file as it is NOW ("theirs"); the
//! merge recomputes the same comparison and composes the chosen result,
//! read-only. The window submits it through the page host with the reviewed
//! disk revision (STEP3 R6); that shared submit boundary stages the recovery
//! copy (L9-04). The draft lives in the editor or in the host across a restart.
//!
//! Base: the Concord ledger's retained text whose revision equals the draft's
//! `base_rev` (the bytes the editor loaded or last saved). With it the review is
//! 3-way and its rows carry suggestions, and names that text by its sha256
//! (`merge_base_rev`); without it (evicted, unreadable, never recorded) it is
//! 2-way and nothing is pre-selected. Never an authority: only a `"merged"`
//! decision reads the base at merge time, by that name.
//!
//! A missing file is its own disk revision, `"absent"`: the merge refuses when
//! anything (even an empty file) appeared since the review.

use std::collections::HashMap;
use std::io;

use crate::sync_diff::{self, SyncConflictDiff};
use sha2::{Digest, Sha256};
use tine_base::format::Format;
use tine_index::model::PageDto;
use tine_index::projection::page_dto_document;
use tine_names::FileId;
use tine_store::{FileRev, Store};
use tine_text::doc::Document;

use crate::conflicts::{choose_pre, format, id, invalid_path, merge_refused};
use tine_text::doc::parse_page;

/// The disk revision of a missing file.
pub const ABSENT: &str = "absent";

fn changed_on_disk() -> io::Error {
    io::Error::new(
        io::ErrorKind::AlreadyExists,
        "live conflict changed on disk",
    )
}

/// The file as it is now: its text and revision, or `None` when it is absent.
fn disk(store: &Store, file: &FileId) -> io::Result<Option<(String, FileRev)>> {
    match store.read_text(file) {
        Ok(read) => Ok(Some(read)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn disk_rev(read: &Option<(String, FileRev)>) -> String {
    read.as_ref()
        .map_or_else(|| ABSENT.to_owned(), |(_, rev)| rev.clone().into())
}

/// A retained text's identity token (sha256 hex): the review's
/// `merge_base_rev`.
fn token(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

/// The retained text the draft was edited from, and its identity token.
/// `None` when no candidate has the draft's revision.
fn base_for<'a>(bases: &'a [String], base_rev: Option<&str>) -> Option<(&'a str, String)> {
    let wanted = base_rev?;
    let base = bases
        .iter()
        .find(|text| String::from(FileRev::from_bytes(text.as_bytes())) == wanted)?;
    Some((base.as_str(), token(base)))
}

fn sides(
    path: &FileId,
    draft: &PageDto,
    now: &Option<(String, FileRev)>,
) -> (Format, Document, Document) {
    let fmt = format(path);
    let mine = page_dto_document(draft, fmt == Format::Org);
    let theirs = now.as_ref().map_or_else(
        || Document {
            pre_block: None,
            roots: Vec::new(),
            org: fmt == Format::Org,
        },
        |(text, _)| parse_page(fmt, text, false).0,
    );
    (fmt, mine, theirs)
}

/// Review `draft` (the editor's page, loaded at `base_rev`) against the file at
/// `path` as it is now. `held` is the page host's text of that page, which a
/// save of `draft` is laid out over. `bases` are the ledger's retained texts.
/// The answer's `base_rev` is the revision of the bytes Tine would write for
/// `draft` now and `conflict_rev` the disk revision (or [`ABSENT`]), which the
/// resolve requires back: they are equal exactly when the two versions are,
/// also where the rows show no difference (indentation, line endings).
/// The read first has the host look at a file change it missed, so a file that
/// now holds the draft's bytes ends the conflict. Writes nothing. Cost
/// O(file + draft + base bytes).
pub fn live_conflict_diff(
    store: &Store,
    path: &str,
    draft: &PageDto,
    held: Option<&[u8]>,
    base_rev: Option<&str>,
    bases: &[String],
) -> io::Result<SyncConflictDiff> {
    let file = id(store, path)?;
    if let Some(page) = store.as_page(&file) {
        // Only for the host's look at the file; `disk` reports a failed read.
        let _ = store.page(&page);
    }
    let now = disk(store, &file)?;
    let (written, _) = tine_engine::serialize_host_input(store, &file, draft, held, None)?;
    let (fmt, mine, theirs) = sides(&file, draft, &now);
    let mut diff = match base_for(bases, base_rev) {
        Some((base, token)) => {
            let base = parse_page(fmt, base, false).0;
            let mut diff = sync_diff::diff3_docs(&base, &mine, &theirs, None);
            diff.merge_base_rev = Some(token);
            diff
        }
        None => sync_diff::diff_docs(&mine, &theirs),
    };
    diff.base_rev = FileRev::from_bytes(&written).into();
    diff.conflict_rev = disk_rev(&now);
    Ok(diff)
}

/// Compose the result of the user's per-row `decisions` for the reviewed
/// live conflict, read-only: the page as the editor installs it, without a
/// revision. The review showed the disk at `conflict_rev` ([`ABSENT`] for a
/// missing file); a `"merged"` row reads the retained text the review named
/// `merge_base_rev`. Refusals:
/// - the disk moved since the review (`live conflict changed on disk`,
///   scenario: an external-editor race, sync-service delivery, or an honest
///   concurrent instance writing after the review) — the UI refreshes the
///   review;
/// - a `"merged"` row whose reviewed base is no longer retained (`merge base
///   changed since the review`, same scenarios moving the ledger);
/// - an Org file on disk that does not round-trip (malformed imported content).
///
/// The caller writes the result guarded by `conflict_rev`, so a write after
/// this read is the first refusal's race again. Cost O(file + draft + base
/// bytes).
#[allow(clippy::too_many_arguments)]
pub fn merge_live_conflict(
    store: &Store,
    path: &str,
    draft: &PageDto,
    conflict_rev: &str,
    merge_base_rev: Option<&str>,
    bases: &[String],
    decisions: &HashMap<String, String>,
    pre_choice: &str,
) -> io::Result<PageDto> {
    let file = id(store, path)?;
    let page = store.as_page(&file).ok_or_else(invalid_path)?;
    let now = disk(store, &file)?;
    if disk_rev(&now) != conflict_rev {
        return Err(changed_on_disk());
    }
    if let Some((text, _)) = &now {
        if format(&file) == Format::Org && !tine_text::org::org_editable(text) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "the org file does not round-trip; not merging",
            ));
        }
    }
    let (fmt, mine, theirs) = sides(&file, draft, &now);
    let base_doc = match (merge_base_rev, decisions.values().any(|d| d == "merged")) {
        (Some(wanted), true) => match bases.iter().find(|text| token(text) == wanted) {
            Some(base) => Some(parse_page(fmt, base, false).0),
            None => {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "merge base changed since the review",
                ))
            }
        },
        _ => None,
    };
    let roots = sync_diff::merge_blocks3(
        base_doc.as_ref().map(|doc| doc.roots.as_slice()),
        &mine.roots,
        &theirs.roots,
        None,
        decisions,
    )
    .map_err(merge_refused)?;
    let pre_block = choose_pre(pre_choice, fmt, &mine, &theirs)?;
    let org = fmt == Format::Org;
    Ok(store.host_seam().page_dto_for_document(
        &page,
        Document {
            pre_block,
            roots,
            org,
        },
    ))
}
