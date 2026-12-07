//! GH #623 (comment 17): trashing an image after dropping its reference from
//! one block. The backend keeps a file the published graph still references and
//! reports `TrashOutcome::Referenced`, never an error to match by text; once
//! the saves that dropped every reference have landed, the same call trashes
//! the file.
use crate::test_host_writer::HostWriter;
use std::fs;
use std::sync::Arc;
use tine_names::PageKind;
use tine_names::Request;
use tine_ops::assets::{self, TrashOutcome};
use tine_store::{EditKind, SaveBase, Store};

fn fixture(files: &[(&str, &str)]) -> (tempfile::TempDir, Arc<Store>) {
    let root = tempfile::tempdir().unwrap();
    for dir in ["pages", "journals", "logseq", "assets"] {
        fs::create_dir_all(root.path().join(dir)).unwrap();
    }
    for (path, bytes) in files {
        fs::write(root.path().join(path), bytes).unwrap();
    }
    let store = Arc::new(Store::open(root.path(), Default::default()).unwrap().0);
    store.whole_graph().unwrap();
    (root, store)
}

fn drop_reference(store: &Arc<Store>, name: &str) {
    let read = store
        .page_named(Request::legacy(name, PageKind::Page))
        .unwrap()
        .unwrap();
    let mut doc = read.doc.clone();
    for block in &mut doc.blocks {
        block.raw = block
            .raw
            .replace("![a](../assets/x.png)", "")
            .trim()
            .to_string();
    }
    HostWriter::for_store(store)
        .save(
            EditKind::SaveBlock,
            &read.id,
            SaveBase::Existing(read.rev),
            &doc,
        )
        .unwrap();
}

#[test]
fn a_referenced_asset_is_kept_with_a_typed_outcome_until_every_reference_is_saved_away() {
    let _integration_guard = crate::integration_lock();
    let (root, store) = fixture(&[
        ("pages/P.md", "- see ![a](../assets/x.png)\n"),
        ("pages/Q.md", "- also ![a](../assets/x.png)\n"),
        ("assets/x.png", "png"),
    ]);
    let asset = root.path().join("assets/x.png");

    assert_eq!(
        assets::trash_asset(&store, "x.png").unwrap(),
        TrashOutcome::Referenced
    );
    assert!(asset.exists());

    // Dropping the reference from P alone leaves Q's: kept, typed.
    drop_reference(&store, "P");
    assert_eq!(
        assets::trash_asset(&store, "x.png").unwrap(),
        TrashOutcome::Referenced
    );
    assert!(asset.exists());

    // The save that drops the last reference publishes before the trash runs.
    drop_reference(&store, "Q");
    assert_eq!(
        assets::trash_asset(&store, "x.png").unwrap(),
        TrashOutcome::Trashed
    );
    assert!(!asset.exists());
}

#[test]
fn other_trash_failures_stay_errors() {
    let _integration_guard = crate::integration_lock();
    let (_root, store) = fixture(&[("pages/P.md", "- hi\n")]);
    assert!(assets::trash_asset(&store, "gone.png").is_err());
    assert!(assets::trash_asset(&store, "../pages/P.md").is_err());
}

/// A page that uses the asset, written by another program a moment before
/// the trash and not yet published (inside the watcher's debounce, or inside
/// a poll period), keeps the asset: the trash reports `Referenced`. Before,
/// the asset went to the trash and the page showed a broken image.
#[test]
fn an_unpublished_page_that_uses_the_asset_keeps_it() {
    let _integration_guard = crate::integration_lock();
    for watch in [tine_store::WatchMode::Notify, tine_store::WatchMode::Poll] {
        let (root, store) = fixture(&[("pages/P.md", "- hi\n"), ("assets/x.png", "png")]);
        store.set_watch_mode(watch);
        // The mode change wakes the watcher; let that tick pass first.
        std::thread::sleep(std::time::Duration::from_millis(400));
        let published = store.whole_graph().unwrap().rev();
        fs::write(
            root.path().join("pages/New.md"),
            "- uses ![a](../assets/x.png)\n",
        )
        .unwrap();
        assert_eq!(store.whole_graph().unwrap().rev(), published, "{watch:?}");
        assert_eq!(
            assets::trash_asset(&store, "x.png").unwrap(),
            TrashOutcome::Referenced,
            "{watch:?}"
        );
        assert!(root.path().join("assets/x.png").exists(), "{watch:?}");
        store.close();
    }
}
