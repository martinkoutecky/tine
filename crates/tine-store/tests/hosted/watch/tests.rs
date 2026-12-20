//! Tests of `watch::tests` that need a page host or the write engine: they run over the
//! library build of the store, in the integration target, under the module path they had.
use std::fs;
use std::path::PathBuf;
use std::time::Duration;
use tine_base::clock::Instant;
use tine_engine::transaction::WriteEngine;
use tine_store::{OpenOptions, Store, WatchMode};

fn temp_root(tag: &str) -> PathBuf {
    let root = crate::test_support::fresh_dir(&format!("tine-{tag}-"));
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::create_dir_all(root.join("journals")).unwrap();
    root
}

/// GH #623, at the real watcher: a page save through the store is followed
/// by no full stat diff of the graph.
#[cfg(any(target_os = "linux", target_os = "windows"))]
#[test]
fn a_page_save_never_triggers_a_full_stat_diff() {
    let _integration = crate::integration_lock();
    let root = temp_root("own-save-no-full-diff");
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::write(root.join("pages/A.md"), "- old\n").unwrap();
    let store = tine_store::Store::open(
        &root,
        tine_store::OpenOptions {
            approved_external_assets: None,
            watch: tine_store::WatchMode::Notify,
            launch_checkpoint: None,
        },
    )
    .unwrap()
    .0;
    let store = std::sync::Arc::new(store);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    store.whole_graph().unwrap();
    std::thread::sleep(Duration::from_millis(400));
    let before = tine_store::test_host_probes::event_full_diffs(&store);
    let id = tine_names::PageId::from("pages/A.md");
    for round in 0..3 {
        let read = store.page(&id).unwrap();
        let mut doc = read.doc;
        doc.blocks[0].raw = format!("edit {round}");
        host_writer
            .save(
                tine_store::EditKind::ReplacePage,
                &id,
                tine_store::SaveBase::Existing(read.rev),
                &doc,
            )
            .unwrap();
        std::thread::sleep(Duration::from_millis(600));
    }
    assert_eq!(
        tine_store::test_host_probes::event_full_diffs(&store) - before,
        0,
        "a save was followed by a full stat diff"
    );
    // A real external edit is still seen.
    fs::write(root.join("pages/A.md"), "- external\n").unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !store.page(&id).unwrap().doc.blocks[0]
        .raw
        .contains("external")
    {
        assert!(Instant::now() < deadline, "external edit never observed");
        std::thread::sleep(Duration::from_millis(50));
    }
    drop(host_writer);
    store.close();
    drop(store);
    fs::remove_dir_all(root).unwrap();
}

/// No page takes the copy path (`atomic_copy_new` / `atomic_copy_file_new`),
/// so its temps never cost the page lane a full stat diff: a streamed
/// page create is refused before any write, and the watcher sees nothing.
/// Pages are written only by the page host, through `PreparedWrite`.
#[cfg(any(target_os = "linux", target_os = "windows"))]
#[test]
fn a_streamed_page_create_is_refused_before_any_write() {
    let _integration = crate::integration_lock();
    let root = temp_root("streamed-create-refused");
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::write(root.join("pages/A.md"), "- a\n").unwrap();
    let source = root.join("source.bin");
    fs::write(&source, "- streamed\n").unwrap();
    let store = Store::open(
        &root,
        OpenOptions {
            approved_external_assets: None,
            watch: WatchMode::Notify,
            launch_checkpoint: None,
        },
    )
    .unwrap()
    .0;
    store.whole_graph().unwrap();
    std::thread::sleep(Duration::from_millis(400));
    let before = tine_store::test_host_probes::event_full_diffs(&store);
    let id = store.file_id(tine_store::Area::Pages, "S.md").unwrap();
    let tx = store
        .transaction(Some(tine_store::EditKind::ReplacePage))
        .create(
            &id,
            tine_engine::Content::Stream {
                source: fs::File::open(&source).unwrap(),
                max_bytes: 1024,
            },
        );
    let outcome = tx.commit();
    assert!(
        matches!(
            &outcome,
            tine_engine::TxOutcome::NotCommitted {
                why: tine_store::Why::Refused(tine_store::Refusal::InvalidTarget(_)),
                ..
            }
        ),
        "{outcome:?}"
    );
    let names: Vec<_> = fs::read_dir(root.join("pages"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names, ["A.md"]);
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(
        tine_store::test_host_probes::event_full_diffs(&store) - before,
        0
    );
    store.close();
    drop(store);
    fs::remove_dir_all(root).unwrap();
}
