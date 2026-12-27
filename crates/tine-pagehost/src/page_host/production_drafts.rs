//! The draft directory listings of the production adapter (`production.rs`):
//! the skeleton check, the empty-directory answer and the census listings.
use super::{key_base, CUSTODY, QUARANTINE};
use crate::page_host::drafts::{decode_body, decode_marker, Body};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use tine_files::directory_durability as durability;

pub(super) fn is_skeleton_dir(entry: &fs::DirEntry) -> io::Result<bool> {
    let name = entry.file_name();
    Ok((name == QUARANTINE || name == CUSTODY) && entry.file_type()?.is_dir())
}

/// Whether a `drafts-v2/<graph-id>` namespace directory holds no live state:
/// missing, or a non-symlink directory containing only empty `unreadable`/
/// `trash-custody` skeleton subdirectories. Any `.tmp`, draft, quarantined
/// file, custody marker, unknown entry, or nested subdir is non-empty.
pub fn drafts_dir_empty(dir: &Path) -> io::Result<bool> {
    let meta = match fs::symlink_metadata(dir) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(true),
        Err(e) => return Err(e),
    };
    if !meta.is_dir() || meta.is_symlink() {
        return Ok(false);
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if !is_skeleton_dir(&entry)? || fs::read_dir(entry.path())?.next().transpose()?.is_some() {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Create the drafts directory with the strict app-data recipe and read
/// every vehicle in it, by name. An error is never an empty listing.
/// `owned`: the host owns the namespace (`DraftOwnership`). An unowned
/// host only reads it: it creates and syncs nothing, and a missing
/// directory lists empty.
pub(super) fn list(drafts: &Path, owned: bool) -> io::Result<BTreeMap<String, (PathBuf, Vec<u8>)>> {
    let found = BTreeMap::new();
    if !owned {
        return listed(drafts, found).or_else(|error| match error.kind() {
            io::ErrorKind::NotFound => Ok(BTreeMap::new()),
            _ => Err(error),
        });
    }
    // The custody directory is not created here: a malformed one must not
    // stop the graph from opening (REVIEW-2b-r2 V1). The listing creates it.
    durability::create_dir_all_with_sync(drafts, durability::sync_private_directory)?;
    // Also cover a directory chain left readable by an interrupted earlier
    // creation attempt: the chain Tine creates, up to and including the
    // app-data directory (`drafts` is `<app_data>/drafts-v2/<graph id>`).
    // Directories above app data belong to the OS and are not ours to sync;
    // Android's `/data/user/0` is traversable but unreadable, so opening it
    // failed with EACCES and switched crash recovery off (GH #685).
    let app_data = drafts.parent().and_then(Path::parent);
    for dir in drafts.ancestors().filter(|dir| !dir.as_os_str().is_empty()) {
        durability::sync_private_directory(dir)?;
        if Some(dir) == app_data {
            break;
        }
    }
    listed(drafts, found)
}

/// The vehicles in `drafts` (custody, quarantine and temp entries skipped).
pub(super) fn listed(
    drafts: &Path,
    mut found: BTreeMap<String, (PathBuf, Vec<u8>)>,
) -> io::Result<BTreeMap<String, (PathBuf, Vec<u8>)>> {
    for entry in fs::read_dir(drafts)? {
        let entry = entry?;
        if is_skeleton_dir(&entry)? || entry.file_name().to_string_lossy().ends_with(".tmp") {
            continue;
        }
        let name = entry
            .file_name()
            .into_string()
            .unwrap_or_else(|_| format!("invalid-name-{}", uuid::Uuid::new_v4().simple()));
        // An unreadable file goes through the same preserving quarantine
        // path as a checksum/format failure. Enumeration errors propagate.
        let bytes = fs::read(entry.path()).unwrap_or_default();
        found.insert(name, (entry.path(), bytes));
    }
    Ok(found)
}

/// One file that a graph's draft directory keeps.
pub struct KeptDraft {
    pub file: PathBuf,
    pub bytes: Vec<u8>,
    /// What it holds. `None`: Tine cannot read it.
    pub pages: Option<Vec<KeptDraftPage>>,
}

pub struct KeptDraftPage {
    /// The page's file in its graph; empty when the record does not say.
    pub path: String,
    /// Higher is newer.
    pub wseq: u64,
    /// The text; `None`: a deletion that was not finished.
    pub text: Option<Vec<u8>>,
}

/// Every file that the directory `drafts-v2/<graph-id>` keeps, read without changing
/// anything: what [`drafts_dir_empty`] counts, for a graph that has no host.
pub fn kept_drafts(dir: &Path) -> io::Result<Vec<KeptDraft>> {
    let mut found = vec![];
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(found),
        Err(e) => return Err(e),
    };
    for entry in entries {
        let entry = entry?;
        if !is_skeleton_dir(&entry)? {
            found.push(kept_draft(entry.path(), false));
            continue;
        }
        let custody = entry.file_name() == CUSTODY;
        for inner in fs::read_dir(entry.path())? {
            found.push(kept_draft(inner?.path(), custody));
        }
    }
    found.sort_by(|a, b| a.file.cmp(&b.file));
    Ok(found)
}

fn kept_draft(file: PathBuf, custody: bool) -> KeptDraft {
    let page = |path: &str, wseq, text: Option<&[u8]>| KeptDraftPage {
        path: key_base(path).to_owned(),
        wseq,
        text: text.map(<[u8]>::to_vec),
    };
    let read = fs::read(&file);
    let pages = read.as_ref().ok().and_then(|bytes| {
        if custody {
            let marker = decode_marker(bytes).ok()?;
            return Some(vec![page(&marker.page, 0, None)]);
        }
        let records = match decode_body(bytes).ok()? {
            Body::Records(records) | Body::Operation { records, .. } => records,
            Body::Decision(record) => record.into_iter().collect(),
        };
        let of = |r: &crate::page_host::Record| page(&r.page, r.wseq, r.bytes.as_deref());
        Some(records.iter().map(of).collect())
    });
    KeptDraft {
        file,
        bytes: read.unwrap_or_default(),
        pages,
    }
}
