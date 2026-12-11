use std::{fs, path::PathBuf};
use tine_names::{PageKind, Request};
use tine_ops::assets;
use tine_store::WriteEngine;
use tine_store::{Area, Content, EditKind, Store};
fn graph(tag: &str) -> (PathBuf, Store) {
    let root = crate::test_support::fresh_dir(&format!("tine-fail2-{tag}-"));
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::create_dir_all(root.join("journals")).unwrap();
    let (store, _, _) = Store::open(&root, Default::default()).unwrap();
    (root, store)
}
#[test]
fn config_failure_opens_but_never_creates_in_default_directories() {
    let _integration_guard = crate::integration_lock();
    let (root, first) = graph("config");
    first.close();
    fs::create_dir_all(root.join("logseq/config.edn")).unwrap();
    let (store, _, config) = Store::open(&root, Default::default()).unwrap();
    assert!(config.problem.is_some());
    fs::write(root.join("pages/Existing.md"), "- still readable\n").unwrap();
    let existing = store.file_id(Area::Pages, "Existing.md").unwrap();
    let read = store.page(&existing.as_str().into()).unwrap();
    assert!(
        read.read_only.is_some(),
        "the graph restriction still applies"
    );
    assert!(!read.doc.read_only, "the Markdown file itself round-trips");
    let id = store.file_id(Area::Pages, "Wrong.md").unwrap();
    let mut tx = store.page_plan(Some(EditKind::CreatePage));
    tx.create(&id, Content::Bytes(b"- wrong\n".to_vec()));
    assert!(
        tx.plan().is_err(),
        "unknown configured directories must block writes"
    );
    assert!(!root.join("pages/Wrong.md").exists());
    fs::remove_dir(root.join("logseq/config.edn")).unwrap();
    fs::write(
        root.join("logseq/config.edn"),
        "{:pages-directory \"notes\"}\n",
    )
    .unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    assert!(store.config().problem.is_none());
    let store = std::sync::Arc::new(store);
    let app = tempfile::tempdir().unwrap();
    let host = tine_store::PageHost::start_for_tests(&store, app.path()).unwrap();
    let id = store.file_id(Area::Pages, "Recovered.md").unwrap();
    let mut tx = store.page_plan(Some(EditKind::CreatePage));
    tx.create(&id, Content::Bytes(b"- recovered\n".to_vec()));
    host.apply(tx.plan().unwrap()).unwrap();
    assert!(root.join("notes/Recovered.md").exists());
    assert!(!root.join("pages/Recovered.md").exists());
    store.close();
    let _ = fs::remove_dir_all(root);
}
#[test]
fn discovery_read_failure_is_reported_and_good_pages_survive() {
    let _integration_guard = crate::integration_lock();
    let (root, store) = graph("discovery");
    fs::write(root.join("pages/Good.md"), "- good\n").unwrap();
    fs::write(root.join("pages/Bad.md"), b"title:: \xff\n- bad\n").unwrap();
    // A settled delivery: a failure on a stamp inside the two-second racy
    // window is retried quietly (GH #543, storage contract), so an immediate
    // refresh may legitimately not list a file written a moment ago.
    fs::File::options()
        .write(true)
        .open(root.join("pages/Bad.md"))
        .unwrap()
        .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(3600))
        .unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    let view = store.whole_graph().unwrap();
    assert!(view
        .unreadable_files()
        .iter()
        .any(|(id, _)| id.as_str() == "pages/Bad.md"));
    assert!(matches!(
        view.resolve(Request::legacy("Good", PageKind::Page)),
        tine_names::Resolved::Existing { .. }
    ));
    store.close();
    let _ = fs::remove_dir_all(root);
}
#[test]
fn trash_rechecks_references_after_an_external_publication() {
    let _integration_guard = crate::integration_lock();
    let (root, store) = graph("trash");
    fs::create_dir_all(root.join("assets")).unwrap();
    fs::write(root.join("assets/kept.png"), b"asset").unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    assert_eq!(assets::orphan_assets(&store).unwrap().len(), 1);
    fs::write(
        root.join("pages/Arrived.md"),
        "- ![kept](../assets/kept.png)\n",
    )
    .unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    assert_eq!(
        assets::trash_asset(&store, "kept.png").unwrap(),
        assets::TrashOutcome::Referenced,
        "latest published references must defeat old orphan listing"
    );
    assert_eq!(fs::read(root.join("assets/kept.png")).unwrap(), b"asset");
    store.close();
    let _ = fs::remove_dir_all(root);
}

#[test]
fn cold_title_discovery_failure_never_blocks_other_names() {
    let _integration_guard = crate::integration_lock();
    let (root, old) = graph("cold-title");
    old.close();
    fs::write(root.join("pages/Bad.md"), b"title:: Claimed \xff\n- bad\n").unwrap();
    let (store, _, _) = Store::open(&root, Default::default()).unwrap();
    let missing = store.page_named(Request::legacy("Claimed", PageKind::Page));
    let view = store.whole_graph().unwrap();
    store.close();
    assert!(
        matches!(missing, Ok(None)),
        "a miss stays a miss while another file is unreadable"
    );
    assert!(
        view.unreadable_files()
            .iter()
            .any(|(id, _)| id.as_str() == "pages/Bad.md"),
        "an undecodable name is reported, not silently absent"
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn journal_scan_failure_never_reports_a_completed_empty_feed() {
    let _integration_guard = crate::integration_lock();
    let (root, store) = graph("journal-scan");
    store.close();
    let error = tine_interface::journals::feed_page(&store, 10, None)
        .err()
        .unwrap();
    assert_eq!(error.kind(), std::io::ErrorKind::BrokenPipe);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn journal_preview_failure_is_reported_instead_of_an_empty_preview() {
    let _integration_guard = crate::integration_lock();
    let (root, store) = graph("journal-preview");
    fs::write(root.join("journals/2026_06_19.md"), "- good\n").unwrap();
    fs::write(root.join("journals/2026_06_19.org"), b"- bad \xff\n").unwrap();
    // I-22: the bad file stays listed with its failure, never an empty
    // preview that reads as an empty file, and never hiding the day.
    let days = tine_pagehost::journals::journal_conflicts(&store).unwrap();
    let bad = days
        .iter()
        .flat_map(|day| &day.files)
        .find(|file| file.path == "journals/2026_06_19.org")
        .expect("the unreadable duplicate stays listed");
    assert!(
        bad.preview_error.is_some(),
        "incomplete duplicate journal previews must be reported"
    );
    store.close();
    let _ = fs::remove_dir_all(root);
}

#[test]
fn oversized_css_and_directory_read_failure_are_not_css_absence() {
    let _integration_guard = crate::integration_lock();
    let (root, store) = graph("css-errors");
    fs::create_dir_all(root.join("logseq")).unwrap();
    let path = root.join("logseq/custom.css");
    let file = fs::File::create(&path).unwrap();
    file.set_len(tine_store::PARSE_INPUT_MAX_BYTES + 1).unwrap();
    assert_eq!(
        tine_ops::custom_css::read_graph_stylesheet(&store)
            .map(|(text, _)| text)
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::InvalidData
    );
    drop(file);
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    assert!(tine_ops::custom_css::read_graph_stylesheet(&store)
        .map(|(text, _)| text)
        .is_err());
    fs::remove_dir(&path).unwrap();
    assert_eq!(
        tine_ops::custom_css::read_graph_stylesheet(&store)
            .map(|(text, _)| text)
            .unwrap(),
        ""
    );
    store.close();
    let _ = fs::remove_dir_all(root);
}
