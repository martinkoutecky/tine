use crate::owner::GIT;
use std::fs;
use std::path::Path;
use tine_engine::WriteEngine;
use tine_owner::git_autocommit::{commit_now, test_hooks, GitSettings, Outcome, Policy, MESSAGE};
use tine_owner::git_ignore_setup::prepare_git_ignore;

#[path = "../../../crates/tine-owner/src/git_autocommit_tests/fixture.rs"]
mod fixtures;
use fixtures::*;

const BOTH: [&str; 3] = [".syncthing.*", "logseq/.tine-*", "logseq/.recycle"];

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
            prepare_git_ignore(
                &store,
                &f.work,
                &crate::state::first_key(&f.work),
                Some(&app_data),
                &GIT
            )
            .unwrap(),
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
        commit_now(&f.work, MESSAGE, &GIT).unwrap();
        assert_eq!(at_head(&f.repo, ".gitignore"), Some(expected.clone()));
        assert_eq!(at_head(&f.repo, "pages/.syncthing.a.md.tmp"), None);
        assert_eq!(at_head(&f.repo, "logseq/.tine-trash/pages/x__a.md"), None);
        assert_eq!(
            at_head(&f.repo, "pages/a.sync-conflict-20261026-device.md").as_deref(),
            Some("- conflict\n")
        );
        assert!(prepare_git_ignore(
            &store,
            &f.work,
            &crate::state::first_key(&f.work),
            Some(&app_data),
            &GIT
        )
        .unwrap()
        .is_empty());
        assert_eq!(
            fs::read_to_string(f.work.join(".gitignore")).unwrap(),
            expected
        );
        assert_eq!(commit_now(&f.work, MESSAGE, &GIT).unwrap(), Outcome::Clean);

        write(&f.work, ".gitignore", "# user removed the rules\n");
        drop(store);
        let reopened = tine_store::Store::open(&f.work, Default::default())
            .unwrap()
            .0;
        assert!(prepare_git_ignore(
            &reopened,
            &f.work,
            &crate::state::first_key(&f.work),
            Some(&app_data),
            &GIT
        )
        .unwrap()
        .is_empty());
        assert_eq!(
            fs::read_to_string(f.work.join(".gitignore")).unwrap(),
            "# user removed the rules\n"
        );
        // Without the rule Tine's own files still stay out of its commits.
        write(&f.work, "pages/a.md", "- a2\n");
        commit_now(&f.work, MESSAGE, &GIT).unwrap();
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
        crate::settings::set_notice_at(
            &app_data,
            &crate::state::first_key(&f.work),
            "git-syncthing-ignore-checked",
            true,
        )
        .unwrap();
        let store = tine_store::Store::open(&f.work, Default::default())
            .unwrap()
            .0;
        assert_eq!(
            prepare_git_ignore(
                &store,
                &f.work,
                &crate::state::first_key(&f.work),
                Some(&app_data),
                &GIT
            )
            .unwrap(),
            ["logseq/.tine-*", "logseq/.recycle"]
        );
        assert_eq!(
            fs::read_to_string(f.work.join(".gitignore")).unwrap(),
            format!("{gitignore}logseq/.tine-*\nlogseq/.recycle\n")
        );
        assert!(prepare_git_ignore(
            &store,
            &f.work,
            &crate::state::first_key(&f.work),
            Some(&app_data),
            &GIT
        )
        .unwrap()
        .is_empty());
    }
}

