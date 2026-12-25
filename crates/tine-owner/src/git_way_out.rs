//! Taking the server's version when both sides have new commits (ADR 0078
//! §4, "The way out"): what the branch moves to.
//!
//! With `H` this device's tip and `U` the server's, [`take_servers`] makes one commit
//! `W` with the parents `H` and `U`. Its tree is `U`'s, plus the files only
//! this device has, plus a conflict copy of every file this device changed
//! and the server has otherwise. `W` descends from `H`, so the pull's guarded
//! steps ([`git_pull::apply_target`]) bring the graph to it like any fetched commit,
//! and it descends from `U`, so the next push is an ordinary fast-forward:
//! nothing here contacts the server or replaces its history. `H` stays
//! reachable as the first parent (`git log HEAD^1` right afterwards).
//!
//! A file is this device's own version when its content is not the one the
//! two sides last shared (their merge bases); a file only the server changed
//! gets no copy. Nor does one whose copy already exists with the same bytes,
//! so repeating the way out, here or on another device, adds none.
//!
//! `W` is named by the private ref `refs/tine/way-out/<branch>` from before
//! the first file is written until the branch is at it. While `HEAD` is its
//! first parent it is the pull's pending target ([`pending`]), so a killed
//! way out is finished by the next cycle, and no autocommit records its half.
//! Once `HEAD` is anything else the ref means nothing.
//!
//! Cost: O(files in the two tips and their merge base) tree entries, no file
//! content, plus the pull's cost for what differs.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use git2::{ErrorCode, Oid};
use tine_engine::{TrashIf, TxOutcome, WriteEngine};
use tine_names::FileId;
use tine_pagehost::conflicts::sync_copy_winner;
use tine_store::FileRev;

use crate::git_autocommit::{open_checked, GitEnvironment, Unusable, WorkerBinding};
use crate::git_pull::{self, PullOutcome};
use crate::git_run::{Repo, RUN_LOCK};

const MESSAGE: &str =
    "Tine: take the server's version; this device's versions are kept as conflict copies";

/// What taking the server's version would do, shown before it is done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WayOut {
    /// The two tips it was worked out from. The step is taken only while
    /// both still stand.
    device: Oid,
    server: Oid,
    /// Files here that get the server's content, or go because it has none.
    pub replaced: usize,
    /// How many of them are kept as conflict copies: the ones this device
    /// changed. The others the server alone changed.
    pub copies: usize,
}

type Files = BTreeMap<String, (Oid, u32)>;

fn git_failed(error: git2::Error) -> PullOutcome {
    PullOutcome::Unusable(crate::git_autocommit::failed(error))
}

fn reference(repo: &Repo) -> String {
    let branch = repo.branch.trim_start_matches("refs/heads/");
    format!("refs/tine/way-out/{branch}")
}

/// The commit of a way out that was begun from `head` and is not finished.
pub(crate) fn pending(repo: &Repo, head: Oid) -> Option<Oid> {
    let to = repo.repo.refname_to_id(&reference(repo)).ok()?;
    let from = repo.repo.find_commit(to).ok()?.parent_id(0).ok()?;
    (from == head).then_some(to)
}

/// The branch is at the way out's commit, or it was withdrawn: the name goes.
/// A name left behind means nothing ([`pending`]).
pub(crate) fn forget_name(repo: &Repo) {
    if let Ok(mut name) = repo.repo.find_reference(&reference(repo)) {
        if repo.guard.check_git(&repo.repo, &repo.branch).is_ok() {
            let _ = name.delete();
        }
    }
}

/// The conflict copies among what `to` changes on top of `head`: the files
/// of a way out's commit neither side had. Empty for a fetched commit.
pub(crate) fn copies(repo: &Repo, head: Oid, to: Oid) -> Result<BTreeSet<String>, git2::Error> {
    if pending(repo, head) != Some(to) {
        return Ok(BTreeSet::new());
    }
    let server = repo.repo.find_commit(to)?.parent_id(1)?;
    let (device, server) = (files(repo, head)?, files(repo, server)?);
    let mut all = files(repo, to)?;
    all.retain(|path, _| !device.contains_key(path) && !server.contains_key(path));
    Ok(all.into_keys().collect())
}

fn files(repo: &Repo, commit: Oid) -> Result<Files, git2::Error> {
    let mut index = git2::Index::new()?;
    index.read_tree(&repo.repo.find_commit(commit)?.tree()?)?;
    index
        .iter()
        .map(|entry| {
            let path = String::from_utf8(entry.path)
                .map_err(|_| git2::Error::from_str("a file name that is not UTF-8"))?;
            Ok((path, (entry.id, entry.mode)))
        })
        .collect()
}

/// What joins the files of the server's tip in `W`, and what it replaces.
struct Plan {
    kept: Vec<(String, (Oid, u32))>,
    copies: Vec<(String, (Oid, u32))>,
    replaced: usize,
}

