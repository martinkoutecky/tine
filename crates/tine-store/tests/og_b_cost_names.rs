//! Structural publication cost at the real guarded Store save door.
use std::fs;
use tine_base::cost_counters;
use tine_names::PageId;
use tine_store::{EditKind, OpenOptions, SaveBase, Store};
#[test]
fn created_page_patches_reference_tables() {
    let _integration_guard = crate::exclusive_integration_lock();
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("pages")).unwrap();
    for i in 0..128 {
        fs::write(dir.path().join(format!("pages/P{i}.md")), "- unchanged\n").unwrap();
    }
    let store = Store::open(dir.path(), OpenOptions::default()).unwrap().0;
    let store = std::sync::Arc::new(store);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    let held = store.whole_graph().unwrap();
    let mut doc = store.page(&PageId::from("pages/P0.md")).unwrap().doc;
    doc.name = "Added".into();
    cost_counters::reset();
    host_writer
        .save(
            EditKind::ReplacePage,
            &PageId::from("pages/Added.md"),
            SaveBase::CreateNew,
            &doc,
        )
        .unwrap();
    let counts = cost_counters::snapshot();
    assert_eq!(counts.snapshot_rebuilds,0,"I-25: patch new/remove/retitle signatures through stable page slots; exemplar model/persistent.rs: {counts:?}");
    assert!(
        counts.icon_page_probes <= 2,
        "I-25: patch affected icon names; exemplar model/page_icons.rs: {counts:?}"
    );
    assert_eq!(held.corpus(None, false).pages.len(), 128);
    assert_eq!(
        store.whole_graph().unwrap().corpus(None, false).pages.len(),
        129
    );
    store.close();
}

#[test]
fn open_by_name_after_ready_costs_one_full_read_and_no_preamble_read() {
    let _integration_guard = crate::exclusive_integration_lock();
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("pages")).unwrap();
    fs::create_dir(dir.path().join("journals")).unwrap();
    fs::write(dir.path().join("pages/Alpha.md"), "- alpha body\n").unwrap();
    fs::write(
        dir.path().join("pages/Titled.md"),
        "title:: Custom Title\n\n- titled body\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("journals/2026_11_09.md"),
        "- journal body\n",
    )
    .unwrap();
    let store = Store::open(dir.path(), OpenOptions::default()).unwrap().0;
    let _ready = store.whole_graph().unwrap();

    for (label, request, expected_path) in [
        ("plain page", tine_names::written("Alpha"), "pages/Alpha.md"),
        (
            "titled page",
            tine_names::written("Custom Title"),
            "pages/Titled.md",
        ),
        (
            "journal day",
            tine_names::written("Nov 9th, 2026"),
            "journals/2026_11_09.md",
        ),
    ] {
        cost_counters::reset();
        let read = store
            .page_named(&request)
            .unwrap()
            .expect("readable page must open");
        let counts = cost_counters::snapshot();
        assert_eq!(read.id.as_str(), expected_path, "{label}");
        assert_eq!(
            counts.full_reads, 1,
            "{label}: Store::page by name after Ready must cost one full read: {counts:?}"
        );
        assert_eq!(
            counts.preamble_reads, 0,
            "{label}: Store::page by name after Ready must not take the preamble fallback: {counts:?}"
        );
    }

    // Direct Store::page(&id) after Ready must also take the single-read path.
    cost_counters::reset();
    let read = store.page(&PageId::from("pages/Titled.md")).unwrap();
    let counts = cost_counters::snapshot();
    assert_eq!(read.doc.title, "Custom Title");
    assert_eq!(
        counts.full_reads, 1,
        "direct Store::page after Ready: {counts:?}"
    );
    assert_eq!(
        counts.preamble_reads, 0,
        "direct Store::page after Ready must not read preamble: {counts:?}"
    );

    store.close();
}
