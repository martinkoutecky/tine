use std::fs;
use std::path::{Path, PathBuf};
use tine_names::{PageKind, Request};
use tine_ops::pages;
use tine_store::Store;

/// Renames are the page host's (STEP3 §7): each runs through a host started
/// for it under its own app data, as the app's graph binding runs one.
fn hosted<T>(
    store: &std::sync::Arc<tine_store::Store>,
    run: impl FnOnce(&tine_store::PageHost) -> T,
) -> T {
    let app_data = tempfile::tempdir().unwrap();
    let host = tine_store::PageHost::start_for_tests(store, app_data.path()).unwrap();
    run(&host)
}

fn fixture(label: &str) -> (PathBuf, std::sync::Arc<Store>) {
    let root = crate::test_support::fresh_dir(&format!("tine-client-{label}-"));
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::create_dir_all(root.join("assets")).unwrap();
    let store = std::sync::Arc::new(Store::open(&root, Default::default()).unwrap().0);
    (root, store)
}
fn put(root: &Path, rel: &str, body: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

#[test]
fn ambiguous_rename_names_conflicting_files_and_keeps_them_unchanged() {
    let _integration_guard = crate::integration_lock();
    for (label, other, body, old) in [
        (
            "case",
            "pages/marketing box.md",
            "- second\n",
            "Marketing Box",
        ),
        (
            "subfolder",
            "pages/copy/Marketing Box.md",
            "- second\n",
            "Marketing Box",
        ),
        (
            "title",
            "pages/Physical.md",
            "title:: Marketing Box\n\n- second\n",
            "Marketing Box",
        ),
        (
            "namespace",
            "pages/copy/Child.md",
            "title:: Marketing Box/Child\n\n- second\n",
            "Marketing Box",
        ),
    ] {
        let (root, _) = fixture(&format!("duplicate-rename-{label}"));
        if label == "namespace" {
            put(&root, "pages/Marketing Box.md", "- parent\n");
        }
        let first = if label == "namespace" {
            "pages/Marketing Box%2FChild.md"
        } else {
            "pages/Marketing Box.md"
        };
        put(&root, first, "- first\n");
        put(&root, other, body);
        if label == "case" && fs::read_dir(root.join("pages")).unwrap().count() < 2 {
            // A case-insensitive filesystem (Windows, default macOS) holds
            // one file for both spellings, so there is no duplicate.
            continue;
        }
        let store = std::sync::Arc::new(Store::open(&root, Default::default()).unwrap().0);
        let error = hosted(&store, |host| {
            pages::rename_page_expected(&store, host, old, "Internal Tools", None)
        })
        .err()
        .unwrap_or_else(|| panic!("{label}: duplicate identity must still refuse the rename"));
        assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
        let message = error.to_string();
        assert!(message.contains(first), "{label}: {message}");
        assert!(message.contains(other), "{label}: {message}");
        assert!(
            message.contains("merge") && message.contains("remove"),
            "{message}"
        );
        assert!(
            !message.contains(root.to_str().unwrap()),
            "only graph-relative paths: {message}"
        );
        assert_eq!(fs::read_to_string(root.join(first)).unwrap(), "- first\n");
        assert_eq!(fs::read_to_string(root.join(other)).unwrap(), body);
        assert!(!root.join("pages/Internal Tools.md").exists());
    }
}

#[test]
fn title_owned_rename_rebinds_identity_and_plain_rename_keeps_lookup() {
    let _integration_guard = crate::integration_lock();
    for (label, physical, source) in [
        (
            "title",
            "Physical",
            "title:: Effective\n\n- [[Effective]] body\n",
        ),
        (
            "title-matched",
            "Effective",
            "title:: Effective\n\n- [[Effective]] body\n",
        ),
        ("plain", "Physical", "- [[Physical]] body\n"),
    ] {
        let (root, _) = fixture(&format!("rename-identity-{label}"));
        put(&root, &format!("pages/{physical}.md"), source);
        put(
            &root,
            "pages/Ref.md",
            if label != "plain" {
                "- [[Effective]]\n"
            } else {
                "- [[Physical]]\n"
            },
        );
        let store = std::sync::Arc::new(Store::open(&root, Default::default()).unwrap().0);
        let old = if label != "plain" {
            "Effective"
        } else {
            "Physical"
        };
        hosted(&store, |host| {
            pages::rename_page_expected(
                &store,
                host,
                old,
                "Renamed",
                Some(&format!("pages/{physical}.md")),
            )
        })
        .unwrap();
        assert!(!root.join(format!("pages/{physical}.md")).exists());
        let moved = root.join("pages/Renamed.md");
        assert!(moved.exists());
        let bytes = fs::read_to_string(&moved).unwrap();
        if label != "plain" {
            assert_eq!(bytes, "title:: Renamed\n\n- [[Renamed]] body\n");
        } else {
            assert_eq!(bytes, "- [[Renamed]] body\n");
        }
        assert_eq!(
            fs::read_to_string(root.join("pages/Ref.md")).unwrap(),
            "- [[Renamed]]\n"
        );
        let graph = store.whole_graph().unwrap();
        assert!(matches!(
            graph.resolve(Request::legacy("Renamed", PageKind::Page)),
            tine_names::Resolved::Existing { .. }
        ));
        assert!(matches!(
            graph.resolve(Request::legacy(old, PageKind::Page)),
            tine_names::Resolved::Absent { .. }
        ));
    }
}

/// Batch 11 follow-up: an Org page named by its `#+TITLE:` directive (either
/// case) or a `:title:` drawer property is renamed like a Markdown `title::`
/// page. The directive keeps its own spelling; only the name changes. Master
/// leaves the old directive, so the moved page keeps its old name and every
/// rewritten `[[Renamed]]` dangles (receipt 12B, differential).
#[test]
fn org_title_directive_rename_rebinds_identity() {
    let _integration_guard = crate::integration_lock();
    for (label, before, after) in [
        (
            "upper",
            "#+TITLE: Effective\n\n* [[Effective]] body\n",
            "#+TITLE: Renamed\n\n* [[Renamed]] body\n",
        ),
        (
            "lower",
            "#+title:  Effective\r\n* [[Effective]] body\r\n",
            "#+title:  Renamed\r\n* [[Renamed]] body\r\n",
        ),
        (
            "drawer",
            ":PROPERTIES:\n:title: Effective\n:END:\n* [[Effective]] body\n",
            ":PROPERTIES:\n:title: Renamed\n:END:\n* [[Renamed]] body\n",
        ),
        (
            "custom",
            "#+TITLE: Effective\n#+AUTHOR: me\n* body\n",
            "#+TITLE: Renamed\n#+AUTHOR: me\n* body\n",
        ),
    ] {
        for physical in ["Physical", "Effective"] {
            let (root, _) = fixture(&format!("rename-org-title-{label}"));
            let source = format!("pages/{physical}.org");
            put(&root, &source, before);
            put(&root, "pages/Ref.md", "- [[Effective]]\n");
            let store = std::sync::Arc::new(Store::open(&root, Default::default()).unwrap().0);
            hosted(&store, |host| {
                pages::rename_page_expected(&store, host, "Effective", "Renamed", Some(&source))
            })
            .unwrap();
            assert!(!root.join(&source).exists(), "{label}");
            assert_eq!(
                fs::read_to_string(root.join("pages/Renamed.org")).unwrap(),
                after,
                "{label}"
            );
            assert_eq!(
                fs::read_to_string(root.join("pages/Ref.md")).unwrap(),
                "- [[Renamed]]\n"
            );
            let graph = store.whole_graph().unwrap();
            assert!(
                matches!(
                    graph.resolve(Request::legacy("Renamed", PageKind::Page)),
                    tine_names::Resolved::Existing { .. }
                ),
                "{label}"
            );
            assert!(
                matches!(
                    graph.resolve(Request::legacy("Effective", PageKind::Page)),
                    tine_names::Resolved::Absent { .. }
                ),
                "{label}"
            );
        }
    }
}

/// An Org title that names something other than the page being moved is user
/// content: a rename of a different page never rewrites it.
#[test]
fn org_title_naming_another_page_is_left_alone() {
    let _integration_guard = crate::integration_lock();
    let (root, _) = fixture("rename-org-title-other");
    put(
        &root,
        "pages/Other.org",
        "#+TITLE: Other\n* see [[Effective]]\n",
    );
    put(&root, "pages/Effective.md", "- body\n");
    let store = std::sync::Arc::new(Store::open(&root, Default::default()).unwrap().0);
    hosted(&store, |host| {
        pages::rename_page_expected(&store, host, "Effective", "Renamed", None)
    })
    .unwrap();
    assert_eq!(
        fs::read_to_string(root.join("pages/Other.org")).unwrap(),
        "#+TITLE: Other\n* see [[Renamed]]\n"
    );
}

/// An imported Org page Tine cannot reproduce byte-for-byte keeps its bytes:
/// rebinding its `#+TITLE:` would rewrite it, so the rename refuses and
/// nothing moves (storage contract, `rewrite_move::ReadOnly`).
#[test]
fn org_title_rename_refuses_a_page_that_does_not_round_trip() {
    let _integration_guard = crate::integration_lock();
    let (root, _) = fixture("rename-org-title-readonly");
    let source = "#+TITLE: Effective\n* Parent\n*** child\n";
    put(&root, "pages/Physical.org", source);
    let store = std::sync::Arc::new(Store::open(&root, Default::default()).unwrap().0);
    let error = hosted(&store, |host| {
        pages::rename_page_expected(&store, host, "Effective", "Renamed", None)
    })
    .expect_err("a non-round-tripping Org title must not be rewritten");
    assert_eq!(
        pages::RewriteBlocked::of(&error),
        Some(&pages::RewriteBlocked::ReadOnlyOrg {
            file: "pages/Physical.org".into()
        })
    );
    assert_eq!(
        fs::read_to_string(root.join("pages/Physical.org")).unwrap(),
        source
    );
    assert!(!root.join("pages/Renamed.org").exists());
}

/// og-surface row 6: an interrupted rename. The physical move to `New.md`
/// already happened (a crash after the rename, before the title rewrite), so
/// the page named `Old` by its `title::` already sits in the destination
/// file. A retried rename completes in place: the own title and every
/// reference rebind, and the file is not moved or duplicated.
#[test]
fn a_rename_whose_move_already_happened_rebinds_the_title_in_place() {
    let _integration_guard = crate::integration_lock();
    let (root, _) = fixture("rename-interrupted");
    put(&root, "pages/New.md", "title:: Old\n\n- [[Old]] body\n");
    put(&root, "pages/Ref.md", "- [[Old]]\n");
    let store = std::sync::Arc::new(Store::open(&root, Default::default()).unwrap().0);
    hosted(&store, |host| {
        pages::rename_page_expected(&store, host, "Old", "New", Some("pages/New.md"))
    })
    .unwrap();
    assert_eq!(
        fs::read_to_string(root.join("pages/New.md")).unwrap(),
        "title:: New\n\n- [[New]] body\n"
    );
    assert_eq!(
        fs::read_to_string(root.join("pages/Ref.md")).unwrap(),
        "- [[New]]\n"
    );
    let graph = store.whole_graph().unwrap();
    assert!(matches!(
        graph.resolve(Request::legacy("New", PageKind::Page)),
        tine_names::Resolved::Existing { .. }
    ));
    assert!(matches!(
        graph.resolve(Request::legacy("Old", PageKind::Page)),
        tine_names::Resolved::Absent { .. }
    ));
}
