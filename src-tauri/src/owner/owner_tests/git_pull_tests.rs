//! Applying a pull (ADR 0078 §4 rev 2) against a real store, page host and
//! git repository, named after the storage model's scenarios
//! (`docs/storage-model/quint/storage-s37-gitpull.qnt`, qGit*). A crash is a
//! pull stopped at the injected step with its `index.lock` left behind and
//! the P4 set forgotten; a process restart forgets the P4 set.

use git2::{Index, IndexEntry, Oid, Repository, Signature};
use std::path::Path;

use super::Graph;
use crate::owner::GIT;
use tine_names::PageId;
use tine_owner::git_autocommit::{commit_now, Outcome, UNTRACK_MESSAGE};
use tine_owner::git_pull::{pull, test_hook, Held, PullOutcome, Step};
use tine_pagehost::ApplyRefusal;

const A_AT_H: &str = "- one\n  id:: 6512bd43-d9ca-4e3b-9f7a-1a2b3c4d5e6f\n\t- under one\n- two\n";

#[test]
fn r2_late_publication_after_retry_snapshot_keeps_window_undo() {
    test_hook::clear();
    let graph = Graph::new();
    std::fs::write(graph.root.join("pages/window.md"), "- old\n").unwrap();
    let page = PageId::from("pages/window.md");
    let old = graph.store.page(&page).unwrap().doc;
    let repo = repo(&graph);
    let slot = std::sync::Arc::new(graph.slot());
    let h = head(&repo);
    let up = upstream(&repo, &[Edit::Write("pages/window.md", b"- theirs\n")]);
    let delayed = std::rc::Rc::new(std::cell::RefCell::new(None));
    let captured = delayed.clone();
    test_hook::on_host(move |op| {
        *captured.borrow_mut() = Some(op.clone());
        Some((false, Err(ApplyRefusal::Uncertain)))
    });
    assert!(matches!(pull(&*slot, &GIT), PullOutcome::Incomplete(_)));
    test_hook::clear();
    let mut pending = delayed.borrow_mut().take();
    let window = slot.clone();
    let root = graph.root.clone();
    // The retry has already snapshotted receipts and planned. Publish the
    // older operation, then save a real window undo before retry admission.
    test_hook::on_host(move |_| {
        crate::page_commands::with_host(&window, |host| {
            host.apply(pending.take().unwrap()).unwrap();
            let session = serde_json::to_value(host.window_reloaded()).unwrap();
            let generation = session["session"].as_u64().unwrap();
            let id = session["nextId"].as_u64().unwrap();
            let opened = serde_json::to_value(host.open(generation, id, &page).unwrap()).unwrap();
            let version = host.read(&page).unwrap().revision.unwrap().1;
            host.submit(
                generation,
                id + 1,
                opened["key"].as_str().unwrap(),
                &old,
                version,
                None,
                &[tine_store::EditKind::SaveBlock],
            )
            .unwrap();
        })
        .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while std::fs::read(root.join("pages/window.md")).unwrap() != b"- old\n" {
            assert!(
                std::time::Instant::now() < deadline,
                "window undo did not save"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(test_hook::applied(&root), ["pages/window.md"]);
        None
    });
    let outcome = pull(&*slot, &GIT);
    assert_eq!(
        disk(&graph, "pages/window.md").unwrap(),
        b"- old\n",
        "a receipt arriving after the retry snapshot must preserve the window undo: {outcome:?}"
    );
    assert!(
        matches!(outcome, PullOutcome::Held(Held::Changed(_))),
        "{outcome:?}"
    );
    assert_eq!(head(&repo), h);
    test_hook::clear();
    assert_eq!(landed(&pull(&*slot, &GIT)), 0);
    assert_eq!(head(&repo), up);
    assert_eq!(disk(&graph, "pages/window.md").unwrap(), b"- old\n");
}

#[test]
fn r2_unicode_case_only_rename_lands_on_sensitive_volume() {
    for folding in [false, true] {
        for edited in [false, true] {
            test_hook::clear();
            let graph = Graph::new();
            std::fs::write(graph.root.join("pages/é.md"), "- unique unicode\n").unwrap();
            graph.store.whole_graph().unwrap();
            let repo = repo(&graph);
            let slot = graph.slot();
            let bytes = if edited {
                b"- unique unicode\n- extra\n".as_slice()
            } else {
                b"- unique unicode\n".as_slice()
            };
            upstream(
                &repo,
                &[Edit::Remove("pages/é.md"), Edit::Write("pages/É.md", bytes)],
            );
            if folding {
                test_hook::simulate_folding();
            }
            test_hook::on_host(|op| {
                assert_eq!(
                    op.moves,
                    [(PageId::from("pages/É.md"), PageId::from("pages/é.md"))]
                );
                assert_eq!(op.pages.len(), 2, "never a source-only deletion");
                None
            });
            let outcome = pull(&slot, &GIT);
            landed(&outcome);
            test_hook::clear();
            assert_eq!(disk(&graph, "pages/É.md").unwrap(), bytes);
            let listed: Vec<_> = std::fs::read_dir(graph.root.join("pages"))
                .unwrap()
                .map(|entry| entry.unwrap().file_name())
                .collect();
            assert!(listed.contains(&std::ffi::OsString::from("É.md")));
            assert!(!listed.contains(&std::ffi::OsString::from("é.md")));
        }
    }
}

/// The pull asks the transport's `core.autocrlf` answer: every value but
/// `false` refuses before anything lands.
#[test]
fn pull_refuses_every_autocrlf_value_but_false() {
    for value in ["true", "input", "no", "off", "0", "", "maybe"] {
        test_hook::clear();
        let graph = Graph::new();
        let repo = repo(&graph);
        let slot = graph.slot();
        let h = head(&repo);
        upstream(&repo, &[Edit::Write("pages/a.md", b"- theirs\n")]);
        repo.config()
            .unwrap()
            .set_str("core.autocrlf", value)
            .unwrap();
        let outcome = pull(&slot, &GIT);
        assert!(
            matches!(&outcome, PullOutcome::Unusable(tine_owner::git_autocommit::Unusable::Conversion(m))
                if *m == format!("core.autocrlf = {value}")),
            "{value:?}: {outcome:?}"
        );
        assert_eq!(head(&repo), h);
    }
}

fn me() -> Signature<'static> {
    Signature::now("Martin", "martin@example.org").unwrap()
}

/// The graph as a repository with everything committed once, its branch
/// tracking `origin` (what a clone or `git push -u` leaves).
fn repo(graph: &Graph) -> Repository {
    let repo = Repository::init(&graph.root).unwrap();
    {
        let mut config = repo.config().unwrap();
        config.set_str("user.name", "Martin").unwrap();
        config.set_str("user.email", "martin@example.org").unwrap();
        // Hosted Windows runners set core.autocrlf=true globally, which sync
        // refuses by design (ADR 0078 §4); these fixtures model a plain repo.
        config.set_bool("core.autocrlf", false).unwrap();
    }
    commit_all(&repo, "initial");
    let branch = repo.head().unwrap().shorthand().unwrap().to_string();
    repo.remote("origin", "/nonexistent/remote.git").unwrap();
    let mut config = repo.config().unwrap();
    config
        .set_str(&format!("branch.{branch}.remote"), "origin")
        .unwrap();
    config
        .set_str(
            &format!("branch.{branch}.merge"),
            &format!("refs/heads/{branch}"),
        )
        .unwrap();
    drop(config);
    repo
}

fn commit_all(repo: &Repository, message: &str) -> Oid {
    let mut index = repo.index().unwrap();
    index
        .add_all(["*"], git2::IndexAddOption::DEFAULT, None)
        .unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let parent = repo.head().ok().map(|h| h.peel_to_commit().unwrap());
    let parents: Vec<&git2::Commit<'_>> = parent.iter().collect();
    repo.commit(Some("HEAD"), &me(), &me(), message, &tree, &parents)
        .unwrap()
}

fn head(repo: &Repository) -> Oid {
    repo.head().unwrap().peel_to_commit().unwrap().id()
}

enum Edit<'a> {
    Write(&'a str, &'a [u8]),
    Mode(&'a str, &'a [u8], u32),
    Remove(&'a str),
}

fn entry(path: &str, mode: u32) -> IndexEntry {
    IndexEntry {
        ctime: git2::IndexTime::new(0, 0),
        mtime: git2::IndexTime::new(0, 0),
        dev: 0,
        ino: 0,
        mode,
        uid: 0,
        gid: 0,
        file_size: 0,
        id: Oid::ZERO_SHA1,
        flags: 0,
        flags_extended: 0,
        path: path.as_bytes().to_vec(),
    }
}

/// A remote commit on top of `HEAD`, left where a fetch leaves it.
fn upstream(repo: &Repository, edits: &[Edit<'_>]) -> Oid {
    let base = repo.head().unwrap().peel_to_commit().unwrap();
    upstream_on(repo, &base, edits)
}

fn upstream_on(repo: &Repository, base: &git2::Commit<'_>, edits: &[Edit<'_>]) -> Oid {
    let mut index = Index::new().unwrap();
    index.read_tree(&base.tree().unwrap()).unwrap();
    for edit in edits {
        let mut add = |path: &str, bytes: &[u8], mode: u32| {
            let mut e = entry(path, mode);
            e.id = repo.blob(bytes).unwrap();
            e.file_size = bytes.len() as u32;
            index.add(&e)
        };
        match edit {
            Edit::Write(path, bytes) => add(path, bytes, 0o100644),
            Edit::Mode(path, bytes, mode) => add(path, bytes, *mode),
            Edit::Remove(path) => index.remove_path(Path::new(path)),
        }
        .unwrap();
    }
    let tree = repo.find_tree(index.write_tree_to(repo).unwrap()).unwrap();
    let commit = repo
        .commit(None, &me(), &me(), "remote", &tree, &[base])
        .unwrap();
    let branch = repo.head().unwrap().shorthand().unwrap().to_string();
    repo.reference(
        &format!("refs/remotes/origin/{branch}"),
        commit,
        true,
        "fetch",
    )
    .unwrap();
    commit
}

fn tree_of(repo: &Repository, commit: Oid) -> Oid {
    repo.find_commit(commit).unwrap().tree_id()
}

/// What the index would commit now.
fn index_tree(repo: &Repository) -> Oid {
    let mut index = repo.index().unwrap();
    index.read(true).unwrap();
    index.write_tree().unwrap()
}

fn disk(graph: &Graph, path: &str) -> Option<Vec<u8>> {
    std::fs::read(graph.root.join(path)).ok()
}

fn at_u(repo: &Repository, up: Oid, path: &str) -> Option<Vec<u8>> {
    let tree = repo.find_commit(up).unwrap().tree().unwrap();
    let entry = tree.get_path(Path::new(path)).ok()?;
    Some(repo.find_blob(entry.id()).unwrap().content().to_vec())
}

/// Paths git sees as changed, Tine's own folders left out.
fn dirty(repo: &Repository) -> Vec<String> {
    let mut options = git2::StatusOptions::new();
    options.include_untracked(true).recurse_untracked_dirs(true);
    repo.statuses(Some(&mut options))
        .unwrap()
        .iter()
        .filter_map(|e| e.path().ok().map(str::to_string))
        .filter(|p| !p.starts_with("logseq/.tine-") && !p.starts_with("logseq/.recycle/"))
        .collect()
}

fn landed(outcome: &PullOutcome) -> usize {
    match outcome {
        PullOutcome::Landed { written, .. } => *written,
        other => panic!("expected the pull to land, got {other:?}"),
    }
}

fn remove_lock(repo: &Repository) {
    std::fs::remove_file(repo.path().join("index.lock")).unwrap();
}

fn trashed(graph: &Graph, _kind: &str, name: &str) -> bool {
    std::fs::read_dir(graph.root.join("logseq/.recycle"))
        .map(|dir| {
            dir.flatten()
                .any(|e| e.file_name().to_string_lossy().ends_with(name))
        })
        .unwrap_or(false)
}

#[test]
fn a_pulled_file_another_program_overtook_is_named_and_the_rest_lands() {
    test_hook::clear();
    let graph = Graph::new();
    let repo = repo(&graph);
    let slot = graph.slot();
    let png = Edit::Write("assets/one.png", b"theirs one");
    let up = upstream(&repo, &[png, Edit::Write("assets/two.png", b"theirs two")]);
    let first = graph.root.join("assets/one.png");
    tine_store::test_host_probes::PUBLICATION_READ_HOOK.set(Some(Box::new(move || {
        std::fs::write(first, b"by another program").unwrap();
    })));
    match pull(&slot, &GIT) {
        PullOutcome::Landed { overtaken, .. } => assert_eq!(overtaken, ["assets/one.png"]),
        other => panic!("expected the pull to land, got {other:?}"),
    }
    assert_eq!(head(&repo), up);
    assert_eq!(
        disk(&graph, "assets/one.png").unwrap(),
        b"by another program"
    );
    assert_eq!(disk(&graph, "assets/two.png").unwrap(), b"theirs two");
    assert_eq!(dirty(&repo), ["assets/one.png"]);
}

#[test]
fn q_git_pull_lands_a_fast_forward() {
    test_hook::clear();
    let graph = Graph::new();
    let repo = repo(&graph);
    let slot = graph.slot();
    let h = head(&repo);
    let config = b"{:file/name-format :triple-lowbar\n :preferred-format \"markdown\"}\n";
    let up = upstream(
        &repo,
        &[
            Edit::Write("pages/a.md", b"- one, from the laptop\n- two\n"),
            Edit::Write("pages/c.md", b"- new on the laptop\n"),
            Edit::Remove("pages/dup.md"),
            Edit::Write("assets/pic.png", &[0x89, b'P', b'N', b'G', 0, 1, 2, 255]),
            Edit::Write("logseq/config.edn", config),
        ],
    );
    let outcome = pull(&slot, &GIT);
    assert_eq!(landed(&outcome), 5);
    assert_eq!(
        outcome,
        PullOutcome::Landed {
            from: h,
            to: up,
            written: 5,
            overtaken: vec![],
        }
    );
    assert_eq!(head(&repo), up);
    assert_eq!(index_tree(&repo), tree_of(&repo, up));
    for path in [
        "pages/a.md",
        "pages/c.md",
        "pages/dup.md",
        "assets/pic.png",
        "logseq/config.edn",
    ] {
        assert_eq!(disk(&graph, path), at_u(&repo, up, path), "{path}");
    }
    assert!(
        trashed(&graph, "pages", "dup.md"),
        "a pulled deletion keeps the bytes"
    );
    assert_eq!(dirty(&repo), Vec::<String>::new());
    assert_eq!(pull(&slot, &GIT), PullOutcome::UpToDate);
}

#[test]
fn q_git_up_to_date_no_upstream_and_diverged() {
    test_hook::clear();
    let graph = Graph::new();
    let slot = graph.slot();
    {
        let bare = Repository::init(&graph.root).unwrap();
        // See `repo()`: hosted Windows runners set core.autocrlf globally.
        bare.config()
            .unwrap()
            .set_bool("core.autocrlf", false)
            .unwrap();
        commit_all(&bare, "initial");
    }
    assert_eq!(pull(&slot, &GIT), PullOutcome::NoUpstream);
    let _ = std::fs::remove_dir_all(graph.root.join(".git"));
    let repo = repo(&graph);
    let h = head(&repo);
    let branch = repo.head().unwrap().shorthand().unwrap().to_string();
    repo.reference(&format!("refs/remotes/origin/{branch}"), h, true, "fetch")
        .unwrap();
    assert_eq!(pull(&slot, &GIT), PullOutcome::UpToDate);
    // Both sides moved: the remote's commit and a local one on `H`.
    upstream(&repo, &[Edit::Write("pages/a.md", b"- theirs\n")]);
    std::fs::write(graph.root.join("pages/b.md"), "- mine\n").unwrap();
    commit_all(&repo, "local");
    let local = head(&repo);
    assert!(matches!(pull(&slot, &GIT), PullOutcome::Diverged(_)));
    assert_eq!(head(&repo), local);
    assert_eq!(disk(&graph, "pages/a.md").unwrap(), A_AT_H.as_bytes());
}

#[test]
fn q_git_unsaved_input_holds_then_lands() {
    test_hook::clear();
    let graph = Graph::new();
    let repo = repo(&graph);
    let slot = graph.slot();
    let h = head(&repo);
    let up = upstream(&repo, &[Edit::Write("pages/a.md", b"- theirs\n")]);
    test_hook::on_host(|_| {
        Some((
            false,
            Err(ApplyRefusal::Unsaved {
                participant: PageId::from("pages/A.md"),
                spelling: PageId::from("pages/a.md"),
            }),
        ))
    });
    assert_eq!(
        pull(&slot, &GIT),
        PullOutcome::Held(Held::Unsaved("pages/a.md".into()))
    );
    assert_eq!(head(&repo), h);
    assert_eq!(disk(&graph, "pages/a.md").unwrap(), A_AT_H.as_bytes());
    test_hook::clear();
    landed(&pull(&slot, &GIT));
    assert_eq!(head(&repo), up);
}

#[test]
fn q_git_page_changed_after_the_pre_pull_autocommit_holds_then_diverges() {
    test_hook::clear();
    let graph = Graph::new();
    let repo = repo(&graph);
    let slot = graph.slot();
    let h = head(&repo);
    upstream(&repo, &[Edit::Write("pages/a.md", b"- theirs\n")]);
    let root = graph.root.clone();
    // Another editor saves the page after the autocommit, before the write.
    test_hook::on_host(move |_| {
        std::fs::write(root.join("pages/a.md"), "- mine, just now\n").unwrap();
        Some((true, Ok(())))
    });
    let outcome = pull(&slot, &GIT);
    assert!(
        matches!(outcome, PullOutcome::Held(Held::Changed(_))),
        "{outcome:?}"
    );
    test_hook::clear();
    assert_eq!(head(&repo), h);
    assert_eq!(disk(&graph, "pages/a.md").unwrap(), b"- mine, just now\n");
    // The next cycle's autocommit records it; the remote has other commits.
    assert!(matches!(pull(&slot, &GIT), PullOutcome::Diverged(_)));
    assert_ne!(head(&repo), h);
    assert_eq!(disk(&graph, "pages/a.md").unwrap(), b"- mine, just now\n");
}

/// SB1-GITSYNC: another program rewrites a pulled non-page file after the
/// pages landed and before step 3 writes it (s3.7 MGO's check). The store's
/// revision guard keeps the outside bytes; the pull holds at `H`, and the
/// next cycle records the edit and reports the divergence.
#[test]
fn q_git_outside_edit_to_a_pulled_file_during_the_apply_is_kept() {
    test_hook::clear();
    let graph = Graph::new();
    let repo = repo(&graph);
    std::fs::create_dir_all(graph.root.join("assets")).unwrap();
    std::fs::write(graph.root.join("assets/n.txt"), "note at H\n").unwrap();
    graph.store.refresh(tine_store::Depth::Bytes).unwrap();
    assert!(matches!(
        commit_now(&graph.root, "Tine: autosave", &GIT).unwrap(),
        Outcome::Committed(_)
    ));
    let slot = graph.slot();
    let h = head(&repo);
    upstream(
        &repo,
        &[
            Edit::Write("pages/a.md", b"- theirs\n"),
            Edit::Write("assets/n.txt", b"note at U\n"),
        ],
    );
    let root = graph.root.clone();
    test_hook::on_after_host(move || {
        std::fs::write(root.join("assets/n.txt"), "outside, just now\n").unwrap();
    });
    let outcome = pull(&slot, &GIT);
    assert_eq!(
        outcome,
        PullOutcome::Held(Held::Changed("assets/n.txt".into()))
    );
    test_hook::clear();
    assert_eq!(head(&repo), h);
    assert_eq!(disk(&graph, "pages/a.md").unwrap(), b"- theirs\n");
    assert_eq!(
        disk(&graph, "assets/n.txt").unwrap(),
        b"outside, just now\n"
    );
    assert!(!repo.path().join("index.lock").exists());
    // Not a half-applied pull (the file holds neither H nor U): the next
    // cycle's autocommit records it; the remote has other commits.
    graph.store.refresh(tine_store::Depth::Bytes).unwrap();
    assert!(matches!(pull(&slot, &GIT), PullOutcome::Diverged(_)));
    assert_ne!(head(&repo), h);
    assert_eq!(
        disk(&graph, "assets/n.txt").unwrap(),
        b"outside, just now\n"
    );
}

/// The model's crash after the index install and before the branch moves
/// (P1, P1b): the index names `U`'s blobs under `HEAD` = `H`.
fn crash_after_index(
    graph: &Graph,
    repo: &Repository,
    slot: &crate::state::GraphSlot,
) -> (Oid, Oid) {
    let h = head(repo);
    let up = upstream(
        repo,
        &[
            Edit::Write("pages/a.md", b"- theirs\n"),
            Edit::Write("pages/c.md", b"- new\n"),
            Edit::Remove("pages/dup.md"),
        ],
    );
    test_hook::crash_at(Step::AfterIndex);
    assert!(matches!(pull(slot, &GIT), PullOutcome::Incomplete(_)));
    assert!(repo.path().join("index.lock").exists());
    assert_eq!(head(repo), h);
    assert_eq!(index_tree(repo), tree_of(repo, up));
    test_hook::restart(&graph.root);
    (h, up)
}

#[test]
fn q_git_crash_between_index_and_ref_resumes() {
    test_hook::clear();
    let graph = Graph::new();
    let repo = repo(&graph);
    let slot = graph.slot();
    let (_, up) = crash_after_index(&graph, &repo, &slot);
    // The next cycle: the stale lock holds it until the user removes it.
    assert_eq!(
        pull(&slot, &GIT),
        PullOutcome::Held(Held::Busy("index.lock".into()))
    );
    remove_lock(&repo);
    // P3: the cadence (and every other) autocommit skips the half-applied
    // tree instead of committing it on `H`.
    assert_eq!(
        commit_now(&graph.root, "Tine: autosave", &GIT).unwrap(),
        Outcome::PullPending
    );
    assert_eq!(landed(&pull(&slot, &GIT)), 0);
    assert_eq!(head(&repo), up);
    assert_eq!(dirty(&repo), Vec::<String>::new());
}

#[test]
fn q_git_plain_commit_after_the_crash_records_no_reversion() {
    test_hook::clear();
    let graph = Graph::new();
    let repo = repo(&graph);
    let slot = graph.slot();
    let (h, up) = crash_after_index(&graph, &repo, &slot);
    remove_lock(&repo);
    // The user's own `git commit` in between commits what the index names.
    let tree = repo.find_tree(index_tree(&repo)).unwrap();
    let parent = repo.find_commit(h).unwrap();
    let plain = repo
        .commit(Some("HEAD"), &me(), &me(), "by hand", &tree, &[&parent])
        .unwrap();
    assert_eq!(
        tree_of(&repo, plain),
        tree_of(&repo, up),
        "no reversion recorded"
    );
    assert!(matches!(pull(&slot, &GIT), PullOutcome::Diverged(_)));
}

#[test]
fn q_git_every_crash_point_keeps_head_and_index_consistent() {
    for step in [Step::AfterPages, Step::AfterBarrier, Step::AfterIndex] {
        test_hook::clear();
        let graph = Graph::new();
        let repo = repo(&graph);
        let slot = graph.slot();
        let h = head(&repo);
        let up = upstream(
            &repo,
            &[
                Edit::Write("pages/a.md", b"- theirs\n"),
                Edit::Write("assets/n.txt", b"note\n"),
            ],
        );
        test_hook::crash_at(step);
        assert!(
            matches!(pull(&slot, &GIT), PullOutcome::Incomplete(_)),
            "{step:?}"
        );
        // The branch never moves ahead of the index (the model's reversion).
        assert_eq!(head(&repo), h, "{step:?}");
        let _ = std::fs::remove_file(repo.path().join("index.lock"));
        test_hook::restart(&graph.root);
        assert_eq!(
            commit_now(&graph.root, "Tine: autosave", &GIT).unwrap(),
            Outcome::PullPending,
            "{step:?}"
        );
        landed(&pull(&slot, &GIT));
        assert_eq!(head(&repo), up, "{step:?}");
        assert_eq!(disk(&graph, "assets/n.txt").unwrap(), b"note\n");
        assert_eq!(dirty(&repo), Vec::<String>::new(), "{step:?}");
    }
}

/// SB1-GITSYNC (REG-SB1-GIT-RESUME-STATUS-ERROR): the resume test's status
/// scan fails while a restarted host saves a recovered page (libgit2 reads a
/// file being replaced: "error reading file for hashing"). The autocommit
/// must not take that as a local change: committing the half-applied tree
/// on `H` makes the pull `diverged` (s3.7 P3).
#[test]
fn q_git_resume_test_that_cannot_scan_defers_the_autocommit() {
    test_hook::clear();
    let graph = Graph::new();
    let repo = repo(&graph);
    let slot = graph.slot();
    let h = head(&repo);
    let up = upstream(
        &repo,
        &[
            Edit::Write("pages/a.md", b"- theirs\n"),
            Edit::Write("assets/n.txt", b"note\n"),
        ],
    );
    test_hook::crash_at(Step::AfterPages);
    assert!(matches!(pull(&slot, &GIT), PullOutcome::Incomplete(_)));
    let _ = std::fs::remove_file(repo.path().join("index.lock"));
    test_hook::restart(&graph.root);
    test_hook::fail_status();
    assert_eq!(
        commit_now(&graph.root, "Tine: autosave", &GIT).unwrap(),
        Outcome::PullPending
    );
    assert_eq!(head(&repo), h, "the half-applied tree was committed");
    landed(&pull(&slot, &GIT));
    assert_eq!(head(&repo), up);
    assert_eq!(dirty(&repo), Vec::<String>::new());
}

#[test]
fn q_git_resume_test_that_cannot_hash_a_file_defers_the_autocommit() {
    test_hook::clear();
    let graph = Graph::new();
    let repo = repo(&graph);
    let slot = graph.slot();
    let h = head(&repo);
    let up = upstream(
        &repo,
        &[
            Edit::Write("pages/a.md", b"- theirs\n"),
            Edit::Write("assets/n.txt", b"note\n"),
        ],
    );
    test_hook::crash_at(Step::AfterPages);
    assert!(matches!(pull(&slot, &GIT), PullOutcome::Incomplete(_)));
    let _ = std::fs::remove_file(repo.path().join("index.lock"));
    test_hook::restart(&graph.root);
    test_hook::fail_hash();
    assert_eq!(
        commit_now(&graph.root, "Tine: autosave", &GIT).unwrap(),
        Outcome::PullPending
    );
    assert_eq!(head(&repo), h, "the half-applied tree was committed");
    landed(&pull(&slot, &GIT));
    assert_eq!(head(&repo), up);
    assert_eq!(dirty(&repo), Vec::<String>::new());
}

#[test]
fn q_git_resume_after_uncertain() {
    test_hook::clear();
    let graph = Graph::new();
    let repo = repo(&graph);
    let slot = graph.slot();
    let up = upstream(
        &repo,
        &[
            Edit::Write("pages/a.md", b"- theirs\n"),
            Edit::Write("assets/n.txt", b"note\n"),
        ],
    );
    test_hook::on_host(|_| Some((true, Err(ApplyRefusal::Uncertain))));
    assert!(matches!(pull(&slot, &GIT), PullOutcome::Incomplete(_)));
    test_hook::clear();
    assert_eq!(disk(&graph, "pages/a.md").unwrap(), b"- theirs\n");
    test_hook::restart(&graph.root);
    // Only the asset is left; the page is already at `U`.
    assert_eq!(landed(&pull(&slot, &GIT)), 1);
    assert_eq!(head(&repo), up);
}

#[test]
fn q_git_edit_back_to_h_within_the_process_is_kept() {
    test_hook::clear();
    let graph = Graph::new();
    let repo = repo(&graph);
    let slot = graph.slot();
    let up = upstream(&repo, &[Edit::Write("pages/a.md", b"- theirs\n")]);
    test_hook::crash_at(Step::BarrierFails);
    assert!(matches!(pull(&slot, &GIT), PullOutcome::Incomplete(_)));
    assert_eq!(
        test_hook::applied(&graph.root),
        vec!["pages/a.md".to_string()]
    );
    // The user restores the old text before the next cycle (P4).
    std::fs::write(graph.root.join("pages/a.md"), A_AT_H).unwrap();
    landed(&pull(&slot, &GIT));
    assert_eq!(head(&repo), up);
    assert_eq!(disk(&graph, "pages/a.md").unwrap(), A_AT_H.as_bytes());
    // The restored text is the user's change on top of `U`.
    assert!(matches!(
        commit_now(&graph.root, "Tine: autosave", &GIT).unwrap(),
        Outcome::Committed(_)
    ));
}

#[test]
fn q_git_foreign_staged_blob_refuses() {
    test_hook::clear();
    let graph = Graph::new();
    let repo = repo(&graph);
    let slot = graph.slot();
    let h = head(&repo);
    upstream(&repo, &[Edit::Write("pages/a.md", b"- theirs\n")]);
    let mut index = repo.index().unwrap();
    index
        .add_frombuffer(&entry("pages/a.md", 0o100644), b"- staged by hand\n")
        .unwrap();
    index.write().unwrap();
    let outcome = pull(&slot, &GIT);
    assert!(
        matches!(&outcome, PullOutcome::Refused { path, .. } if path == "pages/a.md"),
        "{outcome:?}"
    );
    assert_eq!(head(&repo), h);
    assert_eq!(disk(&graph, "pages/a.md").unwrap(), A_AT_H.as_bytes());
}

#[test]
fn q_git_page_rename_lands_and_resumes() {
    for (edited, half_done) in [(false, false), (true, false), (false, true)] {
        test_hook::clear();
        let graph = Graph::new();
        let repo = repo(&graph);
        let slot = graph.slot();
        let old = disk(&graph, "pages/b.md").unwrap();
        let mut new = old.clone();
        if edited {
            new.extend_from_slice(b"- one more line\n");
        }
        let up = upstream(
            &repo,
            &[Edit::Remove("pages/b.md"), Edit::Write("pages/b2.md", &new)],
        );
        if half_done {
            // The receiver written, the source not yet deleted.
            std::fs::write(graph.root.join("pages/b2.md"), &new).unwrap();
        }
        landed(&pull(&slot, &GIT));
        assert_eq!(head(&repo), up);
        assert_eq!(disk(&graph, "pages/b.md"), None, "{edited} {half_done}");
        assert_eq!(
            disk(&graph, "pages/b2.md").unwrap(),
            new,
            "{edited} {half_done}"
        );
        assert!(trashed(&graph, "pages", "b.md"), "{edited} {half_done}");
        assert_eq!(dirty(&repo), Vec::<String>::new());
    }
}

#[test]
fn q_git_barrier_syncs_paths_already_at_u() {
    test_hook::clear();
    let graph = Graph::new();
    let repo = repo(&graph);
    let slot = graph.slot();
    upstream(&repo, &[Edit::Write("pages/a.md", b"- theirs\n")]);
    test_hook::on_host(|_| Some((true, Err(ApplyRefusal::Uncertain))));
    assert!(matches!(pull(&slot, &GIT), PullOutcome::Incomplete(_)));
    test_hook::clear();
    test_hook::restart(&graph.root);
    let _ = tine_files::directory_durability::take_synced_directories();
    assert_eq!(landed(&pull(&slot, &GIT)), 0);
    let synced = tine_files::directory_durability::take_synced_directories();
    let pages = graph.root.join("pages");
    assert!(
        synced.iter().any(|d| d == &pages),
        "the skipped page's folder is made durable before the ref moves: {synced:?}"
    );
}

#[test]
fn q_git_refuses_by_name_before_writing() {
    let cases: Vec<(&str, Vec<Edit<'_>>, &str)> = vec![
        (
            "symlink",
            vec![Edit::Mode("pages/l.md", b"a.md", 0o120000)],
            "pages/l.md",
        ),
        (
            "mode",
            vec![Edit::Mode("pages/a.md", A_AT_H.as_bytes(), 0o100755)],
            "pages/a.md",
        ),
        (
            "file-to-folder",
            vec![
                Edit::Remove("pages/dup.md"),
                Edit::Write("pages/dup.md/x.md", b"- x\n"),
            ],
            "pages/dup.md/x.md",
        ),
    ];
    for (name, edits, path) in cases {
        test_hook::clear();
        let graph = Graph::new();
        let repo = repo(&graph);
        let slot = graph.slot();
        let h = head(&repo);
        // A second, ordinary change that must not be written either.
        let mut edits = edits;
        edits.push(Edit::Write("pages/b.md", b"- theirs\n"));
        upstream(&repo, &edits);
        let before = disk(&graph, "pages/b.md");
        let outcome = pull(&slot, &GIT);
        assert!(
            matches!(&outcome, PullOutcome::Refused { path: p, .. } if p == path),
            "{name}: {outcome:?}"
        );
        assert_eq!(head(&repo), h, "{name}");
        assert_eq!(disk(&graph, "pages/b.md"), before, "{name}");
    }
}

/// D-20261029-GT: another device's `logseq/.tine-*` files (an older Tine
/// committed its trash) are neither written nor a reason to refuse; the
/// rest of the pull lands. The index's own entries follow the pulled commit,
/// so nothing is staged after it (an ordinary `git commit` records nothing
/// of them); this device's own bytes survive; a no-op autocommit changes
/// nothing, and the next real change untracks them in a parent of its own.
#[test]
fn q_git_pull_skips_tine_own_paths_without_refusing() {
    test_hook::clear();
    let graph = Graph::new();
    let repo = repo(&graph);
    let slot = graph.slot();
    let added = "logseq/.tine-trash/pages/x.md";
    let gone = "logseq/.tine-trash/pages/gone.md";
    let mine = "logseq/.tine-trash/pages/mine.md";
    std::fs::create_dir_all(graph.root.join("logseq/.tine-trash/pages")).unwrap();
    std::fs::write(graph.root.join(mine), b"- this device\n").unwrap();
    let nothing_staged = |at: Oid, step: &str| {
        assert_eq!(
            index_tree(&repo),
            tree_of(&repo, at),
            "{step}: nothing staged"
        );
    };
    let h = head(&repo);
    // Incoming own adds, one where this device has other bytes, with a page.
    let u1 = upstream(
        &repo,
        &[
            Edit::Write(added, b"- x\n"),
            Edit::Write(gone, b"- gone\n"),
            Edit::Write(mine, b"- the laptop's\n"),
            Edit::Write("pages/b.md", b"- theirs\n"),
        ],
    );
    assert_eq!(
        pull(&slot, &GIT),
        PullOutcome::Landed {
            from: h,
            to: u1,
            written: 1,
            overtaken: vec![],
        }
    );
    nothing_staged(u1, "add");
    assert_eq!(disk(&graph, "pages/b.md"), at_u(&repo, u1, "pages/b.md"));
    assert_eq!(
        disk(&graph, added),
        None,
        "another device's trash is not written"
    );
    assert_eq!(disk(&graph, mine), Some(b"- this device\n".to_vec()));
    // An incoming own change and delete, with a page.
    let u2 = upstream(
        &repo,
        &[
            Edit::Write(added, b"- x, again\n"),
            Edit::Remove(gone),
            Edit::Write("pages/c.md", b"- new\n"),
        ],
    );
    assert_eq!(
        pull(&slot, &GIT),
        PullOutcome::Landed {
            from: u1,
            to: u2,
            written: 1,
            overtaken: vec![],
        }
    );
    nothing_staged(u2, "change and delete");
    assert_eq!(disk(&graph, added), None);
    assert_eq!(
        commit_now(&graph.root, "Tine: autosave", &GIT).unwrap(),
        Outcome::Clean
    );
    assert_eq!(head(&repo), u2);
    nothing_staged(u2, "no-op autocommit");
    // The next real change untracks them first, in a commit of its own.
    std::fs::write(graph.root.join("pages/b.md"), b"- mine\n").unwrap();
    let Outcome::Committed(real) = commit_now(&graph.root, "Tine: autosave", &GIT).unwrap() else {
        panic!("the edit is committed");
    };
    let real = repo.find_commit(real).unwrap();
    let untrack = real.parent(0).unwrap();
    assert_eq!(untrack.message().ok(), Some(UNTRACK_MESSAGE));
    assert_eq!(untrack.parent_id(0).unwrap(), u2);
    for path in [added, mine] {
        assert!(
            real.tree().unwrap().get_path(Path::new(path)).is_err(),
            "{path}"
        );
    }
    nothing_staged(real.id(), "after the untrack");
    assert_eq!(disk(&graph, mine), Some(b"- this device\n".to_vec()));
}

/// The own entries are part of the index published before the ref (P1): a
/// crash between the two resumes to the same consistent state.
#[test]
fn q_git_own_entries_resume_across_index_and_ref() {
    test_hook::clear();
    let graph = Graph::new();
    let repo = repo(&graph);
    let slot = graph.slot();
    let h = head(&repo);
    let own = "logseq/.tine-trash/pages/x.md";
    let up = upstream(
        &repo,
        &[
            Edit::Write(own, b"- x\n"),
            Edit::Write("pages/a.md", b"- theirs\n"),
        ],
    );
    test_hook::crash_at(Step::AfterIndex);
    assert!(matches!(pull(&slot, &GIT), PullOutcome::Incomplete(_)));
    assert_eq!(head(&repo), h);
    assert_eq!(index_tree(&repo), tree_of(&repo, up), "the index names U");
    test_hook::restart(&graph.root);
    remove_lock(&repo);
    assert_eq!(
        commit_now(&graph.root, "Tine: autosave", &GIT).unwrap(),
        Outcome::PullPending
    );
    assert_eq!(landed(&pull(&slot, &GIT)), 0);
    assert_eq!(head(&repo), up);
    assert_eq!(index_tree(&repo), tree_of(&repo, up), "nothing staged");
    assert_eq!(disk(&graph, own), None);
}

#[test]
fn q_git_ignored_local_file_in_the_way_refuses() {
    test_hook::clear();
    let graph = Graph::new();
    std::fs::write(graph.root.join(".gitignore"), "pages/ign.md\n").unwrap();
    let repo = repo(&graph);
    let slot = graph.slot();
    std::fs::write(graph.root.join("pages/ign.md"), "- mine, ignored\n").unwrap();
    upstream(&repo, &[Edit::Write("pages/ign.md", b"- theirs\n")]);
    let outcome = pull(&slot, &GIT);
    assert!(
        matches!(&outcome, PullOutcome::Refused { path, reason } if path == "pages/ign.md" && reason.contains("ignored")),
        "{outcome:?}"
    );
    assert_eq!(disk(&graph, "pages/ign.md").unwrap(), b"- mine, ignored\n");
}

#[test]
fn q_git_publication_is_remembered_before_host_returns() {
    test_hook::clear();
    let graph = Graph::new();
    std::fs::write(graph.root.join("pages/window.md"), "- old\n").unwrap();
    let page = PageId::from("pages/window.md");
    let old = graph.store.page(&page).unwrap().doc;
    let repo = repo(&graph);
    let slot = std::sync::Arc::new(graph.slot());
    let up = upstream(&repo, &[Edit::Write("pages/window.md", b"- theirs\n")]);
    let root = graph.root.clone();
    let window = slot.clone();
    test_hook::on_after_host(move || {
        // This is inside host_apply, before its caller can inspect disk.
        // Drive the same open/submit protocol as a window, saving back to H.
        crate::page_commands::with_host(&window, |host| {
            let session = serde_json::to_value(host.window_reloaded()).unwrap();
            let generation = session["session"].as_u64().unwrap();
            let id = session["nextId"].as_u64().unwrap();
            let opened = serde_json::to_value(host.open(generation, id, &page).unwrap()).unwrap();
            let version = host.read(&page).unwrap().revision.unwrap().1;
            host.submit(
                generation,
                id + 1,
                opened["key"].as_str().unwrap(),
                &old,
                version,
                None,
                &[tine_store::EditKind::SaveBlock],
            )
            .unwrap();
        })
        .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while std::fs::read(root.join("pages/window.md")).unwrap() != b"- old\n" {
            assert!(
                std::time::Instant::now() < deadline,
                "window undo did not save"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    });
    test_hook::crash_at(Step::BarrierFails);
    assert!(matches!(pull(&*slot, &GIT), PullOutcome::Incomplete(_)));
    assert_eq!(test_hook::applied(&graph.root), ["pages/window.md"]);
    landed(&pull(&*slot, &GIT));
    assert_eq!(head(&repo), up);
    assert_eq!(disk(&graph, "pages/window.md").unwrap(), b"- old\n");
}

#[test]
fn q_git_publication_after_uncertain_updates_the_retained_sink() {
    test_hook::clear();
    let graph = Graph::new();
    let repo = repo(&graph);
    let slot = graph.slot();
    let up = upstream(&repo, &[Edit::Write("pages/a.md", b"- theirs\n")]);
    let delayed = std::rc::Rc::new(std::cell::RefCell::new(None));
    let captured = delayed.clone();
    test_hook::on_host(move |op| {
        *captured.borrow_mut() = Some(op.clone());
        Some((false, Err(ApplyRefusal::Uncertain)))
    });
    assert!(matches!(pull(&slot, &GIT), PullOutcome::Incomplete(_)));
    assert!(test_hook::applied(&graph.root).is_empty());
    test_hook::clear();
    // Owner has returned; the original HostOp still owns its sink. The
    // store's late-slot test separately drives admitted work losing a caller.
    let op = delayed.borrow_mut().take().unwrap();
    crate::page_commands::with_host(&slot, |host| host.apply(op))
        .unwrap()
        .unwrap();
    assert_eq!(test_hook::applied(&graph.root), ["pages/a.md"]);
    std::fs::write(graph.root.join("pages/a.md"), A_AT_H).unwrap();
    landed(&pull(&slot, &GIT));
    assert_eq!(head(&repo), up);
    assert_eq!(disk(&graph, "pages/a.md").unwrap(), A_AT_H.as_bytes());
}

#[test]
fn q_git_pending_target_survives_refetch() {
    for undo in [false, true] {
        test_hook::clear();
        let graph = Graph::new();
        let repo = repo(&graph);
        let slot = graph.slot();
        let h = head(&repo);
        let u1 = upstream(&repo, &[Edit::Write("pages/a.md", b"- first\n")]);
        test_hook::crash_at(Step::BarrierFails);
        assert!(matches!(pull(&slot, &GIT), PullOutcome::Incomplete(_)));
        if undo {
            std::fs::write(graph.root.join("pages/a.md"), A_AT_H).unwrap();
        }
        let parent = repo.find_commit(u1).unwrap();
        // An empty-tree advance exercises undo; otherwise U2 changes the
        // same page again while the disk still holds U1.
        let edits = if undo {
            vec![]
        } else {
            vec![Edit::Write("pages/a.md", b"- second\n")]
        };
        let u2 = upstream_on(&repo, &parent, &edits);
        let auto = commit_now(&graph.root, "Tine: autosave", &GIT).unwrap();
        assert!(
            matches!(auto, Outcome::PullPending | Outcome::Clean),
            "{auto:?}"
        );
        assert_eq!(head(&repo), h);
        landed(&pull(&slot, &GIT));
        assert_eq!(head(&repo), u1, "finish the pending target first");
        assert_eq!(
            disk(&graph, "pages/a.md").unwrap(),
            if undo {
                A_AT_H.as_bytes()
            } else {
                b"- first\n"
            }
        );
        if !undo {
            landed(&pull(&slot, &GIT));
            assert_eq!(head(&repo), u2);
            assert_eq!(disk(&graph, "pages/a.md").unwrap(), b"- second\n");
        }
    }
}

/// A pending target the server's history no longer contains is forgotten:
/// what the pull wrote is kept as this device's commit, never overwritten.
#[test]
fn q_git_force_push_forgets_the_pending_target_and_keeps_its_text() {
    test_hook::clear();
    let graph = Graph::new();
    let repo = repo(&graph);
    let slot = graph.slot();
    let h = head(&repo);
    upstream(&repo, &[Edit::Write("pages/a.md", b"- first\n")]);
    test_hook::crash_at(Step::BarrierFails);
    assert!(matches!(pull(&slot, &GIT), PullOutcome::Incomplete(_)));
    upstream(&repo, &[Edit::Write("pages/a.md", b"- force pushed\n")]);
    let outcome = pull(&slot, &GIT);
    assert!(matches!(outcome, PullOutcome::Diverged(_)), "{outcome:?}");
    let tip = repo.find_commit(head(&repo)).unwrap();
    assert_eq!(tip.parent_id(0).unwrap(), h);
    assert_eq!(disk(&graph, "pages/a.md").unwrap(), b"- first\n");
    assert!(test_hook::applied(&graph.root).is_empty());
}

#[test]
fn q_git_case_only_rename_keeps_both_sides() {
    for folding in [false, true] {
        for edited in [false, true] {
            test_hook::clear();
            let graph = Graph::new();
            let repo = repo(&graph);
            let slot = graph.slot();
            let mut bytes = disk(&graph, "pages/a.md").unwrap();
            if edited {
                bytes.extend_from_slice(b"- extra\n");
            }
            let up = upstream(
                &repo,
                &[
                    Edit::Remove("pages/a.md"),
                    Edit::Write("pages/A.md", &bytes),
                ],
            );
            if folding {
                test_hook::simulate_folding();
                // As `git init` sets it on APFS and NTFS: libgit2's index
                // lookups then fold case (hosted macOS, run 40689517236).
                repo.config()
                    .unwrap()
                    .set_bool("core.ignorecase", true)
                    .unwrap();
            }
            test_hook::on_host(|op| {
                assert_eq!(
                    op.moves,
                    [(PageId::from("pages/A.md"), PageId::from("pages/a.md"))]
                );
                assert_eq!(op.pages.len(), 2, "never a source-only deletion");
                None
            });
            landed(&pull(&slot, &GIT));
            test_hook::clear();
            assert_eq!(head(&repo), up);
            assert_eq!(disk(&graph, "pages/A.md").unwrap(), bytes);
            let names: Vec<_> = std::fs::read_dir(graph.root.join("pages"))
                .unwrap()
                .map(|e| e.unwrap().file_name())
                .collect();
            assert!(names.contains(&"A.md".into()));
            assert!(!names.contains(&"a.md".into()));
            let mut index = repo.index().unwrap();
            index.read(true).unwrap();
            let staged: Vec<_> = index
                .iter()
                .map(|e| String::from_utf8(e.path).unwrap())
                .filter(|p| p.eq_ignore_ascii_case("pages/a.md"))
                .collect();
            assert_eq!(staged, ["pages/A.md"], "folding={folding} edited={edited}");
        }
    }
}

#[test]
fn q_git_all_planning_refusals_precede_page_writes() {
    for bad in ["logseq/config.edn", "pages/z.md"] {
        test_hook::clear();
        let graph = Graph::new();
        let repo = repo(&graph);
        let slot = graph.slot();
        upstream(
            &repo,
            &[
                Edit::Write("pages/a.md", b"- theirs\n"),
                Edit::Write(
                    bad,
                    if bad == "logseq/config.edn" {
                        b"{:pages-directory \"../outside\"}\n"
                    } else {
                        &[0xff]
                    },
                ),
            ],
        );
        let outcome = pull(&slot, &GIT);
        assert!(
            matches!(&outcome, PullOutcome::Refused { path, .. } if path == bad),
            "{outcome:?}"
        );
        assert_eq!(disk(&graph, "pages/a.md").unwrap(), A_AT_H.as_bytes());
        assert!(test_hook::applied(&graph.root).is_empty());
    }
}

#[test]
fn q_git_later_rename_planning_refusal_precedes_the_first_move() {
    test_hook::clear();
    let graph = Graph::new();
    std::fs::write(graph.root.join("pages/z.md"), "- unique z\n").unwrap();
    std::fs::write(graph.root.join("pages/z2.org"), "* twin\n").unwrap();
    graph.store.whole_graph().unwrap();
    let repo = repo(&graph);
    let slot = graph.slot();
    let b = disk(&graph, "pages/b.md").unwrap();
    upstream(
        &repo,
        &[
            Edit::Remove("pages/b.md"),
            Edit::Write("pages/b2.md", &b),
            Edit::Remove("pages/z.md"),
            Edit::Write("pages/z2.md", b"- unique z\n"),
        ],
    );
    let outcome = pull(&slot, &GIT);
    assert!(
        matches!(&outcome, PullOutcome::Refused { path, .. }
        if path == "pages/z2.md"),
        "{outcome:?}"
    );
    assert_eq!(disk(&graph, "pages/b.md").unwrap(), b);
    assert_eq!(disk(&graph, "pages/b2.md"), None);
}

#[test]
fn q_git_late_staged_refusal_names_partial_progress() {
    test_hook::clear();
    let graph = Graph::new();
    let repo = repo(&graph);
    let slot = graph.slot();
    let h = head(&repo);
    upstream(&repo, &[Edit::Write("pages/a.md", b"- theirs\n")]);
    let root = graph.root.clone();
    test_hook::on_before_lock(move || {
        let repo = Repository::open(root).unwrap();
        let mut index = repo.index().unwrap();
        index
            .add_frombuffer(&entry("pages/a.md", 0o100644), b"- foreign\n")
            .unwrap();
        index.write().unwrap();
    });
    for _ in 0..2 {
        let outcome = pull(&slot, &GIT);
        assert!(
            matches!(&outcome, PullOutcome::StoppedPartway { path, reason }
            if path == "pages/a.md" && reason.contains("files were already updated")),
            "{outcome:?}"
        );
        assert_eq!(head(&repo), h);
        assert_eq!(disk(&graph, "pages/a.md").unwrap(), b"- theirs\n");
    }
}

#[test]
fn q_git_checkout_race_is_diverged() {
    test_hook::clear();
    let graph = Graph::new();
    let repo = repo(&graph);
    let slot = graph.slot();
    let h = head(&repo);
    upstream(&repo, &[Edit::Write("pages/a.md", b"- theirs\n")]);
    repo.branch("other", &repo.find_commit(h).unwrap(), false)
        .unwrap();
    let root = graph.root.clone();
    test_hook::on_before_lock(move || {
        Repository::open(root)
            .unwrap()
            .set_head("refs/heads/other")
            .unwrap();
    });
    let outcome = pull(&slot, &GIT);
    assert!(matches!(outcome, PullOutcome::Diverged(_)), "{outcome:?}");
    assert_eq!(head(&repo), h);
    assert_eq!(disk(&graph, "pages/a.md").unwrap(), b"- theirs\n");
    assert!(matches!(pull(&slot, &GIT), PullOutcome::Diverged(_)));
}

#[test]
fn q_git_pull_inside_a_bigger_work_tree_refuses() {
    test_hook::clear();
    let graph = Graph::new();
    let outer = graph.root.parent().unwrap();
    let repo = Repository::init(outer).unwrap();
    {
        let mut config = repo.config().unwrap();
        config.set_str("user.name", "Martin").unwrap();
        config.set_str("user.email", "martin@example.org").unwrap();
    }
    commit_all(&repo, "initial");
    let outcome = pull(&graph.slot(), &GIT);
    assert_eq!(outcome.code(), "refused", "{outcome:?}");
}

/// Review of 6fb074e9f: the resume test (s3.7 P3) leaves out exactly the
/// temp names Tine writes. Beside a half-applied pull, each of those keeps the
/// autocommit deferred; a user's file that only looks like one is a local
/// change, so the autocommit is not deferred.
#[test]
fn q_git_resume_test_leaves_out_exactly_tines_temp_names() {
    use tine_files::atomic_file::{tine_temp_names, TEMP_LOOK_ALIKES};
    use tine_owner::git_autocommit::open_checked;
    use tine_owner::git_pull::defers_autocommit;
    test_hook::clear();
    let graph = Graph::new();
    let repo = repo(&graph);
    let slot = graph.slot();
    let up = upstream(
        &repo,
        &[
            Edit::Write("pages/a.md", b"- theirs\n"),
            Edit::Write("assets/n.txt", b"note\n"),
        ],
    );
    test_hook::crash_at(Step::AfterPages);
    assert!(matches!(pull(&slot, &GIT), PullOutcome::Incomplete(_)));
    let _ = std::fs::remove_file(repo.path().join("index.lock"));
    test_hook::restart(&graph.root);
    let deferred = || defers_autocommit(&open_checked(&graph.root, &GIT).unwrap());
    assert!(deferred(), "the half-applied pull alone defers");

    let tine: Vec<_> = tine_temp_names("a.md")
        .iter()
        .map(|name| graph.root.join("pages").join(name))
        .collect();
    for path in &tine {
        std::fs::write(path, b"half a save").unwrap();
    }
    assert!(
        deferred(),
        "a temp Tine writes was taken for a local change"
    );
    for name in TEMP_LOOK_ALIKES {
        let path = graph.root.join("pages").join(name);
        std::fs::write(&path, b"the user's").unwrap();
        assert!(!deferred(), "{name} was left out of the resume test");
        std::fs::remove_file(&path).unwrap();
    }
    for path in &tine {
        std::fs::remove_file(path).unwrap();
    }
    landed(&pull(&slot, &GIT));
    assert_eq!(head(&repo), up);
}

/// Review of c897398d8, B1: a temp an older Tine committed, still on disk, in
/// an otherwise clean checkout. The remote edits a page; the pull fast-forwards
/// with no local commit before it (the pre-pull autocommit used to remove the
/// temp in a commit of its own, and the pull then reported Diverged).
#[test]
fn a_tracked_tine_temp_still_on_disk_lets_a_clean_checkout_fast_forward() {
    const TEMPS: &[&str] = &[
        "assets/.a.png.4242.21.capture.tmp",
        "pages/.a.md.4242.17.tmp",
        "assets/.tine-tx-1759000000000-1.tmp",
    ];
    test_hook::clear();
    let graph = Graph::new();
    for path in TEMPS {
        let full = graph.root.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, b"half a save").unwrap();
    }
    let repo = repo(&graph);
    let slot = graph.slot();
    let up = upstream(&repo, &[Edit::Write("pages/a.md", b"- theirs\n")]);
    landed(&pull(&slot, &GIT));
    assert_eq!(
        head(&repo),
        up,
        "a local commit came before the fast-forward"
    );
    assert_eq!(disk(&graph, "pages/a.md").unwrap(), b"- theirs\n");
    for path in TEMPS {
        assert_eq!(disk(&graph, path).unwrap(), b"half a save", "{path}");
    }
}

/// Model check of c897398d8: the remote deletes a temp an older Tine
/// committed, and the pull stops after deleting it, before `HEAD` moves. The
/// next autocommit defers (the deletion is the pull's progress, not a local
/// change) and the retried pull lands on `U` with no local deletion commit.
#[test]
fn an_interrupted_pull_that_deleted_a_tracked_tine_temp_resumes() {
    const TEMP: &str = "assets/.a.png.4242.21.capture.tmp";
    for step in [Step::AfterBarrier, Step::AfterIndex] {
        test_hook::clear();
        let graph = Graph::new();
        std::fs::create_dir_all(graph.root.join("assets")).unwrap();
        std::fs::write(graph.root.join(TEMP), b"half a save").unwrap();
        let repo = repo(&graph);
        let slot = graph.slot();
        let h = head(&repo);
        let up = upstream(&repo, &[Edit::Remove(TEMP)]);
        test_hook::crash_at(step);
        assert!(
            matches!(pull(&slot, &GIT), PullOutcome::Incomplete(_)),
            "{step:?}"
        );
        assert_eq!(disk(&graph, TEMP), None, "{step:?}: the pull deleted it");
        assert_eq!(head(&repo), h, "{step:?}");
        let _ = std::fs::remove_file(repo.path().join("index.lock"));
        test_hook::restart(&graph.root);
        assert_eq!(
            commit_now(&graph.root, "Tine: autosave", &GIT).unwrap(),
            Outcome::PullPending,
            "{step:?}: the pull's own deletion was taken for a local change"
        );
        assert_eq!(head(&repo), h, "{step:?}");
        landed(&pull(&slot, &GIT));
        assert_eq!(head(&repo), up, "{step:?}");
    }
}

/// The resume rule alone (model check of c897398d8), from the state an
/// interrupted pull leaves: `H` tracks a temp, `U` deletes it, the file is
/// gone from disk, `HEAD` and the index are still at `H`. The deletion is the
/// pull's progress: the autocommit defers. The same deletion with no pull
/// pending is the user's, committed like any deletion.
#[test]
fn the_resume_test_counts_a_pulled_temp_deletion_as_progress() {
    const TEMP: &str = "assets/.a.png.4242.21.capture.tmp";
    for pending in [true, false] {
        test_hook::clear();
        let graph = Graph::new();
        std::fs::create_dir_all(graph.root.join("assets")).unwrap();
        std::fs::write(graph.root.join(TEMP), b"half a save").unwrap();
        let repo = repo(&graph);
        let h = head(&repo);
        if pending {
            upstream(&repo, &[Edit::Remove(TEMP)]);
        }
        std::fs::remove_file(graph.root.join(TEMP)).unwrap();
        let outcome = commit_now(&graph.root, "Tine: autosave", &GIT).unwrap();
        if pending {
            assert_eq!(outcome, Outcome::PullPending);
            assert_eq!(head(&repo), h);
        } else {
            assert!(matches!(outcome, Outcome::Committed(_)), "{outcome:?}");
            assert!(tree_of(&repo, head(&repo)) != tree_of(&repo, h));
        }
    }
}

/// A pulled file whose `title::` another page holds still lands: only a page
/// the user makes is refused a taken title.
#[test]
fn a_pulled_file_with_a_taken_title_lands() {
    test_hook::clear();
    let graph = Graph::new();
    std::fs::write(graph.root.join("pages/Owner.md"), "title:: Taken\n\n- x\n").unwrap();
    graph.store.whole_graph().unwrap();
    let repo = repo(&graph);
    let slot = graph.slot();
    let body = b"title:: Taken\n\n- theirs\n";
    upstream(&repo, &[Edit::Write("pages/Arrived.md", body)]);
    landed(&pull(&slot, &GIT));
    assert_eq!(disk(&graph, "pages/Arrived.md").unwrap(), body);
}
