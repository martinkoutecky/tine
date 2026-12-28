//! Going on when both sides have new commits (ADR 0078 §4, "The way out"):
//! what the branch moves to.
//!
//! With `H` this device's tip and `U` the server's, [`join_sides`] makes one commit
//! `W` with the parents `H` and `U`. File by file, against the state the two
//! sides last shared: what only one side did stands; where both did something
//! else, the server's stands and this device's version is a conflict copy
//! ([`plan`]). `W` descends from `H`, so the pull's guarded steps
//! ([`git_pull::apply_target`]) bring the graph to it like any fetched commit,
//! and it descends from `U`, so the next push is an ordinary fast-forward:
//! nothing here contacts the server or replaces its history. `H` stays
//! reachable as the first parent (`git log HEAD^1` right afterwards).
//!
//! `W` is named by the private ref [`NAME`] from before the first file is
//! written until the branch is at it. While `HEAD` is its first parent it is
//! the pull's pending target ([`pending`]), so a killed way out is finished by
//! the next cycle, and no autocommit records its half. Once `HEAD` is anything
//! else the ref means nothing.
//!
//! Cost: O(files in the two tips and their merge bases) tree entries, plus the
//! pull's cost for what differs, its planning once more for the question. Only
//! when an ignore rule changes, one scan of the ignored files.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::Hash;
use std::path::Path;

use git2::{ErrorCode, Oid, Status};
use tine_engine::{TrashIf, TxOutcome, WriteEngine};
use tine_names::FileId;
use tine_pagehost::conflicts::sync_copy_winner;
use tine_store::{FileRev, Store};

use crate::git_autocommit::{self, open_checked, GitEnvironment, Unusable, WorkerBinding};
use crate::git_ignore_setup::git_ignores;
use crate::git_pull::{self, PullOutcome};
use crate::git_run::{Repo, RUN_LOCK};

const MESSAGE: &str = "Tine: join both sides; where both changed a file, the server's version \
stands and this device's is a conflict copy";

/// The ref that names an unfinished way out's commit. One for the repository:
/// what it means depends on `HEAD` alone.
const NAME: &str = "refs/tine/way-out";

/// What going on would do, shown before it is done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WayOut {
    /// The two tips it was worked out from. The step is taken only while
    /// both still stand.
    device: Oid,
    server: Oid,
    /// Files both sides changed: the server's version stands, this device's
    /// becomes a conflict copy.
    pub both: Vec<String>,
    /// Files deleted here that will be deleted on the server.
    pub deleted: Vec<String>,
    /// Files git ignores here and never sent, which the ignore rules
    /// afterwards no longer cover: they are sent from then on.
    pub sent: Vec<String>,
}

type Files = BTreeMap<String, (Oid, u32)>;

fn git_failed(error: git2::Error) -> PullOutcome {
    PullOutcome::Unusable(crate::git_autocommit::failed(error))
}

/// The commit of a way out that was begun from `head` and is not finished.
pub(crate) fn pending(repo: &Repo, head: Oid) -> Option<Oid> {
    let to = repo.repo.refname_to_id(NAME).ok()?;
    let from = repo.repo.find_commit(to).ok()?.parent_id(0).ok()?;
    (from == head).then_some(to)
}

