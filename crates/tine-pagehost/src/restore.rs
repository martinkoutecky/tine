//! Replace the graph's live page, journal, and asset-sidecar set from backup files.
//!
//! Coordinates preflight destination aliasing, same-filesystem recovery
//! reservation, no-replace retirement, and area iteration over `tine-store`'s
//! bounded `RestoreSession` capability (CN4/CN5).

use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use cap_std::{
    ambient_authority,
    fs::{Dir, OpenOptions},
};
use tine_base::io_error::IoError;
use tine_names::FileId;
use tine_store::host_seam::{RestoreSession, WriteTarget};
use tine_store::root_binding::BoundDirectory;
use tine_store::{Area, EditKind, GraphRev, Store};

static RECOVERY_SEQ: AtomicU64 = AtomicU64::new(0);
#[cfg(feature = "test-faults")]
static RESTORE_BOUNDARY: AtomicU64 = AtomicU64::new(0);

#[cfg(feature = "test-faults")]
fn restore_abort_boundary() {
    let index = RESTORE_BOUNDARY.fetch_add(1, Ordering::Relaxed);
    if std::env::var("TINE_RESTORE_ABORT_BOUNDARY")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        == Some(index)
    {
        std::process::abort();
    }
}

/// One caller-supplied snapshot file. `rel` is relative to `area`; `bytes`
/// are the content the caller already verified against its backup (restore
/// writes exactly these bytes and never re-reads a backup).
pub struct RestoreFile {
    /// Destination graph area.
    pub area: Area,
    /// Destination name relative to `area`.
    pub rel: String,
    /// The verified content to write.
    pub bytes: Vec<u8>,
}

/// Completed work and recovery locations, including after a partial failure.
#[derive(Debug)]
pub struct RestoreReport {
    /// Number of input files copied into the graph. A test oracle: the app
    /// reports recovery locations, never this count.
    #[cfg(any(test, feature = "test-faults"))]
    pub restored: u64,
    /// Same-filesystem recovery directories holding retired files.
    pub recovery: Vec<PathBuf>,
    /// Files another program wrote during the restore, left in place: a target
    /// it created before the no-replace copy (its bytes need not differ from
    /// the restore baseline), or a restored file that, read back, does not hold
    /// the restore's bytes.
    pub kept_external: Vec<FileId>,
    /// Revision published for a changed disk state, or the current revision
    /// if restore made no change. During a failed initial load this is the
    /// unchanged current revision even if restore wrote files: no view covers
    /// those writes until recovery's first view does.
    pub graph_rev: GraphRev,
}

/// A restore stopped at `phase`; `done` describes work already completed.
#[derive(Debug)]
pub struct RestoreFailed {
    /// Human-readable phase description. This is not a stable enum or a value
    /// suitable for programmatic branching.
    pub phase: String,
    /// Error that stopped the restore.
    pub cause: IoError,
    /// Work completed before the failure; recovery locations remain available.
    pub done: RestoreReport,
}

/// The failure as the window reads it: its kind first, then what was kept where.
impl std::fmt::Display for RestoreFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (kind, cause) = (&self.cause.kind, &self.cause.message);
        let recovery: Vec<_> = (self.done.recovery.iter())
            .map(|path| path.display().to_string())
            .collect();
        let kept: Vec<_> = (self.done.kept_external.iter())
            .map(|file| file.as_str())
            .collect();
        write!(
            f,
            "restore-failed:{kind:?}: {}: {cause}; recovery: {}; kept live: {}",
            self.phase,
            recovery.join(", "),
            kept.join(", ")
        )
    }
}

struct Recovery<'a> {
    bound: &'a BoundDirectory,
    root_target: WriteTarget,
    root: Dir,
    dir: Dir,
    path: PathBuf,
}

fn fail(phase: &str, cause: io::Error, done: RestoreReport) -> RestoreFailed {
    RestoreFailed {
        phase: phase.into(),
        cause: cause.into(),
        done,
    }
}

