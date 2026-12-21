use std::path::{Path, PathBuf};
use std::sync::Arc;
use tine_engine::transaction::WriteEngine;

use tine_store::{Area, LoadError, OpenOptions, Refusal, Store, Why};

struct Fixture(PathBuf);

impl Fixture {
    fn new(label: &str) -> Self {
        let root = crate::test_support::fresh_dir(&format!("tine-lifecycle-{label}-"));
        std::fs::create_dir_all(root.join("pages")).unwrap();
        std::fs::create_dir_all(root.join("journals")).unwrap();
        Self(std::fs::canonicalize(root).unwrap())
    }

    fn root(&self) -> &Path {
        &self.0
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn compare_checked_open(root: &Path, approved: Option<&Path>, expected_error: Option<&str>) {
    let new = Store::open(
        root,
        OpenOptions {
            approved_external_assets: approved.map(Path::to_path_buf),
            watch: Default::default(),
            launch_checkpoint: None,
        },
    )
    .map(|(store, _, _)| {
        store.close();
    });
    assert_eq!(expected_error.is_none(), new.is_ok());
    if let (Some(expected), Err(actual)) = (expected_error, new) {
        assert_eq!(actual.to_string(), expected);
    }
}

#[test]
fn checked_open_matches_legacy_layout_and_consent() {
    let _integration_guard = crate::test_transactions::integration_lock();
    let ordinary = Fixture::new("ordinary");
    std::fs::write(ordinary.root().join("pages/A.md"), "- hello\n").unwrap();
    compare_checked_open(ordinary.root(), None, None);

    let missing_pages = Fixture::new("missing-pages");
    std::fs::remove_dir(missing_pages.root().join("pages")).unwrap();
    compare_checked_open(missing_pages.root(), None, None);

    let file = Fixture::new("not-folder");
    let file_path = file.root().join("a-file");
    std::fs::write(&file_path, "file").unwrap();
    assert!(matches!(
        Store::inspect(&file_path),
        Err(tine_store::OpenError::NotAFolder(_))
    ));
    assert!(matches!(
        Store::open(&file_path, OpenOptions::default()),
        Err(tine_store::OpenError::NotAFolder(_))
    ));

    #[cfg(unix)]
    {
        let linked_pages = Fixture::new("linked-pages");
        let outside = Fixture::new("outside-pages");
        std::fs::remove_dir(linked_pages.root().join("pages")).unwrap();
        std::os::unix::fs::symlink(
            outside.root().join("pages"),
            linked_pages.root().join("pages"),
        )
        .unwrap();
        compare_checked_open(
            linked_pages.root(),
            None,
            Some("pages directory escapes graph root: \"pages\""),
        );

        let external = Fixture::new("external-assets");
        let first = Fixture::new("first-assets");
        let second = Fixture::new("second-assets");
        std::fs::create_dir(first.root().join("target")).unwrap();
        std::fs::create_dir(second.root().join("target")).unwrap();
        std::os::unix::fs::symlink(first.root().join("target"), external.root().join("assets"))
            .unwrap();
        let first_target = first.root().join("target");
        compare_checked_open(
            external.root(),
            None,
            Some(&format!(
                "external assets directory requires approval: {}",
                first_target.display()
            )),
        );
        compare_checked_open(external.root(), Some(&first_target), None);
        std::fs::remove_file(external.root().join("assets")).unwrap();
        std::os::unix::fs::symlink(second.root().join("target"), external.root().join("assets"))
            .unwrap();
        compare_checked_open(
            external.root(),
            Some(&first_target),
            Some(&format!(
                "external assets directory changed; approved {} but graph now resolves to {}",
                first_target.display(),
                second.root().join("target").display()
            )),
        );
    }
}

#[test]
fn inspection_does_not_write() {
    let _integration_guard = crate::test_transactions::integration_lock();
    let fixture = Fixture::new("inspect");
    let before: Vec<_> = std::fs::read_dir(fixture.root())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    let inspection = Store::inspect(fixture.root()).unwrap();
    let after: Vec<_> = std::fs::read_dir(fixture.root())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(
        inspection.root,
        std::fs::canonicalize(fixture.root()).unwrap()
    );
    assert!(inspection.external_assets.is_none());
    assert_eq!(before, after);
}

#[cfg(unix)]
#[test]
fn external_assets_consent_compares_live_canonical_target() {
    let _integration_guard = crate::test_transactions::integration_lock();
    let graph = Fixture::new("consent-graph");
    let first = Fixture::new("consent-first");
    let second = Fixture::new("consent-second");
    std::os::unix::fs::symlink(first.root(), graph.root().join("assets")).unwrap();
    let inspection = Store::inspect(graph.root()).unwrap();
    assert!(inspection.approves_external_assets(first.root()).unwrap());
    assert!(!inspection.approves_external_assets(second.root()).unwrap());
    std::fs::remove_file(graph.root().join("assets")).unwrap();
    std::os::unix::fs::symlink(second.root(), graph.root().join("assets")).unwrap();
    let retargeted = Store::inspect(graph.root()).unwrap();
    assert!(!retargeted.approves_external_assets(first.root()).unwrap());
    assert!(retargeted.approves_external_assets(second.root()).unwrap());
}

#[test]
fn unreadable_config_reports_problem_without_changing_legacy_defaults() {
    let _integration_guard = crate::test_transactions::integration_lock();
    let fixture = Fixture::new("bad-config");
    std::fs::create_dir_all(fixture.root().join("logseq")).unwrap();
    std::fs::write(fixture.root().join("logseq/config.edn"), [0xff]).unwrap();
    let (store, _, state) = Store::open(fixture.root(), OpenOptions::default()).unwrap();
    assert!(state.problem.is_some());
    assert_eq!(state.config.pages_dir, "pages");
    assert_eq!(
        store.config().problem.unwrap().kind,
        std::io::ErrorKind::InvalidData
    );
    store.close();
    assert_eq!(store.config().pages_dir, "pages");
}

#[test]
fn close_releases_load_waiter_and_refuses_commit() {
    let _integration_guard = crate::test_transactions::integration_lock();
    let fixture = Fixture::new("close-loading");
    for i in 0..1200 {
        std::fs::write(fixture.root().join(format!("pages/{i}.md")), "- load\n").unwrap();
    }
    std::fs::write(fixture.root().join(".tine-test-pause-load"), "").unwrap();
    let (store, _, _) = Store::open(fixture.root(), OpenOptions::default()).unwrap();
    let store = Arc::new(store);
    let waiter = Arc::clone(&store);
    let (entered, started) = std::sync::mpsc::channel();
    let waiting = std::thread::spawn(move || {
        entered.send(()).unwrap();
        waiter.whole_graph().map(|_| ())
    });
    started.recv().unwrap();
    store.close();
    store.close();
    assert!(matches!(waiting.join().unwrap(), Err(LoadError::Closed)));
    let id = store.file_id(Area::Pages, "AfterClose.md").unwrap();
    let mut tx = store.page_plan(Some(tine_store::EditKind::ReplacePage));
    tx.create(&id, tine_engine::Content::Bytes(b"- forbidden\n".to_vec()));
    assert!(matches!(tx.plan(), Err(Why::Refused(Refusal::Closed))));
    assert!(!fixture.root().join("pages/AfterClose.md").exists());
}

#[test]
fn whole_graph_taken_before_close_keeps_answering() {
    let _integration_guard = crate::test_transactions::integration_lock();
    let fixture = Fixture::new("old-view");
    std::fs::write(fixture.root().join("pages/A.md"), "- hello\n").unwrap();
    let (store, _, _) = Store::open(fixture.root(), OpenOptions::default()).unwrap();
    let view = store.whole_graph().unwrap();
    store.close();
    assert!(view
        .inventory(tine_names::inventory::InventoryScope::All)
        .0
        .iter()
        .any(|entry| entry.name == "A"));
    assert!(matches!(store.whole_graph(), Err(LoadError::Closed)));
}

#[test]
fn same_root_scan_keeps_old_commands_open() {
    let _integration_guard = crate::test_transactions::integration_lock();
    let fixture = Fixture::new("scan-load");
    std::fs::write(fixture.root().join("pages/A.md"), "- before\n").unwrap();
    let (store, _, _) = Store::open(fixture.root(), OpenOptions::default()).unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    assert!(store.whole_graph().is_ok());
    let id = store.file_id(Area::Pages, "AfterCancel.md").unwrap();
    let store = Arc::new(store);
    let mut tx = store.page_plan(Some(tine_store::EditKind::ReplacePage));
    tx.create(&id, tine_engine::Content::Bytes(b"- after\n".to_vec()));
    crate::test_host_writer::HostWriter::start(&store)
        .apply(tx.plan().unwrap())
        .unwrap();
    assert_eq!(
        std::fs::read(fixture.root().join("pages/AfterCancel.md")).unwrap(),
        b"- after\n"
    );
    store.close();
}

#[test]
fn journal_identity_stays_available_after_close_without_disk() {
    let _integration_guard = crate::test_transactions::integration_lock();
    let fixture = Fixture::new("closed-journal-id");
    std::fs::write(fixture.root().join("journals/2026_09_25.md"), "- one\n").unwrap();
    let (store, _, _) = Store::open(fixture.root(), OpenOptions::default()).unwrap();
    let added = store.file_id(Area::Journals, "2026_09_26.md").unwrap();
    let store = Arc::new(store);
    let mut tx = store.page_plan(Some(tine_store::EditKind::ReplacePage));
    tx.create(&added, tine_engine::Content::Bytes(b"- two\n".to_vec()));
    crate::test_host_writer::HostWriter::start(&store)
        .apply(tx.plan().unwrap())
        .unwrap();
    store.close();
    std::fs::remove_dir_all(fixture.root().join("journals")).unwrap();
    assert_eq!(
        store
            .day_file_or_proposal(tine_names::Day::from_ordinal(20260925).unwrap())
            .as_str(),
        "journals/2026_09_25.md"
    );
    assert_eq!(
        store
            .day_file_or_proposal(tine_names::Day::from_ordinal(20260926).unwrap())
            .as_str(),
        "journals/2026_09_26.md"
    );
}
