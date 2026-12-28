//! Applying a pull: the fast-forward of ADR 0078 §4 (rev 2), as the storage
//! model s3.7 specifies it (`docs/storage-model/spec/SPEC-s37-gitpull.md`;
//! journal D-20261028-SG, D-20261028-GU).
//!
//! Fetch leaves the upstream tip `U` in the branch's remote-tracking ref. With
//! `H` = `HEAD` and `U` a strict descendant of `H`, the changed paths are
//! applied without git's checkout:
//!
//! 1. a pre-check that refuses by name before anything is written;
//! 2. pages through page-host operations planned from `H`'s bytes, refusing
//!    unsaved input (one operation per detected rename, one for the rest);
//! 3. other files through the store's guarded transactions;
//! 4. under `index.lock`, a durability barrier over every changed path,
//!    those skipped as already at `U` included (P2);
//! 5. the index entries moved to `U`'s blobs and the index installed durably,
//!    then the branch moved from `H` to `U` by compare-and-swap (P1, P1b).
//!    Tine's own `logseq/.tine-*` entries take `U`'s too, though their files
//!    are never written (D-20261029-GT), so nothing is staged after a pull.
//!
//! Anything that stops before step 5 leaves `HEAD` at `H`; the next cycle
//! resumes from step 1. Meanwhile every autocommit skips ([`defers_autocommit`],
//! P3) while each path that differs from `H` holds its `U` blob or is one this
//! process's pull applied (P4). Stated limit (D-20261028-GU): a pulled path
//! edited back to exactly its `H` bytes, followed by a crash, power cut or
//! graph switch before step 5, is overwritten by the resume; that text is
//! `H`'s blob and stays in git history.
//!
//! A diverged branch has no such `U`. When the user goes on all the same,
//! [`crate::git_way_out`] makes one: a commit on top of `H` and the server's
//! tip, which the same steps apply, its conflict copies first.
//!
//! The whole pull holds the runs' lock (ADR §3), so no autocommit or run
//! commit falls between its steps. Sync needs the graph root to be the work
//! tree root (ADR §1): a bigger repository's fast-forward changes files Tine
//! does not own.
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tine_engine::WriteEngine;

use git2::{Delta, FileMode, ObjectType, Oid};
use tine_engine::{Content, HostEffect, HostOp, Input, TrashIf, TxOutcome};
use tine_names::{FileId, PageId};
use tine_pagehost::ApplyRefusal;
use tine_store::{EditKind, FileRev, Why};

use crate::git_autocommit::{self, GitEnvironment, Outcome, Unusable, WorkerBinding};
use crate::git_run::{LockRefusal, Repo, RUN_LOCK};
use crate::git_way_out;

const REFLOG: &str = "tine: pull (fast-forward)";

/// Why a pull did not land now, but may on a later cycle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Held {
    /// A pulled page has unsaved input (`pull-held: unsaved`).
    Unsaved(String),
    /// A file no longer holds its `H` bytes (`pull-held: changed`): the next
    /// cycle autocommits it, then the pull is `diverged`.
    Changed(String),
    /// Other work holds the pages, or another git command runs
    /// (`pull-held: busy`).
    Busy(String),
}

/// What one pull cycle came to (ADR 0078 §4, the refusal table).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PullOutcome {
    /// `HEAD` already is, or descends from, the upstream tip.
    UpToDate,
    /// The branch moved from `from` to `to`; `written` paths were written
    /// this cycle (the others were already at `to`). `overtaken` paths hold
    /// what another program put there as they were written: theirs stays, a
    /// change of this device against `to`.
    Landed {
        from: Oid,
        to: Oid,
        written: usize,
        overtaken: Vec<String>,
    },
    /// The upstream tip is not a descendant of `HEAD` (or became not one):
    /// phase 1 stops. A race can leave earlier file publications in place.
    Diverged(String),
    Held(Held),
    /// Some paths may be at `U`, the ref is at `H`: the resume finishes it
    /// (`pull-incomplete`).
    Incomplete(String),
    /// The repository content needs the user (`pull-refused`); nothing was
    /// written this cycle.
    Refused {
        path: String,
        reason: String,
    },
    /// A refusal after publication began: files were already updated; the
    /// named path needs attention before this pending target can finish.
    StoppedPartway {
        path: String,
        reason: String,
    },
    /// The branch has no upstream to pull from.
    NoUpstream,
    /// The repository or its configuration cannot sync (`refused: …`).
    Unusable(Unusable),
}

impl PullOutcome {
    pub fn code(&self) -> &'static str {
        match self {
            Self::UpToDate => "up-to-date",
            Self::Landed { .. } => "landed",
            Self::Diverged(_) => "diverged",
            Self::Held(Held::Unsaved(_)) => "pull-held-unsaved",
            Self::Held(Held::Changed(_)) => "pull-held-changed",
            Self::Held(Held::Busy(_)) => "pull-held-busy",
            Self::Incomplete(_) => "pull-incomplete",
            Self::Refused { .. } => "pull-refused",
            Self::StoppedPartway { .. } => "pull-stopped",
            Self::NoUpstream => "no-upstream",
            Self::Unusable(_) => "refused",
        }
    }
}

// ---- P4: what this process applied -------------------------------------------

/// Paths this process's pull put `U`'s blob into, for one `(H, U)` per work
/// tree (s3.7 P4). In memory only: a crash forgets it (the stated limit).
struct Applied {
    base: Oid,
    upstream: Oid,
    branch: String,
    paths: Arc<Mutex<BTreeSet<PageId>>>,
}

static APPLIED: Mutex<Option<HashMap<PathBuf, Applied>>> = Mutex::new(None);

pub(crate) fn applied_paths(key: &Path, base: Oid, upstream: Oid) -> HashSet<String> {
    let map = APPLIED.lock().unwrap_or_else(|p| p.into_inner());
    map.as_ref()
        .and_then(|m| m.get(key))
        .filter(|a| a.base == base && a.upstream == upstream)
        .map(|a| {
            a.paths
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .iter()
                .map(|p| p.as_str().to_string())
                .collect()
        })
        .unwrap_or_default()
}

fn publication_sink(
    key: &Path,
    base: Oid,
    upstream: Oid,
    branch: &str,
) -> Arc<Mutex<BTreeSet<PageId>>> {
    let mut map = APPLIED.lock().unwrap_or_else(|p| p.into_inner());
    let entry = map
        .get_or_insert_with(HashMap::new)
        .entry(key.to_path_buf())
        .or_insert_with(|| Applied {
            base,
            upstream,
            branch: branch.to_string(),
            paths: Arc::default(),
        });
    if entry.base != base || entry.upstream != upstream {
        *entry = Applied {
            base,
            upstream,
            branch: branch.to_string(),
            paths: Arc::default(),
        };
    }
    entry.paths.clone()
}