/// Restore page and journal text, asset `.edn` sidecars, and config from
/// caller-verified bytes. The input is the complete desired set in those
/// areas: every unlisted live page, journal, and asset sidecar is retired
/// into same-filesystem recovery roots. Graph files are retired under
/// `logseq/.recycle/<restore-id>`; asset sidecars under
/// `assets/.tine-restore-recovery/<restore-id>`. The returned `recovery`
/// paths locate them; there is no restore-import or cleanup call.
/// Passing only one page retires every other live page and journal; use a
/// transaction to replace one file. The app passes every file from a
/// verified whole-graph backup snapshot. Hidden asset recovery folders
/// are omitted by `scan_area`, but their reported paths can be inspected
/// with ordinary filesystem access or raw `Store::read` file ids.
/// Replaced files are retired too. An unlisted `config.edn` and
/// `custom.css` stay live. Only `config.edn` is accepted in the Meta area;
/// Trash targets and non-`.edn` assets are refused. A supplied config is
/// refused if it exceeds 64 MiB, is not UTF-8, fails the same parse-input
/// admission as graph load, names unsafe managed directories, or changes
/// the current pages/journals directories: this restore places
/// files in the current directories. Any `.edn` file under
/// assets counts as a sidecar, regardless of a matching PDF. Restore
/// copies sidecar bytes and supplies no EDN parser or sidecar schema.
/// Other asset files are left in place. The method then copies new files
/// with a no-replace publish. If another writer creates a target after it
/// was retired, that live file is kept, its id is in `kept_external`, and
/// restore stops with `RestoreFailed`: later inputs are not copied and later
/// extras are not retired. If another writer changes a file after it was
/// restored, theirs is kept too; restore finishes every other file and then
/// returns `RestoreFailed` naming it. `kept_external` is non-empty only on
/// failure. An empty or text-free input is accepted and retires all
/// live pages and journals; the safety snapshot and recovery roots retain
/// their prior bytes. It blocks saves and transactions
/// for the full operation. Cost includes all input bytes, all live page,
/// journal, and sidecar bytes hashed for baseline and publication, and an
/// asset-tree walk excluding earlier `.tine-restore-recovery` sidecars,
/// and a whole-graph reparse under the writer lock, even
/// for a small input. The file lists and baseline stamps retain O(live +
/// input file count) memory. A changed
/// restore publishes one
/// `Origin::Own` revision for the final disk state, including `Removed`
/// tuples for retired live files and a `logseq/config.edn` file tuple when
/// config changed.
/// The config is reloaded before the resulting view is published. A changed
/// partial result on failure publishes the final disk state after a
/// successful initial load. After a failed initial load, writes remain
/// guarded but publication waits for successful `refresh()` recovery.
/// An in-flight save holding the writer lock
/// finishes before this restore; a later save checks against restored
/// bytes. After any failure, check `done.recovery` and
/// `done.kept_external` when reconciling disk state; a retry retires the
/// partial result again. Existing `WholeGraph` views
/// remain captured snapshots until the final publication. `page()` and the
/// watcher wait for the writer lock; `scan_area()` can observe intermediate
/// files because it reads disk without that lock.
/// A crash can leave a partial restore with whole individual files and
/// recovery directories; there is no import or cleanup call. Each
/// retired entry, and every recovery directory created for it, is synced
/// before any replacement is published, so power loss cannot keep the
/// replacement while losing the retired original (one directory sync per
/// retired file plus one per created directory).
/// An editor must separately
/// preserve its unsaved buffer and compare its base revision before saving.
///
/// `graph_text: Some(hidden)` restores a whole-graph snapshot instead: text
/// arrives as `Area::Graph` files at their graph-relative paths (Pages and
/// Journals inputs are refused), and the unlisted live text retired is
/// every file in the graph-text scope as recorded at snapshot time, with
/// `hidden` in place of the live `:hidden`, into `<restore-id>/graph/`.
/// `None` is the configured-roots restore described above.
///
/// Two inputs that would be one file at their actual destination (names
/// differing in letter case where that directory folds case, or on Apple
/// volumes in Unicode normalization) refuse before anything is reserved,
/// retired or written; see `tine_files::destination_alias::check_destinations`.
pub(crate) fn restore(
    _kind: EditKind,
    store: &Store,
    mut files: Vec<RestoreFile>,
    graph_text: Option<(&[String], bool)>,
) -> Result<RestoreReport, RestoreFailed> {
    let (mut session, graph_rev) = match store.host_seam().begin_restore(graph_text) {
        Ok(opened) => opened,
        Err((graph_rev, error)) => {
            return Err(fail(
                "restore",
                error,
                RestoreReport {
                    #[cfg(any(test, feature = "test-faults"))]
                    restored: 0,
                    recovery: Vec::new(),
                    kept_external: Vec::new(),
                    graph_rev,
                },
            ));
        }
    };
    let mut done = RestoreReport {
        #[cfg(any(test, feature = "test-faults"))]
        restored: 0,
        recovery: Vec::new(),
        kept_external: Vec::new(),
        graph_rev,
    };
    for file in &files {
        if let Err(error) = session.admit_file(file.area, &file.rel, &file.bytes) {
            return Err(fail("restore", error, done));
        }
    }
    let assets_path = match session.check_live() {
        Ok(path) => path,
        Err((phase, error)) => return Err(fail(phase, error, done)),
    };
    let (pages_dir, journals_dir, trash_rel, asset_recovery_rel) = session.layout();
    let mut changed = false;
    let outcome: Result<(), (&'static str, io::Error)> = (|| {
        let (graph_bound, assets_bound) = session.bounds();
        let root_path = graph_bound.root().to_path_buf();
        // Destination identity has one owner (REVIEW-backup-zip-2 R2, E2):
        // resolved here, before any recovery area is reserved.
        let destinations = files.iter().map(|file| match file.area {
            Area::Pages => root_path.join(&pages_dir).join(&file.rel),
            Area::Journals => root_path.join(&journals_dir).join(&file.rel),
            Area::Assets => assets_path.join(&file.rel),
            Area::Graph => root_path.join(&file.rel),
            Area::Meta | Area::Trash => root_path.join("logseq/config.edn"),
        });
        tine_files::destination_alias::check_destinations(destinations)
            .map_err(|error| ("restore", error))?;
        let recovery_id = format!(
            "{}-pre-restore-extras-{}-{}",
            tine_config::date::utc_backup_stamp(),
            std::process::id(),
            RECOVERY_SEQ.fetch_add(1, Ordering::Relaxed)
        );
        let graph = graph_bound
            .write_target(&root_path)
            .and_then(|t| reserve(t, Path::new(trash_rel), &recovery_id, graph_bound))
            .map_err(|error| ("couldn't create restore recovery area", error))?;
        done.recovery.push(graph.path.clone());
        let assets = assets_bound
            .write_target(&assets_path)
            .and_then(|t| reserve(t, Path::new(asset_recovery_rel), &recovery_id, assets_bound))
            .map_err(|error| ("couldn't create asset restore recovery area", error))?;
        done.recovery.push(assets.path.clone());
        #[cfg(feature = "test-faults")]
        pause_after_binding_for_test(&root_path).map_err(|error| ("restore", error))?;

        // The old protocol completes one area before starting the next one.
        let text_areas = match graph_text {
            None => vec![
                (
                    Area::Journals,
                    "restore journals failed",
                    journals_dir.as_str(),
                    "journals",
                ),
                (
                    Area::Pages,
                    "restore pages failed",
                    pages_dir.as_str(),
                    "pages",
                ),
            ],
            Some(_) => vec![(Area::Graph, "restore graph text failed", "", "graph")],
        };
        for (area, phase, live_prefix, recovery_prefix) in
            text_areas
                .into_iter()
                .chain([(Area::Assets, "restore asset sidecars failed", "", "")])
        {
            let bound = if area == Area::Assets {
                &assets
            } else {
                &graph
            };
            let (mut names, mut written) = (HashSet::new(), HashSet::new());
            for file in files.iter_mut().filter(|file| file.area == area) {
                let live_rel = if live_prefix.is_empty() {
                    PathBuf::from(&file.rel)
                } else {
                    Path::new(live_prefix).join(&file.rel)
                };
                let recover_rel = if recovery_prefix.is_empty() {
                    PathBuf::from(&file.rel)
                } else {
                    Path::new(recovery_prefix).join(&file.rel)
                };
                let id = match area {
                    Area::Graph => FileId::from(file.rel.clone()),
                    _ => (store.file_id(area, &file.rel))
                        .map_err(|error| (phase, io::Error::other(format!("{error:?}"))))?,
                };
                let mut copying = false;
                let result: io::Result<()> = (|| {
                    if move_if_present(bound, &live_rel, &recover_rel)? {
                        changed = true;
                    }
                    copying = true;
                    copy_new(&session, &id, bound, &live_rel, &file.bytes)?;
                    changed = true;
                    Ok(())
                })();
                if let Err(error) = result {
                    if copying && error.kind() == io::ErrorKind::AlreadyExists {
                        done.kept_external.push(id);
                    }
                    return Err((phase, error));
                }
                names.insert(PathBuf::from(&file.rel));
                written.extend(file_of(&bound.root_target.join(&live_rel)));
                #[cfg(any(test, feature = "test-faults"))]
                {
                    done.restored += 1;
                }
            }
            let live_dir = if live_prefix.is_empty() {
                Path::new("")
            } else {
                Path::new(live_prefix)
            };
            // A listing may spell a folder otherwise than the backup did: the
            // disk, not the spelling, says whether it shows a file just written.
            let restored = |child: &Path| {
                names.contains(child)
                    || file_of(&bound.root_target.join(live_dir).join(child))
                        .is_some_and(|file| written.contains(&file))
            };
            retire_extras(
                &session,
                bound,
                live_dir,
                Path::new(recovery_prefix),
                &restored,
                area,
                &mut changed,
            )
            .map_err(|error| (phase, error))?;
        }
        if let Some(file) = files.iter_mut().find(|file| file.area == Area::Meta) {
            let live = Path::new("logseq/config.edn");
            real_parent(&graph.root, Path::new("logseq"), Some(&graph.root_target))
                .map_err(|error| ("couldn't prepare live config directory", error))?;
            if move_if_present(&graph, live, live)
                .map_err(|error| ("recover current config failed", error))?
            {
                changed = true;
            }
            let id = FileId::from("logseq/config.edn".to_string());
            if let Err(error) = copy_new(&session, &id, &graph, live, &file.bytes) {
                if error.kind() == io::ErrorKind::AlreadyExists {
                    done.kept_external.push(id);
                }
                return Err(("restore config failed", error));
            }
            changed = true;
            #[cfg(any(test, feature = "test-faults"))]
            {
                done.restored += 1;
            }
        }
        Ok(())
    })();
    let (graph_rev, overtaken) = session.finish(changed, outcome.is_ok());
    done.graph_rev = graph_rev;
    let complete = overtaken.is_empty();
    done.kept_external.extend(overtaken);
    match outcome {
        Ok(()) if complete => Ok(done),
        Ok(()) => Err(fail(
            "every other file was restored",
            io::Error::new(
                io::ErrorKind::WouldBlock,
                "another program wrote the files kept live at the same moment, so the backup's version is not in them",
            ),
            done,
        )),
        Err((phase, error)) => Err(fail(phase, error, done)),
    }
}

