//! Tests of `store::rev5_tests` that need a page host or the write engine: they run over the
//! library build of the store, in the integration target, under the module path they had.
use std::fs;
use std::fs::File;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::sync::Arc;
use std::sync::Condvar;
use std::sync::Mutex;
use std::time::Duration;
use tine_engine::transaction::WriteEngine;
use tine_index::model::PageDto;
use tine_index::query::QueryExportSpec;
use tine_names::FileId;
use tine_names::PageId;
use tine_names::PageKind;
use tine_store::store::*;
use tine_store::test_host_probes::TestPause;

#[test]
fn replace_detects_external_write_after_temp_sync() {
    let _integration = crate::integration_lock();
    let root = crate::test_support::fresh_dir("tine-final-guard-");
    fs::create_dir_all(root.join("assets")).unwrap();
    fs::create_dir_all(root.join("pages")).unwrap();
    let path = root.join("assets/a.edn");
    fs::write(&path, "before").unwrap();
    let store = Store::open(&root, Default::default()).unwrap().0;
    store.whole_graph().unwrap();
    let id = store.file_id(Area::Assets, "a.edn").unwrap();
    let rev = tine_store::test_host_probes::file_rev_from_file(&path).unwrap();
    store.inject_fault(tine_store::FaultPoint::AfterTempSync);
    let tx = store.transaction(None).replace(&id, rev, b"mine".to_vec());
    assert!(matches!(
        tx.commit(),
        tine_engine::TxOutcome::NotCommitted {
            why: tine_store::Why::Conflict { disk: Some(_), .. },
            ..
        }
    ));
    assert_eq!(fs::read(&path).unwrap(), b"external after temp sync");
    drop(store);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn failed_load_transaction_write_is_in_first_recovered_view() {
    let _integration = crate::integration_lock();
    use tine_store::test_host_probes as probes;
    use tine_store::{Depth, EditKind, LoadError, SaveBase, Store};
    let root = crate::test_support::fresh_dir("tine-failed-tx-");
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::write(root.join("pages/A.md"), "- before\n").unwrap();
    let store = Store::open(&root, Default::default()).unwrap().0;
    let prior = store.whole_graph().unwrap().rev();
    let id = PageId::from("pages/A.md");
    let read = store.page(&id).unwrap();
    let mut doc = read.doc;
    doc.blocks[0].raw = "committed while failed".into();
    probes::set_load_failed(&store, "injected", false);
    let store = Arc::new(store);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    host_writer
        .save(
            EditKind::ReplacePage,
            &id,
            SaveBase::Existing(read.rev),
            &doc,
        )
        .unwrap();
    assert!(matches!(store.whole_graph(), Err(LoadError::Failed { .. })));
    store.refresh(Depth::Stamps).unwrap();
    let recovered = store.whole_graph().unwrap();
    assert!(recovered.rev() > prior);
    assert!(recovered.corpus(None, false).pages.iter().any(|page| {
        page.name == "A"
            && page.document.roots[0]
                .raw()
                .contains("committed while failed")
    }));
    drop(store);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn failed_initial_load_defers_page_and_save_publication_until_recovery() {
    let _integration = crate::integration_lock();
    use tine_store::test_host_probes as probes;
    use tine_store::{Depth, EditKind, LoadError, SaveBase, Store};
    let root = crate::test_support::fresh_dir("tine-failed-load-");
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::write(root.join("pages/A.md"), "- before\n").unwrap();
    let pause = root.join(".tine-test-pause-load");
    fs::write(&pause, "").unwrap();
    let store = Store::open(&root, Default::default()).unwrap().0;
    let store = std::sync::Arc::new(store);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    let changes = store.subscribe();
    assert!(matches!(store.is_graph_ready(), Ok(false)));
    probes::set_load_failed(&store, "injected failure", true);
    assert!(
        matches!(store.is_graph_ready(), Err(LoadError::Failed { reason }) if reason == "injected failure")
    );
    fs::write(root.join("pages/A.md"), "- changed outside\n").unwrap();
    let id = PageId::from("pages/A.md");
    let read = store.page(&id).unwrap();
    assert!(read.doc.blocks[0].raw.contains("changed outside"));
    assert!(store
        .page_named(&tine_names::persisted("A", tine_names::PageKind::Page))
        .unwrap()
        .is_some());
    assert!(matches!(store.whole_graph(), Err(LoadError::Failed { .. })));
    assert!(changes.try_recv().unwrap().is_none());

    let mut doc = read.doc;
    doc.blocks[0].raw = "changed here".into();
    host_writer
        .save(
            EditKind::ReplacePage,
            &id,
            SaveBase::Existing(read.rev),
            &doc,
        )
        .unwrap();
    assert!(changes.try_recv().unwrap().is_none());
    assert!(matches!(store.whole_graph(), Err(LoadError::Failed { .. })));

    store.refresh(Depth::Stamps).unwrap();
    assert!(matches!(store.is_graph_ready(), Ok(true)));
    let view = store.whole_graph().unwrap();
    assert!(view
        .corpus(None, false)
        .pages
        .iter()
        .any(|page| { page.name == "A" && page.document.roots[0].raw().contains("changed here") }));
    assert!(store.page(&id).unwrap().doc.blocks[0]
        .raw
        .contains("changed here"));
    assert!(changes.try_recv().unwrap().is_some());
    fs::remove_file(pause).unwrap();
    store.close();
    assert!(matches!(store.is_graph_ready(), Err(LoadError::Closed)));
    drop(store);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn recovery_publishes_save_attempted_after_reconcile() {
    let _integration = crate::integration_lock();
    use tine_store::test_host_probes as probes;
    use tine_store::{Depth, EditKind, SaveBase, Store};
    let root = crate::test_support::fresh_dir("tine-recovery-save-");
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::write(root.join("pages/A.md"), "- before\n").unwrap();
    let store = Arc::new(Store::open(&root, Default::default()).unwrap().0);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    let old = store.whole_graph().unwrap();
    let id = PageId::from("pages/A.md");
    let read = store.page(&id).unwrap();
    let mut doc = read.doc;
    doc.blocks[0].raw = "saved during recovery".into();
    probes::set_load_failed(&store, "injected failure", false);
    let pause: TestPause = Arc::new((Mutex::new((false, false)), Condvar::new()));
    probes::set_recovery_reconcile_pause(&store, Some(Arc::clone(&pause)));
    let recovery_store = Arc::clone(&store);
    let recovery = std::thread::spawn(move || recovery_store.refresh(Depth::Stamps).unwrap());
    wait_hook(&pause);
    let save_store = host_writer.clone();
    let (attempting, attempted) = mpsc::channel();
    let save = std::thread::spawn(move || {
        attempting.send(()).unwrap();
        save_store.save(
            EditKind::ReplacePage,
            &id,
            SaveBase::Existing(read.rev),
            &doc,
        )
    });
    attempted.recv_timeout(Duration::from_secs(5)).unwrap();
    // On the old path the save can complete while recovery is paused;
    // after the fix it waits for recovery's writer critical section.
    std::thread::sleep(Duration::from_millis(100));
    release_hook(&pause);
    recovery.join().unwrap();
    assert!(matches!(save.join().unwrap(), Ok(_)));
    let view = store.whole_graph().unwrap();
    assert!(view.rev() > old.rev());
    assert!(view.corpus(None, false).pages.iter().any(|page| {
        page.name == "A"
            && page.document.roots[0]
                .raw()
                .contains("saved during recovery")
    }));
    drop(store);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn own_save_during_initial_parse_does_not_restart() {
    let _integration = crate::integration_lock();
    use tine_store::test_host_probes as probes;
    use tine_store::{EditKind, SaveBase, Store};
    let root = crate::test_support::fresh_dir("tine-load-delta-");
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::write(root.join("pages/A.md"), "- old A\n").unwrap();
    fs::write(root.join("pages/B.md"), "- old B\n").unwrap();
    let hold_load = root.join(".tine-test-pause-load");
    fs::write(&hold_load, "").unwrap();
    let store = Store::open(&root, Default::default()).unwrap().0;
    let store = std::sync::Arc::new(store);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    let pause: TestPause = Arc::new((Mutex::new((false, false)), Condvar::new()));
    probes::set_warm_after_first_page_pause(&store, Some(Arc::clone(&pause)));
    fs::remove_file(hold_load).unwrap();
    wait_hook(&pause);
    let id = PageId::from("pages/A.md");
    let read = store.page(&id).unwrap();
    let mut doc = read.doc;
    doc.blocks[0].raw = "new A".into();
    fs::write(root.join("pages/B.md"), "- external B\n").unwrap();
    host_writer
        .save(
            EditKind::ReplacePage,
            &id,
            SaveBase::Existing(read.rev),
            &doc,
        )
        .unwrap();
    release_hook(&pause);
    let view = store.whole_graph().unwrap();
    assert!(view
        .corpus(None, false)
        .pages
        .iter()
        .any(|page| page.name == "A" && page.document.roots[0].raw().contains("new A")));
    assert!(view
        .corpus(None, false)
        .pages
        .iter()
        .any(|page| page.name == "B" && page.document.roots[0].raw().contains("external B")));
    assert_eq!(probes::warm_passes(&store), 1);
    store.close();
    drop(store);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn create_during_cold_load_is_in_first_complete_view() {
    let _integration = crate::integration_lock();
    use tine_index::model::{BlockDto, PageDto};
    use tine_names::inventory::InventoryScope;
    use tine_store::test_host_probes as probes;
    use tine_store::{Cancel, EditKind, SaveBase, SearchRequest, Store};

    let root = crate::test_support::fresh_dir("tine-cold-create-");
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::write(root.join("pages/A.md"), "- existing\n").unwrap();
    let hold_load = root.join(".tine-test-pause-load");
    fs::write(&hold_load, "").unwrap();
    let store = Arc::new(Store::open(&root, Default::default()).unwrap().0);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    let warm_pause: TestPause = Arc::new((Mutex::new((false, false)), Condvar::new()));
    probes::set_warm_after_first_page_pause(&store, Some(Arc::clone(&warm_pause)));
    let installed_pause: TestPause = Arc::new((Mutex::new((false, false)), Condvar::new()));
    probes::set_warm_after_install_pause(&store, Some(Arc::clone(&installed_pause)));
    let save_pause: TestPause = Arc::new((Mutex::new((false, false)), Condvar::new()));
    probes::set_cold_cache_reconcile_pause(&store, Some(Arc::clone(&save_pause)));
    fs::remove_file(hold_load).unwrap();
    wait_hook(&warm_pause);

    let saving = host_writer.clone();
    let save = std::thread::spawn(move || {
        saving.save(
            EditKind::ReplacePage,
            &PageId::from("pages/Meta.md"),
            SaveBase::CreateNew,
            &PageDto {
                stamp: None,
                name: "Meta".into(),
                kind: PageKind::Page,
                title: "Meta".into(),
                pre_block: None,
                blocks: vec![BlockDto {
                    raw: "a perfectly ordinary block".into(),
                    ..Default::default()
                }],
                rev: None,
                format: Default::default(),
                read_only: false,
                guide: false,
            },
        )
    });
    wait_hook(&save_pause);
    release_hook(&warm_pause);
    wait_hook(&installed_pause);
    release_hook(&save_pause);
    release_hook(&installed_pause);
    assert!(matches!(save.join().unwrap(), Ok(_)));
    let view = store.whole_graph().unwrap();
    assert!(view
        .corpus(None, false)
        .pages
        .iter()
        .any(|page| page.name == "Meta"));
    assert!(
        (view.resolve(&tine_names::persisted("Meta", tine_names::PageKind::Page))).is_existing()
    );
    assert!(view
        .inventory(InventoryScope::All)
        .0
        .iter()
        .any(|entry| entry.name == "Meta"));
    assert_eq!(
        view.search(
            &SearchRequest {
                transliteration: false,
                text: "ordinary".into(),
                within: None,
                page_limit: 10,
                block_limit: 10,
                explain: false,
                page_match_scope: None,
                page_view: None,
                block_view: None,
            },
            &Cancel::default(),
        )
        .unwrap()
        .hits
        .len(),
        1
    );
    store.close();
    drop(store);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn own_page_writes_stay_in_view_with_notify_and_poll() {
    let _integration = crate::integration_lock();
    use tine_engine::{Content, WriteEngine as _};
    use tine_pagehost::RestoreFile;
    use tine_store::{Area, EditKind, OpenOptions, SaveBase, Store, WatchMode};
    for mode in [WatchMode::Notify, WatchMode::Poll] {
        let root = crate::test_support::fresh_dir(&format!("tine-own-view-{mode:?}-"));
        fs::create_dir_all(root.join("pages")).unwrap();
        fs::create_dir_all(root.join("journals")).unwrap();
        fs::create_dir_all(root.join("assets")).unwrap();
        let store = Store::open(
            &root,
            OpenOptions {
                watch: mode,
                ..Default::default()
            },
        )
        .unwrap()
        .0;
        store.whole_graph().unwrap();

        let a = PageId::from("pages/A.md");
        let store = Arc::new(store);
        let host_writer = crate::test_host_writer::HostWriter::start(&store);
        let mut create = store.page_plan(Some(EditKind::ReplacePage));
        create.create(&a.file(), Content::Bytes(b"- initial word\n".to_vec()));
        host_writer.apply(create.plan().unwrap()).unwrap();
        assert!((store
            .whole_graph()
            .unwrap()
            .resolve(&tine_names::persisted("A", tine_names::PageKind::Page)))
        .is_existing());

        let read = store.page(&a).unwrap();
        let mut doc = read.doc;
        doc.blocks[0].raw = "saved word".into();
        host_writer
            .save(
                EditKind::ReplacePage,
                &a,
                SaveBase::Existing(read.rev),
                &doc,
            )
            .unwrap();
        assert!(store
            .whole_graph()
            .unwrap()
            .corpus(None, false)
            .pages
            .iter()
            .any(|page| {
                page.name == "A" && page.document.roots[0].raw().contains("saved word")
            }));

        let b = PageId::from("pages/B.md");
        let mut moving = store.page_plan(Some(EditKind::ReplacePage));
        moving.move_file(
            &a.file(),
            tine_store::test_host_probes::file_rev_from_file(&root.join("pages/A.md")).unwrap(),
            &b.file(),
            None,
        );
        host_writer.apply(moving.plan().unwrap()).unwrap();
        let moved = store.whole_graph().unwrap();
        assert!(
            (moved.resolve(&tine_names::persisted("B", tine_names::PageKind::Page))).is_existing()
        );
        assert!(
            !(moved.resolve(&tine_names::persisted("A", tine_names::PageKind::Page))).is_existing()
        );

        // A restore runs with the host stopped (`binding.rs`, §7 step 4).
        drop(host_writer);
        let source = root.join("restore-source.md");
        fs::write(&source, "- restored word\n").unwrap();
        tine_pagehost::PageHost::restore(
            EditKind::ReplacePage,
            &store,
            vec![RestoreFile {
                area: Area::Pages,
                rel: "C.md".into(),
                bytes: fs::read(&source).unwrap(),
            }],
            None,
        )
        .unwrap();
        let restored = store.whole_graph().unwrap();
        assert!(
            (restored.resolve(&tine_names::persisted("C", tine_names::PageKind::Page)))
                .is_existing()
        );
        assert!(
            !(restored.resolve(&tine_names::persisted("B", tine_names::PageKind::Page)))
                .is_existing()
        );
        assert!(restored.corpus(None, false).pages.iter().any(|page| {
            page.name == "C" && page.document.roots[0].raw().contains("restored word")
        }));
        store.close();
        drop(store);
        fs::remove_dir_all(root).unwrap();
    }
}

fn pause_own_publication_ext(store: &tine_store::Store, path: &Path, written: &str) -> TestPause {
    let arm = || {
        let pause: TestPause = Arc::new((Mutex::new((false, false)), Condvar::new()));
        tine_store::test_host_probes::set_note_own_pause(store, Some(Arc::clone(&pause)));
        pause
    };
    let mut pause = arm();
    loop {
        wait_hook(&pause);
        if String::from_utf8_lossy(&fs::read(path).unwrap()).contains(written) {
            return pause;
        }
        let next = arm();
        release_hook(&pause);
        pause = next;
    }
}

#[test]
fn external_write_between_own_save_and_stamp_is_observed() {
    let _integration = crate::integration_lock();
    use tine_engine::WriteEngine as _;
    use tine_store::{Depth, EditKind, OpenOptions, SaveBase, Store, WatchMode};
    let root = crate::test_support::fresh_dir("tine-save-stamp-race-");
    fs::create_dir_all(root.join("pages")).unwrap();
    let path = root.join("pages/A.md");
    fs::write(&path, "- before\n").unwrap();
    let store = Arc::new(
        Store::open(
            &root,
            OpenOptions {
                watch: WatchMode::Poll,
                ..Default::default()
            },
        )
        .unwrap()
        .0,
    );
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    store.whole_graph().unwrap();
    let id = PageId::from("pages/A.md");
    let read = store.page(&id).unwrap();
    let mut doc = read.doc;
    doc.blocks[0].raw = "own save".into();
    let save_store = host_writer.clone();
    let mut tx = store.page_plan(Some(EditKind::ReplacePage));
    tx.save_page(
        &[EditKind::ReplacePage],
        &id,
        SaveBase::Existing(read.rev),
        &doc,
    );
    let op = tx.plan().unwrap();
    let save = std::thread::spawn(move || save_store.apply(op));
    let pause = pause_own_publication_ext(&store, &path, "own save");
    tine_store::test_host_probes::set_note_own_pause(&store, None);
    fs::write(&path, "- external winner\n").unwrap();
    release_hook(&pause);
    assert!(matches!(save.join().unwrap(), Ok(_)));
    store.refresh(Depth::Stamps).unwrap();
    assert!(host_writer.quiesce_for_tests(Duration::from_secs(20)));
    assert!(store
        .whole_graph()
        .unwrap()
        .corpus(None, false)
        .pages
        .iter()
        .any(|page| {
            page.name == "A" && page.document.roots[0].raw().contains("external winner")
        }));
    store.close();
    drop(store);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn revert_and_delete_after_own_publication_are_external() {
    let _integration = crate::integration_lock();
    use tine_engine::WriteEngine as _;
    use tine_store::{ChangeKind, EditKind, OpenOptions, Origin, SaveBase, Store, WatchMode};
    let root = crate::test_support::fresh_dir("tine-own-race-");
    fs::create_dir_all(root.join("pages")).unwrap();
    let path = root.join("pages/A.md");
    fs::write(&path, "- before\n").unwrap();
    let store = Arc::new(
        Store::open(
            &root,
            OpenOptions {
                watch: WatchMode::Poll,
                ..Default::default()
            },
        )
        .unwrap()
        .0,
    );
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    store.whole_graph().unwrap();
    let changes = store.subscribe();
    let id = PageId::from("pages/A.md");
    let read = store.page(&id).unwrap();
    let mut doc = read.doc;
    doc.blocks[0].raw = "own save".into();
    let saving = host_writer.clone();
    let mut tx = store.page_plan(Some(EditKind::ReplacePage));
    tx.save_page(
        &[EditKind::ReplacePage],
        &id,
        SaveBase::Existing(read.rev),
        &doc,
    );
    let op = tx.plan().unwrap();
    let save = std::thread::spawn(move || saving.apply(op));
    let pause = pause_own_publication_ext(&store, &path, "own save");
    tine_store::test_host_probes::set_note_own_pause(&store, None);
    fs::write(&path, "- before\n").unwrap();
    release_hook(&pause);
    assert!(matches!(save.join().unwrap(), Ok(_)));
    assert!(host_writer.quiesce_for_tests(Duration::from_secs(20)));
    let observed: Vec<_> = std::iter::from_fn(|| changes.try_recv().unwrap()).collect();
    assert!(observed.iter().any(|change| {
        change.origin == Origin::External
            && change.files.iter().any(|(file, kind, _)| {
                file.as_str() == "pages/A.md" && *kind == ChangeKind::Modified
            })
    }));
    assert!(store
        .whole_graph()
        .unwrap()
        .corpus(None, false)
        .pages
        .iter()
        .any(|page| page.name == "A" && page.document.roots[0].raw().contains("before")));
    let read = store.page(&PageId::from("pages/A.md")).unwrap();
    let mut doc = read.doc;
    doc.blocks[0].raw = "second own save".into();
    let saving = host_writer.clone();
    let mut tx = store.page_plan(Some(EditKind::ReplacePage));
    tx.save_page(
        &[EditKind::ReplacePage],
        &PageId::from("pages/A.md"),
        SaveBase::Existing(read.rev),
        &doc,
    );
    let op = tx.plan().unwrap();
    let save = std::thread::spawn(move || saving.apply(op));
    let pause = pause_own_publication_ext(&store, &path, "second own save");
    tine_store::test_host_probes::set_note_own_pause(&store, None);
    fs::remove_file(&path).unwrap();
    release_hook(&pause);
    assert!(matches!(save.join().unwrap(), Ok(_)));
    assert!(host_writer.quiesce_for_tests(Duration::from_secs(20)));
    let observed: Vec<_> = std::iter::from_fn(|| changes.try_recv().unwrap()).collect();
    assert!(observed
        .iter()
        .any(|change| change.origin == Origin::External
            && change.files.iter().any(
                |(file, kind, _)| file.as_str() == "pages/A.md" && *kind == ChangeKind::Removed
            )));
    assert!(store
        .whole_graph()
        .unwrap()
        .corpus(None, false)
        .pages
        .iter()
        .all(|page| page.name != "A"));
    store.close();
    drop(store);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn notify_rewatches_recreated_managed_directory() {
    let _integration = crate::integration_lock();
    use tine_store::{ChangeKind, EditKind, OpenOptions, Origin, SaveBase, Store, WatchMode};
    let root = crate::test_support::fresh_dir("tine-rewatch-");
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::create_dir_all(root.join("journals")).unwrap();
    fs::write(root.join("pages/A.md"), "- before\n").unwrap();
    let store = Store::open(
        &root,
        OpenOptions {
            watch: WatchMode::Notify,
            ..Default::default()
        },
    )
    .unwrap()
    .0;
    let store = std::sync::Arc::new(store);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    store.whole_graph().unwrap();
    let changes = store.subscribe();
    fs::remove_dir_all(root.join("pages")).unwrap();
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::write(root.join("pages/B.md"), "- after\n").unwrap();
    let deadline = tine_base::clock::Instant::now() + Duration::from_secs(8);
    let mut observed = false;
    while tine_base::clock::Instant::now() < deadline {
        if let Some(change) = changes.try_recv().unwrap() {
            if change.origin == Origin::External
                && change.files.iter().any(|(id, kind, _)| {
                    id.as_str() == "pages/B.md" && *kind == ChangeKind::Created
                })
            {
                observed = true;
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(observed, "recreated directory contents must be observed");
    assert!(store
        .whole_graph()
        .unwrap()
        .corpus(None, false)
        .pages
        .iter()
        .any(|page| page.name == "B"));
    let b = PageId::from("pages/B.md");
    let read = store.page(&b).unwrap();
    let mut doc = read.doc;
    doc.blocks[0].raw = "saved after rewatch".into();
    host_writer
        .save(
            EditKind::ReplacePage,
            &b,
            SaveBase::Existing(read.rev),
            &doc,
        )
        .unwrap();
    assert!(store
        .whole_graph()
        .unwrap()
        .corpus(None, false)
        .pages
        .iter()
        .any(|page| {
            page.name == "B" && page.document.roots[0].raw().contains("saved after rewatch")
        }));
    store.close();
    drop(store);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn failed_save_external_delete_is_external_and_own_trash_stays_own() {
    let _integration = crate::integration_lock();
    use tine_engine::{TrashIf, WriteEngine as _};
    use tine_store::{ChangeKind, Depth, EditKind, Origin, SaveBase, Store};
    let root = crate::test_support::fresh_dir("tine-delete-origin-");
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::write(root.join("pages/A.md"), "- old A\n").unwrap();
    fs::write(root.join("pages/B.md"), "- old B\n").unwrap();
    let store = Store::open(&root, Default::default()).unwrap().0;
    let store = std::sync::Arc::new(store);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    store.whole_graph().unwrap();
    let changes = store.subscribe();
    let a = PageId::from("pages/A.md");
    let b = PageId::from("pages/B.md");
    let read_a = store.page(&a).unwrap();
    let read_b = store.page(&b).unwrap();
    let mut doc = read_a.doc;
    doc.blocks[0].raw = "new A".into();
    let mut tx = store.page_plan(Some(EditKind::ReplacePage));
    tx.save_page(
        &[EditKind::ReplacePage],
        &a,
        SaveBase::Existing(read_a.rev),
        &doc,
    );
    let op = tx.plan().unwrap();
    // The outside delete lands after planning; the host's guard finds it.
    fs::remove_file(root.join("pages/A.md")).unwrap();
    assert!(matches!(
        host_writer.apply(op),
        Err(tine_pagehost::ApplyRefusal::Changed)
    ));
    assert!(host_writer.quiesce_for_tests(Duration::from_secs(20)));
    store.refresh(Depth::Stamps).unwrap();
    // A hold's retired rows publish a change that names no file.
    let named = || loop {
        let change = changes.try_recv().unwrap().expect("a published change");
        if !change.files.is_empty() {
            break change;
        }
    };
    let deleted = named();
    assert_eq!(deleted.origin, Origin::External);
    assert!(deleted
        .files
        .iter()
        .any(|(id, kind, _)| { id == &a.file() && *kind == ChangeKind::Removed }));
    let mut tx = store.page_plan(Some(EditKind::ReplacePage));
    tx.trash(&b.file(), read_b.rev, TrashIf::Any);
    host_writer.apply(tx.plan().unwrap()).unwrap();
    let trashed = named();
    assert_eq!(trashed.origin, Origin::Own);
    assert!(trashed
        .files
        .iter()
        .any(|(id, kind, _)| { id == &b.file() && *kind == ChangeKind::Removed }));
    store.close();
    drop(store);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn streamed_create_uses_recorded_revision_for_own_publication() {
    let _integration = crate::integration_lock();
    let root = crate::test_support::fresh_dir("tine-stream-own-");
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::create_dir_all(root.join("assets")).unwrap();
    let source = root.join("stream-source.bin");
    fs::write(&source, b"stream content").unwrap();
    let store = Store::open(&root, Default::default()).unwrap().0;
    store.whole_graph().unwrap();
    let changes = store.subscribe();
    let stream_id = store.file_id(Area::Assets, "stream.bin").unwrap();
    let bytes_id = store.file_id(Area::Assets, "bytes.bin").unwrap();
    store.inject_fault(tine_store::FaultPoint::RemoveStreamStageAfterWrite);
    let tx = store
        .transaction(Some(tine_store::EditKind::ReplacePage))
        .create(
            &stream_id,
            tine_engine::Content::Stream {
                source: File::open(&source).unwrap(),
                max_bytes: 1024,
            },
        );
    assert!(matches!(
        tx.commit(),
        tine_engine::TxOutcome::Committed { .. }
    ));
    let stream_change = changes.try_recv().unwrap().unwrap();
    assert_eq!(stream_change.origin, Origin::Own);
    assert!(stream_change
        .files
        .iter()
        .any(|(id, _, _)| id == &stream_id));
    store.refresh(tine_store::Depth::Stamps).unwrap();
    assert!(
        changes.try_recv().unwrap().is_none(),
        "present streamed asset was removed by a full watcher scan"
    );
    store.set_watch_mode(WatchMode::Poll);
    let tx = store
        .transaction(Some(tine_store::EditKind::ReplacePage))
        .create(
            &bytes_id,
            tine_engine::Content::Bytes(b"byte content".to_vec()),
        );
    assert!(matches!(
        tx.commit(),
        tine_engine::TxOutcome::Committed { .. }
    ));
    assert_eq!(changes.try_recv().unwrap().unwrap().origin, Origin::Own);
    store.refresh(tine_store::Depth::Stamps).unwrap();
    assert!(
        changes.try_recv().unwrap().is_none(),
        "present byte asset was removed by a full watcher scan"
    );
    let tx = store
        .transaction(Some(tine_store::EditKind::ReplacePage))
        .replace(
            &bytes_id,
            tine_store::test_host_probes::file_rev_from_file(&root.join("assets/bytes.bin"))
                .unwrap(),
            b"replaced content".to_vec(),
        );
    assert!(matches!(
        tx.commit(),
        tine_engine::TxOutcome::Committed { .. }
    ));
    assert_eq!(changes.try_recv().unwrap().unwrap().origin, Origin::Own);
    store.refresh(tine_store::Depth::Stamps).unwrap();
    assert!(
        changes.try_recv().unwrap().is_none(),
        "present replaced asset was removed by a full watcher scan"
    );
    let moved_id = store.file_id(Area::Assets, "moved.bin").unwrap();
    let tx = store
        .transaction(Some(tine_store::EditKind::ReplacePage))
        .move_file(
            &bytes_id,
            tine_store::test_host_probes::file_rev_from_file(&root.join("assets/bytes.bin"))
                .unwrap(),
            &moved_id,
            None,
        );
    assert!(matches!(
        tx.commit(),
        tine_engine::TxOutcome::Committed { .. }
    ));
    assert_eq!(changes.try_recv().unwrap().unwrap().origin, Origin::Own);
    store.refresh(tine_store::Depth::Stamps).unwrap();
    assert!(
        changes.try_recv().unwrap().is_none(),
        "present moved asset was removed by a full watcher scan"
    );
    let tx = store
        .transaction(Some(tine_store::EditKind::ReplacePage))
        .trash(
            &moved_id,
            tine_store::test_host_probes::file_rev_from_file(&root.join("assets/moved.bin"))
                .unwrap(),
            tine_engine::TrashIf::Any,
        );
    assert!(matches!(
        tx.commit(),
        tine_engine::TxOutcome::Committed { .. }
    ));
    assert_eq!(changes.try_recv().unwrap().unwrap().origin, Origin::Own);
    store.refresh(tine_store::Depth::Stamps).unwrap();
    assert!(
        changes.try_recv().unwrap().is_none(),
        "trashed asset was reported twice"
    );
    store.close();
    drop(store);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn own_config_replace_is_not_removed_by_page_inventory_scan() {
    let _integration = crate::integration_lock();
    let root = crate::test_support::fresh_dir("tine-config-own-scan-");
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::create_dir_all(root.join("logseq")).unwrap();
    let path = root.join("logseq/config.edn");
    fs::write(&path, "{:foo 1}\n").unwrap();
    let store = Store::open(&root, Default::default()).unwrap().0;
    store.whole_graph().unwrap();
    let changes = store.subscribe();
    let id = store.file_id(Area::Meta, "config.edn").unwrap();
    let tx = store
        .transaction(Some(tine_store::EditKind::ReplacePage))
        .replace(
            &id,
            tine_store::test_host_probes::file_rev_from_file(&path).unwrap(),
            b"{:foo 2}\n".to_vec(),
        );
    assert!(matches!(
        tx.commit(),
        tine_engine::TxOutcome::Committed { .. }
    ));
    assert_eq!(changes.try_recv().unwrap().unwrap().origin, Origin::Own);
    store.refresh(tine_store::Depth::Stamps).unwrap();
    assert!(
        changes.try_recv().unwrap().is_none(),
        "present config was removed by page inventory scan"
    );
    store.close();
    drop(store);
    fs::remove_dir_all(root).unwrap();
}

#[cfg(unix)]
#[test]
fn raced_approved_external_asset_is_modified_not_removed() {
    let _integration = crate::integration_lock();
    use std::os::unix::fs::symlink;

    let root = crate::test_support::fresh_dir("tine-approved-asset-race-");
    let outside = root.with_extension("assets");
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::create_dir_all(&outside).unwrap();
    symlink(&outside, root.join("assets")).unwrap();
    let store = Arc::new(
        Store::open(
            &root,
            OpenOptions {
                approved_external_assets: Some(outside.clone()),
                ..Default::default()
            },
        )
        .unwrap()
        .0,
    );
    store.whole_graph().unwrap();
    let changes = store.subscribe();
    let pause: TestPause = Arc::new((Mutex::new((false, false)), Condvar::new()));
    tine_store::test_host_probes::set_note_own_pause(&store, Some(Arc::clone(&pause)));
    let id = store.file_id(Area::Assets, "raced.bin").unwrap();
    let writing = Arc::clone(&store);
    let tx = std::thread::spawn(move || {
        let tx = writing
            .transaction(Some(tine_store::EditKind::ReplacePage))
            .create(&id, tine_engine::Content::Bytes(b"own".to_vec()));
        tx.commit()
    });
    wait_hook(&pause);
    fs::write(outside.join("raced.bin"), b"external").unwrap();
    release_hook(&pause);
    assert!(matches!(
        tx.join().unwrap(),
        tine_engine::TxOutcome::Committed { .. }
    ));
    let own = changes.try_recv().unwrap().unwrap();
    let external = changes.try_recv().unwrap().unwrap();
    assert_eq!(own.origin, Origin::Own);
    assert_eq!(external.origin, Origin::External);
    assert!(
        external
            .files
            .iter()
            .any(|(id, kind, _)| id.as_str() == "assets/raced.bin"
                && *kind == ChangeKind::Modified),
        "race change: {external:?}"
    );
    assert_eq!(fs::read(outside.join("raced.bin")).unwrap(), b"external");
    store.close();
    drop(store);
    fs::remove_dir_all(root).unwrap();
    fs::remove_dir_all(outside).unwrap();
}

#[test]
fn oversized_page_refuses_save_and_every_host_plan_writes_nothing() {
    let _integration = crate::integration_lock();
    use tine_engine::{TrashIf, WriteEngine as _};
    use tine_store::test_host_probes as probes;
    use tine_store::{EditKind, Refusal, SaveBase, Store, Why};
    let root = crate::test_support::fresh_dir("tine-opaque-page-");
    fs::create_dir_all(root.join("pages")).unwrap();
    let a_path = root.join("pages/A.md");
    let file = File::create(&a_path).unwrap();
    file.set_len(tine_store::PARSE_INPUT_MAX_BYTES + 1).unwrap();
    fs::write(root.join("pages/Small.md"), "- small\n").unwrap();
    let store = Arc::new(Store::open(&root, Default::default()).unwrap().0);
    store.whole_graph().unwrap();
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    let a = PageId::from("pages/A.md");
    let a_rev = probes::file_rev_from_file(&a_path).unwrap();
    let doc = store.page(&PageId::from("pages/Small.md")).unwrap().doc;
    assert!(matches!(
        host_writer.save(
            EditKind::ReplacePage,
            &a,
            SaveBase::Existing(a_rev.clone()),
            &doc
        ),
        Err(crate::test_host_writer::SaveRefused::Planned(Why::Refused(
            Refusal::InvalidTarget(_)
        )))
    ));
    // A host operation carries staged bytes, and these bytes cannot be staged.
    let moved = FileId::from("pages/Moved.md".to_string());
    let mut plan = store.page_plan(Some(EditKind::ReplacePage));
    plan.move_file(&a.file(), a_rev.clone(), &moved, None);
    assert!(matches!(
        plan.plan().unwrap_err(),
        Why::Refused(Refusal::InvalidTarget(_))
    ));
    let mut plan = store.page_plan(Some(EditKind::ReplacePage));
    plan.trash(&a.file(), a_rev, TrashIf::Any);
    assert!(matches!(
        plan.plan().unwrap_err(),
        Why::Refused(Refusal::InvalidTarget(_))
    ));
    assert_eq!(
        fs::metadata(&a_path).unwrap().len(),
        tine_store::PARSE_INPUT_MAX_BYTES + 1
    );
    assert!(!root.join("pages/Moved.md").exists());
    drop(host_writer);
    store.close();
    drop(store);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn rollback_external_live_bytes_publish_as_external() {
    let _integration = crate::integration_lock();
    let root = crate::test_support::fresh_dir("tine-rollback-origin-");
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::create_dir_all(root.join("assets")).unwrap();
    fs::write(root.join("assets/a.edn"), "old A").unwrap();
    let store = Store::open(&root, Default::default()).unwrap().0;
    store.whole_graph().unwrap();
    let changes = store.subscribe();
    let a = store.file_id(Area::Assets, "a.edn").unwrap();
    let tx = store.transaction(None).replace(
        &a,
        store.read(&a, Some(1024)).unwrap().1,
        b"new A".to_vec(),
    );
    store.inject_fault(tine_store::FaultPoint::MidStepIo);
    store.inject_fault(tine_store::FaultPoint::UndoLiveWrite);
    assert!(matches!(
        tx.commit(),
        tine_engine::TxOutcome::NotCommitted { .. }
    ));
    let found: Vec<_> = std::iter::from_fn(|| changes.try_recv().unwrap()).collect();
    assert!(
        found.iter().any(|change| {
            change.origin == Origin::External && change.files.iter().any(|(id, _, _)| id == &a)
        }),
        "{found:?}"
    );
    assert_eq!(
        store.read(&a, Some(1024)).unwrap().0,
        b"external during undo"
    );
    drop(store);
    fs::remove_dir_all(root).unwrap();
}

fn wait_hook(pause: &TestPause) {
    let (state, ready) = &**pause;
    let mut state = state.lock().unwrap();
    let deadline = tine_base::clock::Instant::now() + Duration::from_secs(10);
    while !state.0 {
        let remaining = deadline.saturating_duration_since(tine_base::clock::Instant::now());
        assert!(!remaining.is_zero(), "test pause hook was not reached");
        state = ready.wait_timeout(state, remaining).unwrap().0;
    }
}

fn release_hook(pause: &TestPause) {
    let (state, ready) = &**pause;
    state.lock().unwrap().1 = true;
    ready.notify_all();
}

#[test]
fn whole_graph_reader_completes_during_writer_and_snapshot_publication() {
    let _integration = crate::integration_lock();
    use tine_store::test_host_probes as probes;
    use tine_store::{EditKind, SaveBase, Store};
    let root = crate::test_support::fresh_dir("tine-d3-noblock-");
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::write(root.join("pages/Source.md"), "- [[Target]] before\n").unwrap();
    let store = Arc::new(Store::open(&root, Default::default()).unwrap().0);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    let old = store.whole_graph().unwrap();
    let id = PageId::from("pages/Source.md");
    for during_cache_write in [true, false] {
        let read = store.page(&id).unwrap();
        let mut doc = read.doc;
        doc.blocks[0].raw.push_str(" edited");
        let pause: TestPause = Arc::new((Mutex::new((false, false)), Condvar::new()));
        if during_cache_write {
            probes::set_cache_publish_pause(&store, Some(Arc::clone(&pause)));
        } else {
            probes::set_publish_pause(&store, Some(Arc::clone(&pause)));
        }
        let writer_store = host_writer.clone();
        let writer_id = id.clone();
        let writer = std::thread::spawn(move || {
            writer_store.save(
                EditKind::ReplacePage,
                &writer_id,
                SaveBase::Existing(read.rev),
                &doc,
            )
        });
        wait_hook(&pause);
        let (send, receive) = mpsc::channel();
        let reader_store = Arc::clone(&store);
        let reader_view = old.clone();
        let reader = std::thread::spawn(move || {
            let acquired = reader_store.whole_graph().unwrap();
            let result = (
                reader_view.backlinks("Target").unwrap().len(),
                acquired.resolve(&tine_names::persisted("Source", tine_names::PageKind::Page)),
            );
            send.send(result).unwrap();
        });
        let result = receive.recv_timeout(Duration::from_secs(2));
        release_hook(&pause);
        if during_cache_write {
            probes::set_cache_publish_pause(&store, None);
        } else {
            probes::set_publish_pause(&store, None);
        }
        assert!(matches!(writer.join().unwrap(), Ok(_)));
        reader.join().unwrap();
        let (count, resolved) = result.expect("reader blocked behind writer publication");
        assert_eq!(count, 1);
        assert!((resolved).is_existing());
    }
    store.close();
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn reader_registration_during_publication_neither_waits_nor_goes_stale() {
    let _integration = crate::integration_lock();
    use tine_store::test_host_probes as probes;
    use tine_store::{EditKind, QuerySubscription, SaveBase, Store};
    let root = crate::test_support::fresh_dir("tine-d3-unlinked-");
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::write(root.join("pages/Source.md"), "- before\n").unwrap();
    fs::write(root.join("pages/Target.md"), "- target\n").unwrap();
    let store = Arc::new(Store::open(&root, Default::default()).unwrap().0);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    store.whole_graph().unwrap();
    let id = PageId::from("pages/Source.md");
    let read = store.page(&id).unwrap();
    let mut doc = read.doc;
    // Not a mention of Target: only the late registration can fire its key.
    doc.blocks[0].raw.push_str(" edited");
    let pause: TestPause = Arc::new((Mutex::new((false, false)), Condvar::new()));
    probes::set_publish_pause(&store, Some(Arc::clone(&pause)));
    let writer_store = host_writer.clone();
    let writer = std::thread::spawn(move || {
        writer_store.save(
            EditKind::ReplacePage,
            &id,
            SaveBase::Existing(read.rev),
            &doc,
        )
    });
    wait_hook(&pause);
    assert!(
        !probes::writer_try_lock_ok(&store),
        "publication holds the writer"
    );
    let (send, receive) = mpsc::channel();
    let register_store = Arc::clone(&store);
    let register = std::thread::spawn(move || {
        register_store.register_unlinked_reference("late".into(), Some("Target".into()));
        let (query, _) = tine_query::parse_query_text(
            "@page and name = 'Target'",
            tine_query::QueryDialect::Tql,
            tine_config::date::JournalDate::today(),
        );
        register_store
            .register_query_subscription(
                "late-query".into(),
                Some(QuerySubscription::Query {
                    query,
                    context: Default::default(),
                }),
                None,
            )
            .unwrap();
        send.send(()).unwrap();
    });
    let registered = receive.recv_timeout(Duration::from_secs(2));
    release_hook(&pause);
    probes::set_publish_pause(&store, None);
    assert!(matches!(writer.join().unwrap(), Ok(_)));
    register.join().unwrap();
    registered.expect("registration waited behind the writer");
    let (fires_text, fires_query) = probes::published_answers_fire(&store, "target", "late-query");
    assert!(fires_text);
    assert!(fires_query);
    store.close();
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn whole_graph_carries_only_unaffected_backlink_memos() {
    let _integration = crate::integration_lock();
    use tine_store::test_host_probes as probes;
    use tine_store::{EditKind, SaveBase, Store};
    let root = crate::test_support::fresh_dir("tine-d3-memos-");
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::write(root.join("pages/A.md"), "- [[Alpha]] original\n").unwrap();
    fs::write(root.join("pages/B.md"), "- [[Beta]] original\n").unwrap();
    let store = Store::open(&root, Default::default()).unwrap().0;
    let store = std::sync::Arc::new(store);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    let old = store.whole_graph().unwrap();
    assert_eq!(old.backlinks("Alpha").unwrap().len(), 1);
    assert_eq!(old.backlinks("Beta").unwrap().len(), 1);
    let id = PageId::from("pages/A.md");
    let read = store.page(&id).unwrap();
    let mut doc = read.doc;
    doc.blocks[0].raw = "[[Alpha]] edited".into();
    host_writer
        .save(
            EditKind::ReplacePage,
            &id,
            SaveBase::Existing(read.rev),
            &doc,
        )
        .unwrap();
    let fresh = store.whole_graph().unwrap();
    let before = probes::result_dto_constructions();
    assert_eq!(fresh.backlinks("Beta").unwrap().len(), 1);
    assert_eq!(probes::result_dto_constructions(), before);
    let alpha = fresh.backlinks("Alpha").unwrap();
    assert!(probes::result_dto_constructions() > before);
    assert_eq!(alpha[0].blocks[0].raw, "[[Alpha]] edited");
    assert_eq!(
        old.backlinks("Alpha").unwrap()[0].blocks[0].raw,
        "[[Alpha]] original"
    );
    store.close();
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn whole_graph_concurrent_reader_writer_watcher_loop() {
    let _integration = crate::integration_lock();
    use std::sync::atomic::AtomicUsize;
    use tine_base::clock::Instant;
    use tine_names::inventory::InventoryScope;
    use tine_store::{Depth, EditKind, QueryDialect, SaveBase, Store};
    let root = crate::test_support::fresh_dir("tine-d3-loop-");
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::write(root.join("pages/Writer.md"), "- [[Target]] initial\n").unwrap();
    fs::write(root.join("pages/External.md"), "- outside initial\n").unwrap();
    let store = Arc::new(Store::open(&root, Default::default()).unwrap().0);
    store.whole_graph().unwrap();
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    let stop = Arc::new(AtomicBool::new(false));
    let reads = Arc::new(AtomicUsize::new(0));
    let mut threads = Vec::new();
    for _ in 0..3 {
        let store = Arc::clone(&store);
        let stop = Arc::clone(&stop);
        let reads = Arc::clone(&reads);
        threads.push(std::thread::spawn(move || {
            while !stop.load(Ordering::Acquire) {
                let view = store.whole_graph().unwrap();
                let rev = view.rev();
                let page_count = view.corpus(None, false).pages.len();
                let _ = view.backlinks("Target").unwrap();
                let _ = view.query("[[Target]]", QueryDialect::Simple).unwrap();
                let _ = view.resolve(&tine_names::persisted(
                    "External",
                    tine_names::PageKind::Page,
                ));
                let _ = view.inventory(InventoryScope::All);
                assert_eq!(view.rev(), rev);
                assert_eq!(view.corpus(None, false).pages.len(), page_count);
                reads.fetch_add(1, Ordering::Relaxed);
            }
        }));
    }
    let writer_store = host_writer.clone();
    let reading = Arc::clone(&store);
    let writer_stop = Arc::clone(&stop);
    threads.push(std::thread::spawn(move || {
        let id = PageId::from("pages/Writer.md");
        let mut n = 0;
        while !writer_stop.load(Ordering::Acquire) {
            let read = reading.page(&id).unwrap();
            let mut doc = read.doc;
            doc.blocks[0].raw = format!("[[Target]] edit {n}");
            writer_store
                .save(
                    EditKind::ReplacePage,
                    &id,
                    SaveBase::Existing(read.rev),
                    &doc,
                )
                .unwrap();
            n += 1;
        }
    }));
    let watch_store = Arc::clone(&store);
    let watch_stop = Arc::clone(&stop);
    let external = root.join("pages/External.md");
    threads.push(std::thread::spawn(move || {
        let mut n = 0;
        while !watch_stop.load(Ordering::Acquire) {
            fs::write(&external, format!("- outside {n}\n")).unwrap();
            watch_store.refresh(Depth::Stamps).unwrap();
            n += 1;
        }
    }));
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(2) {
        std::thread::sleep(Duration::from_millis(20));
    }
    stop.store(true, Ordering::Release);
    for thread in threads {
        thread.join().unwrap();
    }
    assert!(reads.load(Ordering::Relaxed) > 0);
    store.close();
    fs::remove_dir_all(root).unwrap();
}

fn view_answers(view: &tine_store::WholeGraph) -> Vec<(&'static str, String)> {
    let cancel = tine_store::Cancel::default();
    let query_rows = |dialect| match view.query("[[Target]]", dialect).unwrap() {
        tine_store::QueryResult::Simple(rows) => format!("{rows:?}"),
        tine_store::QueryResult::Advanced(rows) => format!("{rows:?}"),
    };
    let resolved = |name| {
        let target = view.resolve(&tine_names::persisted(name, tine_names::PageKind::Page));
        if let Some(id) = target.claimant() {
            format!("existing:{id:?}:{:?}", target.alternates())
        } else if target.is_alias() {
            format!("alias:{:?}", target.alias_owners())
        } else if let Some(proposal) = target.proposal() {
            format!("absent:{:?}", proposal.path())
        } else {
            "none".to_owned()
        }
    };
    let mut assets: Vec<_> = tine_store::test_host_probes::view_referenced_assets(&view)
        .iter()
        .cloned()
        .collect();
    assets.sort();
    vec![
        ("rev", format!("{:?}", view.rev())),
        ("unreadable_files", format!("{:?}", view.unreadable_files())),
        (
            "corpus",
            format!(
                "{:?}",
                view.corpus(None, false)
                    .pages
                    .iter()
                    .map(|p| &p.name)
                    .collect::<Vec<_>>()
            ),
        ),
        ("referenced_assets", format!("{assets:?}")),
        (
            "inventory",
            format!(
                "{:?}",
                view.inventory(tine_names::inventory::InventoryScope::All)
                    .0
                    .iter()
                    .map(|entry| &entry.name)
                    .collect::<Vec<_>>()
            ),
        ),
        (
            "explicit_referrers",
            format!("{:?}", view.explicit_referrers(&["Target".into()])),
        ),
        ("resolve", resolved("New Alias")),
        ("resolve_absent", resolved("A/B")),
        ("query_simple", query_rows(tine_store::QueryDialect::Simple)),
        (
            "query_advanced",
            query_rows(tine_store::QueryDialect::Advanced),
        ),
        (
            "search",
            format!(
                "{:?}",
                view.search(
                    &tine_store::SearchRequest {
                        transliteration: false,
                        text: "Target".into(),
                        within: None,
                        page_limit: 10,
                        block_limit: 10,
                        explain: false,
                        page_match_scope: None,
                        page_view: None,
                        block_view: None,
                    },
                    &cancel
                )
                .unwrap()
                .hits
            ),
        ),
        (
            "backlinks",
            format!("{:?}", view.backlinks("Target").unwrap()),
        ),
        (
            "unlinked_references",
            format!("{:?}", view.unlinked_references("Target").unwrap()),
        ),
        (
            "backlink_filter_context",
            format!("{:?}", view.backlink_filter_context("Target", &[]).unwrap()),
        ),
        (
            "blocks",
            format!("{:?}", view.blocks(&["d3-block".into()], true).unwrap()),
        ),
        (
            "preview_block",
            format!(
                "{:?}",
                view.preview_block(&tine_text::authored::IdOperand::exact("d3-block"), 10)
                    .unwrap()
            ),
        ),
        (
            "block_referrers",
            format!("{:?}", view.block_referrers("d3-block").unwrap()),
        ),
        ("block_ref_counts", format!("{:?}", view.block_ref_counts())),
        (
            "complete_page_names",
            format!(
                "{:?}",
                view.complete_page_names("", 20, None, false, None)
                    .into_iter()
                    .map(|(page, _)| page)
                    .collect::<Vec<_>>()
                    .iter()
                    .map(|entry| &entry.name)
                    .collect::<Vec<_>>()
            ),
        ),
        (
            "find_blocks",
            format!("{:?}", view.find_blocks("Target", 10, &cancel).unwrap()),
        ),
        (
            "export_query_subtrees",
            format!(
                "{:?}",
                view.export_query_subtrees(&[QueryExportSpec {
                    key: "d3".into(),
                    query: "[[Target]]".into(),
                    dialect: Default::default(),
                }])
                .unwrap()
            ),
        ),
        (
            "property_facets",
            format!(
                "{:?}",
                view.property_facets(tine_store::FacetPolicy::CompletionKeys)
            ),
        ),
        ("templates", format!("{:?}", view.templates())),
        (
            "page_icons",
            format!("{:?}", view.page_icons(&["Source".into()])),
        ),
        (
            "journal_content_days",
            format!("{:?}", view.journal_content_days()),
        ),
    ]
}

#[test]
fn whole_graph_view_is_stable_across_external_publication() {
    let _integration = crate::integration_lock();
    use tine_engine::{Content, TxOutcome, WriteEngine as _};
    use tine_names::inventory::InventoryScope;
    use tine_store::{Depth, EditKind, SaveBase, Store};
    let root = crate::test_support::fresh_dir("tine-d3-stability-");
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::write(root.join("pages/Source.md"), "- [[Target]] before\n").unwrap();
    let store = Store::open(&root, Default::default()).unwrap().0;
    let store = std::sync::Arc::new(store);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    let old = store.whole_graph().unwrap();
    let original_answers = view_answers(&old);
    let old_corpus = old.corpus(None, false).pages.len();
    let old_backlinks = old.backlinks("Target").unwrap().len();
    let old_inventory = old.inventory(InventoryScope::All).0.len();
    assert!((old.resolve(&tine_names::persisted("Added", tine_names::PageKind::Page))).is_absent());

    let source = PageId::from("pages/Source.md");
    let read = store.page(&source).unwrap();
    let mut doc = read.doc;
    doc.blocks[0].raw = "[[Target]] after save".into();
    host_writer
        .save(
            EditKind::ReplacePage,
            &source,
            SaveBase::Existing(read.rev),
            &doc,
        )
        .unwrap();
    assert_eq!(view_answers(&old), original_answers);
    let fresh_after_save = store.whole_graph().unwrap();
    assert_ne!(view_answers(&fresh_after_save), original_answers);

    let tx = store.transaction(Some(EditKind::ReplacePage)).create(
        &FileId::from("logseq/config.edn".to_owned()),
        Content::Bytes(b"{:file/name-format :triple-lowbar}\n".to_vec()),
    );
    assert!(matches!(tx.commit(), TxOutcome::Committed { .. }));
    assert_eq!(view_answers(&old), original_answers);

    let alias_page = PageDto {
        stamp: None,
        name: "AliasOwner".into(),
        kind: PageKind::Page,
        title: "AliasOwner".into(),
        pre_block: Some("alias:: New Alias".into()),
        blocks: vec![tine_index::model::BlockDto {
            id: "alias-block".into(),
            raw: "owner".into(),
            ..Default::default()
        }],
        rev: None,
        format: Default::default(),
        read_only: false,
        guide: false,
    };
    host_writer
        .save(
            EditKind::ReplacePage,
            &PageId::from("pages/AliasOwner.md"),
            SaveBase::CreateNew,
            &alias_page,
        )
        .unwrap();
    assert_eq!(view_answers(&old), original_answers);

    fs::write(root.join("pages/Added.md"), "- [[Target]] after\n").unwrap();
    store.refresh(Depth::Stamps).unwrap();
    let fresh = store.whole_graph().unwrap();
    assert!(fresh.rev() != old.rev());
    assert_eq!(old.corpus(None, false).pages.len(), old_corpus);
    assert_eq!(old.backlinks("Target").unwrap().len(), old_backlinks);
    assert_eq!(old.inventory(InventoryScope::All).0.len(), old_inventory);
    assert!((old.resolve(&tine_names::persisted("Added", tine_names::PageKind::Page))).is_absent());
    assert!(
        (fresh.resolve(&tine_names::persisted("Added", tine_names::PageKind::Page))).is_existing()
    );
    assert!((fresh.resolve(&tine_names::persisted(
        "New Alias",
        tine_names::PageKind::Page
    )))
    .is_alias());
    assert_eq!(view_answers(&old), original_answers);
    let fresh_answers = view_answers(&fresh);
    store.close();
    fs::remove_dir_all(root).unwrap();
    assert_eq!(view_answers(&old), original_answers);
    assert_eq!(view_answers(&fresh), fresh_answers);
}
