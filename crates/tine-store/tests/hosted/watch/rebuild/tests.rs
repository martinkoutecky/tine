//! Tests of `watch::rebuild::tests` that need a page host or the write engine: they run over the
//! library build of the store, in the integration target, under the module path they had.
use std::fs;
use std::path::{Path, PathBuf};
use tine_names::PageId;

fn temp_root(tag: &str) -> PathBuf {
    let root = crate::test_support::fresh_dir(&format!("tine-{tag}-"));
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::create_dir_all(root.join("journals")).unwrap();
    root
}

/// Rewrite `path` in place with same-length `text` and put its mtime back:
/// what a sync client or restore-from-backup tool does, and the one shape a
/// stat diff cannot see (length and modification time unchanged).
fn rewrite_keeping_stamp(path: &Path, text: &str) {
    let before = fs::metadata(path).unwrap();
    assert_eq!(
        before.len(),
        text.len() as u64,
        "the rewrite must keep the length"
    );
    fs::write(path, text).unwrap();
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(before.modified().unwrap())
        .unwrap();
    let after = fs::metadata(path).unwrap();
    assert_eq!(
        (after.len(), after.modified().unwrap()),
        (before.len(), before.modified().unwrap())
    );
}

/// An open editor keeps its base revision across the rebuild: a save made
/// over a file the rebuild found changed is refused as a stale save.
#[test]
fn rebuild_leaves_an_open_editors_base_revision_stale_not_overwritten() {
    let _integration = crate::integration_lock();
    let root = temp_root("rebuild-stale-base");
    let path = root.join("pages/A.md");
    fs::write(&path, "- old one\n").unwrap();
    let store = std::sync::Arc::new(
        tine_store::Store::open(
            &root,
            tine_store::OpenOptions {
                watch: tine_store::WatchMode::Poll,
                ..Default::default()
            },
        )
        .unwrap()
        .0,
    );
    store.whole_graph().unwrap();
    store.stop_watcher_for_tests();
    let id = PageId::from("pages/A.md");
    let open_editor = store.page(&id).unwrap();

    rewrite_keeping_stamp(&path, "- new one\n");
    store.refresh(tine_store::Depth::Rebuild).unwrap();

    let mut doc = open_editor.doc.clone();
    doc.blocks[0].raw = "editor text".into();
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    match host_writer.save(
        tine_store::EditKind::ReplacePage,
        &id,
        tine_store::SaveBase::Existing(open_editor.rev),
        &doc,
    ) {
        Err(crate::test_host_writer::SaveRefused::Planned(tine_store::Why::Conflict {
            ..
        })) => {}
        other => panic!("a stale save over the rebuilt file was not refused: {other:?}"),
    }
    assert_eq!(fs::read_to_string(&path).unwrap(), "- new one\n");
    drop(host_writer);
    store.close();
    drop(store);
    fs::remove_dir_all(root).unwrap();
}