/// Create the recovery root `<parent_rel>/<id>` and make its entry, and every
/// ancestor entry up to `root_target`, durable before any file is retired into
/// it. Scenario: power loss after restore published the replacement bytes —
/// a recovery tree whose directory entries never reached disk loses the only
/// copy of a retired file (an external editor's edit made after the safety
/// snapshot). One sync per path component, once per restore.
fn reserve<'a>(
    root_target: WriteTarget,
    parent_rel: &Path,
    id: &str,
    bound: &'a BoundDirectory,
) -> io::Result<Recovery<'a>> {
    bound.check()?;
    let root = Dir::open_ambient_dir(&root_target, ambient_authority())?;
    let parent = real_parent(&root, parent_rel, Some(&root_target))?;
    let parent_path = root_target.join(parent_rel);
    let path = parent_path.join(id);
    parent.create_dir(id)?;
    let mut synced = parent_path;
    loop {
        tine_files::directory_durability::sync_directory_entry(&synced)?;
        if synced == *root_target || !synced.pop() {
            break;
        }
    }
    let dir = parent.open_dir(id)?;
    Ok(Recovery {
        bound,
        root_target,
        root,
        dir,
        path,
    })
}

/// Open `rel` under `root` without following symlinks. `create: Some(base)`
/// (`base` is `root`'s own path) creates missing components and syncs the
/// parent of each one it creates, so a file later published inside survives
/// power loss together with its directory chain (scenario as in [`reserve`]).
fn real_parent(root: &Dir, rel: &Path, create: Option<&Path>) -> io::Result<Dir> {
    let mut current = root.try_clone()?;
    let mut current_path = create.map(Path::to_path_buf);
    let path_kind = if create.is_some() {
        "restore recovery"
    } else {
        "live restore"
    };
    for component in rel.components() {
        let std::path::Component::Normal(name) = component else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{path_kind} path is not relative"),
            ));
        };
        if let Some(parent_path) = current_path.as_mut() {
            match current.create_dir(name) {
                Ok(()) => tine_files::directory_durability::sync_directory_entry(parent_path)?,
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
            parent_path.push(name);
        }
        let meta = current.symlink_metadata(name)?;
        if !meta.is_dir() || meta.file_type().is_symlink() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{path_kind} path contains a non-directory entry"),
            ));
        }
        current = current.open_dir(name)?;
    }
    Ok(current)
}

