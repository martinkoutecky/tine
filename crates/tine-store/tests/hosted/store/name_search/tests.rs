//! Tests of `store::name_search::tests` that need a page host or the write engine: they run over the
//! library build of the store, in the integration target, under the module path they had.
use std::fs;
use tine_names::PageId;

/// Name-cache work of one body-only save in a graph of `pages` Han-named
/// pages, and whether the save kept the key-map container. Work counts
/// every document the name enumeration visits plus every name it yields.
fn body_save_name_work(pages: usize, rewalk: bool) -> (usize, bool) {
    use tine_store::test_host_probes as probes;
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("pages")).unwrap();
    for n in 0..pages {
        fs::write(root.path().join(format!("pages/北京{n}.md")), "- body\n").unwrap();
    }
    // The mutant arms for this page's publication alone.
    let edited = if rewalk {
        format!("pages/北京{}.md", probes::REWALK_NAME_OWNERS_PAGE)
    } else {
        "pages/北京0.md".to_owned()
    };
    if rewalk {
        fs::rename(
            root.path().join("pages/北京0.md"),
            root.path().join(&edited),
        )
        .unwrap();
    }
    let store = tine_store::Store::open(root.path(), Default::default())
        .unwrap()
        .0;
    let store = std::sync::Arc::new(store);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    let before = store.whole_graph().unwrap();
    let id = PageId::from(edited);
    let read = store.page(&id).unwrap();
    let mut doc = read.doc;
    doc.blocks[0].raw = "changed body".into();
    let saved = host_writer.save(
        tine_store::EditKind::ReplacePage,
        &id,
        tine_store::SaveBase::Existing(read.rev),
        &doc,
    );
    assert!(matches!(saved, Ok(_)));
    let after = store.whole_graph().unwrap();
    let shared = probes::view_transliteration_ptr_eq(&before, &after);
    let work = probes::view_name_cache_work(&after);
    store.close();
    (work, shared)
}

/// The publication cost guard: a body save's name-cache work is the
/// changed page's old and new documents and names (2 + 2), the same in a
/// small and a large graph, and keeps the key-map container.
fn assert_body_save_name_work_is_bounded(rewalk: bool) {
    let small = body_save_name_work(50, rewalk);
    let large = body_save_name_work(5000, rewalk);
    assert!(
        small.1 && large.1,
        "body edit rebuilt the Han cache container"
    );
    assert_eq!(
        small.0, large.0,
        "name-cache work of a body save grew with the graph"
    );
    assert_eq!(
        large.0, 4,
        "only the changed page's old/new document and Han name may be visited"
    );
}

#[test]
fn pinyin_body_save_shares_cache_on_many_han_names() {
    let _integration = crate::integration_lock();
    assert_body_save_name_work_is_bounded(false);
}

/// Re-review F4 (card hApslk): a semantically correct implementation that
/// rebuilds prior ownership by walking every old page keeps the same keys
/// and container, yet the guard above must reject it.
#[test]
fn pinyin_cost_guard_rejects_a_graph_wide_ownership_rebuild() {
    let _integration = crate::integration_lock();
    let (work, shared) = body_save_name_work(50, true);
    assert!(shared, "the mutant keeps the key-map container");
    assert!(work >= 50, "the mutant's page walk is counted: {work}");
    let caught = std::panic::catch_unwind(|| assert_body_save_name_work_is_bounded(true));
    assert!(caught.is_err(), "the cost guard passed a graph-wide walk");
}

