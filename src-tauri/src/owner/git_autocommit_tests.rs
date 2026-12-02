//! Autocommit against real repositories (ADR 0078 slice 1, review
//! `tine-agents/subagent-tasks/notes/review-adr-0078-git.md`).

use super::*;
use git2::{Repository, Signature};
use std::fs;

#[test]
fn continuous_saves_commit_within_61_minutes() {
    let f = fixture(&[("pages/a.md", "- initial\n")]);
    let start = Instant::now();
    let mut cadence = CommitCadence::default();
    let mut last_commit = Some(start);
    let mut commits = 0;
    for seconds in (30..=61 * 60).step_by(15) {
        let now = start + Duration::from_secs(seconds);
        if seconds % 30 == 0 {
            write(&f.work, "pages/a.md", &format!("- saved at {seconds}\n"));
            cadence.changed(now);
        }
        if cadence.due(now, last_commit, minutes(10)) {
            assert!(matches!(
                commit_now(&f.work, MESSAGE),
                Ok(Outcome::Committed(_))
            ));
            cadence.succeeded(true);
            last_commit = Some(now);
            commits += 1;
        }
    }
    assert_eq!(
        commits, 1,
        "continuous saves must receive one recovery commit"
    );
    assert_eq!(
        at_head(&f.repo, "pages/a.md").as_deref(),
        Some("- saved at 3630\n")
    );
}

#[test]
fn a_deadline_commit_still_refuses_a_held_git_lock_and_retries_after_another_save() {
    let f = fixture(&[("pages/a.md", "- initial\n")]);
    let start = Instant::now();
    let deadline = start + minutes(60);
    let mut cadence = CommitCadence::default();
    cadence.changed(start);
    cadence.changed(deadline);
    assert!(cadence.due(deadline, None, minutes(10)));
    write(&f.work, "pages/a.md", "- pending\n");
    let before = head(&f.repo).id();
    let lock = f.repo.path().join("index.lock");
    fs::write(&lock, "another git command").unwrap();
    assert_eq!(commit_now(&f.work, MESSAGE), Err(Unusable::Busy));
    assert_eq!(head(&f.repo).id(), before);
    fs::remove_file(lock).unwrap();
    cadence.changed(deadline + TICK);
    assert!(cadence.due(deadline + TICK, None, minutes(10)));
    assert!(matches!(
        commit_now(&f.work, MESSAGE),
        Ok(Outcome::Committed(_))
    ));
    cadence.succeeded(true);
    assert_eq!(
        at_head(&f.repo, "pages/a.md").as_deref(),
        Some("- pending\n")
    );
    assert!(!cadence.due(deadline + TICK, Some(deadline + TICK), minutes(10)));
}

/// Each substitution happens after open_checked and all earlier boundaries,
/// so an opening refusal cannot stand in for a later mutation guard.
#[cfg(unix)]
fn check_repack_metadata_boundary(boundary: &'static str) {
    let f = fixture(&[("pages/a.md", "- old\n")]);
    let checked = open_checked(&f.work).unwrap();
    if boundary == "pack-write" {
        // Keep the ODB readable: packbuilder reads it lazily at write.
        // Redirect only the output directory after insertion completes.
        let pack = f.repo.path().join("objects/pack");
        let detached = f._dir.path().join("detached-pack");
        let outside = f._dir.path().join("outside-pack");
        fs::create_dir(&outside).unwrap();
        let destination = outside.clone();
        let reached = std::rc::Rc::new(std::cell::Cell::new(false));
        let witnessed = reached.clone();
        repack_test_hook::install(boundary, move || {
            fs::rename(&pack, detached).unwrap();
            std::os::unix::fs::symlink(destination, pack).unwrap();
            witnessed.set(true);
        });
        let result = repack_guarded(&checked);
        eprintln!("SB1 {boundary}: {result:?}");
        assert!(result.is_err(), "{boundary}");
        assert!(reached.get());
        assert_eq!(
            fs::read_dir(outside).unwrap().count(),
            0,
            "pack write escaped its metadata scope"
        );
        return;
    }
    let gitdir = f.repo.path().to_path_buf();
    let detached = f._dir.path().join("detached-metadata");
    let objects = loose_objects(&gitdir.join("objects"));
    assert!(!objects.is_empty());
    let files: Vec<_> = objects
        .iter()
        .map(|oid| {
            let hex = oid.to_string();
            PathBuf::from("objects").join(&hex[..2]).join(&hex[2..])
        })
        .collect();
    let replacement = gitdir.clone();
    let planted = files.clone();
    let reached = std::rc::Rc::new(std::cell::Cell::new(false));
    let witnessed = reached.clone();
    repack_test_hook::install(boundary, move || {
        fs::rename(&replacement, detached).unwrap();
        fs::create_dir_all(replacement.join("objects")).unwrap();
        if boundary != "pack-create" {
            fs::create_dir(replacement.join("objects/pack")).unwrap();
        }
        for byte in 0..=255u8 {
            fs::create_dir_all(replacement.join(format!("objects/{byte:02x}"))).unwrap();
        }
        for file in planted {
            fs::write(replacement.join(file), b"replacement-owned").unwrap();
        }
        tine_files::directory_durability::take_synced_directories();
        witnessed.set(true);
    });
    let result = repack_guarded(&checked);
    eprintln!("SB1 {boundary}: {result:?}");
    assert!(result.is_err(), "{boundary}");
    assert!(reached.get(), "{boundary} must reach its own substitution");
    assert!(
        tine_files::directory_durability::take_synced_directories()
            .iter()
            .all(|dir| !dir.starts_with(&gitdir)),
        "{boundary}: synced replacement metadata"
    );
    assert_eq!(
        gitdir.join("objects/pack").exists(),
        boundary != "pack-create"
    );
    if boundary != "pack-create" {
        assert_eq!(
            fs::read_dir(gitdir.join("objects/pack")).unwrap().count(),
            0,
            "{boundary}"
        );
    }
    for file in files {
        assert_eq!(
            fs::read(gitdir.join(file)).unwrap(),
            b"replacement-owned",
            "{boundary}"
        );
    }
    for byte in 0..=255u8 {
        assert!(
            gitdir.join(format!("objects/{byte:02x}")).is_dir(),
            "{boundary}: removed replacement fanout"
        );
    }
}

#[cfg(unix)]
#[test]
fn sb1_repack_checks_pack_create() {
    check_repack_metadata_boundary("pack-create");
}
#[cfg(unix)]
#[test]
fn sb1_repack_checks_pack_write() {
    check_repack_metadata_boundary("pack-write");
}
#[cfg(unix)]
#[test]
fn sb1_repack_checks_pack_sync() {
    check_repack_metadata_boundary("pack-sync");
}
#[cfg(unix)]
#[test]
fn sb1_repack_checks_object_unlink() {
    check_repack_metadata_boundary("object-unlink");
}
#[cfg(unix)]
#[test]
fn sb1_repack_checks_fanout_remove() {
    check_repack_metadata_boundary("fanout-remove");
}

#[test]
fn precompose_refusal_applies_to_macos_and_ios() {
    assert_eq!(Unusable::Precompose.code(), "precompose");
    assert_eq!(
        Unusable::Precompose.message(),
        "On this device the repository needs `git config core.precomposeunicode true`, or page names with accents would be recorded as renames."
    );
}

#[cfg(unix)]
fn directory_alias(target: &Path, path: &Path) {
    std::os::unix::fs::symlink(target, path).unwrap();
}

#[cfg(windows)]
fn directory_alias(target: &Path, path: &Path) {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    // libgit2 returns forward-slash paths; mklink treats those as switches.
    // Preserve UTF-16 and verbatim prefixes while changing only separators.
    let native = |path: &Path| {
        std::ffi::OsString::from_wide(
            &path
                .as_os_str()
                .encode_wide()
                .map(|c| if c == b'/' as u16 { b'\\' as u16 } else { c })
                .collect::<Vec<_>>(),
        )
    };
    let output = std::process::Command::new("cmd")
        .args(["/D", "/C", "mklink", "/J"])
        .arg(native(path))
        .arg(native(target))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "mklink /J must create the Git containment fixture: {:?}; stdout: {}; stderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(same_file::is_same_file(target, path).unwrap());
}

#[test]
#[cfg_attr(
    target_os = "android",
    ignore = "Android root identity is vanish-only (A-MUTATION-CONTAINMENT): a replaced root is not detected"
)]
fn sb1_autocommit_refuses_root_replacement_before_index_lock() {
    let f = fixture(&[("pages/a.md", "- old\n")]);
    fs::write(f.work.join("pages/a.md"), "- pending\n").unwrap();
    let root = f.work.clone();
    let moved = f._dir.path().join("moved");
    super::super::git_run::lock_test_hook::install(move || {
        fs::rename(&root, &moved).unwrap();
        fs::create_dir(&root).unwrap();
        Repository::init(&root).unwrap();
    });
    let error = commit_now(&f.work, "autosave").unwrap_err();
    assert!(error.message().contains("GraphRootMoved"), "{error:?}");
    assert!(!f.work.join(".git/index.lock").exists());
    assert!(!f.work.join(".git/index").exists());
}

/// s3.7 P1/P1b: when the branch moves, the index already durably stages the
/// commit's blob (installed, and `.git` synced after the rename). Moving the
/// ref first, or leaving the index rename unsynced, lets a crash or power cut
/// bring the old index back under the new `HEAD`, and the user's next plain
/// `git commit` would record a reversion of the autocommit.
#[test]
fn autocommit_index_is_durable_before_the_branch_moves() {
    use super::super::git_run::lock_test_hook;
    let f = fixture(&[("pages/a.md", "- old\n")]);
    fs::write(f.work.join("pages/a.md"), "- new\n").unwrap();
    let gitdir = f.repo.path().to_path_buf();
    let seen = std::rc::Rc::new(std::cell::Cell::new(None));
    let record = seen.clone();
    let _ = tine_files::directory_durability::take_synced_directories();
    lock_test_hook::install_before_ref_move(move || {
        record.set(Some(lock_test_hook::durable_entry(&gitdir, "pages/a.md")));
    });
    assert!(matches!(
        commit_now(&f.work, "autosave"),
        Ok(Outcome::Committed(_))
    ));
    let (staged, synced) = seen.take().expect("the branch moved");
    let blob = git2::Oid::hash_object(git2::ObjectType::Blob, b"- new\n").unwrap();
    assert_eq!(
        staged,
        Some(blob),
        "the index is installed before the ref move"
    );
    // Unix: a real `.git` fsync. Windows: the graph folders' entry sync, with
    // identity checks and no directory flush (D-20261028-WDD, ADR 0078 §2);
    // the census row for `IndexLock::install` pins `sync_directory_witness`,
    // never the private (flushing) variant.
    #[cfg(unix)]
    assert!(synced, "`.git` is fsynced before the ref move");
    #[cfg(windows)]
    assert!(
        synced,
        "`.git`'s entry sync (no directory flush on Windows) runs before the ref move"
    );
}