fn move_if_present(recovery: &Recovery<'_>, live: &Path, recover: &Path) -> io::Result<bool> {
    recovery.bound.check()?;
    let name = live
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing live file name"))?;
    let live_parent =
        match real_parent(&recovery.root, live.parent().unwrap_or(Path::new("")), None) {
            Ok(parent) => parent,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(error),
        };
    match live_parent.symlink_metadata(name) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Ok(meta) if meta.file_type().is_symlink() => {
            recovery
                .bound
                .write_target(&recovery.root_target.join(live))?;
        }
        Ok(meta) if meta.is_file() => {}
        Ok(_) => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "live restore target is not a regular file",
            ))
        }
        Err(error) => return Err(error),
    }
    let recovery_name = recover
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing recovery file name"))?;
    let recovery_parent_path = recovery
        .path
        .join(recover.parent().unwrap_or(Path::new("")));
    let recovery_parent = real_parent(
        &recovery.dir,
        recover.parent().unwrap_or(Path::new("")),
        Some(&recovery.path),
    )?;
    match recovery_parent.symlink_metadata(recovery_name) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Ok(_) => {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "restore recovery destination already exists",
            ))
        }
        Err(error) => return Err(error),
    }
    match tine_files::no_replace::rename_noreplace_dir(
        &live_parent,
        Path::new(name),
        &recovery_parent,
        recovery_name,
    ) {
        Ok(()) => {
            // The retired file is protected only once its recovery entry is
            // durable; the caller publishes the replacement after this
            // (power-loss scenario in [`reserve`]).
            tine_files::directory_durability::sync_directory_entry(&recovery_parent_path)?;
            #[cfg(feature = "test-faults")]
            restore_abort_boundary();
            Ok(true)
        }
        Err(rename_error) => {
            let mut source = live_parent.open(name)?.into_std();
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            let mut copy = recovery_parent
                .open_with(recovery_name, &options)?
                .into_std();
            io::copy(&mut source, &mut copy)?;
            tine_files::atomic_file::sync_file_handle(&copy)?;
            tine_files::directory_durability::sync_directory_entry(&recovery_parent_path)?;
            Err(io::Error::new(
                rename_error.kind(),
                format!("live file copied to recovery but could not be atomically detached: {rename_error}"),
            ))
        }
    }
}

fn copy_new(
    session: &RestoreSession<'_>,
    id: &FileId,
    recovery: &Recovery<'_>,
    live: &Path,
    bytes: &[u8],
) -> io::Result<()> {
    recovery.bound.check()?;
    real_parent(
        &recovery.root,
        live.parent().unwrap_or(Path::new("")),
        Some(&recovery.root_target),
    )?;
    if live.file_name().is_none() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "missing live file name",
        ));
    }
    let rel = live.to_str().expect("restore inputs name files as strings");
    // The shared no-replace create: an occupied target is `AlreadyExists`.
    session.write_new(id, &recovery.root_target, rel, bytes)?;
    #[cfg(feature = "test-faults")]
    restore_abort_boundary();
    Ok(())
}

/// Which file `path` names, as the system tells it (two spellings of one name
/// give one answer): volume and inode, on Windows the name the disk has. `None`
/// for a symlink and where the system does not say.
fn file_of(path: &Path) -> Option<impl Eq + std::hash::Hash> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if meta.is_symlink() {
        return None;
    }
    #[cfg(unix)]
    let file = {
        use std::os::unix::fs::MetadataExt;
        Some((meta.dev(), meta.ino()))
    };
    #[cfg(not(unix))]
    let file = std::fs::canonicalize(path).ok();
    file
}