#[test]
fn ignore_lines_use_git_rules_and_only_write_the_nested_graph() {
    // (the parent's rule, the lines the nested graph's own .gitignore gets)
    for (rule, added) in [
        (
            Some(".syncthing.*\n"),
            vec!["logseq/.tine-*", "logseq/.recycle"],
        ),
        (Some(".*\n"), vec![]),
        (
            Some("**/logseq/.tine-*\n"),
            vec![".syncthing.*", "logseq/.recycle"],
        ),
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
            prepare_git_ignore(
                &store,
                &root,
                &crate::state::first_key(&root),
                Some(&app_data),
                &GIT
            )
            .unwrap(),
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
        assert!(prepare_git_ignore(
            &store,
            &root,
            &crate::state::first_key(&root),
            Some(&app_data),
            &GIT
        )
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
    let original = ".syncthing.*\nlogseq/.tine-*\nlogseq/.recycle\n!logseq/.tine-trash/\n!logseq/.tine-trash/**\n";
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
        prepare_git_ignore(
            &store,
            &f.work,
            &crate::state::first_key(&f.work),
            Some(&app_data),
            &GIT
        )
        .unwrap(),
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
    let (lines, _) = prepare_git_ignore(
        &store,
        &f.work,
        &crate::state::first_key(&f.work),
        Some(&app_data),
        &GIT,
    )
    .unwrap_err();
    assert_eq!(lines, BOTH);
    write(&f.work, "pages/.syncthing.a.md.tmp", "partial");
    write(&f.work, "logseq/.tine-trash/pages/x__a.md", "- trashed\n");
    write(
        &f.work,
        "pages/a.sync-conflict-20261026-device.md",
        "- conflict\n",
    );
    commit_now(&f.work, MESSAGE, &GIT).unwrap();
    assert_eq!(at_head(&f.repo, "pages/.syncthing.a.md.tmp"), None);
    assert_eq!(at_head(&f.repo, "logseq/.tine-trash/pages/x__a.md"), None);
    assert_eq!(
        at_head(&f.repo, "pages/a.sync-conflict-20261026-device.md").as_deref(),
        Some("- conflict\n")
    );
    fs::remove_dir(f.work.join(".gitignore")).unwrap();
    assert!(prepare_git_ignore(
        &store,
        &f.work,
        &crate::state::first_key(&f.work),
        Some(&app_data),
        &GIT
    )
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
    assert!(prepare_git_ignore(
        &store,
        &f.work,
        &crate::state::first_key(&f.work),
        Some(&app_data),
        &GIT
    )
    .is_err());
    assert!(!f.work.join(".gitignore").exists());
    let (lines, _) = prepare_git_ignore(
        &store,
        &f.work,
        &crate::state::first_key(&f.work),
        None,
        &GIT,
    )
    .unwrap_err();
    assert_eq!(lines, BOTH, "without app data every line is named");
    assert!(!f.work.join(".gitignore").exists());
}

#[test]
fn root_gitignore_keeps_the_non_page_revision_and_target_guards() {
    use tine_engine::{Content, TxOutcome};
    use tine_names::FileId;
    use tine_store::Why;
    let f = fixture(&[("pages/a.md", "- a\n")]);
    let store = tine_store::Store::open(&f.work, Default::default())
        .unwrap()
        .0;
    let id = FileId::from(".gitignore".to_owned());
    assert!(store.as_page(&id).is_none());
    let tx = store
        .transaction(None)
        .create(&id, Content::Bytes(b"# original\n".to_vec()));
    assert!(matches!(tx.commit(), TxOutcome::Committed { .. }));
    let (_, base) = store.read(&id, None).unwrap();
    write(&f.work, ".gitignore", "# outside edit\n");
    let tx = store
        .transaction(None)
        .replace(&id, base, b"# stale append\n.syncthing.*\n".to_vec());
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
    let tx = store
        .transaction(None)
        .create(&id, Content::Bytes(b"# overwrite\n".to_vec()));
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
    assert!(prepare_git_ignore(
        &store,
        &f.work,
        &crate::state::first_key(&f.work),
        Some(&f._dir.path().join("device")),
        &GIT
    )
    .is_err());
    assert_eq!(fs::read_to_string(outside).unwrap(), "# outside\n");
}

/// A stale page deletion deleted nothing: like a failed operation it leaves
/// only the first commit, so an edit landing meanwhile is not committed
/// under the deletion's message.
#[test]
fn a_stale_page_deletion_leaves_only_the_first_commit() {
    use tine_pagehost::PageOperation;
    let f = fixture(&[("pages/a.md", "- a\n")]);
    let _worker = test_hooks::configured_worker(
        &f.work,
        GitSettings {
            policy: Policy::Commit,
            interval: std::time::Duration::from_secs(600),
        },
    );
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
}

/// A read-only or owner-lock-refused page deletion deleted nothing: like a
/// stale or failed operation it leaves only the first commit, so an edit
/// landing meanwhile is not committed under the deletion's message.
#[test]
fn a_read_only_or_unowned_page_deletion_leaves_only_the_first_commit() {
    use tine_pagehost::PageOperation;
    for outcome in [PageOperation::ReadOnly, PageOperation::NoOwnerLock] {
        let f = fixture(&[("pages/a.md", "- a\n")]);
        let _worker = test_hooks::configured_worker(
            &f.work,
            GitSettings {
                policy: Policy::Commit,
                interval: std::time::Duration::from_secs(600),
            },
        );
        write(&f.work, "pages/a.md", "- pending\n");
        let deleted = crate::page_commands::around_delete(
            &f.work,
            || "Delete page \"a\"".into(),
            || {
                write(&f.work, "pages/a.md", "- edited meanwhile\n");
                Ok(outcome)
            },
            || panic!("an unchanged deletion deleted nothing"),
        );
        assert_eq!(deleted, Ok(outcome));
        assert_eq!(head(&f.repo).message().ok(), Some(MESSAGE));
        assert_eq!(
            at_head(&f.repo, "pages/a.md").as_deref(),
            Some("- pending\n")
        );
    }
}

/// F4: an existing autocommit graph that already handled `.syncthing.*` and
/// `logseq/.tine-*` receives only `logseq/.recycle` on upgrade, and the setup
/// reports `["logseq/.recycle"]` so the toast and Settings status name only it.
#[test]
fn upgraded_autocommit_graph_gets_only_the_recycle_ignore_line() {
    let f = fixture(&[("pages/a.md", "- a\n")]);
    write(&f.work, ".gitignore", ".syncthing.*\nlogseq/.tine-*\n");
    let app_data = f._dir.path().join("device");
    (GIT.set_notice)(
        &app_data,
        &crate::state::first_key(&f.work),
        "git-syncthing-ignore-checked",
        true,
    )
    .unwrap();
    (GIT.set_notice)(
        &app_data,
        &crate::state::first_key(&f.work),
        "git-tine-own-ignore-checked",
        true,
    )
    .unwrap();
    let store = tine_store::Store::open(&f.work, Default::default())
        .unwrap()
        .0;
    assert_eq!(
        prepare_git_ignore(
            &store,
            &f.work,
            &crate::state::first_key(&f.work),
            Some(&app_data),
            &GIT
        )
        .unwrap(),
        vec!["logseq/.recycle"]
    );
    assert_eq!(
        fs::read_to_string(f.work.join(".gitignore")).unwrap(),
        ".syncthing.*\nlogseq/.tine-*\nlogseq/.recycle\n"
    );
    assert!(f
        .repo
        .status_should_ignore(Path::new("logseq/.recycle/123__pages_a.md"))
        .unwrap());
    assert!(prepare_git_ignore(
        &store,
        &f.work,
        &crate::state::first_key(&f.work),
        Some(&app_data),
        &GIT
    )
    .unwrap()
    .is_empty());
}
