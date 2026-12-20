//! The draft directory listings of the production adapter (`production.rs`):
//! the skeleton check, the empty-directory answer and the census listings.
use super::{CUSTODY, QUARANTINE};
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