/// Admission pins the target before asynchronous work can outlive the caller.
/// A fetch may advance its tracking ref but cannot replace this provenance.
/// A target the server's tip no longer contains (its history was replaced) is
/// forgotten here: what the pull already wrote is this device's text then.
fn pinned_target(repo: &Repo) -> Option<(Oid, Oid, String)> {
    let key = work_tree_key(repo)?;
    let (base, up, branch) = {
        let map = APPLIED.lock().unwrap_or_else(|p| p.into_inner());
        let entry = map.as_ref()?.get(&key)?;
        (entry.base, entry.upstream, entry.branch.clone())
    };
    let replaced = repo.branch == branch
        && git_way_out::pending(repo, base) != Some(up)
        && upstream(repo).is_some_and(|tip| {
            tip != up && !repo.repo.graph_descendant_of(tip, up).unwrap_or(true)
        });
    if replaced {
        forget_applied(&key);
        return None;
    }
    Some((base, up, branch))
}

pub(crate) fn forget_applied(key: &Path) {
    let mut map = APPLIED.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(map) = map.as_mut() {
        map.remove(key);
    }
}

pub(crate) fn work_tree_key(repo: &Repo) -> Option<PathBuf> {
    std::fs::canonicalize(repo.repo.workdir()?).ok()
}

// ---- the upstream and P3 ---------------------------------------------------------

/// The branch's remote-tracking tip, as the last fetch left it.
pub(crate) fn upstream(repo: &Repo) -> Option<Oid> {
    let name = repo.repo.branch_upstream_name(&repo.branch).ok()?;
    repo.repo.refname_to_id(name.as_str().ok()?).ok()
}

/// A fetched `U` (or a way out's commit, [`git_way_out::pending`]) that is a
/// strict descendant of `HEAD`'s `H`.
fn pending_upstream(repo: &Repo) -> Option<(Oid, Oid)> {
    let head = repo.tip().ok()??.id();
    if let Some((base, up, branch)) = pinned_target(repo) {
        return (head == base && repo.branch == branch).then_some((base, up));
    }
    if let Some(up) = git_way_out::pending(repo, head) {
        return Some((head, up));
    }
    let up = upstream(repo)?;
    (up != head && repo.repo.graph_descendant_of(up, head).ok()?).then_some((head, up))
}

/// The resume test (s3.7 P3), run before every autocommit: `true` when a
/// fetched `U` is a strict descendant of `H` and every path under the graph
/// root that differs from `H` holds its `U` blob or is a path this process's
/// pull applied (P4); a Tine temp is never a local change, and counts only
/// when it holds the pull's own change. Then the half-applied tree is the
/// pull's, not a local change, and committing it on `H` would make the next
/// cycle diverge. Costs
/// one status scan, and only while such a `U` exists. A scan that fails defers
/// too (REG-SB1-GIT-RESUME-STATUS-ERROR).
pub fn defers_autocommit(repo: &Repo) -> bool {
    if repo.check_top_folder().is_err() {
        #[cfg(any(test, feature = "test-hooks"))]
        test_hook::resume_note(format_args!("not deferred: graph prefix {:?}", repo.prefix));
        return false;
    }
    let Some((head, up)) = pending_upstream(repo) else {
        #[cfg(any(test, feature = "test-hooks"))]
        test_hook::resume_note(format_args!("not deferred: no pending upstream"));
        return false;
    };
    let Some(key) = work_tree_key(repo) else {
        #[cfg(any(test, feature = "test-hooks"))]
        test_hook::resume_note(format_args!(
            "not deferred: work-tree canonicalization failed"
        ));
        return false;
    };
    let (Ok(h_tree), Ok(u_tree)) = (
        repo.repo.find_commit(head).and_then(|c| c.tree()),
        repo.repo.find_commit(up).and_then(|c| c.tree()),
    ) else {
        #[cfg(any(test, feature = "test-hooks"))]
        test_hook::resume_note(format_args!("not deferred: cannot read H={head} or U={up}"));
        return false;
    };
    let applied = applied_paths(&key, head, up);
    let mut options = git2::StatusOptions::new();
    options
        .include_untracked(true)
        .recurse_untracked_dirs(true)
        .include_ignored(false)
        .exclude_submodules(true)
        .renames_head_to_index(false)
        .renames_index_to_workdir(false);
    let scanned = repo.repo.statuses(Some(&mut options));
    #[cfg(any(test, feature = "test-hooks"))]
    let scanned = if test_hook::status_fails() {
        Err(git2::Error::from_str("error reading file for hashing: "))
    } else {
        scanned
    };
    // A scan that fails (libgit2 hashing a file a page save is replacing)
    // cannot rule the pull out, and committing then would record the
    // half-applied tree as a local change: defer, the next one asks again.
    let Ok(statuses) = scanned else {
        #[cfg(any(test, feature = "test-hooks"))]
        test_hook::resume_note(format_args!("deferred: status scan failed"));
        return true;
    };
    let mut differs = false;
    for entry in statuses.iter() {
        let Ok(path) = std::str::from_utf8(entry.path_bytes()) else {
            #[cfg(any(test, feature = "test-hooks"))]
            test_hook::resume_note(format_args!(
                "not deferred: non-UTF-8 path {:?}",
                entry.path_bytes()
            ));
            return false;
        };
        // Tine's own folders (the graph trash a pulled deletion fills) are
        // not the pull's paths: the pull leaves them out of `H` and `U`.
        if path.ends_with('/')
            || git_autocommit::tine_own(path.as_bytes())
            || git_autocommit::new_trash(path.as_bytes(), entry.status())
            || git_autocommit::syncthing_temp(path.as_bytes())
        {
            continue;
        }
        if entry.status().is_empty() || entry.status() == git2::Status::IGNORED {
            continue;
        }
        // A Tine temp is never a local change. One the pull itself changed
        // (a tracked temp `U` deletes, already gone from disk, or one this
        // process's pull applied) is the pull's progress: without it, an
        // interrupted pull whose only change was that deletion would be
        // committed locally and then diverge (model check of c897398d8).
        if git_autocommit::tine_temp(path) {
            let at_u = blob_at(&u_tree, path);
            if applied.contains(path)
                || (at_u != blob_at(&h_tree, path)
                    && hash_on_disk(&key.join(path)).is_ok_and(|disk| disk == at_u))
            {
                differs = true;
            }
            continue;
        }
        differs = true;
        if applied.contains(path) {
            continue;
        }
        let at_u = blob_at(&u_tree, path);
        let on_disk = match hash_on_disk(&key.join(path)) {
            Ok(blob) => blob,
            // A folder or link where a file was is a local change.
            Err(e) if e.kind() == std::io::ErrorKind::InvalidInput => {
                #[cfg(any(test, feature = "test-hooks"))]
                test_hook::resume_note(format_args!(
                    "not deferred: {path:?} is not a regular file: {e}"
                ));
                return false;
            }
            // A read that fails (a page save replacing the file, a sharing
            // violation) cannot rule the pull out either: defer, as for a
            // failed scan (REG-SB1-GIT-RESUME-HASH-ERROR).
            Err(_error) => {
                #[cfg(any(test, feature = "test-hooks"))]
                test_hook::resume_note(format_args!("deferred: hash of {path:?} failed: {_error}"));
                return true;
            }
        };
        if on_disk != at_u {
            #[cfg(any(test, feature = "test-hooks"))]
            test_hook::resume_note(format_args!(
                "not deferred: {path:?} status={:?} disk={on_disk:?} H={:?} U={at_u:?}; H={head} U={up}",
                entry.status(), blob_at(&h_tree, path),
            ));
            return false;
        }
        // A path `U` does not change differs from `H` only by a local edit.
        if at_u == blob_at(&h_tree, path) {
            #[cfg(any(test, feature = "test-hooks"))]
            test_hook::resume_note(format_args!(
                "not deferred: {path:?} differs in status but H=U={at_u:?}"
            ));
            return false;
        }
    }
    #[cfg(any(test, feature = "test-hooks"))]
    test_hook::resume_note(format_args!(
        "deferred={differs}: completed status scan H={head} U={up}"
    ));
    differs
}

