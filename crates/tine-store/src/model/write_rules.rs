//! Stateless file and name rules the write door hands the engine as they are
//! (`crate::write_door`): the typed writers over a checked target, the trash
//! layout, and the page-input bound. Future homes: tine-files, tine-names.
use super::*;

/// A page file's bytes behind the parse-input bound, with the open file's metadata, taken before its
/// bytes are read (GH #623: an own-write stamp without another open).
pub fn read_parse_bytes_observed(path: &Path) -> io::Result<(Vec<u8>, fs::Metadata)> {
    let mut input = fs::File::open(path)?;
    read_parse_open_file(&mut input)
}

/// Refuse `bytes` the parser must not be given as the file at `path` (size, encoding).
pub fn validate_parse_bytes_for_path(bytes: &[u8], path: &Path) -> io::Result<()> {
    validate_parse_text(bytes, path).map(|_| ())
}

/// What withdrawing a file to conflict trash found.
pub enum Withdrawal {
    /// The file held the expected bytes and is now at this trash id.
    Exact(FileId),
    /// The file held other bytes and is live again at its path.
    ExternalLive,
    /// The file held other bytes and could not go back: it is at this id.
    ExternalRecovery(FileId),
    /// No file was there.
    Missing,
}

/// Single trash destination owner (D-20261218-TRL): flat OG Logseq `logseq/.recycle/`.
pub const TRASH_REL: &str = "logseq/.recycle";
/// Where an earlier Tine put deleted files, in typed buckets: read, never written.
pub(crate) const LEGACY_TRASH_REL: &str = "logseq/.tine-trash";

/// Whether the graph-relative `rel` is inside Tine's trash.
pub fn is_trash_rel(rel: &str) -> bool {
    [TRASH_REL, LEGACY_TRASH_REL].iter().any(|dir| {
        rel.strip_prefix(dir)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    })
}

/// The trash entry for the graph-relative `rel`, stamped now and tagged `tag`.
pub fn trash_file(rel: &str, tag: &str) -> FileId {
    // The flat name drops the folder, so a file outside `assets/` whose flat name starts with `assets_` would
    // read as a trashed asset and be purged; it gets a tag instead, so it is kept as a recovery copy
    // (review 6403f86fe F1).
    let outside_assets = !rel.starts_with("assets/") && !rel.starts_with("assets\\");
    let tag = if tag.is_empty() && outside_assets && trash_payload(rel, "").starts_with("assets_") {
        "file"
    } else {
        tag
    };
    let prefix = if tag.is_empty() {
        format!("{}__", trash_stamp())
    } else {
        format!("{}__{tag}__", trash_stamp())
    };
    FileId::from(format!("{TRASH_REL}/{}", trash_payload(rel, &prefix)))
}

/// The time stamp trash entries are named with.
pub fn trash_stamp() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::UNIX_EPOCH;
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let ms = tine_base::clock::system_now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    format!("{ms}-{}", SEQ.fetch_add(1, Ordering::Relaxed))
}

/// Atomically move one file without ever replacing an existing destination.
/// Platform-native no-replace rename semantics ensure the source name and inode
/// cannot be swapped between a check and an unlink.
pub fn move_file_noreplace(src: &Path, dest: &WriteTarget) -> io::Result<()> {
    tine_files::no_replace::move_file_noreplace(src, dest)
}

/// Remove the file at a checked target.
pub fn remove_graph_file(path: &WriteTarget) -> io::Result<()> {
    fs::remove_file(path)
}

/// Remove the empty folder at a checked target.
pub fn remove_graph_dir(path: &WriteTarget) -> io::Result<()> {
    fs::remove_dir(path)
}

/// Atomically publish a newly-created file without clobbering a destination that
/// appeared after the caller's collision check. The payload is fsynced in a
/// same-directory temp, then atomically renamed into the final name only if absent.
pub fn atomic_write_new(path: &WriteTarget, bytes: &[u8]) -> io::Result<()> {
    tine_files::atomic_file::atomic_write_new(path, bytes)
}

/// Atomic write: write to a temp file in the same directory, then rename. The
/// temp name is unique per write (pid + sequence) so two concurrent writers to
/// the same path (e.g. an autosave and a highlight/rename rewrite) can't truncate
/// each other's temp; the rename is still atomic. The temp is removed if the
/// write fails, so a unique name never leaks an orphan behind.
pub fn atomic_write(path: &WriteTarget, bytes: &[u8]) -> io::Result<()> {
    tine_files::atomic_file::atomic_write(path, bytes)
}

/// Replace `path` with `bytes` only while it still holds `old`: the temp is
/// synced, `after_temp_sync` runs (a fault point), then the comparison and
/// the rename (`PreparedWrite::publish_if`), then the directory sync, whose
/// failure follows a completed rename (`is_directory_sync_failure`). A
/// changed file is the caller's `changed(absent)` error.
pub fn replace_if(
    path: &WriteTarget,
    bytes: &[u8],
    old: &[u8],
    after_temp_sync: impl FnOnce() -> io::Result<()>,
    changed: impl FnOnce(bool) -> io::Error,
) -> io::Result<()> {
    use tine_files::atomic_file::{Mode, PreparedWrite, Published, Source, TempTag};
    let mut prepared =
        PreparedWrite::prepare(path, Source::Bytes(bytes), Mode::Default, TempTag::Replace)?;
    after_temp_sync()?;
    match prepared.publish_if_and_sync(Some(old), || Ok(()))? {
        // `Kept`: the bytes are at `path`, the displaced version beside it.
        Published::Done | Published::Kept { .. } => Ok(()),
        Published::Changed { absent } => Err(changed(absent)),
    }
}

/// Copy into a newly-created destination without replacing a path that appeared
/// concurrently (temp tag `.restore`). Used by restore after the previous live
/// inode has been moved to recovery: a sync writer that recreates the live name
/// wins and the restore aborts instead of clobbering it.
pub fn atomic_copy_new(src: &Path, dst: &WriteTarget) -> io::Result<()> {
    use tine_files::atomic_file::{Mode, PreparedWrite, Source};
    let input = fs::File::open(src)?;
    PreparedWrite::prepare(
        dst,
        Source::File(&input, u64::MAX),
        Mode::Default,
        tine_files::atomic_file::TempTag::Restore,
    )?
    .publish_and_sync(true)
}

/// Copy from an already-open source capability into a new destination while
/// enforcing a byte ceiling during the stream (temp tag `.capture`, [`tine_files::atomic_file::TempTag::Capture`]). This is
/// the native-capture path: it avoids reopening an attacker-replaceable
/// pathname and avoids whole-value Android/IPC/base64 amplification.
pub fn atomic_copy_file_new(
    input: &mut fs::File,
    dst: &WriteTarget,
    max_bytes: u64,
) -> io::Result<()> {
    use tine_files::atomic_file::{Mode, PreparedWrite, Source};
    PreparedWrite::prepare(
        dst,
        Source::File(input, max_bytes),
        Mode::Default,
        tine_files::atomic_file::TempTag::Capture,
    )?
    .publish_and_sync(true)
}