#[cfg(unix)]
#[test]
fn sb1_index_lock_refuses_a_redirected_index() {
    let f = fixture(&[("pages/a.md", "- old\n")]);
    let foreign = f._dir.path().join("foreign-index");
    let original = fs::read(f.repo.path().join("index")).unwrap();
    fs::write(&foreign, &original).unwrap();
    fs::remove_file(f.repo.path().join("index")).unwrap();
    std::os::unix::fs::symlink(&foreign, f.repo.path().join("index")).unwrap();
    fs::write(f.work.join("pages/a.md"), "- pending\n").unwrap();
    assert!(commit_now(&f.work, "autosave").is_err());
    assert!(fs::symlink_metadata(f.repo.path().join("index"))
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(fs::read(foreign).unwrap(), original);
}

#[test]
#[cfg_attr(
    target_os = "android",
    ignore = "Android root identity is vanish-only (A-MUTATION-CONTAINMENT): a replaced root is not detected"
)]
fn sb1_index_cleanup_preserves_files_after_metadata_root_replacement() {
    let f = fixture(&[("pages/a.md", "- old\n")]);
    let checked = open_checked(&f.work).unwrap();
    let lock = IndexLock::acquire(&f.repo, checked.guard).unwrap();
    let gitdir = f.work.join(".git");
    drop(checked.repo);
    drop(f.repo);
    let names: Vec<_> = fs::read_dir(&gitdir)
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name())
        .filter(|name| name.to_string_lossy().starts_with("tine-index-") || name == "index.lock")
        .collect();
    assert_eq!(names.len(), 2, "the held lock and private index must exist");
    // Windows refuses to rename an ancestor of an open file. Move the held
    // lock (std opens it with delete sharing) outside first, then put it back
    // in the detached metadata. Keep IndexLock alive so its real Drop runs
    // against the replacement, with every preservation assertion intact.
    let held = f._dir.path().join("held-index.lock");
    fs::rename(gitdir.join("index.lock"), &held).unwrap();
    let moved = f._dir.path().join("old-gitdir");
    fs::rename(&gitdir, &moved).unwrap();
    fs::rename(&held, moved.join("index.lock")).unwrap();
    fs::create_dir(&gitdir).unwrap();
    for name in &names {
        fs::write(gitdir.join(name), b"replacement-owned").unwrap();
    }
    drop(lock);
    for name in &names {
        assert_eq!(fs::read(gitdir.join(name)).unwrap(), b"replacement-owned");
        assert!(
            moved.join(name).exists(),
            "detached lock/copy left for inspection"
        );
    }
}

#[cfg(any(unix, windows))]
#[test]
fn sb1_repack_refuses_redirected_pack_directory() {
    let f = fixture(&[("pages/a.md", "- old\n")]);
    let outside = f._dir.path().join("foreign-pack");
    fs::create_dir(&outside).unwrap();
    let pack = f.repo.path().join("objects/pack");
    fs::rename(&pack, f._dir.path().join("old-pack")).unwrap();
    directory_alias(&outside, &pack);
    assert!(repack(&f.repo).is_err());
    assert_eq!(fs::read_dir(outside).unwrap().count(), 0);
}

#[cfg(any(unix, windows))]
#[test]
fn sb1_libgit_refuses_redirected_object_fanout() {
    let f = fixture(&[("pages/a.md", "- old\n")]);
    let outside = f._dir.path().join("foreign-objects");
    fs::create_dir(&outside).unwrap();
    let objects = f.repo.path().join("objects");
    let slot = (0..=255u8)
        .map(|n| objects.join(format!("{n:02x}")))
        .find(|path| !path.exists())
        .unwrap();
    directory_alias(&outside, &slot);
    fs::write(f.work.join("pages/a.md"), "- pending\n").unwrap();
    assert!(commit_now(&f.work, "autosave").is_err());
    assert_eq!(fs::read_dir(outside).unwrap().count(), 0);
}

#[cfg(any(unix, windows))]
#[test]
fn sb1_git_directory_alias_is_refused_before_any_metadata_write() {
    let f = fixture(&[("pages/a.md", "- old\n")]);
    let gitdir = f.work.join(".git");
    let outside = f._dir.path().join("redirected-gitdir");
    fs::rename(&gitdir, &outside).unwrap();
    directory_alias(&outside, &gitdir);
    let index = fs::read(outside.join("index")).unwrap();
    let head = fs::read(outside.join("HEAD")).unwrap();
    fs::write(f.work.join("pages/a.md"), "- pending\n").unwrap();
    assert!(commit_now(&f.work, "autosave").is_err());
    assert_eq!(fs::read(outside.join("index")).unwrap(), index);
    assert_eq!(fs::read(outside.join("HEAD")).unwrap(), head);
    assert!(!outside.join("index.lock").exists());
}

struct Fixture {
    _dir: tempfile::TempDir,
    work: PathBuf,
    repo: Repository,
}

#[test]
fn sb1_linked_worktree_keeps_its_selected_git_metadata_scope() {
    let f = fixture(&[("pages/a.md", "- old\n")]);
    let tip = head(&f.repo).id();
    let linked = f._dir.path().join("linked");
    f.repo.worktree("linked", &linked, None).unwrap();
    assert!(linked.join(".git").is_file());
    fs::write(linked.join("pages/a.md"), "- linked edit\n").unwrap();
    assert!(matches!(
        commit_now(&linked, "autosave"),
        Ok(Outcome::Committed(_))
    ));
    assert_eq!(head(&f.repo).id(), tip);
    assert_eq!(
        at_head(&Repository::open(linked).unwrap(), "pages/a.md").as_deref(),
        Some("- linked edit\n")
    );
}

/// A repository at `work` holding `files`, all committed by the user.
fn fixture(files: &[(&str, &str)]) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let work = dir.path().join("work");
    fs::create_dir_all(&work).unwrap();
    let repo = Repository::init(&work).unwrap();
    {
        let mut config = repo.config().unwrap();
        config.set_str("user.name", "Martin").unwrap();
        config.set_str("user.email", "martin@example.org").unwrap();
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        config.set_bool("core.precomposeunicode", true).unwrap();
    }
    for (path, text) in files {
        write(&work, path, text);
    }
    let mut index = repo.index().unwrap();
    index
        .add_all(["*"], git2::IndexAddOption::DEFAULT, None)
        .unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let me = Signature::now("Martin", "martin@example.org").unwrap();
    repo.commit(Some("HEAD"), &me, &me, "initial", &tree, &[])
        .unwrap();
    drop(tree);
    Fixture {
        _dir: dir,
        work,
        repo,
    }
}

fn write(work: &Path, path: &str, text: &str) {
    let full = work.join(path);
    fs::create_dir_all(full.parent().unwrap()).unwrap();
    fs::write(full, text).unwrap();
}

fn head(repo: &Repository) -> git2::Commit<'_> {
    repo.head().unwrap().peel_to_commit().unwrap()
}

fn at_head(repo: &Repository, path: &str) -> Option<String> {
    let entry = head(repo).tree().unwrap().get_path(Path::new(path)).ok()?;
    let blob = repo.find_blob(entry.id()).ok()?;
    Some(String::from_utf8(blob.content().to_vec()).unwrap())
}

/// `git status` paths that differ, as libgit2 sees them (ignored excluded).
fn dirty(repo: &Repository) -> Vec<String> {
    let mut options = StatusOptions::new();
    options.include_untracked(true).recurse_untracked_dirs(true);
    let mut out: Vec<String> = repo
        .statuses(Some(&mut options))
        .unwrap()
        .iter()
        .map(|e| e.path().unwrap().to_string())
        .collect();
    out.sort();
    out
}

#[test]
fn an_autocommit_records_every_change_under_the_root_and_leaves_the_tree_clean() {
    let f = fixture(&[("pages/a.md", "- a\n"), ("pages/b.md", "- b\n")]);
    write(&f.work, "pages/a.md", "- a changed\n");
    fs::remove_file(f.work.join("pages/b.md")).unwrap();
    write(&f.work, "pages/c.md", "- new by another editor\n");
    write(&f.work, "assets/x.png", "png");

    let outcome = commit_now(&f.work, MESSAGE).unwrap();
    let Outcome::Committed(oid) = outcome else {
        panic!("{outcome:?}")
    };
    let commit = head(&f.repo);
    assert_eq!(commit.id(), oid);
    assert_eq!(commit.message().ok(), Some(MESSAGE));
    assert_eq!(commit.author().email().ok(), Some("martin@example.org"));
    assert_eq!(commit.parent_count(), 1);
    assert_eq!(
        at_head(&f.repo, "pages/a.md").as_deref(),
        Some("- a changed\n")
    );
    assert_eq!(at_head(&f.repo, "pages/b.md"), None);
    assert_eq!(
        at_head(&f.repo, "pages/c.md").as_deref(),
        Some("- new by another editor\n")
    );
    assert_eq!(at_head(&f.repo, "assets/x.png").as_deref(), Some("png"));
    assert_eq!(
        dirty(&f.repo),
        Vec::<String>::new(),
        "index and work tree match HEAD"
    );
    assert!(!f.repo.path().join("index.lock").exists());

    assert_eq!(commit_now(&f.work, MESSAGE).unwrap(), Outcome::Clean);
    assert_eq!(head(&f.repo).id(), oid, "nothing to commit makes no commit");
}