/// The branch is at the way out's commit, or it was withdrawn: the name goes.
/// A name left behind means nothing ([`pending`]).
pub(crate) fn forget_name(repo: &Repo) {
    if let Ok(mut name) = repo.repo.find_reference(NAME) {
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

/// The files after the way out, and what the question says about them.
struct Plan {
    /// Every file but the new copies.
    files: Files,
    copies: Vec<(String, (Oid, u32))>,
    both: Vec<String>,
    deleted: Vec<String>,
}

/// The files of `sides` that are not alike on all of them, by what they are:
/// one page, as the store names it from its path, or the file at one path.
fn by_file(store: &Store, sides: &[Files]) -> Vec<Vec<Files>> {
    #[derive(PartialEq, Eq, Hash)]
    enum Key<P> {
        Page(P),
        Path(String),
    }
    let mut groups = HashMap::new();
    for (side, files) in sides.iter().enumerate() {
        for (path, file) in files {
            if sides.iter().all(|other| other.get(path) == Some(file)) {
                continue;
            }
            let page = store.page_by_path(&FileId::from(path.clone()));
            let key = page.map_or_else(|| Key::Path(path.clone()), Key::Page);
            let group = groups
                .entry(key)
                .or_insert_with(|| vec![Files::new(); sides.len()]);
            group[side].insert(path.clone(), *file);
        }
    }
    groups.into_values().collect()
}

/// The rule, file by file: what only one side did since the common state
/// stands; where both did something else, the server's files stand and this
/// device's versions become copies. Without a common state, or with several
/// that disagree about the file, both count as having changed it, and a file
/// only this device has is kept: nothing is deleted on a guess.
fn plan(store: &Store, repo: &Repo, device: Oid, server: Oid) -> Result<Plan, PullOutcome> {
    let mut commits = vec![device, server];
    match repo.repo.merge_bases(device, server) {
        Ok(bases) => commits.extend(bases.iter()),
        Err(e) if e.code() == ErrorCode::NotFound => {}
        Err(e) => return Err(git_failed(e)),
    }
    let mut sides = Vec::new();
    for commit in commits {
        let mut files = files(repo, commit).map_err(git_failed)?;
        files.retain(|path, _| !git_autocommit::tine_own(path.as_bytes()));
        sides.push(files);
    }
    let mut plan = Plan {
        files: sides[1].clone(),
        copies: Vec::new(),
        both: Vec::new(),
        deleted: Vec::new(),
    };
    let mut wanted = Vec::new();
    for group in by_file(store, &sides) {
        let [ours, theirs, bases @ ..] = group.as_slice() else {
            unreachable!("two tips")
        };
        let base = (bases.first()).filter(|first| bases.iter().all(|base| base == *first));
        if ours == theirs || base == Some(ours) {
            continue;
        }
        if base == Some(theirs) || (base.is_none() && theirs.is_empty()) {
            if ours.is_empty() {
                plan.deleted.extend(theirs.keys().cloned());
            }
            plan.files.retain(|path, _| !theirs.contains_key(path));
            plan.files.extend(ours.clone());
            continue;
        }
        for (path, file) in ours {
            if theirs.values().any(|(blob, _)| *blob == file.0) {
                continue;
            }
            // The copy stands beside the server's file of this page, in the
            // format its own text is in.
            let beside = match theirs.keys().next() {
                Some(other) if !theirs.contains_key(path) => {
                    let format = Path::new(path).extension().unwrap_or_default();
                    let name = Path::new(other).with_extension(format);
                    name.to_string_lossy().into_owned()
                }
                _ => path.clone(),
            };
            wanted.push((path.clone(), beside, file.0));
        }
    }
    wanted.sort();
    plan.deleted.sort();
    fits(repo, &sides[0], &plan.files)?;
    let already: BTreeSet<(String, Oid)> = (plan.files.iter())
        .filter_map(|(path, (blob, _))| Some((sync_copy_winner(path)?, *blob)))
        .collect();
    let mut taken: BTreeSet<String> = (plan.files.keys().chain(sides[0].keys()))
        .map(|path| tine_names::fold_file_name(path))
        .collect();
    for (path, beside, blob) in wanted {
        let at = beside.rfind('/').map_or(0, |slash| slash + 1);
        let (dir, name) = beside.split_at(at);
        let page = store.as_page(&FileId::from(path.clone())).is_some();
        let copy = tine_files::atomic_file::free_copy_name(name, !page, |copy| {
            taken.insert(tine_names::fold_file_name(&format!("{dir}{copy}")))
        });
        let Some(copy) = copy.map(|copy| format!("{dir}{copy}")) else {
            return Err(git_pull::refused(
                &path,
                "its name is too long for a conflict copy beside it; give this page a shorter \
                 name, then sync again",
            ));
        };
        plan.both.push(path);
        // A version whose copy exists, here or on the server, gets no second.
        if !sync_copy_winner(&copy).is_some_and(|of| already.contains(&(of, blob))) {
            // An ordinary file, whatever it is a copy of: a pull adds no program.
            plan.copies.push((copy, (blob, 0o100644)));
        }
    }
    Ok(plan)
}

/// Refuse by name what one folder cannot hold: a file where the other side has
/// a folder, and, where the volume folds case, two spellings of one entry
/// (only a page can be moved from one to the other, inside its folder).
fn fits(repo: &Repo, ours: &Files, files: &Files) -> Result<(), PullOutcome> {
    for path in files.keys() {
        let mut folders = path.match_indices('/').map(|(at, _)| &path[..at]);
        if let Some(file) = folders.find(|folder| files.contains_key(*folder)) {
            let here = if ours.contains_key(path) { path } else { file };
            return Err(git_pull::refused(
                here,
                format!(
                    "{file} is a file on one side and a folder on the other; rename or delete \
                     it here, then sync again"
                ),
            ));
        }
    }
    let config = repo.repo.config().map_err(git_failed)?;
    if !config.get_bool("core.ignorecase").unwrap_or(false) {
        return Ok(());
    }
    let here: HashMap<_, _> = (ours.keys())
        .map(|path| (tine_names::fold_file_name(path), path))
        .collect();
    for path in files.keys().filter(|path| !ours.contains_key(*path)) {
        let id = |path: &str| FileId::from(path.to_string());
        match here.get(&tine_names::fold_file_name(path)) {
            Some(other)
                if !(tine_names::file_kind::is_graph_text_path(path.as_ref())
                    && tine_names::file_kind::case_only(&id(other), &id(path))) =>
            {
                return Err(git_pull::refused(
                    other,
                    format!(
                        "the server spells this file {path}; give it that name or another one \
                         here, then sync again"
                    ),
                ))
            }
            _ => {}
        }
    }
    Ok(())
}

/// The files on this device that git ignores now and would not under the
/// ignore rules of `after`. Git answers both: the scan says what is ignored,
/// and a second view of the repository, whose work tree holds only the rules
/// as they will be, is asked about each.
fn newly_sent(repo: &Repo, ours: &Files, after: &Files) -> Result<Vec<String>, PullOutcome> {
    fn is_rules(path: &str) -> bool {
        path.rsplit('/').next() == Some(".gitignore")
    }
    fn rules(files: &Files) -> BTreeMap<&str, Oid> {
        let rules = files.iter().filter(|(path, _)| is_rules(path));
        rules
            .map(|(path, (blob, _))| (path.as_str(), *blob))
            .collect()
    }
    let after_rules = rules(after);
    if rules(ours) == after_rules {
        return Ok(Vec::new());
    }
    let root =
        (repo.repo.workdir()).ok_or_else(|| PullOutcome::Unusable(Unusable::NotARepository))?;
    let mut options = git2::StatusOptions::new();
    options
        .include_ignored(true)
        .recurse_ignored_dirs(true)
        .exclude_submodules(true);
    let statuses = repo.repo.statuses(Some(&mut options)).map_err(git_failed)?;
    let ignored: Vec<String> = (statuses.iter())
        .filter(|entry| entry.status() == Status::IGNORED)
        .filter_map(|entry| String::from_utf8(entry.path_bytes().to_vec()).ok())
        .filter(|path| !git_autocommit::never_added(path) && !after.contains_key(path))
        .filter(|path| std::fs::symlink_metadata(root.join(path)).is_ok_and(|m| m.is_file()))
        .collect();
    let mut texts = Vec::new();
    for (path, blob) in after_rules {
        // A name git would not check out must not lead out of the view.
        let plain = |part| matches!(part, std::path::Component::Normal(_));
        if !Path::new(path).components().all(plain) {
            return Err(git_pull::refused(path, "not a path inside the graph"));
        }
        let blob = repo.repo.find_blob(blob).map_err(git_failed)?;
        texts.push((path.to_string(), blob.content().to_vec()));
    }
    // Rules git itself ignores stay on this device, as they are.
    for path in ignored.iter().filter(|path| is_rules(path)) {
        texts.push((
            path.clone(),
            std::fs::read(root.join(path)).map_err(rules_failed)?,
        ));
    }
    let view = repo.repo.path().join("tine-ignore-rules");
    let sent = under_rules(repo, &view, &texts, ignored);
    let removed = clear(&view);
    let sent = sent?;
    removed.map_err(rules_failed)?;
    Ok(sent)
}

/// Which of `paths` git does not ignore in a work tree at `view` that holds
/// only the ignore files `rules`.
fn under_rules(
    repo: &Repo,
    view: &Path,
    rules: &[(String, Vec<u8>)],
    mut paths: Vec<String>,
) -> Result<Vec<String>, PullOutcome> {
    let write = || -> std::io::Result<()> {
        repo.guard.check_path(view)?;
        clear(view)?;
        std::fs::create_dir(view)?;
        for (path, text) in rules {
            let file = view.join(path);
            std::fs::create_dir_all(file.parent().unwrap_or(view))?;
            std::fs::write(file, text)?;
        }
        Ok(())
    };
    write().map_err(rules_failed)?;
    let later = git2::Repository::open(repo.repo.path()).map_err(git_failed)?;
    later.set_workdir(view, false).map_err(git_failed)?;
    let mut failed = None;
    paths.retain(|path| match git_ignores(&later, path) {
        Ok(ignored) => !ignored,
        Err(error) => {
            failed = Some(git_failed(error));
            false
        }
    });
    failed.map_or(Ok(paths), Err)
}

fn rules_failed(error: std::io::Error) -> PullOutcome {
    PullOutcome::Incomplete(format!("the ignore rules could not be compared: {error}"))
}

fn clear(folder: &Path) -> std::io::Result<()> {
    match std::fs::remove_dir_all(folder) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// `plan`'s files as a tree, with Tine's own files as the server has them.
/// Only objects are written.
fn joined_tree(repo: &Repo, server: Oid, plan: &Plan) -> Result<Oid, git2::Error> {
    let mut index = git2::Index::new()?;
    index.read_tree(&repo.repo.find_commit(server)?.tree()?)?;
    let theirs = files(repo, server)?;
    for path in theirs.keys() {
        if !git_autocommit::tine_own(path.as_bytes()) && !plan.files.contains_key(path) {
            index.remove(path.as_ref(), 0)?;
        }
    }
    let ours = (plan.files.iter()).filter(|(path, file)| theirs.get(*path) != Some(file));
    for (path, (id, mode)) in ours.chain(plan.copies.iter().map(|(path, file)| (path, file))) {
        index.add(&git2::IndexEntry {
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
        })?;
    }
    repo.guard.check_git(&repo.repo, &repo.branch)?;
    index.write_tree_to(&repo.repo)
}

/// Make `W` of `tree` and name it. Nothing in the graph, the index or the
/// branch moves.
fn begin(repo: &Repo, at: &WayOut, tree: Oid) -> Result<Oid, git2::Error> {
    let (device, server) = (
        repo.repo.find_commit(at.device)?,
        repo.repo.find_commit(at.server)?,
    );
    let tree = repo.repo.find_tree(tree)?;
    let user = repo.user();
    let check = || repo.guard.check_git(&repo.repo, &repo.branch);
    check()?;
    let to = (repo.repo).commit(None, &user, &user, MESSAGE, &tree, &[&device, &server])?;
    check()?;
    repo.repo.reference(NAME, to, true, "tine: way out")?;
    Ok(to)
}

/// One press. Saves and commits what was typed, then works the way out out
/// against the server's tip as the last fetch left it. `Ok(Some(_))`: it is
/// not the one in `agreed`, so nothing was changed and the user is to be
/// asked. `Ok(None)`: the branch is at the joined state, copies included.
/// `Err`: the pull's own refusals, all asked before the question; one that
/// comes at the press before any file was written withdraws the way out, any
/// other leaves it for the next cycle to finish.
/// `UpToDate` means the two sides are not diverged (any more).
pub(crate) fn join_sides(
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
    git_pull::commit_first(&repo, root, git)?;
    let device = tip()?;
    if within(device, server) || within(server, device) {
        return Err(PullOutcome::UpToDate);
    }
    let plan = plan(slot.store(), &repo, device, server)?;
    let ours = files(&repo, device).map_err(git_failed)?;
    let sent = newly_sent(&repo, &ours, &plan.files)?;
    let way_out = WayOut {
        device,
        server,
        both: plan.both.clone(),
        deleted: plan.deleted.clone(),
        sent,
    };
    let tree = joined_tree(&repo, server, &plan).map_err(git_failed)?;
    if agreed != Some(&way_out) {
        let copies = plan.copies.iter().map(|(path, _)| path.clone()).collect();
        git_pull::check_target(slot, &repo, device, tree, &copies)?;
        return Ok(Some(way_out));
    }
    let to = begin(&repo, &way_out, tree).map_err(git_failed)?;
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