/// Retire every live text file (or asset sidecar) under `live_dir` that the
/// restore did not write. Directories are queued, not recursed into, so a
/// delivered tree of any depth costs heap, not stack (I-22). The directory
/// popped next (the last one queued) keeps a handle opened from its parent, so
/// a deep chain costs O(depth) opens, not O(depth²), with at most two open.
fn retire_extras(
    session: &RestoreSession<'_>,
    recovery: &Recovery<'_>,
    live_dir: &Path,
    recovery_prefix: &Path,
    restored: &dyn Fn(&Path) -> bool,
    area: Area,
    changed: &mut bool,
) -> io::Result<()> {
    // A name that is not UTF-8 is never graph text, but an asset folder may
    // have one; its lossy spelling cannot turn into the recovery folder's name.
    let in_scope = |child: &Path, dir: bool| {
        (area == Area::Assets || child.to_str().is_some())
            && session.in_scope(area, &child.to_string_lossy(), dir)
    };
    let mut pending: Vec<(PathBuf, Option<Dir>)> = vec![(PathBuf::new(), None)];
    while let Some((rel, handle)) = pending.pop() {
        let current = match handle.map_or_else(
            || real_parent(&recovery.root, &live_dir.join(&rel), None),
            Ok,
        ) {
            Ok(value) => value,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        let queued = pending.len();
        for entry in current.read_dir(".")? {
            let entry = entry?;
            let name = entry.file_name();
            let child = rel.join(&name);
            let kind = entry.file_type()?;
            if kind.is_dir() {
                if area == Area::Assets {
                    if !in_scope(&child, true) {
                        continue;
                    }
                } else if name.to_str().is_none_or(|s| s.starts_with('.'))
                    || (area == Area::Graph && !in_scope(&child, true))
                {
                    continue;
                }
                pending.push((child, None));
            } else if ((area == Area::Assets
                && kind.is_file()
                && tine_names::file_kind::is_asset_sidecar_path(&child))
                || (area != Area::Assets
                    && (kind.is_file() || kind.is_symlink())
                    && tine_names::file_kind::is_graph_text_path(&child)
                    && (area != Area::Graph || in_scope(&child, false))))
                && !restored(&child)
            {
                let live = live_dir.join(&child);
                let recover = recovery_prefix.join(&child);
                if move_if_present(recovery, &live, &recover)? {
                    *changed = true;
                }
            }
        }
        if pending.len() > queued {
            let (rel, handle) = pending.last_mut().expect("queued above");
            let name = rel.file_name().expect("queued child has a name");
            // Any failure here leaves `None`: `real_parent` then repeats the
            // same checks from the root and reports the error.
            *handle = current
                .symlink_metadata(name)
                .ok()
                .filter(|meta| meta.is_dir() && !meta.file_type().is_symlink())
                .and_then(|_| current.open_dir(name).ok());
        }
    }
    Ok(())
}

#[cfg(feature = "test-faults")]
fn pause_after_binding_for_test(root: &Path) -> io::Result<()> {
    let request = root.join(".tine-restore-test-pause");
    if !request.exists() {
        return Ok(());
    }
    std::fs::write(root.join(".tine-restore-test-paused"), b"ready")?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !root.join(".tine-restore-test-resume").exists() {
        if std::time::Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "restore test pause timed out",
            ));
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    Ok(())
}

#[cfg(test)]
mod config_directory_tests {
    use super::*;
    use std::fs;

    #[test]
    fn restore_refuses_directory_switch_and_accepts_current_layout() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("pages")).unwrap();
        fs::create_dir_all(root.join("journals")).unwrap();
        fs::create_dir_all(root.join("assets")).unwrap();
        fs::write(root.join("pages/A.md"), "- keep me\n").unwrap();
        let source = root.join("candidate.edn");
        fs::write(&source, "{:pages-directory \"other\"}\n").unwrap();
        let store = Store::open(root, Default::default()).unwrap().0;
        store.whole_graph().unwrap();
        let candidate = |path: &Path| RestoreFile {
            area: Area::Meta,
            rel: "config.edn".into(),
            bytes: fs::read(path).unwrap(),
        };
        assert!(restore(
            EditKind::ReplacePage,
            &store,
            vec![candidate(&source)],
            None
        )
        .is_err());
        assert_eq!(fs::read(root.join("pages/A.md")).unwrap(), b"- keep me\n");
        fs::write(
            &source,
            "{:pages-directory \"pages\" :journals-directory \"journals\"}\n",
        )
        .unwrap();
        let page_source = root.join("page-source.md");
        fs::write(&page_source, "- keep me\n").unwrap();
        let result = restore(
            EditKind::ReplacePage,
            &store,
            vec![
                candidate(&source),
                RestoreFile {
                    area: Area::Pages,
                    rel: "A.md".into(),
                    bytes: fs::read(&page_source).unwrap(),
                },
            ],
            None,
        );
        assert!(result.is_ok(), "{result:?}");
        store.close();
    }

    #[test]
    fn restore_refuses_unloadable_config_before_retiring_pages() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("pages")).unwrap();
        fs::create_dir_all(root.join("assets")).unwrap();
        fs::write(root.join("pages/A.md"), b"- keep me\n").unwrap();
        let source = root.join("candidate.edn");
        let store = Store::open(root, Default::default()).unwrap().0;
        for bytes in [
            vec![0xff, 0xfe],
            format!("{}\n", "(".repeat(129) + &")".repeat(129)).into_bytes(),
        ] {
            fs::write(&source, &bytes).unwrap();
            let input = RestoreFile {
                area: Area::Meta,
                rel: "config.edn".into(),
                bytes: bytes.clone(),
            };
            assert!(restore(EditKind::ReplacePage, &store, vec![input], None).is_err());
            assert_eq!(fs::read(root.join("pages/A.md")).unwrap(), b"- keep me\n");
        }
        store.close();
    }
}