#[test]
fn syncthing_temps_are_never_committed_but_conflict_copies_are() {
    let f = fixture(&[("pages/a.md", "- a\n")]);
    write(&f.work, "pages/.syncthing.a.md.tmp", "half a page");
    write(&f.work, ".syncthing.asset.tmp", "half an asset");
    write(
        &f.work,
        "pages/a.sync-conflict-20261026-device.md",
        "- other edits\n",
    );
    // Even a temp staged by another git program must not enter the commit.
    let mut index = f.repo.index().unwrap();
    index.add_path(Path::new(".syncthing.asset.tmp")).unwrap();
    index.write().unwrap();
    commit_now(&f.work, MESSAGE).unwrap();
    assert_eq!(at_head(&f.repo, "pages/.syncthing.a.md.tmp"), None);
    assert_eq!(at_head(&f.repo, ".syncthing.asset.tmp"), None);
    assert_eq!(
        at_head(&f.repo, "pages/a.sync-conflict-20261026-device.md").as_deref(),
        Some("- other edits\n")
    );
}

#[test]
fn syncthing_filter_is_relative_to_the_graph_and_retires_old_tracked_temps() {
    let f = fixture(&[
        (".syncthing.graph/pages/a.md", "- original\n"),
        (".syncthing.graph/pages/.syncthing.old.tmp", "old partial"),
        (".syncthing.outside.tmp", "outside graph"),
    ]);
    let root = f.work.join(".syncthing.graph");
    write(&root, "pages/a.md", "- edited\n");
    commit_now(&root, MESSAGE).unwrap();
    assert_eq!(
        at_head(&f.repo, ".syncthing.graph/pages/a.md").as_deref(),
        Some("- edited\n")
    );
    assert_eq!(
        at_head(&f.repo, ".syncthing.graph/pages/.syncthing.old.tmp"),
        None
    );
    assert_eq!(
        fs::read_to_string(root.join("pages/.syncthing.old.tmp")).unwrap(),
        "old partial"
    );
    assert_eq!(
        at_head(&f.repo, ".syncthing.outside.tmp").as_deref(),
        Some("outside graph")
    );
}

const BOTH: [&str; 2] = [".syncthing.*", "logseq/.tine-*"];

#[test]
fn ignore_lines_are_appended_once_and_removal_survives_reopen() {
    for original in [
        None,
        Some("# keep\r\nassets/private"),
        Some("# keep\n"),
        Some(""),
    ] {
        let f = fixture(&[("pages/a.md", "- a\n")]);
        if let Some(text) = original {
            write(&f.work, ".gitignore", text);
        }
        let app_data = f._dir.path().join("device");
        let store = tine_store::Store::open(&f.work, Default::default())
            .unwrap()
            .0;
        write(&f.work, "pages/.syncthing.a.md.tmp", "partial");
        write(&f.work, "logseq/.tine-trash/pages/x__a.md", "- trashed\n");
        write(
            &f.work,
            "pages/a.sync-conflict-20261026-device.md",
            "- conflict\n",
        );
        // Both lines in one write, one notice (D-20261029-GT).
        assert_eq!(
            prepare_git_ignore(&store, &f.work, Some(&app_data)).unwrap(),
            BOTH
        );
        let newline = if original.is_some_and(|s| s.contains("\r\n")) {
            "\r\n"
        } else {
            "\n"
        };
        let mut expected = original.unwrap_or_default().to_owned();
        if !expected.is_empty() && !expected.ends_with('\n') {
            expected.push_str(newline);
        }
        for line in BOTH {
            expected.push_str(line);
            expected.push_str(newline);
        }
        assert_eq!(
            fs::read_to_string(f.work.join(".gitignore")).unwrap(),
            expected
        );
        assert!(f
            .repo
            .status_should_ignore(Path::new("logseq/.tine-trash/pages/x__a.md"))
            .unwrap());
        commit_now(&f.work, MESSAGE).unwrap();
        assert_eq!(at_head(&f.repo, ".gitignore"), Some(expected.clone()));
        assert_eq!(at_head(&f.repo, "pages/.syncthing.a.md.tmp"), None);
        assert_eq!(at_head(&f.repo, "logseq/.tine-trash/pages/x__a.md"), None);
        assert_eq!(
            at_head(&f.repo, "pages/a.sync-conflict-20261026-device.md").as_deref(),
            Some("- conflict\n")
        );
        assert!(prepare_git_ignore(&store, &f.work, Some(&app_data))
            .unwrap()
            .is_empty());
        assert_eq!(
            fs::read_to_string(f.work.join(".gitignore")).unwrap(),
            expected
        );
        assert_eq!(commit_now(&f.work, MESSAGE).unwrap(), Outcome::Clean);

        write(&f.work, ".gitignore", "# user removed the rules\n");
        drop(store);
        let reopened = tine_store::Store::open(&f.work, Default::default())
            .unwrap()
            .0;
        assert!(prepare_git_ignore(&reopened, &f.work, Some(&app_data))
            .unwrap()
            .is_empty());
        assert_eq!(
            fs::read_to_string(f.work.join(".gitignore")).unwrap(),
            "# user removed the rules\n"
        );
        // Without the rule Tine's own files still stay out of its commits.
        write(&f.work, "pages/a.md", "- a2\n");
        commit_now(&f.work, MESSAGE).unwrap();
        assert_eq!(at_head(&f.repo, "logseq/.tine-trash/pages/x__a.md"), None);
        assert!(f.work.join("logseq/.tine-trash/pages/x__a.md").is_file());
    }
}

/// A device that already added (or was asked about) `.syncthing.*` gets only
/// the new line, once, whether the old line is still there or was removed.
#[test]
fn a_device_that_had_the_syncthing_line_gets_only_the_tine_line_once() {
    for kept in [true, false] {
        let f = fixture(&[("pages/a.md", "- a\n")]);
        let app_data = f._dir.path().join("device");
        let gitignore = if kept {
            "# mine\n.syncthing.*\n"
        } else {
            "# mine\n"
        };
        write(&f.work, ".gitignore", gitignore);
        crate::settings::set_notice_at(&app_data, &f.work, "git-syncthing-ignore-checked", true)
            .unwrap();
        let store = tine_store::Store::open(&f.work, Default::default())
            .unwrap()
            .0;
        assert_eq!(
            prepare_git_ignore(&store, &f.work, Some(&app_data)).unwrap(),
            ["logseq/.tine-*"]
        );
        assert_eq!(
            fs::read_to_string(f.work.join(".gitignore")).unwrap(),
            format!("{gitignore}logseq/.tine-*\n")
        );
        assert!(prepare_git_ignore(&store, &f.work, Some(&app_data))
            .unwrap()
            .is_empty());
    }
}

#[test]
fn ignore_lines_use_git_rules_and_only_write_the_nested_graph() {
    // (the parent's rule, the lines the nested graph's own .gitignore gets)
    for (rule, added) in [
        (Some(".syncthing.*\n"), vec!["logseq/.tine-*"]),
        (Some(".*\n"), vec![]),
        (Some("**/logseq/.tine-*\n"), vec![".syncthing.*"]),
        // Narrower or negated rules leave the real trash visible: not present.
        (
            Some(".*\n!**/logseq/.tine-trash/\n!**/logseq/.tine-trash/**\n"),
            vec!["logseq/.tine-*"],
        ),
        (Some("**/logseq/.tine-trash/\n"), BOTH.to_vec()),
        (None, BOTH.to_vec()),
    ] {
        let f = fixture(&[("Notes [work]/pages/a.md", "- a\n")]);
        let root = f.work.join("Notes [work]");
        let original = rule.unwrap_or("# parent stays untouched\n");
        write(&f.work, ".gitignore", original);
        let store = tine_store::Store::open(&root, Default::default())
            .unwrap()
            .0;
        let app_data = f._dir.path().join("device");
        assert_eq!(
            prepare_git_ignore(&store, &root, Some(&app_data)).unwrap(),
            added
        );
        assert_eq!(
            fs::read_to_string(f.work.join(".gitignore")).unwrap(),
            original
        );
        if added.is_empty() {
            assert!(
                !root.join(".gitignore").exists(),
                "the parent pattern already covers both"
            );
        } else {
            let lines: String = added.iter().map(|l| format!("{l}\n")).collect();
            assert_eq!(fs::read_to_string(root.join(".gitignore")).unwrap(), lines);
        }
        // The graph-relative line matches the nested graph's own folder,
        // and nothing outside it.
        let repo = &f.repo;
        assert!(!listed(repo, "Notes [work]/logseq/.tine-trash/pages/x.md"));
        if rule.is_none() {
            assert!(!repo
                .status_should_ignore(Path::new("logseq/.tine-trash/pages/x.md"))
                .unwrap());
        }
        write(&f.work, ".gitignore", "# removed broader user rule\n");
        assert!(prepare_git_ignore(&store, &root, Some(&app_data))
            .unwrap()
            .is_empty());
    }
}

/// R3: a user negation that re-includes the trash under a covering rule
/// does not count as the line being present; the appended line comes last,
/// so terminal git then ignores the trash too.
#[test]
fn a_negated_trash_rule_still_gets_the_tine_line() {
    let f = fixture(&[("pages/a.md", "- a\n")]);
    let original = ".syncthing.*\nlogseq/.tine-*\n!logseq/.tine-trash/\n!logseq/.tine-trash/**\n";
    write(&f.work, ".gitignore", original);
    let trash = "logseq/.tine-trash/pages/x__a.md";
    assert!(
        listed(&f.repo, trash),
        "the negation keeps the trash visible"
    );
    let store = tine_store::Store::open(&f.work, Default::default())
        .unwrap()
        .0;
    let app_data = f._dir.path().join("device");
    assert_eq!(
        prepare_git_ignore(&store, &f.work, Some(&app_data)).unwrap(),
        vec!["logseq/.tine-*"]
    );
    assert_eq!(
        fs::read_to_string(f.work.join(".gitignore")).unwrap(),
        format!("{original}logseq/.tine-*\n")
    );
    assert!(
        !listed(&f.repo, trash),
        "the appended line comes last and wins"
    );
}