fn blob_at(tree: &git2::Tree<'_>, path: &str) -> Option<Oid> {
    let entry = tree.get_path(Path::new(path)).ok()?;
    (entry.kind() == Some(ObjectType::Blob)).then(|| entry.id())
}

/// The blob id of the regular file at `path`, `None` when absent; a folder,
/// symlink or other non-file is an `InvalidInput` error, a failed read any
/// other error.
fn hash_on_disk(path: &Path) -> std::io::Result<Option<Oid>> {
    #[cfg(any(test, feature = "test-hooks"))]
    if test_hook::hash_fails() {
        return Err(std::io::Error::other("error reading file for hashing"));
    }
    #[cfg(any(test, feature = "test-hooks"))]
    if test_hook::folding() && !path.exists() {
        if let Some(parent) = path.parent() {
            if let Ok(entries) = std::fs::read_dir(parent) {
                for entry in entries.flatten() {
                    if tine_names::file_kind::case_only(
                        &FileId::from(entry.file_name().to_string_lossy().into_owned()),
                        &FileId::from(
                            path.file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .into_owned(),
                        ),
                    ) {
                        return hash_on_disk(&entry.path());
                    }
                }
            }
        }
    }
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
        Ok(meta) if meta.is_file() => Oid::hash_file(ObjectType::Blob, path)
            .map(Some)
            .map_err(|e| std::io::Error::other(e.message().to_string())),
        Ok(_) => Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "not a regular file",
        )),
    }
}

// ---- the pull ----------------------------------------------------------------------

/// One side of a changed entry: its path, blob and mode in `H` or `U`.
#[derive(Debug, Clone)]
struct Side {
    path: String,
    blob: Oid,
    mode: u32,
}

/// One changed entry between `H` and `U`. A detected page rename has both
/// sides at different paths; otherwise both paths are equal.
#[derive(Debug, Clone)]
struct Change {
    old: Option<Side>,
    new: Option<Side>,
    page: bool,
}

impl Change {
    fn paths(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for side in [&self.old, &self.new].into_iter().flatten() {
            if !out.contains(&side.path.as_str()) {
                out.push(&side.path);
            }
        }
        out
    }

    fn renamed(&self) -> bool {
        matches!((&self.old, &self.new), (Some(o), Some(n)) if o.path != n.path)
    }

    /// The blob `path` holds in `U` (`None`: absent).
    fn u_blob(&self, path: &str) -> Option<Oid> {
        self.new.as_ref().filter(|s| s.path == path).map(|s| s.blob)
    }

    /// The blob `path` holds in `H` (`None`: absent).
    fn h_blob(&self, path: &str) -> Option<Oid> {
        self.old.as_ref().filter(|s| s.path == path).map(|s| s.blob)
    }
}

pub(crate) fn refused(path: &str, reason: impl Into<String>) -> PullOutcome {
    PullOutcome::Refused {
        path: path.to_string(),
        reason: reason.into(),
    }
}

fn changed(path: &str) -> PullOutcome {
    PullOutcome::Held(Held::Changed(path.to_string()))
}

/// Pull now: the pre-pull autocommit (unless the resume test defers it),
/// then the fast-forward to the fetched upstream tip.
pub fn pull(slot: &dyn WorkerBinding, git: &'static GitEnvironment) -> PullOutcome {
    let _run = RUN_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    pull_locked(slot, git)
}

fn pull_locked(slot: &dyn WorkerBinding, git: &'static GitEnvironment) -> PullOutcome {
    let root = slot.root_key();
    let repo = match git_autocommit::open_checked(root, git) {
        Ok(repo) => repo,
        Err(error) => return PullOutcome::Unusable(error),
    };
    if let Err(error) = check_sync(&repo) {
        return error;
    }
    if let Some((_, _, branch)) = pinned_target(&repo) {
        if repo.branch != branch {
            return PullOutcome::Diverged("the branch changed while a pull was pending".into());
        }
    }
    let Some(fetched) = upstream(&repo) else {
        return PullOutcome::NoUpstream;
    };
    let head = match repo.tip() {
        Ok(Some(tip)) => tip.id(),
        Ok(None) => {
            return PullOutcome::Unusable(Unusable::Repository(
                "the branch has no commits yet; clone the remote instead".into(),
            ))
        }
        Err(error) => return PullOutcome::Unusable(Unusable::Failed(error.message)),
    };
    let descends = |a: Oid, b: Oid| repo.repo.graph_descendant_of(a, b).unwrap_or(false);
    let way_out = git_way_out::pending(&repo, head);
    let up = if let Some(way_out) = way_out {
        way_out
    } else if let Some((base, pending, branch)) = pinned_target(&repo) {
        if head != base || repo.branch != branch {
            return PullOutcome::Diverged("the branch changed while a pull was pending".into());
        }
        pending
    } else {
        fetched
    };
    if up == head || descends(head, up) {
        return PullOutcome::UpToDate;
    }
    if !descends(up, head) {
        return PullOutcome::Diverged("this device and the remote both have new commits".into());
    }
    match commit_first(&repo, root, git) {
        Ok(false) => {}
        Ok(true) => {
            return PullOutcome::Diverged(
                "this device had changes, now committed; the remote has others".into(),
            )
        }
        Err(outcome) => return outcome,
    }
    apply_target(slot, &repo, head, up)
}

/// The pre-pull autocommit (ADR §3), answering whether it made a commit; the
/// resume test inside it (P3) keeps a half-applied pull from being committed
/// as a local change.
pub(crate) fn commit_first(
    repo: &Repo,
    root: &Path,
    git: &'static GitEnvironment,
) -> Result<bool, PullOutcome> {
    let committed = match git_autocommit::commit_locked(root, git_autocommit::MESSAGE, git) {
        Ok(outcome) => matches!(outcome, Outcome::Committed(_)),
        Err(Unusable::Busy) => return Err(PullOutcome::Held(Held::Busy("index.lock".into()))),
        Err(error) => return Err(PullOutcome::Unusable(error)),
    };
    if !committed && repo.repo.path().join("gc.pid").exists() {
        return Err(PullOutcome::Held(Held::Busy("gc.pid".into())));
    }
    Ok(committed)
}

