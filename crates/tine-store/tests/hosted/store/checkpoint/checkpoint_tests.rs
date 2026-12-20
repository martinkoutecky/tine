//! Tests of `store::checkpoint::checkpoint_tests` that need a page host or the write engine: they run over the
//! library build of the store, in the integration target, under the module path they had.
//! Launch checkpoint (ADR 0070): round trip, fallbacks, racy stamps, R5.
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};
use tine_names::PageId;
use tine_store::test_host_probes as probes;
use tine_store::{OpenOptions, Store, WatchMode};

fn set_mtime(path: &Path, when: SystemTime) {
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(when)
        .unwrap();
}

fn old() -> SystemTime {
    SystemTime::now() - Duration::from_secs(3600)
}

/// A small graph whose files are all outside the racy window.
fn graph() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    for dir in ["pages", "journals", "logseq"] {
        fs::create_dir_all(root.path().join(dir)).unwrap();
    }
    let files = [
        (
            "logseq/config.edn",
            "{:preferred-format :markdown}\n".to_owned(),
        ),
        ("pages/A.md", "- links [[One]]\n".to_owned()),
        (
            "pages/B.md",
            "alias:: Bee\ntags:: t0\n\n- TODO [#A] see [[A]] #t1\n  - child ((x))\n".to_owned(),
        ),
        (
            "pages/One.md",
            "title:: One\n- icon:: x\n- body\n".to_owned(),
        ),
        ("pages/C.org", "* heading [[A]]\n** child\n".to_owned()),
        ("journals/2026_01_02.md", "- day [[B]] [[Bee]]\n".to_owned()),
    ];
    for (rel, text) in files {
        let path = root.path().join(rel);
        fs::write(&path, text).unwrap();
        set_mtime(&path, old());
    }
    root
}

fn open_cp(root: &Path, cp: &Path) -> Store {
    Store::open(
        root,
        OpenOptions {
            watch: WatchMode::Poll,
            launch_checkpoint: Some(cp.to_path_buf()),
            ..Default::default()
        },
    )
    .unwrap()
    .0
}

fn load_outcome(store: &Store) -> String {
    store.diagnostics()["checkpoint"]["load"]["outcome"]
        .as_str()
        .unwrap_or("none")
        .to_owned()
}

/// I-13 (D-20261022-GX): the block index is exact, so a warm launch must not
/// serve one built for the written generation's runtime ids. A block typed in
/// the editor carries the editor's id; the loader reassigns runtime ids as a
/// parse does, and every id the loaded pages hold resolves to its page.
#[test]
fn a_warm_launch_resolves_every_runtime_block_id_of_the_loaded_pages() {
    let _integration = crate::integration_lock();
    let root = graph();
    fs::write(
        root.path().join("pages/C.org"),
        "* heading\n:PROPERTIES:\n:ID: org-persisted-id\n:END:\n** nested\n",
    )
    .unwrap();
    set_mtime(&root.path().join("pages/C.org"), old());
    let cp = root.path().join("launch.bin");
    {
        let store = std::sync::Arc::new(
            tine_store::Store::open(
                root.path(),
                tine_store::OpenOptions {
                    watch: tine_store::WatchMode::Poll,
                    launch_checkpoint: Some(cp.clone()),
                    ..Default::default()
                },
            )
            .unwrap()
            .0,
        );
        let host_writer = crate::test_host_writer::HostWriter::start(&store);
        store.view(tine_store::Purpose::Lookup).unwrap();
        let id = PageId::from("pages/A.md".to_owned());
        let mut read = store.page(&id).unwrap();
        let mut typed = read.doc.blocks[0].clone();
        typed.id = "11111111-2222-4333-8444-555555555555".into();
        typed.raw = "typed above".into();
        let mut child = typed.clone();
        child.id = "22222222-2222-4333-8444-555555555555".into();
        child.raw = "nested typed child\nid:: nested-persisted-id".into();
        typed.children.push(child);
        read.doc.blocks.insert(0, typed);
        host_writer
            .save(
                tine_store::EditKind::ReplacePage,
                &id,
                tine_store::SaveBase::Existing(read.rev),
                &read.doc,
            )
            .unwrap();
        let view = store.view(tine_store::Purpose::Lookup).unwrap();
        let _ = view.blocks(&["nested-persisted-id".into()], true).unwrap();
        let _ = view.backlinks("T").unwrap();
        drop(view);
        assert!(matches!(
            store.write_checkpoint_now(),
            Some(tine_store::CheckpointWrite::Written { .. })
        ));
        drop(host_writer);
        store.close();
    }

    let store = open_cp(root.path(), &cp);
    let view = store.view(tine_store::Purpose::Lookup).unwrap();
    assert_eq!(load_outcome(&store), "loaded");
    assert!(
        probes::view_warm_parts(&view).0,
        "a built block index loads built"
    );
    assert_eq!(probes::view_index_full_builds(&view).0, 0);
    assert!(probes::view_block_owner_page(&view, "11111111-2222-4333-8444-555555555555").is_none());
    let held: Vec<(String, String)> = probes::view_block_ids_with_pages(&view);
    let ids: Vec<String> = held.iter().map(|(id, _)| id.clone()).collect();
    let pages: Vec<Option<String>> = view
        .blocks(&ids, true)
        .unwrap()
        .into_iter()
        .map(|group| group.map(|group| group.page))
        .collect();
    assert_eq!(
        pages,
        held.into_iter()
            .map(|(_, page)| Some(page))
            .collect::<Vec<_>>(),
        "every runtime id of a loaded page resolves to that page"
    );
    store.close();
}