/// Whether git lists `path` (created for the question) as untracked:
/// libgit2's status walk, like git's, never enters an ignored folder (its
/// single-path ignore query lets a negation for the path itself win).
fn listed(repo: &git2::Repository, path: &str) -> bool {
    let full = repo.workdir().unwrap().join(path);
    fs::create_dir_all(full.parent().unwrap()).unwrap();
    fs::write(&full, "x").unwrap();
    let mut options = git2::StatusOptions::new();
    options.include_untracked(true).recurse_untracked_dirs(true);
    let listed = repo
        .statuses(Some(&mut options))
        .unwrap()
        .iter()
        .any(|e| e.path().ok() == Some(path));
    fs::remove_file(&full).unwrap();
    listed
}

#[test]
fn ignore_failure_never_allows_a_temp_or_own_commit_or_retries_the_write() {
    let f = fixture(&[("pages/a.md", "- a\n")]);
    let store = tine_store::Store::open(&f.work, Default::default())
        .unwrap()
        .0;
    let app_data = f._dir.path().join("device");
    fs::create_dir(f.work.join(".gitignore")).unwrap();
    let (lines, _) = prepare_git_ignore(&store, &f.work, Some(&app_data)).unwrap_err();
    assert_eq!(lines, BOTH);
    write(&f.work, "pages/.syncthing.a.md.tmp", "partial");
    write(&f.work, "logseq/.tine-trash/pages/x__a.md", "- trashed\n");
    write(
        &f.work,
        "pages/a.sync-conflict-20261026-device.md",
        "- conflict\n",
    );
    commit_now(&f.work, MESSAGE).unwrap();
    assert_eq!(at_head(&f.repo, "pages/.syncthing.a.md.tmp"), None);
    assert_eq!(at_head(&f.repo, "logseq/.tine-trash/pages/x__a.md"), None);
    assert_eq!(
        at_head(&f.repo, "pages/a.sync-conflict-20261026-device.md").as_deref(),
        Some("- conflict\n")
    );
    fs::remove_dir(f.work.join(".gitignore")).unwrap();
    assert!(prepare_git_ignore(&store, &f.work, Some(&app_data))
        .unwrap()
        .is_empty());
    assert!(!f.work.join(".gitignore").exists());
}

#[test]
fn ignore_setup_does_not_write_without_durable_attempt_memory() {
    let f = fixture(&[("pages/a.md", "- a\n")]);
    let store = tine_store::Store::open(&f.work, Default::default())
        .unwrap()
        .0;
    let app_data = f._dir.path().join("not-a-directory");
    fs::write(&app_data, "occupied").unwrap();
    assert!(prepare_git_ignore(&store, &f.work, Some(&app_data)).is_err());
    assert!(!f.work.join(".gitignore").exists());
    let (lines, _) = prepare_git_ignore(&store, &f.work, None).unwrap_err();
    assert_eq!(lines, BOTH, "without app data every line is named");
    assert!(!f.work.join(".gitignore").exists());
}