/// Steps 1–5 from `HEAD` = `head` to its descendant `up`, for a caller that
/// holds [`RUN_LOCK`] and has committed local changes.
pub(crate) fn apply_target(
    slot: &dyn WorkerBinding,
    repo: &Repo,
    head: Oid,
    up: Oid,
) -> PullOutcome {
    let outcome = apply_pull(slot, repo, head, up);
    // A way out's copies replace nothing: with only them written, a refusal
    // is still one before any file was updated.
    let copies = git_way_out::copies(repo, head, up).unwrap_or_default();
    let outcome = late_refusal(
        outcome,
        work_tree_key(repo).is_some_and(|key| {
            (applied_paths(&key, head, up).iter()).any(|path| !copies.contains(path))
        }),
    );
    if matches!(outcome, PullOutcome::Landed { .. }) {
        git_way_out::forget_name(repo);
    }
    outcome
}

/// Sync refuses what a checkout would rewrite (G5, ADR §1): a graph inside a
/// bigger work tree, and eol normalisation.
pub(crate) fn check_sync(repo: &Repo) -> Result<(), PullOutcome> {
    repo.check_top_folder()
        .map_err(|why| PullOutcome::Unusable(Unusable::Repository(why.into())))?;
    let failed = |e: git2::Error| PullOutcome::Unusable(Unusable::Failed(e.message().into()));
    let config = repo.repo.config().map_err(failed)?;
    match crate::git_sync::autocrlf_conversion(&config).map_err(failed)? {
        Some(value) => Err(PullOutcome::Unusable(Unusable::Conversion(format!(
            "core.autocrlf = {value}"
        )))),
        None => Ok(()),
    }
}

fn regular(mode: FileMode) -> Option<u32> {
    match mode {
        FileMode::Blob | FileMode::BlobGroupWritable => Some(0o100644),
        FileMode::BlobExecutable => Some(0o100755),
        _ => None,
    }
}

/// The changed entries between `H` and `U` (step 1, first half: their kinds).
fn changes(
    slot: &dyn WorkerBinding,
    repo: &Repo,
    h_tree: &git2::Tree<'_>,
    u_tree: &git2::Tree<'_>,
) -> Result<Vec<Change>, PullOutcome> {
    let git = |e: git2::Error| PullOutcome::Unusable(Unusable::Failed(e.message().into()));
    let mut diff = repo
        .repo
        .diff_tree_to_tree(Some(h_tree), Some(u_tree), None)
        .map_err(git)?;
    diff.find_similar(Some(git2::DiffFindOptions::new().renames(true)))
        .map_err(git)?;
    let filemode = repo
        .repo
        .config()
        .ok()
        .and_then(|c| c.get_bool("core.filemode").ok())
        .unwrap_or(cfg!(unix));
    let is_page = |path: &str| {
        let file = FileId::from(path.to_string());
        slot.store().as_page(&file).is_some()
    };
    let mut out = Vec::new();
    for delta in diff.deltas() {
        let name = |file: git2::DiffFile<'_>| -> Result<String, PullOutcome> {
            file.path()
                .and_then(Path::to_str)
                .map(|p| p.replace('\\', "/"))
                .ok_or_else(|| refused("?", "a path that is not UTF-8"))
        };
        let (old_path, new_path) = (name(delta.old_file())?, name(delta.new_file())?);
        let side = |file: git2::DiffFile<'_>, path: &str| -> Result<Option<Side>, PullOutcome> {
            if file.mode() == FileMode::Unreadable {
                return Ok(None);
            }
            match regular(file.mode()) {
                Some(mode) => Ok(Some(Side {
                    path: path.to_string(),
                    blob: file.id(),
                    mode,
                })),
                None => Err(refused(
                    path,
                    match file.mode() {
                        FileMode::Link => "a symbolic link",
                        FileMode::Commit => "a submodule",
                        _ => "not a regular file",
                    },
                )),
            }
        };
        match delta.status() {
            Delta::Added | Delta::Deleted | Delta::Modified | Delta::Renamed => {}
            Delta::Typechange => return Err(refused(&new_path, "a type change")),
            other => {
                return Err(refused(
                    &new_path,
                    format!("an unexpected change ({other:?})"),
                ))
            }
        }
        let old = side(delta.old_file(), &old_path)?;
        let new = side(delta.new_file(), &new_path)?;
        match (&old, &new) {
            (Some(o), Some(n)) if o.mode != n.mode => {
                return Err(refused(&new_path, "a file mode change"))
            }
            (None, Some(n)) if filemode && n.mode == 0o100755 => {
                return Err(refused(&new_path, "a new executable file"))
            }
            _ => {}
        }
        let renamed = old_path != new_path && old.is_some() && new.is_some();
        if renamed && !(is_page(&old_path) && is_page(&new_path)) {
            // Only a page rename is a host move; other files (a copy of a
            // deleted page among them) are a delete and an add.
            out.push(Change {
                page: is_page(&old_path),
                old,
                new: None,
            });
            out.push(Change {
                page: is_page(&new_path),
                old: None,
                new,
            });
            continue;
        }
        out.push(Change {
            page: is_page(&new_path),
            old,
            new,
        });
    }
    let out = pair_pages(slot.store(), out);
    // A file that becomes a folder or the other way round.
    let old_paths: BTreeSet<&str> = out
        .iter()
        .filter_map(|c| c.old.as_ref().map(|s| s.path.as_str()))
        .collect();
    let new_paths: BTreeSet<&str> = out
        .iter()
        .filter_map(|c| c.new.as_ref().map(|s| s.path.as_str()))
        .collect();
    for (from, to) in [(&old_paths, &new_paths), (&new_paths, &old_paths)] {
        for path in to.iter() {
            let mut at = 0;
            while let Some(slash) = path[at..].find('/') {
                at += slash;
                if from.contains(&path[..at]) {
                    return Err(refused(path, "a file becomes a folder or a folder a file"));
                }
                at += 1;
            }
        }
    }
    Ok(out)
}

/// A page whose file went and came back under another path (folder, letter
/// case, format, spelling of the day) moved, however little its text has in
/// common: git pairs files by their text, the store knows the page. Written as
/// a new file instead, it would meet its own old one.
fn pair_pages(store: &tine_store::Store, changes: Vec<Change>) -> Vec<Change> {
    let page = |side: &Side| store.page_by_path(&FileId::from(side.path.clone()));
    let moved = |c: &&Change| {
        let path = |side: &Option<Side>| side.as_ref().map(|side| side.path.clone());
        c.page && path(&c.old) != path(&c.new)
    };
    let mut gone: HashMap<_, Side> = (changes.iter().filter(moved))
        .filter_map(|c| c.old.as_ref())
        .filter_map(|old| Some((page(old)?, old.clone())))
        .collect();
    let mut pairs: HashMap<String, Side> = HashMap::new();
    for new in changes.iter().filter(moved).filter_map(|c| c.new.as_ref()) {
        let old = page(new).and_then(|page| gone.remove(&page));
        if let Some(old) = old.filter(|old| old.mode == new.mode) {
            pairs.insert(new.path.clone(), old);
        }
    }
    let paired: BTreeSet<String> = pairs.values().map(|old| old.path.clone()).collect();
    let mut out = Vec::new();
    for mut change in changes {
        let own = (change.new.as_ref()).and_then(|new| pairs.remove(&new.path));
        let other = change
            .old
            .take_if(|old| own.is_some() || paired.contains(&old.path));
        // What git had paired this file with, when that is another page.
        if let Some(old) = other.filter(|old| !paired.contains(&old.path)) {
            out.push(Change {
                old: Some(old),
                new: None,
                page: change.page,
            });
        }
        change.old = own.or(change.old.take());
        if change.old.is_some() || change.new.is_some() {
            out.push(change);
        }
    }
    out
}