fn plan(repo: &Repo, device: Oid, server: Oid) -> Result<Plan, PullOutcome> {
    let bases = match repo.repo.merge_bases(device, server) {
        Ok(bases) => bases.iter().copied().collect(),
        // Unrelated histories share nothing: every difference is ours.
        Err(e) if e.code() == ErrorCode::NotFound => Vec::new(),
        Err(e) => return Err(git_failed(e)),
    };
    let bases = (bases.into_iter().map(|base| files(repo, base)))
        .collect::<Result<Vec<_>, _>>()
        .map_err(git_failed)?;
    let known = |path: &str| bases.iter().any(|base| base.contains_key(path));
    let shared = |path: &str, blob: Oid| {
        (bases.iter().filter_map(|base| base.get(path))).any(|(id, _)| *id == blob)
    };
    let mut ours = files(repo, device).map_err(git_failed)?;
    ours.retain(|path, _| !crate::git_autocommit::tine_own(path.as_bytes()));
    let theirs = files(repo, server).map_err(git_failed)?;
    // The server's files this device has under no name, by folded name: one
    // of them may be the other spelling of a file only this device has.
    let unmatched: HashMap<String, &String> = (theirs.keys())
        .filter(|path| !ours.contains_key(*path))
        .map(|path| (tine_names::fold_file_name(path), path))
        .collect();
    let folds = repo
        .repo
        .config()
        .and_then(|config| config.get_bool("core.ignorecase"))
        .unwrap_or(false);
    let mut plan = Plan {
        kept: Vec::new(),
        copies: Vec::new(),
        replaced: 0,
    };
    let mut wanted = Vec::new();
    for (path, &(blob, mode)) in &ours {
        let theirs_at = theirs.get(path);
        if theirs_at.is_some_and(|(id, _)| *id == blob) {
            continue;
        }
        // The server's file this one is a version of.
        let twin = unmatched.get(&tine_names::fold_file_name(path));
        let winner = match twin {
            Some(twin) if theirs_at.is_none() => twin.as_str(),
            _ => path,
        };
        if winner == path && theirs_at.is_none() && !known(path) {
            plan.kept.push((path.clone(), (blob, mode)));
            continue;
        }
        if winner != path && folds && !tine_names::file_kind::is_graph_text_path(path.as_ref()) {
            // The two names are one directory entry here, and only a page can
            // be moved from one spelling to the other.
            return Err(git_pull::refused(
                path,
                format!("the server spells this file {winner}"),
            ));
        }
        plan.replaced += 1;
        let ours_only = !shared(path, blob) && !shared(winner, blob);
        if ours_only && theirs.get(winner).is_none_or(|(id, _)| *id != blob) {
            wanted.push((winner.to_owned(), (blob, mode)));
        }
    }
    let present = || theirs.iter().chain(plan.kept.iter().map(|(p, f)| (p, f)));
    let already: BTreeSet<(String, Oid)> = present()
        .filter_map(|(path, (blob, _))| Some((sync_copy_winner(path)?, *blob)))
        .collect();
    let mut taken: BTreeSet<String> = present()
        .chain(&ours)
        .map(|(path, _)| tine_names::fold_file_name(path))
        .collect();
    for (winner, file) in wanted {
        if already.contains(&(winner.clone(), file.0)) {
            continue;
        }
        let (dir, name) = winner
            .rfind('/')
            .map_or(("", winner.as_str()), |at| winner.split_at(at + 1));
        let copy = tine_files::atomic_file::free_copy_name(name, |copy| {
            taken.insert(tine_names::fold_file_name(&format!("{dir}{copy}")))
        });
        let Some(copy) = copy else {
            return Err(git_pull::refused(
                &winner,
                "its name is too long for a conflict copy beside it",
            ));
        };
        // An ordinary file, whatever its winner is: the pull adds no program.
        let file = (file.0, 0o100644);
        plan.copies.push((format!("{dir}{copy}"), file));
    }
    Ok(plan)
}

/// Make `W` and name it. Nothing in the graph, the index or the branch moves.
fn begin(repo: &Repo, at: &WayOut, plan: &Plan) -> Result<Oid, PullOutcome> {
    let (device, server) = (
        repo.repo.find_commit(at.device).map_err(git_failed)?,
        repo.repo.find_commit(at.server).map_err(git_failed)?,
    );
    let mut index = git2::Index::new().map_err(git_failed)?;
    index
        .read_tree(&server.tree().map_err(git_failed)?)
        .map_err(git_failed)?;
    let before = index.len();
    for (path, (id, mode)) in plan.kept.iter().chain(&plan.copies) {
        index
            .add(&git2::IndexEntry {
                ctime: git2::IndexTime::new(0, 0),
                mtime: git2::IndexTime::new(0, 0),
                dev: 0,
                ino: 0,
                mode: *mode,
                uid: 0,
                gid: 0,
                file_size: 0,
                id: *id,
                flags: 0,
                flags_extended: 0,
                path: path.clone().into_bytes(),
            })
            .map_err(git_failed)?;
        // libgit2 drops a file that a folder of this path replaces.
        if index.get_path(path.as_ref(), 0).is_none() {
            return Err(git_pull::refused(path, "it could not be added"));
        }
    }
    if index.len() != before + plan.kept.len() + plan.copies.len() {
        return Err(git_pull::refused(
            &plan.kept.first().map_or("?", |(path, _)| path),
            "a file here is a folder on the server or a folder a file",
        ));
    }
    let check = || repo.guard.check_git(&repo.repo, &repo.branch);
    check().map_err(git_failed)?;
    let tree = index.write_tree_to(&repo.repo).map_err(git_failed)?;
    let tree = repo.repo.find_tree(tree).map_err(git_failed)?;
    let user = repo.user();
    let to = repo
        .repo
        .commit(None, &user, &user, MESSAGE, &tree, &[&device, &server])
        .map_err(git_failed)?;
    check().map_err(git_failed)?;
    repo.repo
        .reference(&reference(repo), to, true, "tine: way out")
        .map_err(git_failed)?;
    Ok(to)
}