/// D-20261029-GT: `logseq/.tine-*` files an older Tine committed leave the
/// history in a Tine commit of their own, just before the next real change;
/// they stay on disk, and an untrack alone makes no commit.
#[test]
fn committed_own_files_are_untracked_in_their_own_commit_with_the_next_change() {
    for prefix in ["", "Notes [work]/"] {
        let files = [
            (format!("{prefix}pages/a.md"), "- a\n"),
            (format!("{prefix}logseq/config.edn"), "{}\n"),
            (format!("{prefix}logseq/.tine-trash/pages/x__b.md"), "- b\n"),
            (format!("{prefix}logseq/.tine-other"), "own\n"),
            // Outside the nested graph: not its own folder.
            (
                "logseq/.tine-outside-the-graph".to_owned(),
                "not this graph's\n",
            ),
        ];
        let files: Vec<(&str, &str)> = files
            .iter()
            .filter(|(path, _)| !prefix.is_empty() || !path.contains("outside"))
            .map(|(path, text)| (path.as_str(), *text))
            .collect();
        let f = fixture(&files);
        let root = f.work.join(prefix.trim_end_matches('/'));
        let initial = head(&f.repo).id();
        assert_eq!(commit_now(&root, MESSAGE).unwrap(), Outcome::Clean);
        assert_eq!(
            head(&f.repo).id(),
            initial,
            "an untrack alone makes no commit"
        );

        write(&root, "pages/a.md", "- a2\n");
        let Ok(Outcome::Committed(oid)) = commit_now(&root, MESSAGE) else {
            panic!("the edit is committed");
        };
        let edit = f.repo.find_commit(oid).unwrap();
        assert_eq!(edit.message().ok(), Some(MESSAGE));
        let untrack = edit.parent(0).unwrap();
        assert_eq!(untrack.message().ok(), Some(UNTRACK_MESSAGE));
        assert_eq!(untrack.parent_id(0).unwrap(), initial);
        let at = |commit: &git2::Commit<'_>, path: &str| {
            commit.tree().unwrap().get_path(Path::new(path)).is_ok()
        };
        for own in ["logseq/.tine-trash/pages/x__b.md", "logseq/.tine-other"] {
            let path = format!("{prefix}{own}");
            assert!(!at(&untrack, &path) && !at(&edit, &path), "{path}");
            assert!(f.work.join(&path).is_file(), "{path} stays on disk");
        }
        // Only the own files changed in the untrack commit.
        assert!(!at(&untrack, &format!("{prefix}logseq/.tine-trash")));
        assert!(at(&untrack, &format!("{prefix}logseq/config.edn")));
        assert_eq!(
            at_head(&f.repo, &format!("{prefix}pages/a.md")).as_deref(),
            Some("- a2\n")
        );
        let initial_tree = f.repo.find_commit(initial).unwrap().tree().unwrap();
        let diff = f
            .repo
            .diff_tree_to_tree(Some(&initial_tree), Some(&untrack.tree().unwrap()), None)
            .unwrap();
        let mut changed: Vec<String> = diff
            .deltas()
            .map(|d| {
                d.old_file()
                    .path()
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect();
        changed.sort();
        assert_eq!(
            changed,
            [
                format!("{prefix}logseq/.tine-other"),
                format!("{prefix}logseq/.tine-trash/pages/x__b.md"),
            ]
        );
        if !prefix.is_empty() {
            assert!(
                at(&edit, "logseq/.tine-outside-the-graph"),
                "only the graph's own folder is Tine's"
            );
        }
        assert_eq!(commit_now(&root, MESSAGE).unwrap(), Outcome::Clean);
    }
}

#[test]
fn root_gitignore_keeps_the_non_page_revision_and_target_guards() {
    use tine_names::FileId;
    use tine_store::{Content, TxOutcome, Why};
    let f = fixture(&[("pages/a.md", "- a\n")]);
    let store = tine_store::Store::open(&f.work, Default::default())
        .unwrap()
        .0;
    let id = FileId::from(".gitignore".to_owned());
    assert!(store.as_page(&id).is_none());
    let mut tx = store.transaction(None);
    tx.create(&id, Content::Bytes(b"# original\n".to_vec()));
    assert!(matches!(tx.commit(), TxOutcome::Committed { .. }));
    let (_, base) = store.read(&id, None).unwrap();
    write(&f.work, ".gitignore", "# outside edit\n");
    let mut tx = store.transaction(None);
    tx.replace(&id, base, b"# stale append\n.syncthing.*\n".to_vec());
    assert!(matches!(
        tx.commit(),
        TxOutcome::NotCommitted {
            why: Why::Conflict { .. },
            ..
        }
    ));
    assert_eq!(
        fs::read_to_string(f.work.join(".gitignore")).unwrap(),
        "# outside edit\n"
    );
    let mut tx = store.transaction(None);
    tx.create(&id, Content::Bytes(b"# overwrite\n".to_vec()));
    assert!(matches!(tx.commit(), TxOutcome::NotCommitted { .. }));
    for name in [
        ".git/config",
        ".other-root-file",
        "../.gitignore",
        "sub/.gitignore",
    ] {
        assert!(store.read(&FileId::from(name.to_owned()), None).is_err());
    }
}

#[cfg(unix)]
#[test]
fn ignore_setup_refuses_a_root_symlink_to_an_outside_file() {
    let f = fixture(&[("pages/a.md", "- a\n")]);
    let outside = f._dir.path().join("outside-ignore");
    fs::write(&outside, "# outside\n").unwrap();
    std::os::unix::fs::symlink(&outside, f.work.join(".gitignore")).unwrap();
    let store = tine_store::Store::open(&f.work, Default::default())
        .unwrap()
        .0;
    assert!(prepare_git_ignore(&store, &f.work, Some(&f._dir.path().join("device"))).is_err());
    assert_eq!(fs::read_to_string(outside).unwrap(), "# outside\n");
}

#[test]
fn ignored_files_temps_and_nested_repositories_are_left_out() {
    let f = fixture(&[(".gitignore", "logseq/bak/\n"), ("pages/a.md", "- a\n")]);
    write(&f.work, "logseq/bak/pages/a.md", "backup");
    write(&f.work, "pages/.a.md.4242.17.tmp", "half a save");
    write(&f.work, "pages/.a.md.4242.18.new.tmp", "half a save");
    write(
        &f.work,
        "pages/.tine-tx-1759000000000-1.tmp",
        "a staged transaction",
    );
    let nested = f.work.join("vendor/other");
    fs::create_dir_all(&nested).unwrap();
    Repository::init(&nested).unwrap();
    write(&nested, "x.md", "x");
    write(&f.work, "pages/a.md", "- a2\n");

    commit_now(&f.work, MESSAGE).unwrap();
    let tree = head(&f.repo).tree().unwrap();
    assert!(tree.get_path(Path::new("logseq/bak")).is_err());
    assert!(tree.get_path(Path::new("pages/.a.md.4242.17.tmp")).is_err());
    assert!(tree
        .get_path(Path::new("pages/.a.md.4242.18.new.tmp"))
        .is_err());
    assert!(tree
        .get_path(Path::new("pages/.tine-tx-1759000000000-1.tmp"))
        .is_err());
    assert!(
        tree.get_path(Path::new("vendor")).is_err(),
        "no gitlink for a nested repository"
    );
    assert_eq!(at_head(&f.repo, "pages/a.md").as_deref(), Some("- a2\n"));
}

#[test]
fn a_graph_inside_a_bigger_repository_commits_only_itself_even_with_glob_characters() {
    let f = fixture(&[
        ("Notes [work]/pages/a.md", "- a\n"),
        ("Notes w/pages/a.md", "- sibling\n"),
        ("src/main.rs", "fn main() {}\n"),
    ]);
    let root = f.work.join("Notes [work]");
    write(&f.work, "Notes [work]/pages/a.md", "- a2\n");
    write(&f.work, "Notes w/pages/a.md", "- sibling changed\n");
    write(&f.work, "src/main.rs", "fn main() { staged }\n");
    // The user staged a change outside the graph.
    let mut index = f.repo.index().unwrap();
    index.add_path(Path::new("src/main.rs")).unwrap();
    index.write().unwrap();
    let staged = index.get_path(Path::new("src/main.rs"), 0).unwrap().id;

    commit_now(&root, MESSAGE).unwrap();
    assert_eq!(
        at_head(&f.repo, "Notes [work]/pages/a.md").as_deref(),
        Some("- a2\n")
    );
    assert_eq!(
        at_head(&f.repo, "Notes w/pages/a.md").as_deref(),
        Some("- sibling\n")
    );
    assert_eq!(
        at_head(&f.repo, "src/main.rs").as_deref(),
        Some("fn main() {}\n")
    );
    let index = f.repo.index().unwrap();
    assert_eq!(
        index.get_path(Path::new("src/main.rs"), 0).unwrap().id,
        staged,
        "the user's staged change outside the graph stays staged"
    );
    assert_eq!(
        dirty(&f.repo),
        vec!["Notes w/pages/a.md".to_string(), "src/main.rs".to_string()]
    );
}

#[test]
fn a_held_index_lock_refuses_and_changes_nothing() {
    let f = fixture(&[("pages/a.md", "- a\n")]);
    write(&f.work, "pages/a.md", "- a2\n");
    let lock = f.repo.path().join("index.lock");
    fs::write(&lock, "someone else's").unwrap();
    let before = head(&f.repo).id();
    assert_eq!(commit_now(&f.work, MESSAGE), Err(Unusable::Busy));
    assert_eq!(head(&f.repo).id(), before);
    assert_eq!(
        fs::read_to_string(&lock).unwrap(),
        "someone else's",
        "never touched"
    );
}

#[test]
fn a_content_filter_refuses() {
    let f = fixture(&[
        (".gitattributes", "*.md filter=crypt\n"),
        ("pages/a.md", "- a\n"),
    ]);
    write(&f.work, "pages/a.md", "- secret\n");
    let refused = commit_now(&f.work, MESSAGE).unwrap_err();
    assert_eq!(refused.code(), "conversion", "{refused:?}");
    assert_eq!(at_head(&f.repo, "pages/a.md").as_deref(), Some("- a\n"));
}

#[test]
fn eol_normalisation_does_not_refuse_a_commit() {
    let f = fixture(&[(".gitattributes", "* text=auto\n"), ("pages/a.md", "- a\n")]);
    f.repo
        .config()
        .unwrap()
        .set_str("core.autocrlf", "input")
        .unwrap();
    write(&f.work, "pages/a.md", "- a2\n");
    assert!(matches!(
        commit_now(&f.work, MESSAGE),
        Ok(Outcome::Committed(_))
    ));
    assert_eq!(at_head(&f.repo, "pages/a.md").as_deref(), Some("- a2\n"));
}

/// Review R7: libgit2 reports a skip-worktree file missing from the work
/// tree as deleted; committing that would delete it on every device.
#[test]
fn skip_worktree_entries_refuse_instead_of_committing_deletions() {
    let f = fixture(&[("pages/a.md", "- a\n"), ("pages/b.md", "- b\n")]);
    let mut index = f.repo.index().unwrap();
    let mut entry = index.get_path(Path::new("pages/b.md"), 0).unwrap();
    entry.flags |= 0x4000; // extended
    entry.flags_extended |= 1 << 14; // skip-worktree
    index.add(&entry).unwrap();
    index.write().unwrap();
    fs::remove_file(f.work.join("pages/b.md")).unwrap();
    write(&f.work, "pages/a.md", "- a2\n");
    assert_eq!(commit_now(&f.work, MESSAGE), Err(Unusable::Sparse));
    assert_eq!(at_head(&f.repo, "pages/b.md").as_deref(), Some("- b\n"));

    f.repo
        .config()
        .unwrap()
        .set_bool("core.sparseCheckout", true)
        .unwrap();
    assert_eq!(commit_now(&f.work, MESSAGE), Err(Unusable::Sparse));
}

/// G5: every change git sees. A file the user untracked but did not ignore
/// is still there for git, so it stays committed (review F2: skipping it
/// only deleted it once, and made a lost index a mass deletion).
#[test]
fn a_file_untracked_but_not_ignored_stays_committed() {
    let f = fixture(&[("pages/a.md", "- a\n"), ("pages/private.md", "- p\n")]);
    let mut index = f.repo.index().unwrap();
    index.remove_path(Path::new("pages/private.md")).unwrap();
    index.write().unwrap();
    write(&f.work, "pages/a.md", "- a2\n");
    commit_now(&f.work, MESSAGE).unwrap();
    assert_eq!(
        at_head(&f.repo, "pages/private.md").as_deref(),
        Some("- p\n")
    );
    assert!(dirty(&f.repo).is_empty(), "{:?}", dirty(&f.repo));
}

/// Review B1: committing from a missing index would delete every file.
#[test]
fn a_missing_index_refuses_instead_of_committing_deletions() {
    let f = fixture(&[("pages/a.md", "- a\n"), ("pages/b.md", "- b\n")]);
    write(&f.work, "pages/a.md", "- a2\n");
    fs::remove_file(f.repo.path().join("index")).unwrap();
    let before = head(&f.repo).id();
    let refused = commit_now(&f.work, MESSAGE).unwrap_err();
    assert_eq!(refused.code(), "repository", "{refused:?}");
    assert!(
        refused.message().contains("git reset"),
        "{}",
        refused.message()
    );
    assert_eq!(head(&f.repo).id(), before);
    assert!(!f.repo.path().join("index").exists(), "nothing installed");
    assert!(!f.repo.path().join("index.lock").exists(), "lock released");
}

/// Review B1(b): another holder's live copy is never removed: copies are
/// cleaned only by a holder of `index.lock`.
#[test]
fn a_live_index_copy_survives_while_another_holds_the_lock() {
    let f = fixture(&[("pages/a.md", "- a\n")]);
    let held = IndexLock::acquire(&f.repo, open_checked(&f.work).unwrap().guard).unwrap();
    let copies = |dir: &Path| {
        fs::read_dir(dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("tine-index-"))
            .count()
    };
    assert_eq!(copies(f.repo.path()), 1);
    write(&f.work, "pages/a.md", "- a2\n");
    assert_eq!(commit_now(&f.work, MESSAGE), Err(Unusable::Busy));
    assert_eq!(copies(f.repo.path()), 1, "the holder's copy is untouched");
    drop(held);
    assert_eq!(copies(f.repo.path()), 0);
}

/// Review B2: `.gitattributes` applies by pattern, so every staged file is
/// checked, not only sample paths.
#[test]
fn an_lfs_tracked_asset_refuses_the_commit() {
    let f = fixture(&[
        (
            ".gitattributes",
            "*.pdf filter=lfs diff=lfs merge=lfs -text\n",
        ),
        ("pages/a.md", "- a\n"),
    ]);
    assert!(git_status(&f.work, GitSettings::default())
        .unusable
        .is_none());
    write(&f.work, "pages/a.md", "- a2\n");
    write(&f.work, "assets/paper.pdf", "%PDF raw");
    let refused = commit_now(&f.work, MESSAGE).unwrap_err();
    assert_eq!(refused.code(), "conversion", "{refused:?}");
    assert!(
        refused.message().contains("assets/paper.pdf"),
        "{}",
        refused.message()
    );
    assert_eq!(at_head(&f.repo, "assets/paper.pdf"), None);
    assert_eq!(at_head(&f.repo, "pages/a.md").as_deref(), Some("- a\n"));
}

#[test]
fn a_conflicted_index_is_named_not_busy() {
    let f = fixture(&[("pages/a.md", "- a\n")]);
    let mut index = f.repo.index().unwrap();
    let mut entry = index.get_path(Path::new("pages/a.md"), 0).unwrap();
    index.remove_path(Path::new("pages/a.md")).unwrap();
    for stage in [1u16, 2, 3] {
        entry.flags = (entry.flags & !0x3000) | (stage << 12);
        index.add(&entry).unwrap();
    }
    index.write().unwrap();
    assert_eq!(commit_now(&f.work, MESSAGE), Err(Unusable::Conflicted));
}

#[test]
fn not_a_repository_and_a_detached_head_are_named() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        commit_now(dir.path(), MESSAGE),
        Err(Unusable::NotARepository)
    );
    let f = fixture(&[("pages/a.md", "- a\n")]);
    let id = head(&f.repo).id();
    f.repo.set_head_detached(id).unwrap();
    assert_eq!(
        commit_now(&f.work, MESSAGE).unwrap_err().code(),
        "repository"
    );
}

#[test]
fn a_first_commit_on_an_unborn_branch_works() {
    let dir = tempfile::tempdir().unwrap();
    let repo = Repository::init(dir.path()).unwrap();
    {
        let mut config = repo.config().unwrap();
        config.set_str("user.name", "Martin").unwrap();
        config.set_str("user.email", "martin@example.org").unwrap();
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        config.set_bool("core.precomposeunicode", true).unwrap();
    }
    write(dir.path(), "pages/a.md", "- a\n");
    assert!(matches!(
        commit_now(dir.path(), MESSAGE),
        Ok(Outcome::Committed(_))
    ));
    assert_eq!(head(&repo).parent_count(), 0);
    assert_eq!(at_head(&repo, "pages/a.md").as_deref(), Some("- a\n"));
}

