//! GH #620: deletion is idempotent after an honest external-file removal.
//! The identity checks run before the page host's deletion and bind it to
//! the bytes they read (`pages::delete_page_expected`, Q-P2b-5).
use std::fs;
use std::sync::Arc;
use tine_names::{PageId, PageKind};
use tine_ops::pages;
use tine_pagehost::{PageHost, PageOperation};
use tine_store::Store;

fn fixture(files: &[(&str, &str)]) -> (tempfile::TempDir, Arc<Store>) {
    let root = tempfile::tempdir().unwrap();
    for dir in ["pages", "journals", "logseq"] {
        fs::create_dir_all(root.path().join(dir)).unwrap();
    }
    for (path, bytes) in files {
        fs::write(root.path().join(path), bytes).unwrap();
    }
    let store = Arc::new(Store::open(root.path(), Default::default()).unwrap().0);
    store.whole_graph().unwrap();
    (root, store)
}

/// The window's `page_delete`: a fresh host and session per call, as after a
/// restart. Returns the operation the checks handed the host, or their error.
fn delete(
    store: &Arc<Store>,
    name: &str,
    kind: PageKind,
    expected_path: Option<&str>,
) -> std::io::Result<PageOperation> {
    let app_data = tempfile::tempdir().unwrap();
    let host = PageHost::start_for_tests(store, app_data.path()).unwrap();
    let session = serde_json::to_value(host.window_reloaded()).unwrap()["session"]
        .as_u64()
        .unwrap();
    pages::delete_page_expected(store, &host, session, name, kind, expected_path)
}

#[test]
fn delete_after_external_removal_accepts_the_displayed_path_without_writes() {
    let _integration_guard = crate::integration_lock();
    for (name, path, kind) in [
        (
            "Example/Namespace",
            "pages/Example%2FNamespace.md",
            PageKind::Page,
        ),
        ("Oct 1st, 2026", "journals/2026_10_01.md", PageKind::Journal),
    ] {
        let (root, store) = fixture(&[(path, "- displayed body\n"), ("pages/Kept.md", "- kept\n")]);
        fs::remove_file(root.path().join(path)).unwrap();
        store.refresh(tine_store::Depth::Stamps).unwrap();
        assert_eq!(
            delete(&store, name, kind, Some(path)).unwrap(),
            PageOperation::Applied
        );
        // Repeated Delete and restart are equally harmless; no trash or page is created.
        assert_eq!(
            delete(&store, name, kind, Some(path)).unwrap(),
            PageOperation::Applied
        );
        drop(store);
        let reopened = Arc::new(Store::open(root.path(), Default::default()).unwrap().0);
        assert_eq!(
            delete(&reopened, name, kind, Some(path)).unwrap(),
            PageOperation::Applied
        );
        assert!(!root.path().join(path).exists());
        assert!(!root.path().join("logseq/.recycle").exists());
        assert_eq!(
            fs::read(root.path().join("pages/Kept.md")).unwrap(),
            b"- kept\n"
        );
        let address = match kind {
            PageKind::Page => tine_names::persisted_page(name),
            PageKind::Journal => tine_names::persisted_journal(name),
        };
        assert!(reopened.page_named(&address).unwrap().is_none());
    }
}

#[test]
fn absent_identity_does_not_trash_a_live_file_with_a_changed_title() {
    let _integration_guard = crate::integration_lock();
    let bytes = "title:: Someone Else\n\n- external editor content\n";
    let (root, store) = fixture(&[("pages/Old.md", bytes)]);
    assert_eq!(
        delete(&store, "Old", PageKind::Page, Some("pages/Old.md")).unwrap(),
        PageOperation::Stale
    );
    assert_eq!(
        fs::read_to_string(root.path().join("pages/Old.md")).unwrap(),
        bytes
    );
}

#[test]
fn removed_file_does_not_authorize_deleting_a_replacement_claimant() {
    let _integration_guard = crate::integration_lock();
    let (root, store) = fixture(&[("pages/Replacement.md", "title:: Old\n\n- replacement\n")]);
    assert_eq!(
        delete(&store, "Old", PageKind::Page, Some("pages/Old.md")).unwrap(),
        PageOperation::Stale
    );
    assert_eq!(
        fs::read(root.path().join("pages/Replacement.md")).unwrap(),
        b"title:: Old\n\n- replacement\n"
    );
}