#[cfg(test)]
mod destination_tests {
    use super::*;
    use std::fs;
    use tine_store::test_host_probes as probes;

    #[cfg(not(target_os = "android"))]
    #[test]
    fn l9_restore_refuses_a_replaced_root_before_reserving_recovery() {
        let data = tempfile::tempdir().unwrap();
        let root = data.path().join("graph");
        fs::create_dir_all(root.join("pages")).unwrap();
        fs::create_dir_all(root.join("assets")).unwrap();
        fs::write(root.join("pages/A.md"), b"- original\n").unwrap();
        let store = Store::open(&root, Default::default()).unwrap().0;
        // Windows refuses a directory rename while a background read holds a
        // file inside it open. Finish loading and join the watcher so this
        // test's rename cannot race their reads; keep the store open to
        // exercise restore's root-identity guard.
        store.whole_graph().unwrap();
        store.stop_watcher_for_tests();
        fs::rename(&root, data.path().join("moved")).unwrap();
        fs::create_dir_all(root.join("assets")).unwrap();
        let result = restore(
            EditKind::ReplacePage,
            &store,
            vec![RestoreFile {
                area: Area::Pages,
                rel: "A.md".into(),
                bytes: b"- backup\n".to_vec(),
            }],
            None,
        );
        let error = result.expect_err("must never restore into a replacement graph");
        assert!(error.cause.message.contains("GraphRootMoved"), "{error:?}");
        assert!(
            error.done.recovery.is_empty(),
            "nothing reserved under the replacement"
        );
        assert!(!root.join("pages/A.md").exists());
        assert_eq!(
            fs::read(data.path().join("moved/pages/A.md")).unwrap(),
            b"- original\n"
        );
    }