/// Review R4: only loose objects the new pack holds are deleted.
#[test]
fn repack_deletes_only_packed_loose_objects() {
    let f = fixture(&[("pages/a.md", "- a\n")]);
    for n in 0..5 {
        write(&f.work, "pages/a.md", &format!("- a{n}\n"));
        commit_now(&f.work, MESSAGE).unwrap();
    }
    // Referenced by nothing but the user's index: must survive.
    let staged_only = f.repo.blob(b"staged only").unwrap();
    let objects = f.repo.path().join("objects");
    let before = loose_object_count(&objects);
    let removed = repack(&f.repo).unwrap();
    assert_eq!(
        removed,
        Some(before),
        "every loose object is packed, then deleted"
    );
    // Every object, reachable or not, is still readable.
    let reopened = Repository::open(&f.work).unwrap();
    assert_eq!(at_head(&reopened, "pages/a.md").as_deref(), Some("- a4\n"));
    assert_eq!(
        reopened.find_blob(staged_only).unwrap().content(),
        b"staged only",
        "an unreachable object is packed, never dropped"
    );
    let mut walk = reopened.revwalk().unwrap();
    walk.push_head().unwrap();
    assert_eq!(walk.count(), 6);
    // A second repack with nothing new loose deletes nothing more.
    assert_eq!(repack(&reopened).unwrap(), Some(0));
}

/// Review N1: a repack packs only what was added since the last one; the
/// packed history is never rewritten.
#[test]
fn a_repack_packs_only_new_objects() {
    let f = fixture(&[("pages/a.md", "- a\n"), ("pages/b.md", "- b\n")]);
    let pack_dir = f.repo.path().join("objects/pack");
    let packs = || -> Vec<(PathBuf, u64)> {
        let mut out: Vec<_> = fs::read_dir(&pack_dir)
            .unwrap()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "pack"))
            .map(|e| (e.path(), e.metadata().unwrap().len()))
            .collect();
        out.sort();
        out
    };
    for n in 0..20 {
        write(
            &f.work,
            "pages/a.md",
            &format!("- a{n}\n{}\n", "x".repeat(400)),
        );
        commit_now(&f.work, MESSAGE).unwrap();
    }
    repack(&f.repo).unwrap();
    let first = packs();
    assert_eq!(first.len(), 1);
    write(&f.work, "pages/b.md", "- b changed\n");
    commit_now(&f.work, MESSAGE).unwrap();
    let loose = loose_object_count(&f.repo.path().join("objects"));
    assert_eq!(repack(&f.repo).unwrap(), Some(loose));
    let second = packs();
    assert_eq!(second.len(), 2);
    assert!(second.contains(&first[0]), "the first pack is untouched");
    let added = second.iter().find(|p| !first.contains(p)).unwrap();
    assert!(added.1 < first[0].1, "{} vs {}", added.1, first[0].1);
}

#[test]
fn repack_waits_for_a_running_git_gc() {
    let f = fixture(&[("pages/a.md", "- a\n")]);
    fs::write(f.repo.path().join("gc.pid"), "1 host").unwrap();
    assert_eq!(repack(&f.repo).unwrap(), None);
    assert!(loose_object_count(&f.repo.path().join("objects")) > 0);
}

#[test]
fn failed_repack_preserves_loose_objects_and_commits_continue() {
    let f = fixture(&[("pages/a.md", "- a\n")]);
    let objects = f.repo.path().join("objects");
    let before = loose_objects(&objects);
    // An interrupted/external writer left an unreadable loose object. Fail
    // packing through real libgit2 I/O, without depending on OS permissions.
    let broken = objects.join("ab").join("c".repeat(38));
    fs::create_dir_all(broken.parent().unwrap()).unwrap();
    fs::write(&broken, b"not a compressed git object").unwrap();
    let (worker, _) = registry::get_or_insert(&f.work);
    maybe_repack(&worker, &f.work, true);
    for oid in &before {
        let hex = oid.to_string();
        assert!(objects.join(&hex[..2]).join(&hex[2..]).is_file());
    }
    let last = git_status(&f.work, GitSettings::default()).last;
    assert!(
        last.refused.is_none(),
        "cleanup must not claim commits failed"
    );
    assert_eq!(serde_json::to_value(last).unwrap()["repack_deferred"], true);
    write(&f.work, "pages/a.md", "- saved while cleanup waits\n");
    assert!(matches!(
        commit_now(&f.work, MESSAGE),
        Ok(Outcome::Committed(_))
    ));
    assert_eq!(
        at_head(&f.repo, "pages/a.md").as_deref(),
        Some("- saved while cleanup waits\n")
    );
    fs::remove_file(broken).unwrap();
    // Even the loose-object-triggered failure (no 50-commit counter) must
    // remain pending. A successful commit must not cause immediate retry.
    assert_eq!(worker.state.lock().unwrap().commits_since_repack, 0);
    maybe_repack(&worker, &f.work, true);
    assert!(!loose_objects(&objects).is_empty(), "retry is delayed");
    {
        let mut state = worker.state.lock().unwrap();
        assert!(state.last.repack_deferred);
        state.repack_not_before = Some(Instant::now());
    }
    // Waiting for another git process is a deferral, not recovery.
    let gc_pid = f.repo.path().join("gc.pid");
    fs::write(&gc_pid, "1 host").unwrap();
    maybe_repack(&worker, &f.work, true);
    assert!(worker.state.lock().unwrap().last.repack_deferred);
    assert!(!loose_objects(&objects).is_empty());
    fs::remove_file(gc_pid).unwrap();
    worker.state.lock().unwrap().repack_not_before = Some(Instant::now());
    maybe_repack(&worker, &f.work, true);
    assert!(
        !git_status(&f.work, GitSettings::default())
            .last
            .repack_deferred
    );
    assert!(
        loose_objects(&objects).is_empty(),
        "a later cycle retries cleanup"
    );
    let reopened = Repository::open(&f.work).unwrap();
    assert_eq!(
        at_head(&reopened, "pages/a.md").as_deref(),
        Some("- saved while cleanup waits\n")
    );
    registry::unregister(&worker);
}

#[test]
fn around_brackets_an_operation_with_two_commits_when_the_graph_autocommits() {
    let f = fixture(&[("pages/a.md", "- a\n")]);
    let (worker, _) = registry::get_or_insert(&f.work);
    worker.state.lock().unwrap().settings = GitSettings {
        policy: Policy::Commit,
        interval: minutes(10),
    };
    write(&f.work, "pages/a.md", "- pending\n");
    let before = head(&f.repo).id();
    let result: Result<(), String> = around(
        &f.work,
        || "Rename page \"a\" to \"b\"".into(),
        || {
            fs::rename(f.work.join("pages/a.md"), f.work.join("pages/b.md")).unwrap();
            Ok(())
        },
    );
    result.unwrap();
    let op = head(&f.repo);
    assert_eq!(op.message().ok(), Some("Rename page \"a\" to \"b\""));
    let snapshot = op.parent(0).unwrap();
    assert_eq!(snapshot.message().ok(), Some(MESSAGE));
    assert_eq!(snapshot.parent_id(0).unwrap(), before);
    assert_eq!(
        at_head(&f.repo, "pages/b.md").as_deref(),
        Some("- pending\n")
    );

    // A failed operation leaves only the first commit.
    write(&f.work, "pages/b.md", "- more\n");
    let failed: Result<(), String> = around(
        &f.work,
        || "Delete page \"b\"".into(),
        || Err("refused".into()),
    );
    assert!(failed.is_err());
    assert_eq!(head(&f.repo).message().ok(), Some(MESSAGE));
    registry::unregister(&worker);

    // Off: no commits at all.
    write(&f.work, "pages/b.md", "- off\n");
    let tip = head(&f.repo).id();
    let _: Result<(), String> = around(&f.work, || "x".into(), || Ok(()));
    assert_eq!(head(&f.repo).id(), tip);
}

/// A stale page deletion deleted nothing: like a failed operation it leaves
/// only the first commit, so an edit landing meanwhile is not committed
/// under the deletion's message.
#[test]
fn a_stale_page_deletion_leaves_only_the_first_commit() {
    use tine_store::PageOperation;
    let f = fixture(&[("pages/a.md", "- a\n")]);
    let (worker, _) = registry::get_or_insert(&f.work);
    worker.state.lock().unwrap().settings = GitSettings {
        policy: Policy::Commit,
        interval: minutes(10),
    };
    write(&f.work, "pages/a.md", "- pending\n");
    let deleted = crate::page_commands::around_delete(
        &f.work,
        || "Delete page \"a\"".into(),
        || {
            write(&f.work, "pages/a.md", "- edited meanwhile\n");
            Ok(PageOperation::Stale)
        },
        || panic!("a stale deletion deleted nothing"),
    );
    assert_eq!(deleted, Ok(PageOperation::Stale));
    assert_eq!(head(&f.repo).message().ok(), Some(MESSAGE));
    assert_eq!(
        at_head(&f.repo, "pages/a.md").as_deref(),
        Some("- pending\n")
    );
    registry::unregister(&worker);
}

#[test]
fn settings_round_trip_through_the_device_settings_json() {
    let root = Path::new("/graphs/Notes");
    let mut json = serde_json::json!({"backup_keep": 7});
    assert_eq!(settings_from_json(&json, root), GitSettings::default());
    settings_into_json(
        &mut json,
        root,
        GitSettings {
            policy: Policy::Commit,
            interval: minutes(25),
        },
    );
    assert_eq!(json["backup_keep"], 7);
    let read = settings_from_json(&json, root);
    assert_eq!((read.policy, read.interval), (Policy::Commit, minutes(25)));
    json[SETTINGS_KEY][settings_key(root)]["interval_minutes"] = serde_json::json!(0);
    assert_eq!(
        settings_from_json(&json, root).interval,
        minutes(1),
        "clamped"
    );
    json[SETTINGS_KEY][settings_key(root)]["policy"] = serde_json::json!("sync-everything");
    assert_eq!(
        settings_from_json(&json, root).policy,
        Policy::Off,
        "unknown reads as Off"
    );
}