#[test]
fn confirming_no_file_keeps_a_new_claimant_and_its_text() {
    let _integration_guard = crate::integration_lock();
    for (name, kind, path, original, incoming) in [
        (
            "Notes",
            PageKind::Page,
            "pages/Notes.md",
            None,
            "- new note\n",
        ),
        (
            "Notes",
            PageKind::Page,
            "pages/Imported.md",
            Some("- old title\n"),
            "title:: Notes\n\n- renamed externally\n",
        ),
        (
            "Oct 1st, 2026",
            PageKind::Journal,
            "journals/2026_10_01.md",
            None,
            "- new journal entry\n",
        ),
    ] {
        let files: Vec<_> = original.into_iter().map(|text| (path, text)).collect();
        let (root, store) = fixture(&files);
        store.stop_watcher_for_tests();
        let address = match kind {
            PageKind::Page => tine_names::persisted_page(name),
            PageKind::Journal => tine_names::persisted_journal(name),
        };
        assert!(store.page_named(&address).unwrap().is_none());
        assert_eq!(
            delete(&store, name, kind, None).unwrap(),
            PageOperation::Applied
        );

        fs::write(root.path().join(path), incoming).unwrap();
        let result = delete(&store, name, kind, None).unwrap();
        assert_eq!(
            fs::read_to_string(root.path().join(path)).ok().as_deref(),
            Some(incoming),
            "{kind:?} {name} lost text on {result:?}"
        );
        assert_eq!(result, PageOperation::Stale);
        assert!(!root.path().join("logseq/.recycle").exists());
        assert_eq!(
            delete(&store, name, kind, Some(path)).unwrap(),
            PageOperation::Applied
        );
        assert!(!root.path().join(path).exists());
        assert!(root.path().join("logseq/.recycle").exists());
    }
}

#[test]
fn absent_delete_still_refuses_invalid_paths_and_ambiguous_twins() {
    let _integration_guard = crate::integration_lock();
    let (root, store) = fixture(&[("pages/Old.md", "- one\n"), ("pages/Old.org", "* two\n")]);
    assert!(delete(&store, "Absent", PageKind::Page, Some("../Outside.md")).is_err());
    assert!(delete(&store, "Old", PageKind::Page, Some("pages/Old.md")).is_err());
    assert_eq!(
        fs::read(root.path().join("pages/Old.md")).unwrap(),
        b"- one\n"
    );
    assert_eq!(
        fs::read(root.path().join("pages/Old.org")).unwrap(),
        b"* two\n"
    );
}

#[test]
fn a_delete_outside_the_graph_refuses_without_writes() {
    let _integration_guard = crate::integration_lock();
    let (root, store) = fixture(&[("pages/Old.md", "- one\n")]);
    let app_data = tempfile::tempdir().unwrap();
    let name = format!(
        "{}-Outside.md",
        root.path().file_name().unwrap().to_string_lossy()
    );
    let outside = root.path().parent().unwrap().join(&name);
    fs::write(&outside, "- outside\n").unwrap();
    // The host's own refusal (docs/storage-contract.md
    // `tine-store::page_host::delete`), past the identity checks.
    let host = PageHost::start_for_tests(&store, app_data.path()).unwrap();
    let session = serde_json::to_value(host.window_reloaded()).unwrap()["session"]
        .as_u64()
        .unwrap();
    let deleted = host.delete(
        session,
        &PageId::from(format!("../{name}").as_str()),
        Some(&b"- outside\n"[..]),
    );
    let kept = fs::read(&outside);
    let _ = fs::remove_file(&outside);
    assert_eq!(deleted, PageOperation::Refused);
    assert_eq!(kept.unwrap(), b"- outside\n");
    assert_eq!(
        fs::read(root.path().join("pages/Old.md")).unwrap(),
        b"- one\n"
    );
}

/// Under crossed formats, `2026_04_11` names Nov 4's file in both `written`
/// and `Delete` (one written date reader): deleting with a stale expected path
/// is refused without removing anything, and deleting with the day's actual
/// path applies cleanly.
#[test]
fn a_delete_whose_name_now_opens_elsewhere_is_refused_and_removes_nothing() {
    let _integration_guard = crate::integration_lock();
    let day = "journals/2026_11_04.md";
    let (root, store) = fixture(&[
        (
            "logseq/config.edn",
            "{:journal/page-title-format \"yyyy_dd_MM\" :journal/file-name-format \"yyyy_MM_dd\"}\n",
        ),
        (day, "- November 4 body\n"),
    ]);
    let view = store.whole_graph().unwrap();
    let written = view
        .names()
        .resolve(&tine_names::written("2026_04_11"))
        .file()
        .cloned();
    assert_eq!(written.as_ref().map(PageId::as_str), Some(day));
    assert_eq!(
        delete(
            &store,
            "2026_04_11",
            PageKind::Journal,
            Some("journals/2026_04_11.md"),
        )
        .unwrap(),
        PageOperation::Stale
    );
    assert_eq!(
        fs::read_to_string(root.path().join(day)).unwrap(),
        "- November 4 body\n"
    );
    assert_eq!(
        delete(&store, "2026_04_11", PageKind::Journal, Some(day)).unwrap(),
        PageOperation::Applied
    );
    assert!(!root.path().join(day).exists());
}