/// Step 1: refuse by name before anything is written, and return what is
/// left to apply: each change minus its paths already at `U` (written by an
/// earlier cycle, or by this process's pull: P4). Every path must hold its
/// `H` or its `U` content; anything else is a local change (`pull-held`).
fn pre_check(
    slot: &dyn WorkerBinding,
    repo: &Repo,
    changes: &[Change],
    applied: &HashSet<String>,
) -> Result<Vec<Change>, PullOutcome> {
    let git = |e: git2::Error| PullOutcome::Unusable(Unusable::Failed(e.message().into()));
    let mut index = repo.repo.index().map_err(git)?;
    // `repo` may have been opened before the commit this pull starts from.
    index.read(false).map_err(git)?;
    let mut todo = Vec::new();
    for change in changes {
        let mut pending: Vec<&str> = Vec::new();
        for path in change.paths() {
            if let Some(attr) =
                crate::git_run::checkout_conversion(&repo.repo, Path::new(path)).map_err(git)?
            {
                return Err(refused(
                    path,
                    format!("git converts it on checkout ({attr})"),
                ));
            }
            let id = FileId::from(path.to_string());
            let full = match slot.store().path_for_os_handoff(&id, false) {
                Ok(full) => full,
                Err(
                    tine_store::StoreError::InvalidTarget(_)
                    | tine_store::StoreError::PageSource(_)
                    | tine_store::StoreError::StreamSymlink(_),
                ) => return Err(refused(path, "Tine does not write this file")),
                Err(error) => return Err(PullOutcome::Incomplete(format!("{path}: {error:?}"))),
            };
            let (h, u) = (change.h_blob(path), change.u_blob(path));
            // Under core.ignorecase (APFS, NTFS) the lookup folds case, so
            // a case-only rename's `A.md` would find `a.md`'s entry: only an
            // entry of this exact spelling is staged for this path.
            let staged = index
                .get_path(Path::new(path), 0)
                .filter(|e| e.path == path.as_bytes())
                .map(|e| e.id);
            if staged != h && staged != u {
                return Err(refused(
                    path,
                    "a staged change other than this device's or the remote's",
                ));
            }
            // A case-only move names directory entries, not two independent
            // byte slots. On a folding volume the unlisted destination opens
            // the source; it is still absent for this rename's admission.
            // On a sensitive volume this gives the same two-sided HostOp.
            let case_move = change.renamed()
                && matches!((&change.old, &change.new),
                (Some(old), Some(new)) if tine_names::file_kind::case_only(
                    &FileId::from(old.path.clone()), &FileId::from(new.path.clone())));
            // The OS handoff may canonicalize an alias to its source. Test
            // the requested lexical spelling, not that resolved handoff.
            let disk = match if case_move
                && !listed_entry(&slot.root_key().join(path))
                    .map_err(|e| PullOutcome::Incomplete(format!("{path}: {e}")))?
            {
                Ok(None)
            } else {
                hash_on_disk(&full)
            } {
                Ok(disk) => disk,
                Err(_) => return Err(refused(path, "a folder or link is in the way")),
            };
            if applied.contains(path) || disk == u {
                continue;
            }
            if disk != h {
                if h.is_none()
                    && repo
                        .repo
                        .status_should_ignore(Path::new(path))
                        .unwrap_or(false)
                {
                    return Err(refused(path, "an ignored local file is in the way"));
                }
                return Err(changed(path));
            }
            pending.push(path);
        }
        match pending.len() {
            0 => {}
            n if n == change.paths().len() => todo.push(change.clone()),
            // A rename half done: only the side still at `H` is left (its
            // receiver written: delete the source; its source gone: write
            // the receiver).
            _ => {
                let keep = |side: &Option<Side>| {
                    side.clone().filter(|s| pending.contains(&s.path.as_str()))
                };
                todo.push(Change {
                    old: keep(&change.old),
                    new: keep(&change.new),
                    page: change.page,
                });
            }
        }
    }
    Ok(todo)
}