#[test]
fn tine_temp_matches_only_the_atomic_save_shape() {
    assert!(tine_temp("pages/.a.md.123.4.tmp"));
    assert!(tine_temp(".config.edn.9.10.new.tmp"));
    assert!(tine_temp("pages/.a.md.123.4.capture.tmp"));
    assert!(tine_temp("pages/.tine-tx-1759000000000-1.tmp"));
    // A shape no Tine writer ever made (the tag always starts with a dot).
    assert!(!tine_temp(".config.edn.9.10new.tmp"));
    assert!(!tine_temp("pages/a.md"));
    assert!(!tine_temp("pages/notes.tmp"));
    assert!(!tine_temp("pages/.hidden.tmp"));
    assert!(!tine_temp("pages/a.x.y.tmp"));
    for name in tine_files::atomic_file::tine_temp_names("a.md") {
        assert!(tine_temp(&format!("assets/{name}")), "{name}");
    }
    for name in tine_files::atomic_file::TEMP_LOOK_ALIKES {
        assert!(!tine_temp(&format!("assets/{name}")), "{name}");
    }
}

/// Review of 6fb074e9f: a user's file whose name only looks like a temp is
/// the user's. Added, edited or deleted, it reaches the commit; the temps Tine
/// writes beside it stay out. The names are spelled out (not the shared
/// table) so this test runs unchanged on the commit that skipped them.
#[test]
fn a_users_file_that_looks_like_a_temp_is_committed() {
    const USER: &[&str] = &[
        "assets/.report.2026.11.backup.tmp",
        "assets/.tine-report.tmp",
        "assets/.report.2026.11..tmp",
        "assets/.tine-.tmp",
        "pages/.a.md.1.2new.tmp",
        "assets/.tine-tx-1.tmp",
        // Numbers no writer formats (review of 5582895519, B2).
        "assets/.report.01.2.new.tmp",
        "assets/.report.4294967296.2.private.tmp",
        "assets/.report.1.18446744073709551616.restore.tmp",
        "assets/.tine-restore-01-2.tmp",
        "assets/.tine-tx-1-18446744073709551616.tmp",
        // A stamp past `Duration::MAX.as_millis()` (model check of c897398d8).
        "assets/.tine-tx-18446744073709551616000-1.tmp",
    ];
    const TINE: &[&str] = &[
        "pages/.a.md.4242.17.tmp",
        "pages/.a.md.4242.18.new.tmp",
        "assets/.a.png.4242.19.private.tmp",
        "assets/.a.png.4242.20.restore.tmp",
        "assets/.a.png.4242.21.capture.tmp",
        "assets/.tine-tx-1759000000000-1.tmp",
        "assets/.tine-restore-4242-3.tmp",
        "assets/..tine-tx-1759000000000-1.tmp.4242.22.capture.tmp",
        // Shapes shipped releases wrote (review of 5582895519, B1).
        "assets/.scan.pdf.123.7.import.tmp",
        "logseq/.config.edn.123.7.stage.tmp",
        "logseq/.config.edn.123.7.publish.tmp",
        "pages/.Page.md.123.7.projection.tmp",
    ];
    let f = fixture(&[
        ("pages/a.md", "- a\n"),
        ("assets/.edited.2026.11.backup.tmp", "old"),
        ("assets/.tine-deleted.tmp", "old"),
    ]);
    for path in USER {
        write(&f.work, path, "the user's");
    }
    write(&f.work, "assets/.edited.2026.11.backup.tmp", "new");
    fs::remove_file(f.work.join("assets/.tine-deleted.tmp")).unwrap();
    for path in TINE {
        write(&f.work, path, "half a save");
    }

    commit_now(&f.work, MESSAGE).unwrap();
    for path in USER {
        assert_eq!(
            at_head(&f.repo, path).as_deref(),
            Some("the user's"),
            "{path}"
        );
    }
    assert_eq!(
        at_head(&f.repo, "assets/.edited.2026.11.backup.tmp").as_deref(),
        Some("new")
    );
    assert_eq!(at_head(&f.repo, "assets/.tine-deleted.tmp"), None);
    for path in TINE {
        assert_eq!(at_head(&f.repo, path), None, "{path}");
    }
}

/// Temps a released build committed (tagged, fixed, a temp of a fixed one,
/// legacy), as the candidate-tree tests below share them.
const COMMITTED_TEMPS: &[&str] = &[
    "pages/.a.md.4242.17.tmp",
    "pages/.a.md.4242.18.new.tmp",
    "assets/.a.png.4242.21.capture.tmp",
    "assets/.tine-tx-1759000000000-1.tmp",
    "assets/.tine-restore-4242-3.tmp",
    "assets/..tine-tx-1759000000000-1.tmp.4242.22.capture.tmp",
    "assets/.scan.pdf.123.7.import.tmp",
    "pages/.Page.md.123.7.projection.tmp",
];

/// Review of 5582895519, RN3, as the state model amends it: a temp a released
/// build committed leaves the tip once it is gone from disk, beside a real
/// edit or alone, committed like any deletion; one still on disk keeps
/// `HEAD`'s entry (review of c897398d8, B1).
#[test]
fn a_committed_tine_temp_leaves_the_tip_once_deleted_from_disk() {
    for edit in [true, false] {
        let mut files: Vec<(&str, &str)> = vec![("pages/a.md", "- a\n")];
        files.extend(COMMITTED_TEMPS.iter().map(|path| (*path, "half a save")));
        let f = fixture(&files);
        for path in COMMITTED_TEMPS {
            assert!(at_head(&f.repo, path).is_some(), "fixture: {path}");
        }
        // The user deletes half of the leftovers; the rest stay on disk.
        for path in COMMITTED_TEMPS.iter().step_by(2) {
            fs::remove_file(f.work.join(path)).unwrap();
        }
        if edit {
            write(&f.work, "pages/a.md", "- edited\n");
        }
        assert!(matches!(
            commit_now(&f.work, MESSAGE).unwrap(),
            Outcome::Committed(_)
        ));
        for (i, path) in COMMITTED_TEMPS.iter().enumerate() {
            let expected = (i % 2 == 1).then(|| "half a save".to_string());
            assert_eq!(at_head(&f.repo, path), expected, "edit {edit}: {path}");
        }
        let page = if edit { "- edited\n" } else { "- a\n" };
        assert_eq!(at_head(&f.repo, "pages/a.md").as_deref(), Some(page));
        assert!(dirty(&f.repo).is_empty(), "{:?}", dirty(&f.repo));
        // A second autocommit finds nothing left to do.
        let tip = f.repo.head().unwrap().target();
        assert_eq!(commit_now(&f.work, MESSAGE).unwrap(), Outcome::Clean);
        assert_eq!(f.repo.head().unwrap().target(), tip, "edit {edit}");
    }
}

/// Review of c897398d8, B1: a temp a released build committed and still on
/// disk never changes the tree. A clean checkout stays clean (no
/// scratch-only commit, which turned a fast-forward pull into Diverged), and
/// beside a real edit the temp keeps `HEAD`'s blob even when its bytes on
/// disk changed.
#[test]
fn a_committed_tine_temp_still_on_disk_never_changes_the_tree() {
    let mut files: Vec<(&str, &str)> = vec![("pages/a.md", "- a\n")];
    files.extend(COMMITTED_TEMPS.iter().map(|path| (*path, "half a save")));
    let f = fixture(&files);
    let tip = f.repo.head().unwrap().target();
    assert_eq!(commit_now(&f.work, MESSAGE).unwrap(), Outcome::Clean);
    assert_eq!(f.repo.head().unwrap().target(), tip);

    for path in COMMITTED_TEMPS {
        write(&f.work, path, "another half save");
    }
    assert_eq!(commit_now(&f.work, MESSAGE).unwrap(), Outcome::Clean);
    assert_eq!(f.repo.head().unwrap().target(), tip);

    write(&f.work, "pages/a.md", "- edited\n");
    commit_now(&f.work, MESSAGE).unwrap();
    assert_eq!(
        at_head(&f.repo, "pages/a.md").as_deref(),
        Some("- edited\n")
    );
    for path in COMMITTED_TEMPS {
        assert_eq!(
            at_head(&f.repo, path).as_deref(),
            Some("half a save"),
            "{path}"
        );
    }
}

/// Model check of c897398d8: what another git program staged for a temp is
/// dropped from the candidate tree while the file is on disk. `git add -f`
/// of an untracked temp, and a staged modification or removal of a tracked
/// one, then a page edit: the commit holds `HEAD`'s entry, or its absence.
#[test]
fn a_staged_tine_temp_keeps_heads_entry_in_the_commit() {
    let f = fixture(&[
        ("pages/a.md", "- a\n"),
        ("assets/.a.png.4242.21.capture.tmp", "committed"),
        ("pages/.a.md.4242.17.tmp", "committed"),
    ]);
    write(&f.work, "assets/.b.png.4242.30.capture.tmp", "half a save");
    write(&f.work, "assets/.a.png.4242.21.capture.tmp", "staged edit");
    let mut index = f.repo.index().unwrap();
    // `git add -f`: the temp is staged as a new file.
    index
        .add_path(Path::new("assets/.b.png.4242.30.capture.tmp"))
        .unwrap();
    index
        .add_path(Path::new("assets/.a.png.4242.21.capture.tmp"))
        .unwrap();
    // `git rm --cached`: the tracked temp stays on disk.
    index
        .remove_path(Path::new("pages/.a.md.4242.17.tmp"))
        .unwrap();
    index.write().unwrap();
    write(&f.work, "pages/a.md", "- edited\n");

    commit_now(&f.work, MESSAGE).unwrap();
    assert_eq!(
        at_head(&f.repo, "pages/a.md").as_deref(),
        Some("- edited\n")
    );
    assert_eq!(at_head(&f.repo, "assets/.b.png.4242.30.capture.tmp"), None);
    assert_eq!(
        at_head(&f.repo, "assets/.a.png.4242.21.capture.tmp").as_deref(),
        Some("committed")
    );
    assert_eq!(
        at_head(&f.repo, "pages/.a.md.4242.17.tmp").as_deref(),
        Some("committed")
    );
}

