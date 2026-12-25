//! Tests of `link_identity::tests` that need a page host or the write engine: they run over the
//! library build of the store, in the integration target, under the module path they had.
use std::path::Path;
use tine_engine::link_identity::ensure_link_identity;
use tine_store::link_identity::*;
use tine_store::Store;

#[test]
fn link_identity_crash_worker() {
    let _integration = crate::integration_lock();
    let Ok(root) = std::env::var("TINE_LINK_CRASH_ROOT") else {
        return;
    };
    let (store, _, _) = Store::open(Path::new(&root), Default::default()).unwrap();
    store.inject_fault(tine_store::FaultPoint::AbortAfterStep(0));
    ensure_link_identity(&store).unwrap();
    panic!("identity publication did not reach the crash boundary");
}

#[test]
fn link_identity_kill_reopen_keeps_published_id_and_page_bytes() {
    let _integration = crate::integration_lock();
    let temp = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(temp.path().join("pages")).unwrap();
    std::fs::write(temp.path().join("pages/A.md"), b"- no block id yet\n").unwrap();
    let result = std::process::Command::new(tine_store::test_binary::own_test_binary())
        .args([
            "--exact",
            "link_identity::tests::link_identity_crash_worker",
            "--nocapture",
        ])
        .env("TINE_LINK_CRASH_ROOT", temp.path())
        .output()
        .unwrap();
    assert!(
        !result.status.success(),
        "worker must die after identity publication"
    );
    let published = Store::read_link_identity_at(temp.path(), LinkProbe::Identity)
        .identity
        .unwrap()
        .unwrap();
    let (reopened, _, _) = Store::open(temp.path(), Default::default()).unwrap();
    assert_eq!(ensure_link_identity(&reopened).unwrap(), published);
    assert_eq!(
        std::fs::read(temp.path().join("pages/A.md")).unwrap(),
        b"- no block id yet\n"
    );
}

#[test]
fn link_identity_failed_write_can_retry_without_partial_identity() {
    let _integration = crate::integration_lock();
    let temp = tempfile::tempdir().unwrap();
    let (store, _, _) = Store::open(temp.path(), Default::default()).unwrap();
    store.inject_fault(tine_store::FaultPoint::MidStepIo);
    assert!(ensure_link_identity(&store).is_err());
    assert_eq!(
        Store::read_link_identity_at(temp.path(), LinkProbe::Identity)
            .identity
            .unwrap(),
        None
    );
    let id = ensure_link_identity(&store).unwrap();
    assert_eq!(
        Store::read_link_identity_at(temp.path(), LinkProbe::Identity)
            .identity
            .unwrap(),
        Some(id)
    );
}

#[test]
fn link_identity_reports_sync_and_publication_failures() {
    let _integration = crate::integration_lock();
    // Directory sync exists only on Unix targets: Windows has no
    // directory flush (`sync_directory_entry` returns Ok there), so the
    // DirectorySyncIo fault is armed only on Unix, as in
    // tests/transaction.rs. Its scenario (EIO/ENOSPC on a directory
    // fsync after publication) cannot arise on Windows.
    let mut points = vec![tine_store::FaultPoint::PublicationReadIo];
    if cfg!(unix) {
        points.insert(0, tine_store::FaultPoint::DirectorySyncIo);
    }
    for point in points {
        let temp = tempfile::tempdir().unwrap();
        let (store, _, _) = Store::open(temp.path(), Default::default()).unwrap();
        store.inject_fault(point);
        assert!(
            ensure_link_identity(&store).is_err(),
            "failed publication must not authorize clipboard copy"
        );
        let existing = Store::read_link_identity_at(temp.path(), LinkProbe::Identity)
            .identity
            .unwrap();
        let retried = ensure_link_identity(&store).unwrap();
        if let Some(existing) = existing {
            assert_eq!(retried, existing);
        }
    }
}

#[test]
fn link_identity_is_written_once_durable_and_survives_moves() {
    let _integration = crate::integration_lock();
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("graph");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    std::fs::create_dir_all(root.join("logseq")).unwrap();
    let page = root.join("pages/A.md");
    std::fs::write(&page, "- unchanged\r\n").unwrap();
    assert_eq!(
        Store::read_link_identity_at(&root, LinkProbe::Identity)
            .identity
            .unwrap(),
        None
    );
    let (store, _, _) = Store::open(&root, Default::default()).unwrap();
    assert!(!root.join("logseq/tine-graph-id").exists());
    let id = ensure_link_identity(&store).unwrap();
    assert_eq!(ensure_link_identity(&store).unwrap(), id);
    assert_eq!(
        std::fs::read(root.join("logseq/tine-graph-id"))
            .unwrap()
            .len(),
        37
    );
    assert_eq!(std::fs::read_dir(root.join("logseq")).unwrap().count(), 1);
    drop(store);
    let moved = temp.path().join("renamed");
    std::fs::rename(root, &moved).unwrap();
    assert_eq!(
        Store::read_link_identity_at(&moved, LinkProbe::Identity)
            .identity
            .unwrap(),
        Some(id)
    );
    assert_eq!(
        std::fs::read(moved.join("pages/A.md")).unwrap(),
        b"- unchanged\r\n"
    );
}

#[test]
fn malformed_identity_is_preserved() {
    let _integration = crate::integration_lock();
    let temp = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(temp.path().join("logseq")).unwrap();
    let path = temp.path().join("logseq/tine-graph-id");
    std::fs::write(&path, b"torn").unwrap();
    let (store, _, _) = Store::open(temp.path(), Default::default()).unwrap();
    assert!(ensure_link_identity(&store).is_err());
    assert_eq!(std::fs::read(path).unwrap(), b"torn");
}