fn listed_entry(path: &Path) -> std::io::Result<bool> {
    let Some(parent) = path.parent() else {
        return Ok(false);
    };
    let entries = match std::fs::read_dir(parent) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    for entry in entries {
        if Some(entry?.file_name().as_os_str()) == path.file_name() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Everything a pull does to the graph, planned and checked, nothing written.
struct Ready<'a> {
    changes: Vec<Change>,
    written: usize,
    ops: Vec<HostOp>,
    /// A way out's conflict copies, then the other files that are no pages.
    copies: Vec<(Change, tine_engine::OneChange<'a>)>,
    others: Vec<(Change, tine_engine::OneChange<'a>)>,
}

/// Whether the steps would go through from `HEAD` = `head` to the tree `to`:
/// each refusal [`apply_target`] can give before it writes, asked beforehand.
pub(crate) fn check_target(
    slot: &dyn WorkerBinding,
    repo: &Repo,
    head: Oid,
    to: Oid,
    copies: &BTreeSet<String>,
) -> Result<(), PullOutcome> {
    plan_target(slot, repo, head, to, copies, &HashSet::new()).map(|_| ())
}

/// Step 1 and the planning of steps 2 and 3, from `HEAD` = `head` to `to`.
fn plan_target<'a>(
    slot: &'a dyn WorkerBinding,
    repo: &Repo,
    head: Oid,
    to: Oid,
    copies: &BTreeSet<String>,
    applied: &HashSet<String>,
) -> Result<Ready<'a>, PullOutcome> {
    let git = |e: git2::Error| PullOutcome::Unusable(Unusable::Failed(e.message().into()));
    // Tine's own `logseq/.tine-*` files are per-device (D-20261029-GT): a
    // pull neither writes them nor refuses over them, so both sides are
    // compared without them (an old Tine may have committed its trash).
    let own_free = |tree: git2::Tree<'_>| -> Result<git2::Tree<'_>, git2::Error> {
        repo.repo
            .find_tree(git_autocommit::without_tine_own(repo, &tree, "")?)
    };
    // Nor with the conflict copies, which are new files and nothing else: by
    // its text a copy is the page it is of, and git would pair the two.
    let trees = (|| {
        let to = repo.repo.find_tree(to)?;
        let (mut to, mut new) = (own_free(to)?, Vec::new());
        if !copies.is_empty() {
            let mut index = git2::Index::new()?;
            index.read_tree(&to)?;
            for path in copies {
                let entry = to.get_path(Path::new(path))?;
                index.remove(Path::new(path), 0)?;
                new.push(Change {
                    old: None,
                    new: Some(Side {
                        path: path.clone(),
                        blob: entry.id(),
                        mode: entry.filemode() as u32,
                    }),
                    page: false,
                });
            }
            repo.guard.check_git(&repo.repo, &repo.branch)?;
            to = repo.repo.find_tree(index.write_tree_to(&repo.repo)?)?;
        }
        let from = own_free(repo.repo.find_commit(head)?.tree()?)?;
        Ok::<_, git2::Error>((from, to, new))
    })();
    let (h_tree, u_tree, mut changes) = trees.map_err(git)?;
    changes.extend(self::changes(slot, repo, &h_tree, &u_tree)?);
    let todo = pre_check(slot, repo, &changes, applied)?;
    let blob = |oid: Oid| -> Result<Vec<u8>, PullOutcome> {
        repo.repo
            .find_blob(oid)
            .map(|b| b.content().to_vec())
            .map_err(git)
    };
    // Step 2: pages. Each rename is its own operation (one move per op).
    let (renames, pages): (Vec<&Change>, Vec<&Change>) =
        todo.iter().filter(|c| c.page).partition(|c| c.renamed());
    let mut ops: Vec<HostOp> = Vec::new();
    for change in &renames {
        ops.extend(plan_rename(slot, change, &blob)?);
    }
    if !pages.is_empty() {
        // Identify each planning refusal before combining the pages. Why's
        // Refused variant has no path; a batch's first path is not evidence
        // that it was the page which refused.
        for change in &pages {
            plan_pages(slot, &[*change], &blob)?;
        }
        ops.push(plan_pages(slot, &pages, &blob)?);
    }
    let mut ready = Ready {
        changes,
        written: todo.len(),
        ops,
        copies: Vec::new(),
        others: Vec::new(),
    };
    for change in todo.into_iter().filter(|c| !c.page) {
        let mut tx = plan_other(slot, &change, &blob)?;
        tx.validate()
            .map_err(|why| planned(why, change.paths()[0]))?;
        let copy = (change.new.as_ref()).is_some_and(|new| copies.contains(&new.path));
        let files = if copy {
            &mut ready.copies
        } else {
            &mut ready.others
        };
        files.push((change, tx));
    }
    Ok(ready)
}

/// The pull's steps 1–5 over `H` = `head`, `U` = `up`.
fn apply_pull(slot: &dyn WorkerBinding, repo: &Repo, head: Oid, up: Oid) -> PullOutcome {
    let git = |e: git2::Error| PullOutcome::Unusable(Unusable::Failed(e.message().into()));
    let Some(key) = work_tree_key(repo) else {
        return PullOutcome::Unusable(Unusable::Repository("the work tree is gone".into()));
    };
    let target = (|| {
        let tree = repo.repo.find_commit(up)?.tree_id();
        Ok((tree, git_way_out::copies(repo, head, up)?))
    })();
    let (tree, copies) = match target {
        Ok(target) => target,
        Err(error) => return git(error),
    };
    let applied = applied_paths(&key, head, up);
    let Ready {
        changes,
        written,
        ops,
        copies,
        others,
    } = match plan_target(slot, repo, head, tree, &copies, &applied) {
        Ok(ready) => ready,
        Err(outcome) => return outcome,
    };
    let sink = publication_sink(&key, head, up, &repo.branch);
    // A way out's copies are written, and durable, before anything they are
    // copies of is replaced: if the rest never happens, both versions exist.
    if let Err(outcome) = commit_others(copies, &sink, true) {
        return outcome;
    }
    #[cfg(any(test, feature = "test-hooks"))]
    if test_hook::crash(Step::AfterCopies) {
        forget_applied(&key);
        return PullOutcome::Incomplete("test: crash after the copies".into());
    }
    for mut op in ops {
        op.publications = Some(sink.clone());
        if let Err(outcome) = host_apply(slot, op) {
            return outcome;
        }
    }
    #[cfg(any(test, feature = "test-hooks"))]
    if test_hook::crash(Step::AfterPages) {
        forget_applied(&key);
        return PullOutcome::Incomplete("test: crash after the pages".into());
    }

    // Step 3: other files, each in its own guarded transaction. One that
    // another program wrote at the same moment is named when the rest landed.
    let overtaken = match commit_others(others, &sink, false) {
        Ok(overtaken) => overtaken,
        Err(outcome) => return outcome,
    };
    if git_autocommit::exiting() {
        return PullOutcome::Incomplete("Tine is quitting".into());
    }

    // Step 4: the durability barrier, holding index.lock (P2).
    #[cfg(any(test, feature = "test-hooks"))]
    test_hook::before_lock();
    let mut lock = match repo.lock_index(false) {
        Ok(lock) => lock,
        Err(LockRefusal::Held) => return PullOutcome::Held(Held::Busy("index.lock".into())),
        Err(LockRefusal::BranchChanged) => {
            return PullOutcome::Diverged(
                "the checked-out branch changed while the pull was applied".into(),
            )
        }
        Err(refusal) => return PullOutcome::Incomplete(refusal.message()),
    };
    if let Err(error) = barrier(slot, &key, &changes) {
        return PullOutcome::Incomplete(format!(
            "a pulled file could not be made durable: {error}"
        ));
    }
    #[cfg(any(test, feature = "test-hooks"))]
    if test_hook::crash(Step::AfterBarrier) {
        forget_applied(&key);
        std::mem::forget(lock);
        return PullOutcome::Incomplete("test: crash after the barrier".into());
    }

    // Step 5: the index, then the ref (P1, P1b).
    for change in &changes {
        let mut entries: Vec<(&str, Option<&Side>)> = Vec::new();
        if let Some(old) = &change.old {
            if change.new.as_ref().is_none_or(|n| n.path != old.path) {
                entries.push((&old.path, None));
            }
        }
        if let Some(new) = &change.new {
            entries.push((&new.path, Some(new)));
        }
        for (path, side) in entries {
            let h = change.h_blob(path);
            let (blob, size, mode) = match side {
                Some(side) => {
                    let size = match repo.repo.find_blob(side.blob) {
                        Ok(b) => b.size() as u32,
                        Err(error) => return git(error),
                    };
                    (Some(side.blob), size, side.mode)
                }
                None => (None, 0, change.old.as_ref().map_or(0o100644, |o| o.mode)),
            };
            match lock.set_committed(path, blob, size, mode, h, h) {
                Ok(crate::git_run::IndexSync::Synced) => {}
                Ok(crate::git_run::IndexSync::StagedKept) => {
                    return refused(
                        path,
                        "a staged change other than this device's or the remote's",
                    )
                }
                Err(error) => return git(error),
            }
        }
    }
    if let Err(error) = own_entries_at(repo, &mut lock.index, up) {
        return git(error);
    }
    if let Err(error) = lock.install() {
        return PullOutcome::Incomplete(format!("the index could not be written: {error}"));
    }
    #[cfg(any(test, feature = "test-hooks"))]
    if test_hook::crash(Step::AfterIndex) {
        forget_applied(&key);
        std::mem::forget(lock);
        return PullOutcome::Incomplete("test: crash between the index and the ref".into());
    }
    match repo.advance(Some(head), up, REFLOG) {
        Ok(true) => {
            forget_applied(&key);
            PullOutcome::Landed {
                from: head,
                to: up,
                written,
                overtaken,
            }
        }
        // The index stays at `U`, which matches the working tree.
        Ok(false) => PullOutcome::Diverged("the branch moved while the pull was applied".into()),
        Err(error) => git(error),
    }
}

/// D-20261029-GT: the index's `logseq/.tine-*` entries become exactly `U`'s,
/// so publishing `U` leaves nothing staged (an ordinary `git commit` would
/// otherwise record a deletion or revert of them). Their files are not
/// written: this device's own bytes stay, and git may list them as unstaged
/// until the next real autocommit untracks them. Unchanged entries keep their
/// stat data.
fn own_entries_at(repo: &Repo, index: &mut git2::Index, up: Oid) -> Result<(), git2::Error> {
    let tree = repo.repo.find_commit(up)?.tree()?;
    let mut want: HashMap<Vec<u8>, (Oid, u32)> = HashMap::new();
    if let Some(logseq) = tree
        .get_name("logseq")
        .filter(|e| e.kind() == Some(ObjectType::Tree))
    {
        repo.repo
            .find_tree(logseq.id())?
            .walk(git2::TreeWalkMode::PreOrder, |root, entry| {
                if entry.kind() != Some(ObjectType::Tree) {
                    let mut path = format!("logseq/{root}").into_bytes();
                    path.extend_from_slice(entry.name_bytes());
                    if git_autocommit::tine_own(&path) {
                        want.insert(path, (entry.id(), entry.filemode() as u32));
                    }
                }
                git2::TreeWalkResult::Ok
            })?;
    }
    let mut stale = Vec::new();
    for entry in index.iter().filter(|e| git_autocommit::tine_own(&e.path)) {
        if want.get(&entry.path) == Some(&(entry.id, entry.mode)) {
            want.remove(&entry.path);
        } else {
            stale.push(entry.path);
        }
    }
    for path in stale {
        let path = std::str::from_utf8(&path)
            .map_err(|_| git2::Error::from_str("an own index path is not UTF-8"))?;
        index.remove_path(Path::new(path))?;
    }
    for (path, (id, mode)) in want {
        let size = repo.repo.find_blob(id).map_or(0, |b| b.size() as u32);
        index.add(&git2::IndexEntry {
            ctime: git2::IndexTime::new(0, 0),
            mtime: git2::IndexTime::new(0, 0),
            dev: 0,
            ino: 0,
            mode,
            uid: 0,
            gid: 0,
            file_size: size,
            id,
            flags: 0,
            flags_extended: 0,
            path,
        })?;
    }
    Ok(())
}

/// The edit kinds of a host operation's pages.
fn kinds_of(changes: &[&Change]) -> Vec<EditKind> {
    let mut kinds = Vec::new();
    for change in changes {
        let kind = match (&change.old, &change.new) {
            (Some(_), Some(_)) if change.renamed() => EditKind::RenamePage,
            (Some(_), Some(_)) => EditKind::ReplacePage,
            (None, Some(_)) => EditKind::CreatePage,
            (Some(_), None) => EditKind::DeletePage,
            (None, None) => continue,
        };
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    kinds
}

fn late_refusal(outcome: PullOutcome, published: bool) -> PullOutcome {
    match outcome {
        PullOutcome::Refused { path, reason } if published => PullOutcome::StoppedPartway {
            path,
            reason: format!("files were already updated; {reason}"),
        },
        other => other,
    }
}

fn planned(why: Why, path: &str) -> PullOutcome {
    match why {
        Why::Conflict { file, .. } => changed(file.as_str()),
        // An unreadable config.edn stays the failure a pull has always
        // reported (its codes are CLI API); only the window words it.
        Why::Failed(error) | Why::Refused(tine_store::Refusal::ConfigUnreadable(error))
            if error.kind == std::io::ErrorKind::WouldBlock =>
        {
            PullOutcome::Held(Held::Busy(error.message))
        }
        Why::Failed(error) | Why::Refused(tine_store::Refusal::ConfigUnreadable(error)) => {
            PullOutcome::Incomplete(format!("{error:?}"))
        }
        Why::Refused(tine_store::Refusal::Twin { existing }) => refused(
            path,
            format!(
                "{existing} already has this page's name on this device; rename one of the two \
                 pages, then sync again"
            ),
        ),
        why => refused(path, std::io::Error::from(why).to_string()),
    }
}

#[cfg(test)]
mod planning_tests {
    use super::*;

    #[test]
    fn planning_busy_is_held_before_publication() {
        let message =
            "Tine is still finishing another change to these pages. Try again in a moment.";
        let outcome = planned(
            Why::Failed(tine_base::io_error::IoError {
                kind: std::io::ErrorKind::WouldBlock,
                message: message.into(),
            }),
            "pages/a.md",
        );
        assert_eq!(outcome.code(), "pull-held-busy");
        assert_eq!(outcome, PullOutcome::Held(Held::Busy(message.into())));
    }
}

/// The non-rename pages as one host operation, planned from `H`'s bytes.
fn plan_pages(
    slot: &dyn WorkerBinding,
    changes: &[&Change],
    blob: &dyn Fn(Oid) -> Result<Vec<u8>, PullOutcome>,
) -> Result<HostOp, PullOutcome> {
    let mut tx = slot.store().page_plan(Some(EditKind::ReplacePage));
    for change in changes {
        match (&change.old, &change.new) {
            (Some(old), Some(new)) => {
                let id = PageId::from(new.path.clone());
                let rev = FileRev::from_bytes(&blob(old.blob)?);
                tx.replace_page_bytes(&id, rev, blob(new.blob)?);
            }
            (None, Some(new)) => {
                tx.create(
                    &FileId::from(new.path.clone()),
                    Content::Bytes(blob(new.blob)?),
                );
            }
            (Some(old), None) => {
                let rev = FileRev::from_bytes(&blob(old.blob)?);
                tx.trash(&FileId::from(old.path.clone()), rev, TrashIf::Any);
            }
            (None, None) => {}
        }
    }
    let mut op = tx
        .plan()
        .map_err(|why| planned(why, changes[0].paths()[0]))?;
    op.kinds = kinds_of(changes);
    op.policy = Input::Refuse;
    Ok(op)
}

/// One detected page rename as its own host operation: the move, with the
/// receiver taking `U`'s blob. A page that changes only its format is two: the
/// host never has `.md` and `.org` of one name side by side, not even for the
/// moment a move needs, so the old file goes first.
fn plan_rename(
    slot: &dyn WorkerBinding,
    change: &Change,
    blob: &dyn Fn(Oid) -> Result<Vec<u8>, PullOutcome>,
) -> Result<Vec<HostOp>, PullOutcome> {
    let (Some(old), Some(new)) = (&change.old, &change.new) else {
        unreachable!("a rename has both sides")
    };
    let mut tx = slot.store().page_plan(Some(EditKind::RenamePage));
    let old_bytes = blob(old.blob)?;
    tx.move_file(
        &FileId::from(old.path.clone()),
        FileRev::from_bytes(&old_bytes),
        &FileId::from(new.path.clone()),
        None,
    );
    let mut op = tx.plan().map_err(|why| planned(why, &new.path))?;
    if new.blob != old.blob {
        let bytes = blob(new.blob)?;
        tine_store::parsed_text::admit_bytes(&bytes, &FileId::from(new.path.clone()))
            .map_err(|e| refused(&new.path, e.to_string()))?;
        for (_, effect, _) in &mut op.pages {
            if let HostEffect::Write(receiver) = effect {
                *receiver = bytes.into();
                break;
            }
        }
    }
    op.policy = Input::Refuse;
    let stem = |side: &Side| Path::new(&side.path).with_extension("");
    if stem(old) != stem(new) {
        return Ok(vec![op]);
    }
    op.moves.clear();
    let mut gone = op.clone();
    gone.pages.retain(|page| page.1 == HostEffect::Delete);
    gone.kinds = vec![EditKind::DeletePage];
    op.pages.retain(|page| page.1 != HostEffect::Delete);
    op.kinds = vec![EditKind::CreatePage];
    Ok(vec![gone, op])
}

fn host_apply(slot: &dyn WorkerBinding, op: HostOp) -> Result<(), PullOutcome> {
    #[cfg(any(test, feature = "test-hooks"))]
    let injected = test_hook::host(&op);
    #[cfg(not(any(test, feature = "test-hooks")))]
    let injected: Option<(bool, Result<(), ApplyRefusal>)> = None;
    let result = match injected {
        Some((false, result)) => result,
        Some((true, result)) => {
            let real = slot.apply_on_host(op).map_err(PullOutcome::Incomplete)?;
            real.and(result)
        }
        None => slot.apply_on_host(op).map_err(PullOutcome::Incomplete)?,
    };
    #[cfg(any(test, feature = "test-hooks"))]
    test_hook::after_host();
    result.map_err(host_refused)
}

pub(crate) fn host_refused(refusal: ApplyRefusal) -> PullOutcome {
    match refusal {
        ApplyRefusal::Unsaved { spelling, .. } => {
            PullOutcome::Held(Held::Unsaved(spelling.as_str().to_string()))
        }
        ApplyRefusal::Changed => PullOutcome::Held(Held::Changed(String::new())),
        ApplyRefusal::Busy => PullOutcome::Held(Held::Busy("pages".into())),
        other => PullOutcome::Incomplete(format!("{other:?}")),
    }
}

/// Step 3 for one non-page change: the store's checked atomic writer.
fn plan_other<'a>(
    slot: &'a dyn WorkerBinding,
    change: &Change,
    blob: &dyn Fn(Oid) -> Result<Vec<u8>, PullOutcome>,
) -> Result<tine_engine::OneChange<'a>, PullOutcome> {
    let tx = slot.store().transaction(None);
    Ok(match (&change.old, &change.new) {
        (Some(old), Some(new)) => {
            let rev = FileRev::from_bytes(&blob(old.blob)?);
            tx.replace(&FileId::from(new.path.clone()), rev, blob(new.blob)?)
        }
        (None, Some(new)) => tx.create(
            &FileId::from(new.path.clone()),
            Content::Bytes(blob(new.blob)?),
        ),
        (Some(old), None) => {
            let rev = FileRev::from_bytes(&blob(old.blob)?);
            tx.trash(&FileId::from(old.path.clone()), rev, TrashIf::Any)
        }
        (None, None) => unreachable!("a pending change has at least one path"),
    })
}