#[test]
fn a_crash_left_index_copy_is_removed_only_under_the_lock() {
    let f = fixture(&[("pages/a.md", "- a\n")]);
    let gitdir = f.repo.path();
    fs::write(gitdir.join("tine-index-abc.tmp"), "x").unwrap();
    fs::write(gitdir.join("tine-index-abc.tmp.lock"), "x").unwrap();
    fs::write(gitdir.join("index.lock"), "x").unwrap();
    // Someone else's lock: nothing is cleaned.
    assert_eq!(commit_now(&f.work, MESSAGE), Err(Unusable::Busy));
    assert!(gitdir.join("tine-index-abc.tmp").exists());
    assert!(gitdir.join("index.lock").exists());
    // Once the lock is free, the next holder removes the leftovers.
    fs::remove_file(gitdir.join("index.lock")).unwrap();
    drop(IndexLock::acquire(&f.repo, open_checked(&f.work).unwrap().guard).unwrap());
    assert!(!gitdir.join("tine-index-abc.tmp").exists());
    assert!(!gitdir.join("tine-index-abc.tmp.lock").exists());
    assert!(!gitdir.join("index.lock").exists());
}

/// I-25 measurement (ADR 0078 Unit cost): on 10 000 flat pages, what one
/// incremental repack of 50 one-page autocommits adds to `.git`. Run with
/// `cargo test -p tine --lib -- --ignored measure_incremental_repack --nocapture`.
#[test]
#[ignore]
fn measure_incremental_repack() {
    let pages: Vec<(String, String)> = (0..10_000)
        .map(|n| {
            (
                format!("pages/page {n}.md"),
                format!("- page {n} {}\n", "x".repeat(500)),
            )
        })
        .collect();
    let refs: Vec<(&str, &str)> = pages
        .iter()
        .map(|(p, t)| (p.as_str(), t.as_str()))
        .collect();
    let f = fixture(&refs);
    let pack_bytes = |repo: &Repository| -> u64 {
        fs::read_dir(repo.path().join("objects/pack"))
            .map(|d| d.flatten().map(|e| e.metadata().unwrap().len()).sum())
            .unwrap_or(0)
    };
    repack(&f.repo).unwrap();
    let base = pack_bytes(&f.repo);
    for round in 0..2 {
        let started = Instant::now();
        for n in 0..50 {
            write(
                &f.work,
                &format!("pages/page {}.md", n * 37),
                &format!("- edit {round} {n}\n"),
            );
            commit_now(&f.work, MESSAGE).unwrap();
        }
        let loose = loose_object_count(&f.repo.path().join("objects"));
        let before = pack_bytes(&f.repo);
        let t = Instant::now();
        repack(&f.repo).unwrap();
        let added = pack_bytes(&f.repo) - before;
        println!(
            "round {round}: initial pack {base} B; 50 commits ({:?}) -> {loose} loose objects; repack {:?} adds {added} B ({} B per commit)",
            started.elapsed(),
            t.elapsed(),
            added / 50
        );
    }
}

/// ADR 0078 identity: an autocommit in a repository with no `user.name` /
/// `user.email` commits under the fallback (no "Your name" in unit tests),
/// with only a name under that name and the placeholder email; seen's "me"
/// recognizes exactly those commits.
#[test]
fn an_autocommit_without_a_repository_identity_uses_the_shared_identity_rule() {
    let f = fixture(&[("pages/a.md", "- a\n")]);
    {
        let mut config = f.repo.config().unwrap();
        // Empty local values hide any developer-global identity.
        config.set_str("user.name", "").unwrap();
        config.set_str("user.email", "").unwrap();
    }
    write(&f.work, "pages/a.md", "- a changed\n");
    commit_now(&f.work, MESSAGE).unwrap();
    let author = head(&f.repo).author().to_owned();
    assert_eq!(
        (author.name().ok(), author.email().ok()),
        (
            Some(tine_owner::git_identity::USER_FALLBACK.0),
            Some(tine_owner::git_identity::USER_FALLBACK.1)
        )
    );
    let me = super::super::git_run::user_identity(&f.repo, "");
    assert!(me.wrote(&author) && !me.known);

    f.repo
        .config()
        .unwrap()
        .set_str("user.name", "Ada")
        .unwrap();
    write(&f.work, "pages/a.md", "- a changed again\n");
    commit_now(&f.work, MESSAGE).unwrap();
    let author = head(&f.repo).author().to_owned();
    assert_eq!(
        (author.name().ok(), author.email().ok()),
        (Some("Ada"), Some(tine_owner::git_identity::USER_FALLBACK.1))
    );
    assert!(super::super::git_run::user_identity(&f.repo, "").wrote(&author));
}

#[test]
fn index_lock_identity_failure_leaves_no_lock_behind() {
    // FAT32/exFAT and SMB shares can lack file IDs; a refused capture must
    // not strand the empty lock Tine just created (that blocked every later
    // commit and the user's own git).
    let f = fixture(&[("pages/a.md", "- old\n")]);
    let gitdir = f.work.join(".git");
    super::super::git_run::index_lock_identity::FAIL_CAPTURE.with(|fail| fail.set(true));
    assert!(IndexLock::acquire(&f.repo, open_checked(&f.work).unwrap().guard).is_err());
    assert!(!gitdir.join("index.lock").exists());
    drop(IndexLock::acquire(&f.repo, open_checked(&f.work).unwrap().guard).unwrap());
}

/// Review of a7de52a73, B2: a folder whose only tracked child is a temp (or a
/// page) is replaced by a file of the same name. The old child reads as gone
/// (`ENOTDIR`), the new file is committed, and the commit is not aborted.
#[test]
fn a_folder_replaced_by_a_file_commits_the_file() {
    for child in ["assets/name/.a.md.4242.17.tmp", "assets/name/photo.png"] {
        let f = fixture(&[("pages/a.md", "- a\n"), (child, "old")]);
        std::fs::remove_dir_all(f.work.join("assets/name")).unwrap();
        write(&f.work, "assets/name", "now a file");
        commit_now(&f.work, MESSAGE).unwrap();
        assert_eq!(
            at_head(&f.repo, "assets/name").as_deref(),
            Some("now a file"),
            "{child}"
        );
        assert_eq!(at_head(&f.repo, child), None, "{child}");
    }
}

/// A temp still on disk whose `HEAD` entry cannot be read (the folder's tree
/// object is missing) is not taken for one `HEAD` lacks: the candidate tree
/// would drop an entry `HEAD` has, a change git never saw. The round fails
/// and the index keeps what it held.
#[test]
fn an_unreadable_tip_entry_for_a_temp_fails_the_round() {
    const TEMP: &str = "pages/sub/.a.md.4242.17.tmp";
    let f = fixture(&[("pages/a.md", "- a\n"), (TEMP, "half a save")]);
    let tree = head(&f.repo).tree().unwrap();
    let sub = tree.get_path(Path::new("pages/sub")).unwrap().id();
    let sub = sub.to_string();
    fs::remove_file(f.work.join(".git/objects").join(&sub[..2]).join(&sub[2..])).unwrap();
    // A fresh handle: the fixture's caches the object.
    let repo = Repository::open(&f.work).unwrap();
    let tip = head(&repo).tree().unwrap();
    // git tells a missing object from a path the tree lacks.
    let missing = tip.get_path(Path::new(TEMP)).err().unwrap();
    assert_ne!(missing.code(), git2::ErrorCode::NotFound);
    let absent = tip.get_path(Path::new("pages/b.md")).err().unwrap();
    assert_eq!(absent.code(), git2::ErrorCode::NotFound);

    let mut index = repo.index().unwrap();
    let result = keep_tip_for_scratch(&f.work, Some(&tip), &mut index, TEMP);
    assert!(
        matches!(&result, Err(Unusable::Failed(m)) if m.contains(TEMP)),
        "{result:?}"
    );
    assert!(index.get_path(Path::new(TEMP), 0).is_some());
    // The whole round commits nothing.
    let before = head(&repo).id();
    write(&f.work, "pages/a.md", "- edited\n");
    assert!(matches!(
        commit_now(&f.work, MESSAGE),
        Err(Unusable::Failed(_))
    ));
    assert_eq!(head(&Repository::open(&f.work).unwrap()).id(), before);
}

/// The graph is a folder deep in the repository and the index's tree cache
/// names a folder object that is no longer readable. Read as "no graph
/// subtree", the round would commit the whole graph folder as deleted.
#[test]
fn an_unreadable_graph_subtree_fails_the_round() {
    let f = fixture(&[("notes/graph/pages/a.md", "- a\n"), ("notes/readme", "r\n")]);
    // Another git program stages a change beside the graph and writes the
    // index's tree cache, so the round reuses `notes`' object unread.
    write(&f.work, "notes/readme", "r2\n");
    let mut index = f.repo.index().unwrap();
    index.add_path(Path::new("notes/readme")).unwrap();
    let staged = f.repo.find_tree(index.write_tree().unwrap()).unwrap();
    index.write().unwrap();
    let notes = staged.get_path(Path::new("notes")).unwrap().id();
    let notes = notes.to_string();
    let objects = f.work.join(".git/objects");
    fs::remove_file(objects.join(&notes[..2]).join(&notes[2..])).unwrap();
    let before = head(&f.repo).id();

    let result = commit_now(&f.work.join("notes/graph"), MESSAGE);
    assert!(
        matches!(&result, Err(Unusable::Failed(m)) if m.contains("notes/graph")),
        "{result:?}"
    );
    let repo = Repository::open(&f.work).unwrap();
    assert_eq!(head(&repo).id(), before);
    let page = at_head(&repo, "notes/graph/pages/a.md");
    assert_eq!(page.as_deref(), Some("- a\n"));
}