#[test]
fn pinyin_editor_baseline_survives_autosave() {
    let _integration = crate::integration_lock();
    use tine_store::test_host_probes as probes;
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("pages")).unwrap();
    // An `id::` keeps the edited block's key through the save, as the window's
    // own save does.
    let own = "id:: 00000000-0000-4000-8000-0000000000a1";
    fs::write(
        root.path().join("pages/Owner.md"),
        format!("- [[北京]]\n  {own}\n"),
    )
    .unwrap();
    let store = tine_store::Store::open(root.path(), Default::default())
        .unwrap()
        .0;
    let store = std::sync::Arc::new(store);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    let id = PageId::from("pages/Owner.md");
    let read = store.page(&id).unwrap();
    let mut doc = read.doc;
    let block = doc.blocks[0].id.clone();
    let original = doc.blocks[0].raw.clone();
    let editor = Some(("Owner", block.as_str(), original.as_str()));
    assert_eq!(
        store
            .whole_graph()
            .unwrap()
            .complete_page_names("bj", 8, editor, true, None)
            .into_iter()
            .map(|(page, _)| page)
            .collect::<Vec<_>>()[0]
            .name,
        "北京"
    );
    doc.blocks[0].raw = format!("[[b\n{own}");
    host_writer
        .save(
            tine_store::EditKind::ReplacePage,
            &id,
            tine_store::SaveBase::Existing(read.rev),
            &doc,
        )
        .unwrap();
    let after = store.whole_graph().unwrap();
    assert!(after
        .complete_page_names("bj", 8, editor, true, None)
        .into_iter()
        .map(|(page, _)| page)
        .collect::<Vec<_>>()
        .iter()
        .any(|p| p.name == "北京"));
    assert!(after
        .complete_page_names("bj", 8, None, true, None)
        .into_iter()
        .map(|(page, _)| page)
        .collect::<Vec<_>>()
        .is_empty());
    let builds = probes::transliteration_builds();
    for query in ["b", "be", "bei", "beij", "bj"] {
        assert!(after
            .complete_page_names(query, 8, editor, true, None)
            .into_iter()
            .map(|(page, _)| page)
            .collect::<Vec<_>>()
            .iter()
            .any(|p| p.name == "北京"));
    }
    assert_eq!(
        probes::transliteration_builds(),
        builds,
        "unchanged live baseline must not call the dictionary per keystroke"
    );
    after
        .complete_page_names("", 0, editor, false, None)
        .into_iter()
        .map(|(page, _)| page)
        .collect::<Vec<_>>();
    assert_eq!(
        probes::view_completion_name_keys_len(&after),
        0,
        "closing completion releases obsolete names"
    );
    assert!(!probes::view_transliteration_contains(&after, "北京"));
    store.close();
}

#[test]
fn pinyin_name_ownership_keeps_keys_until_the_last_alias_or_reference_disappears() {
    let _integration = crate::integration_lock();
    use tine_store::test_host_probes as probes;
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("pages")).unwrap();
    fs::write(root.path().join("pages/A.md"), "alias:: 北京\n- [[北京]]\n").unwrap();
    fs::write(root.path().join("pages/B.md"), "- [[北京]]\n").unwrap();
    let store = tine_store::Store::open(root.path(), Default::default())
        .unwrap()
        .0;
    let store = std::sync::Arc::new(store);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    let before = store.whole_graph().unwrap();
    let keys = probes::view_transliteration_key_ptr(&before, "北京").unwrap();
    for page in ["A", "B"] {
        let id = PageId::from(format!("pages/{page}.md"));
        let read = store.page(&id).unwrap();
        let mut doc = read.doc;
        doc.pre_block = None;
        doc.blocks[0].raw = "body".into();
        host_writer
            .save(
                tine_store::EditKind::ReplacePage,
                &id,
                tine_store::SaveBase::Existing(read.rev),
                &doc,
            )
            .unwrap();
        let view = store.whole_graph().unwrap();
        if page == "A" {
            assert_eq!(
                Some(keys),
                probes::view_transliteration_key_ptr(&view, "北京")
            );
        } else {
            assert!(!probes::view_transliteration_contains(&view, "北京"));
        }
    }
    assert_eq!(
        before
            .complete_page_names("bj", 8, None, true, None)
            .into_iter()
            .map(|(page, _)| page)
            .collect::<Vec<_>>()[0]
            .name,
        "北京"
    );
    store.close();
}