/// Publish planned non-page changes one by one, each recorded in `sink`.
/// Answers those another program overtook: its file stands, which for a
/// conflict copy means that the copy is not there, so nothing may be replaced.
fn commit_others(
    others: Vec<(Change, tine_engine::OneChange<'_>)>,
    sink: &Mutex<BTreeSet<PageId>>,
    copies: bool,
) -> Result<Vec<String>, PullOutcome> {
    let mut overtaken = Vec::new();
    for (change, tx) in others {
        let published = || {
            let mut paths = sink.lock().unwrap_or_else(|p| p.into_inner());
            paths.extend(change.paths().into_iter().map(PageId::from));
        };
        match tx.commit() {
            TxOutcome::Committed { .. } => published(),
            TxOutcome::Overtaken { file, .. } if copies => return Err(changed(file.as_str())),
            TxOutcome::Overtaken { file, .. } => {
                published();
                overtaken.push(file.as_str().to_string());
            }
            TxOutcome::NotCommitted { why, .. } => return Err(planned(why, change.paths()[0])),
            TxOutcome::PublicationIncomplete { .. } => {
                // This outcome means commit published its steps, but the
                // subsequent readback failed. Do not lose that publication.
                published();
                return Err(PullOutcome::Incomplete(format!(
                    "{}: a pulled file was written but could not be read back",
                    change.paths()[0]
                )));
            }
        }
    }
    Ok(overtaken)
}

/// Step 4 (P2): every changed path and its folder synced, those already at
/// `U` included; a deleted file's folder and the graph trash's folders. The
/// folder sync is the store's: strict on Unix, no flush on Windows (ADR 0078
/// §2, D-20261028-WDD).
fn barrier(slot: &dyn WorkerBinding, root: &Path, changes: &[Change]) -> std::io::Result<()> {
    #[cfg(any(test, feature = "test-hooks"))]
    if test_hook::crash(Step::BarrierFails) {
        return Err(std::io::Error::other("test: the barrier's sync failed"));
    }
    use tine_files::directory_durability::sync_directory_witness;
    // Each file is opened only after the store's containment check binds it
    // to the graph root (the work tree root, ADR §1).
    let bound = tine_store::root_binding::BoundDirectory::new(root)?;
    let mut folders = BTreeSet::new();
    let mut trash = false;
    for change in changes {
        for path in change.paths() {
            let full = slot
                .store()
                .path_for_os_handoff(&FileId::from(path.to_string()), false)
                .map_err(|e| std::io::Error::other(format!("{path}: {e:?}")))?;
            if change.u_blob(path).is_some() {
                bound.check_path(&full)?;
                #[cfg(windows)]
                let file = std::fs::OpenOptions::new().write(true).open(&full)?;
                #[cfg(not(windows))]
                let file = std::fs::File::open(&full)?;
                file.sync_all()?;
            } else {
                trash = true;
            }
            if let Some(parent) = full.parent() {
                folders.insert(parent.to_path_buf());
            }
        }
    }
    if trash {
        folders.insert(slot.store().config().asset_trash_location);
    }
    // A filesystem without directory sync is the store's weak witness,
    // tolerated as its own publication tolerates it.
    for folder in folders {
        if folder.is_dir() {
            sync_directory_witness(&folder)?;
        }
    }
    Ok(())
}

#[cfg(any(test, feature = "test-hooks"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// After a way out's copies, before anything is replaced.
    AfterCopies,
    AfterPages,
    BarrierFails,
    AfterBarrier,
    AfterIndex,
}

#[cfg(any(test, feature = "test-hooks"))]
#[path = "git_pull/test_hook.rs"]
pub mod test_hook;
