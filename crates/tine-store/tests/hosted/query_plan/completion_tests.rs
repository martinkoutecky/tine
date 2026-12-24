//! Tests of `query_plan::completion_tests` that need a page host or the write engine: they run over the
//! library build of the store, in the integration target, under the module path they had.
#[test]
fn extending_completion_only_ranks_previous_matches() {
    let _integration = crate::integration_lock();
    use tine_store::test_host_probes as probes;
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("pages")).unwrap();
    for n in 0..1000 {
        let name = if n < 160 {
            format!("Needle {n}")
        } else {
            format!("Other {n}")
        };
        // An `id::` keeps the edited block's key through the save, as the
        // window's own save does.
        let text = format!("- body\n  id:: 00000000-0000-4000-8000-{n:012}\n");
        std::fs::write(root.path().join(format!("pages/{name}.md")), text).unwrap();
    }
    let store = std::sync::Arc::new(
        tine_store::Store::open(root.path(), Default::default())
            .unwrap()
            .0,
    );
    let writer = crate::test_host_writer::HostWriter::start(&store);
    let id = tine_names::PageId::from("pages/Other 999.md");
    let read = store.page(&id).unwrap();
    let block = read.doc.blocks[0].id.clone();
    let original = read.doc.blocks[0].raw.clone();
    let editor = Some(("Other 999", block.as_str(), original.as_str()));
    let view = store.whole_graph().unwrap();
    view.complete_page_names("N", 100, editor, false, Some("editor"));
    probes::reset_completion_scores();
    let found = view.complete_page_names("Ne", 100, editor, false, Some("editor"));
    assert_eq!(found.len(), 100);
    let work = probes::completion_scores();
    assert!(work <= 160, "extension ranked {work} names: no rejected name should be revisited (160 previous matches)");
    let mut doc = read.doc;
    doc.blocks[0].raw = original.replace("body", "[[New reference being authored]]");
    writer
        .save(
            tine_store::EditKind::ReplacePage,
            &id,
            tine_store::SaveBase::Existing(read.rev),
            &doc,
        )
        .unwrap();
    let after = store.whole_graph().unwrap();
    probes::reset_completion_scores();
    after.complete_page_names("Nee", 100, editor, false, Some("editor"));
    let work = probes::completion_scores();
    assert!(
        work <= 160,
        "autosave lost the baseline-adjusted narrowing: {work} names ranked"
    );
    // This exact page was outside the first query's displayed 100. Retaining
    // only those rows would lose it when the longer query promotes it.
    let promoted = after.complete_page_names("Needle 159", 100, editor, false, Some("editor"));
    assert_eq!(promoted[0].0.name, "Needle 159");
    probes::reset_completion_scores();
    after.complete_page_names("", 0, editor, false, Some("editor"));
    assert_eq!(
        probes::completion_scores(),
        0,
        "zero-limit lease release must not rank names"
    );
    assert_eq!(probes::view_retained_completion_candidates(&after), 0);
    probes::reset_completion_scores();
    after.complete_page_names("Need", 100, editor, false, Some("editor"));
    assert!(
        probes::completion_scores() <= 1000,
        "reopening must do at most one full pass"
    );
    store.close();
}
