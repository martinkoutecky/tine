//! Tests of `transaction::prepared_move_tests` that need a page host or the write engine: they run over the
//! library build of the store, in the integration target, under the module path they had.
//! A moved page's reference rewrite carried from the caller's planning read
//! (`PagePlan::move_file` with `MoveRewrite::Prepared`): preflight reuses it only for the bytes
//! it was prepared from, and every guard runs against the file as it is at
//! write time. Threat scenarios: an external editor or sync delivery
//! changes the page between the rename's plan and its write (base-revision
//! guard), or a caller hands a proposal for bytes the file no longer holds.
use std::fs;

const PAGE: &str = "title:: Old\n\n- see [[Old]] here\n";

/// Move `pages/Old.md` to `pages/New.md`, carrying a proposal prepared from
/// `prepared_from` (or none), and return the published bytes.
fn moved(on_disk: &str, prepared_from: Option<&str>) -> String {
    use tine_engine::transaction::WriteEngine as _;
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("pages")).unwrap();
    fs::write(dir.path().join("pages/Old.md"), on_disk).unwrap();
    let store = std::sync::Arc::new(
        tine_store::Store::open(dir.path(), Default::default())
            .unwrap()
            .0,
    );
    let writer = crate::test_host_writer::HostWriter::start(&store);
    let from = store.file_id(tine_store::Area::Pages, "Old.md").unwrap();
    let to = store.file_id(tine_store::Area::Pages, "New.md").unwrap();
    let rev = store.read(&from, None).unwrap().1;
    let mut tx = store.page_plan(Some(tine_store::EditKind::RenamePage));
    let renames = tine_engine::RenameMap(vec![("Old".into(), "New".into())]);
    match prepared_from {
        Some(text) => {
            let keyed = std::collections::HashMap::from([(
                tine_names::page_key("Old").into_string(),
                "New".into(),
            )]);
            let p = tine_names::refs::rename_proposal(
                text,
                false,
                &keyed,
                tine_names::refs::RenameFormat::with_names(
                    store.config().file_name_format,
                    tine_store::query_rename_macros(),
                ),
            )
            .unwrap();
            let prepared = tine_engine::MoveRewrite::Prepared {
                renames: std::sync::Arc::new(renames),
                old: text.to_owned(),
                proposal: p,
                format: store.config().file_name_format,
            };
            tx.move_file(&from, rev, &to, prepared)
        }
        None => tx.move_file(&from, rev, &to, Some(&renames)),
    };
    writer.apply(tx.plan().unwrap()).unwrap();
    assert!(!dir.path().join("pages/Old.md").exists());
    let out = fs::read_to_string(dir.path().join("pages/New.md")).unwrap();
    drop(writer);
    store.close();
    out
}

/// A carried proposal publishes exactly what the move computes itself: the
/// references and the own title rebound.
#[test]
fn a_carried_move_rewrite_publishes_the_bytes_the_move_computes() {
    let _integration = crate::integration_lock();
    let computed = moved(PAGE, None);
    assert_eq!(computed, "title:: New\n\n- see [[New]] here\n");
    assert_eq!(moved(PAGE, Some(PAGE)), computed);
}

/// A proposal for bytes the file no longer holds (same revision guard
/// passed) is not reused: preflight recomputes from the staged bytes.
#[test]
fn a_carried_move_rewrite_for_other_bytes_is_recomputed() {
    let _integration = crate::integration_lock();
    let stale = "title:: Old\n\n- an older [[Old]] text\n";
    assert_eq!(moved(PAGE, Some(stale)), moved(PAGE, None));
}