    fn graph() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        let root = base.join("graph");
        fs::create_dir_all(root.join("pages")).unwrap();
        fs::write(root.join("pages/A.md"), "- keep me\n").unwrap();
        // The assets target: external where the host can link it.
        #[cfg(unix)]
        let target = {
            let target = base.join("folding-target");
            fs::create_dir_all(&target).unwrap();
            std::os::unix::fs::symlink(&target, root.join("assets")).unwrap();
            target
        };
        #[cfg(not(unix))]
        let target = {
            fs::create_dir_all(root.join("assets")).unwrap();
            root.join("assets")
        };
        fs::write(target.join("old.edn"), "{:old true}").unwrap();
        (dir, root)
    }

    fn open(root: &Path) -> Store {
        let assets = root.join("assets");
        let external = fs::symlink_metadata(&assets).unwrap().is_symlink();
        let options = tine_store::OpenOptions {
            approved_external_assets: external.then(|| fs::canonicalize(&assets).unwrap()),
            ..Default::default()
        };
        let store = Store::open(root, options).unwrap().0;
        store.whole_graph().unwrap();
        store
    }

    #[cfg(unix)]
    #[test]
    fn external_assets_admission_precedes_recovery_creation() {
        let (_dir, root) = graph();
        let store = open(&root);
        let assets = fs::canonicalize(root.join("assets")).unwrap();
        let error = probes::deny_target_after(&assets, 0, || {
            restore(
                EditKind::ReplacePage,
                &store,
                vec![RestoreFile {
                    area: Area::Assets,
                    rel: "new.edn".into(),
                    bytes: b"{}".to_vec(),
                }],
                None,
            )
        })
        .unwrap_err();
        assert_eq!(error.cause.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(error.done.recovery.len(), 1);
        assert_eq!(names(&assets), ["old.edn"]);
        assert_eq!(fs::read(root.join("pages/A.md")).unwrap(), b"- keep me\n");
        store.close();
    }

    #[cfg(unix)]
    #[test]
    fn external_assets_reservation_rechecks_graph_after_admission() {
        let (dir, root) = graph();
        let store = open(&root);
        store.stop_watcher_for_tests();
        let assets = fs::canonicalize(root.join("assets")).unwrap();
        let target = probes::ensure_asset_write_target(&store, &assets).unwrap();
        fs::rename(&root, dir.path().join("moved")).unwrap();
        let bound = probes::bound_directory(&store);
        let result = reserve(
            target,
            Path::new(tine_files::asset_watch::ASSET_RECOVERY),
            "restore",
            &bound,
        );
        assert!(result.is_err());
        assert_eq!(names(&assets), ["old.edn"]);
        store.close();
    }

    /// A folder name that is not UTF-8 still holds sidecars restore retires.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_non_utf8_asset_folder_is_retired_like_any_other() {
        use std::os::unix::ffi::OsStrExt;
        let (_dir, root) = graph();
        let folder = std::ffi::OsStr::from_bytes(b"caf\xe9");
        let assets = fs::canonicalize(root.join("assets")).unwrap();
        fs::create_dir(assets.join(folder)).unwrap();
        fs::write(assets.join(folder).join("hl.edn"), b"{:old 1}").unwrap();
        let store = open(&root);
        let report = restore(EditKind::ReplacePage, &store, Vec::new(), None).unwrap();
        assert!(!assets.join(folder).join("hl.edn").exists());
        assert_eq!(
            fs::read(report.recovery[1].join(folder).join("hl.edn")).unwrap(),
            b"{:old 1}"
        );
        store.close();
    }

    fn inputs() -> Vec<RestoreFile> {
        let file = |area, rel: &str, bytes: &str| RestoreFile {
            area,
            rel: rel.into(),
            bytes: bytes.as_bytes().to_vec(),
        };
        vec![
            file(Area::Pages, "A.md", "- restored\n"),
            file(Area::Assets, "Pic.edn", "{:upper true}"),
            file(Area::Assets, "pic.edn", "{:lower true}"),
        ]
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    /// E2 (REVIEW-backup-zip-2 R2): a case-sensitive graph root with a
    /// case-insensitive assets target. The host cannot make such a volume,
    /// so the probe's answer is injected at this seam: the assets target
    /// folds, the graph root does not. The sidecar pair refuses before
    /// anything is retired or reserved.
    #[test]
    fn a_pair_aliasing_only_at_the_assets_target_refuses_before_mutation() {
        let (_dir, root) = graph();
        let store = open(&root);
        let target = probes::assets_path(&store);
        let result = tine_files::destination_alias::with_case_probe(
            |dir: &Path| {
                matches!(
                    dir.file_name().and_then(|name| name.to_str()),
                    Some("folding-target" | "assets")
                )
            },
            || restore(EditKind::ReplacePage, &store, inputs(), None),
        );
        let error = result.expect_err("a destination alias must refuse");
        assert_eq!(error.cause.kind, io::ErrorKind::InvalidInput);
        assert!(error.done.recovery.is_empty());
        assert_eq!(fs::read(root.join("pages/A.md")).unwrap(), b"- keep me\n");
        assert_eq!(names(&root.join("pages")), ["A.md"]);
        assert_eq!(names(&target), ["old.edn"]);
        assert!(!root.join("logseq/.recycle").exists());
        store.close();
    }

    /// The same pair where both destinations tell case apart restores both
    /// files. Uses the real probe, so it runs where the host's temporary
    /// volume is case-sensitive (Linux); elsewhere it says so and stops.
    #[test]
    fn the_same_pair_on_case_sensitive_destinations_restores_both() {
        use tine_files::destination_alias::NamePolicy;
        let (_dir, root) = graph();
        let store = open(&root);
        let target = probes::assets_path(&store);
        if NamePolicy::probe(&target) == NamePolicy::FoldCaseAndUnicode
            || NamePolicy::probe(&root.join("pages")) == NamePolicy::FoldCaseAndUnicode
        {
            eprintln!("skipped: this host's temporary volume folds case");
        } else {
            let result = restore(EditKind::ReplacePage, &store, inputs(), None);
            assert!(result.is_ok(), "{result:?}");
            assert_eq!(fs::read(target.join("Pic.edn")).unwrap(), b"{:upper true}");
            assert_eq!(fs::read(target.join("pic.edn")).unwrap(), b"{:lower true}");
            assert_eq!(fs::read(root.join("pages/A.md")).unwrap(), b"- restored\n");
        }
        store.close();
    }

    /// The live folder is `Folder/`, the backup spells it `folder/` (renamed in
    /// case since), for pages and PDF highlights. On a disk that folds case
    /// every file of the backup must stay in the graph and nothing the restore
    /// wrote may land in its recovery folder; a live file the backup lacks
    /// still goes there. Where the disk tells case apart (Linux) the two
    /// spellings stay two folders.
    #[test]
    fn a_folder_renamed_in_case_keeps_the_restored_pages() {
        use tine_files::destination_alias::NamePolicy;
        let (_dir, root) = graph();
        let store = open(&root);
        fs::create_dir_all(root.join("pages/Folder")).unwrap();
        fs::write(root.join("pages/Folder/b.md"), b"- live b\n").unwrap();
        fs::write(root.join("pages/Folder/c.md"), b"- live c\n").unwrap();
        fs::create_dir_all(root.join("assets/Folder")).unwrap();
        fs::write(root.join("assets/Folder/h.edn"), b"live h").unwrap();
        let file = |rel: &str, bytes: &str| RestoreFile {
            area: Area::Pages,
            rel: rel.into(),
            bytes: bytes.as_bytes().to_vec(),
        };
        let folds = NamePolicy::probe(&root.join("pages")) == NamePolicy::FoldCaseAndUnicode;
        let result = restore(
            EditKind::ReplacePage,
            &store,
            vec![
                file("A.md", "- backup a\n"),
                file("folder/b.md", "- backup b\n"),
                file("folder/d.md", "- backup d\n"),
                RestoreFile {
                    area: Area::Assets,
                    rel: "folder/i.edn".into(),
                    bytes: b"backup i".to_vec(),
                },
            ],
            None,
        );
        let report = result.expect("the restore succeeds");
        assert_eq!(
            fs::read(root.join("assets/folder/i.edn")).unwrap(),
            b"backup i"
        );
        let asset_recovery = report.recovery[1].join(if folds { "Folder" } else { "folder" });
        assert!(!asset_recovery.join("i.edn").exists());
        let mut recovered = Vec::new();
        let mut stack = vec![report.recovery[0].clone()];
        while let Some(dir) = stack.pop() {
            for entry in fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                } else {
                    recovered.push(fs::read_to_string(&path).unwrap());
                }
            }
        }
        recovered.sort();
        if folds {
            assert_eq!(
                fs::read(root.join("pages/folder/b.md")).unwrap(),
                b"- backup b\n"
            );
            assert_eq!(
                fs::read(root.join("pages/folder/d.md")).unwrap(),
                b"- backup d\n"
            );
            assert!(!root.join("pages/folder/c.md").exists());
            assert_eq!(recovered, ["- keep me\n", "- live b\n", "- live c\n"]);
        } else {
            // NTFS and APFS fold case by default, as do the hosted runners.
            assert!(
                !cfg!(any(windows, target_os = "macos")),
                "this test expects a case-insensitive temp volume on Windows and macOS"
            );
            eprintln!("this volume tells case apart; only the control runs");
            assert_eq!(
                fs::read(root.join("pages/folder/b.md")).unwrap(),
                b"- backup b\n"
            );
            assert_eq!(
                fs::read(root.join("pages/folder/d.md")).unwrap(),
                b"- backup d\n"
            );
            assert!(!root.join("pages/Folder/b.md").exists());
            assert_eq!(recovered, ["- keep me\n", "- live b\n", "- live c\n"]);
        }
        store.close();
    }

    /// Drive the real mechanisms behind dir-prefix (`Folder/a.md` +
    /// `folder/b.md`) and file-vs-dir (`Folder.md` + `folder.md/b.md`)
    /// refusals:
    /// - `retire_extras` retires every listed file its caller did not write.
    /// - `check_destinations` refuses both dir-prefix twins and file-vs-dir
    ///   collisions (folding and exact) before reserving any recovery area.
    #[test]
    fn dir_prefix_retire_extras_hazard_and_file_vs_dir_refuse_before_mutation() {
        let (_dir, root) = graph();
        let store = open(&root);
        fs::create_dir_all(root.join("pages/Folder")).unwrap();
        fs::write(root.join("pages/Folder/a.md"), b"- a\n").unwrap();
        fs::write(root.join("pages/Folder/b.md"), b"- b\n").unwrap();
        let (session, _) = store.host_seam().begin_restore(None).unwrap();
        let root_target = probes::ensure_write_target(&store, &probes::root(&store)).unwrap();
        let bound = probes::bound_directory(&store);
        let recovery = reserve(
            root_target,
            Path::new("logseq/.tine-trash"),
            "test-prefix",
            &bound,
        )
        .unwrap();
        let restored: HashSet<PathBuf> =
            [PathBuf::from("Folder/a.md"), PathBuf::from("folder/b.md")]
                .into_iter()
                .collect();
        let mut changed = false;
        retire_extras(
            &session,
            &recovery,
            Path::new("pages"),
            Path::new("pages"),
            &|child: &Path| restored.contains(child),
            Area::Pages,
            &mut changed,
        )
        .unwrap();
        drop(session);
        assert!(changed);
        assert!(root.join("pages/Folder/a.md").is_file());
        assert!(!root.join("pages/Folder/b.md").exists());
        assert_eq!(
            fs::read(recovery.path.join("pages/Folder/b.md")).unwrap(),
            b"- b\n"
        );
        store.close();

        let (_dir2, root) = graph();
        let store = open(&root);
        let file = |rel: &str, bytes: &str| RestoreFile {
            area: Area::Pages,
            rel: rel.into(),
            bytes: bytes.as_bytes().to_vec(),
        };
        let err = tine_files::destination_alias::with_case_probe(
            |_| true,
            || {
                restore(
                    EditKind::ReplacePage,
                    &store,
                    vec![file("Folder/a.md", "- a\n"), file("folder/b.md", "- b\n")],
                    None,
                )
            },
        )
        .expect_err("dir-prefix twin on folding volume must refuse");
        assert_eq!(err.cause.kind, io::ErrorKind::InvalidInput);
        assert!(err.done.recovery.is_empty());
        assert!(!probes::trash_root(&root).exists());
        assert_eq!(fs::read(root.join("pages/A.md")).unwrap(), b"- keep me\n");

        let err_folding = tine_files::destination_alias::with_case_probe(
            |_| true,
            || {
                restore(
                    EditKind::ReplacePage,
                    &store,
                    vec![
                        file("Folder.md", "- file\n"),
                        file("folder.md/b.md", "- nested\n"),
                    ],
                    None,
                )
            },
        )
        .expect_err("file-vs-dir collision on folding volume must refuse");
        assert_eq!(err_folding.cause.kind, io::ErrorKind::InvalidInput);
        assert!(err_folding.done.recovery.is_empty());
        assert!(!probes::trash_root(&root).exists());

        let err_exact = restore(
            EditKind::ReplacePage,
            &store,
            vec![
                file("Folder.md", "- file\n"),
                file("Folder.md/b.md", "- nested\n"),
            ],
            None,
        )
        .expect_err("exact file-vs-dir collision must refuse before retiring live files");
        assert_eq!(err_exact.cause.kind, io::ErrorKind::InvalidInput);
        assert!(err_exact.done.recovery.is_empty());
        assert!(!probes::trash_root(&root).exists());
        assert_eq!(fs::read(root.join("pages/A.md")).unwrap(), b"- keep me\n");

        store.close();
    }
}