#[test]
fn pinyin_empty_cache_is_shared_until_a_changed_name_contains_han() {
    let _integration = crate::integration_lock();
    use tine_store::test_host_probes as probes;
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("pages")).unwrap();
    fs::write(root.path().join("pages/Notes.md"), "- 北京 body only\n").unwrap();
    let store = tine_store::Store::open(root.path(), Default::default())
        .unwrap()
        .0;
    let store = std::sync::Arc::new(store);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    let before = store.whole_graph().unwrap();
    assert_eq!(probes::view_transliteration_len(&before), 0);
    let id = PageId::from("pages/Notes.md");
    let read = store.page(&id).unwrap();
    let mut doc = read.doc;
    doc.blocks[0].raw = "new body".into();
    host_writer
        .save(
            tine_store::EditKind::ReplacePage,
            &id,
            tine_store::SaveBase::Existing(read.rev),
            &doc,
        )
        .unwrap();
    let after = store.whole_graph().unwrap();
    assert!(probes::view_transliteration_ptr_eq(&before, &after));
    let read = store.page(&id).unwrap();
    let mut doc = read.doc;
    doc.pre_block = Some("alias:: 北京".into());
    host_writer
        .save(
            tine_store::EditKind::ReplacePage,
            &id,
            tine_store::SaveBase::Existing(read.rev),
            &doc,
        )
        .unwrap();
    let changed = store.whole_graph().unwrap();
    assert_eq!(
        changed
            .complete_page_names("bj", 8, None, true, None)
            .into_iter()
            .map(|(page, _)| page)
            .collect::<Vec<_>>()[0]
            .name,
        "北京"
    );
    assert_eq!(probes::view_transliteration_len(&changed), 1);
    store.close();
}

#[test]
fn pinyin_cache_follows_guarded_alias_save_and_keeps_old_snapshot() {
    let _integration = crate::integration_lock();
    use tine_store::test_host_probes as probes;
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("pages")).unwrap();
    fs::write(root.path().join("pages/北京.md"), "alias:: 南京\n- body\n").unwrap();
    let store = tine_store::Store::open(root.path(), Default::default())
        .unwrap()
        .0;
    let store = std::sync::Arc::new(store);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    let before = store.whole_graph().unwrap();
    assert_eq!(
        before
            .complete_page_names("nanjing", 8, None, true, None)
            .into_iter()
            .map(|(page, _)| page)
            .collect::<Vec<_>>()[0]
            .name,
        "南京"
    );
    assert!(before
        .complete_page_names("nanjing", 8, None, false, None)
        .into_iter()
        .map(|(page, _)| page)
        .collect::<Vec<_>>()
        .is_empty());
    let old_keys = probes::view_transliteration_key_ptr(&before, "北京").unwrap();
    let id = PageId::from("pages/北京.md");
    let read = store.page(&id).unwrap();
    let mut doc = read.doc;
    doc.pre_block = Some("alias:: 上海".into());
    host_writer
        .save(
            tine_store::EditKind::ReplacePage,
            &id,
            tine_store::SaveBase::Existing(read.rev),
            &doc,
        )
        .unwrap();
    let after = store.whole_graph().unwrap();
    assert!(after
        .complete_page_names("nanjing", 8, None, true, None)
        .into_iter()
        .map(|(page, _)| page)
        .collect::<Vec<_>>()
        .is_empty());
    assert_eq!(
        after
            .complete_page_names("shanghai", 8, None, true, None)
            .into_iter()
            .map(|(page, _)| page)
            .collect::<Vec<_>>()[0]
            .name,
        "上海"
    );
    assert_eq!(
        before
            .complete_page_names("nanjing", 8, None, true, None)
            .into_iter()
            .map(|(page, _)| page)
            .collect::<Vec<_>>()[0]
            .name,
        "南京"
    );
    assert!(!probes::view_transliteration_contains(&after, "南京"));
    assert_eq!(
        Some(old_keys),
        probes::view_transliteration_key_ptr(&after, "北京")
    );
    store.close();
}