/// One press. Saves and commits what was typed, then works the way out out
/// against the server's tip as the last fetch left it. `Ok(Some(_))`: it is
/// not the one in `agreed`, so nothing was changed and the user is to be
/// asked. `Ok(None)`: the branch is at the server's version with the copies.
/// `Err`: the pull's own refusals; one that comes before any file was written
/// withdraws the way out, any other leaves it for the next cycle to finish.
/// `UpToDate` means the two sides are not diverged (any more).
pub(crate) fn take_servers(
    slot: &dyn WorkerBinding,
    agreed: Option<&WayOut>,
    git: &'static GitEnvironment,
) -> Result<Option<WayOut>, PullOutcome> {
    let _run = RUN_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let root = slot.root_key();
    let repo = open_checked(root, git).map_err(PullOutcome::Unusable)?;
    git_pull::check_sync(&repo)?;
    let key = git_pull::work_tree_key(&repo).ok_or_else(|| {
        PullOutcome::Unusable(Unusable::Repository("the work tree is gone".into()))
    })?;
    let server = git_pull::upstream(&repo).ok_or(PullOutcome::NoUpstream)?;
    slot.save_open_input()
        .map_err(PullOutcome::Incomplete)?
        .map_err(git_pull::host_refused)?;
    let tip = || {
        let tip = repo.tip();
        let tip = tip.map_err(|e| PullOutcome::Unusable(Unusable::Failed(e.message)))?;
        Ok(tip.ok_or(PullOutcome::NoUpstream)?.id())
    };
    let within = |a: Oid, b: Oid| a == b || repo.repo.graph_descendant_of(a, b).unwrap_or(false);
    if !within(server, tip()?) {
        // A pull that was pending when the server's history was replaced is
        // over: what it already wrote is committed here as this device's.
        git_pull::forget_applied(&key);
    }
    git_pull::commit_first(&repo, root, git)?;
    let device = tip()?;
    if within(device, server) || within(server, device) {
        return Err(PullOutcome::UpToDate);
    }
    let plan = plan(&repo, device, server)?;
    let way_out = WayOut {
        device,
        server,
        replaced: plan.replaced,
        copies: plan.copies.len(),
    };
    if agreed != Some(&way_out) {
        return Ok(Some(way_out));
    }
    let to = begin(&repo, &way_out, &plan)?;
    match git_pull::apply_target(slot, &repo, device, to) {
        PullOutcome::Landed { .. } => Ok(None),
        outcome => {
            // An incomplete one may still publish, or already has.
            let written = git_pull::applied_paths(&key, device, to);
            let copy = |path: &String| plan.copies.iter().find(|(copy, _)| copy == path);
            let untouched = !matches!(outcome, PullOutcome::Incomplete(_))
                && written.iter().all(|path| copy(path).is_some());
            // Nothing was replaced, so the copies already written are of
            // files that still stand. One that will not go keeps the way
            // out, for the next cycle to finish.
            let withdrawn = || {
                let mut copies = written.iter().filter_map(copy);
                copies.all(|(path, (blob, _))| take_back(slot, &repo, path, *blob))
            };
            if untouched && withdrawn() {
                forget_name(&repo);
                git_pull::forget_applied(&key);
            }
            Err(outcome)
        }
    }
}

/// Move a copy this way out wrote to the graph's trash, if it is as written.
fn take_back(slot: &dyn WorkerBinding, repo: &Repo, path: &str, blob: Oid) -> bool {
    let Ok(blob) = repo.repo.find_blob(blob) else {
        return false;
    };
    let rev = FileRev::from_bytes(blob.content());
    let file = FileId::from(path.to_string());
    let tx = slot.store().transaction(None);
    let outcome = tx.trash(&file, rev, TrashIf::Any).commit();
    matches!(outcome, TxOutcome::Committed { .. })
}

/// Finish a way out that a crash, a quit or a held page interrupted.
/// `None`: there is none, or a later local commit ended it.
pub(crate) fn finish_pending(
    slot: &dyn WorkerBinding,
    git: &'static GitEnvironment,
) -> Option<PullOutcome> {
    let repo = open_checked(slot.root_key(), git).ok()?;
    let head = repo.tip().ok()??.id();
    pending(&repo, head)?;
    match git_pull::pull(slot, git) {
        PullOutcome::Diverged(_) => None,
        outcome => Some(outcome),
    }
}
