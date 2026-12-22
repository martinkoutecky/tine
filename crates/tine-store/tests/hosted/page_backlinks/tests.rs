//! Tests of `page_backlinks::tests` that need a page host or the write engine: they run over the
//! library build of the store, in the integration target, under the module path they had.
use std::collections::HashMap;
use std::sync::Arc;

fn save(
    store: &Arc<tine_store::Store>,
    path: &str,
    edit: impl FnOnce(&mut tine_index::PageDto),
) -> serde_json::Value {
    let changes = store.subscribe();
    let id = tine_names::PageId::from(path);
    let mut read = store.page(&id).unwrap();
    edit(&mut read.doc);
    crate::test_host_writer::HostWriter::start(store)
        .save(
            tine_store::EditKind::ReplacePage,
            &id,
            tine_store::SaveBase::Existing(read.rev),
            &read.doc,
        )
        .unwrap();
    let change = changes.try_recv().unwrap().expect("save publication");
    assert!(
        changes.try_recv().unwrap().is_none(),
        "one publication per edit"
    );
    serde_json::to_value(change).unwrap()
}

fn fixture(extra: usize, source_blocks: usize) -> (tempfile::TempDir, Arc<tine_store::Store>) {
    let root = tempfile::tempdir().unwrap();
    for name in ["pages", "journals", "logseq"] {
        std::fs::create_dir(root.path().join(name)).unwrap();
    }
    for (path, body) in [
        ("pages/Target.md", "alias:: Twin\n\n- [[Target]]\n"),
        ("pages/Other.md", "- other\n"),
        ("journals/2026_10_27.md", "- day\n"),
    ] {
        std::fs::write(root.path().join(path), body).unwrap();
    }
    let source: String = std::iter::once("- [[Target]] [[Twin]]\n")
        .chain(std::iter::repeat_n(
            "- unchanged block\n",
            source_blocks - 1,
        ))
        .collect();
    std::fs::write(root.path().join("pages/Source.md"), source).unwrap();
    for at in 0..extra {
        std::fs::write(
            root.path().join(format!("pages/Unrelated {at}.md")),
            "- unrelated\n",
        )
        .unwrap();
    }
    let before = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000);
    for entry in std::fs::read_dir(root.path().join("pages")).unwrap() {
        std::fs::File::options()
            .write(true)
            .open(entry.unwrap().path())
            .unwrap()
            .set_modified(before)
            .unwrap();
    }
    let store = Arc::new(
        tine_store::Store::open(root.path(), Default::default())
            .unwrap()
            .0,
    );
    store.stop_watcher_for_tests();
    store.whole_graph().unwrap().page_backlink_counts();
    (root, store)
}

#[test]
fn publications_patch_one_stamp_and_only_affected_counts() {
    let _integration = crate::integration_lock();
    use tine_store::test_host_probes as probes;
    let mut metric_sizes = Vec::new();
    for source_blocks in [1, 60] {
        let (root, store) = fixture(100, source_blocks);
        let held = store.whole_graph().unwrap();
        let started = std::time::Instant::now();
        let body = save(&store, "pages/Source.md", |page| {
            page.blocks[0].raw = "plain [[Target]] [[Twin]]".to_owned()
        });
        assert_eq!(body["pageModified"].as_array().unwrap().len(), 1);
        assert_eq!(body["pageModified"][0][0], "pages/Source.md");
        assert_eq!(body["pageBacklinkCounts"], serde_json::json!([]));
        let metric_bytes = serde_json::to_vec(&serde_json::json!({"pageModified": body["pageModified"], "pageBacklinkCounts": body["pageBacklinkCounts"]})).unwrap().len();
        metric_sizes.push(metric_bytes);
        eprintln!("Unit cost: source_blocks={source_blocks} metric_bytes={metric_bytes} publication_bytes={} graph_file_bytes={}", serde_json::to_vec(&body).unwrap().len(), std::fs::metadata(root.path().join("pages/Source.md")).unwrap().len());
        let view = store.whole_graph().unwrap();
        let (full_builds, source_visits, snapshot_reads) =
            probes::view_backlink_membership_work(&view).unwrap();
        assert_eq!((full_builds, source_visits), (0, 1));
        assert_eq!(snapshot_reads, 0);
        let reference = save(&store, "pages/Source.md", |page| {
            page.blocks[0].raw = "plain [[Other]]".to_owned()
        });
        assert_eq!(reference["pageModified"].as_array().unwrap().len(), 1);
        assert_eq!(
            reference["pageBacklinkCounts"],
            serde_json::json!([["pages/Other.md", 1], ["pages/Target.md", 0]])
        );
        let view = store.whole_graph().unwrap();
        let (full_builds, source_visits, snapshot_reads) =
            probes::view_backlink_membership_work(&view).unwrap();
        assert_eq!((full_builds, source_visits), (0, 1));
        assert_eq!(snapshot_reads, 0);
        assert_eq!(
            held.page_backlink_counts()
                .0
                .into_iter()
                .collect::<HashMap<_, _>>()["pages/Target.md"],
            1,
            "held snapshot unchanged"
        );
        assert!(
            started.elapsed() < std::time::Duration::from_secs(2),
            "two small edits on a 104-page fixture"
        );
    }
    assert_eq!(
        metric_sizes[0], metric_sizes[1],
        "metric transport costs the edited row, not the page size"
    );
}

#[test]
fn zero_count_namespace_rows_are_removed_without_retaining_metric_keys() {
    let _integration = crate::integration_lock();
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("pages")).unwrap();
    std::fs::write(root.path().join("pages/Space%2FChild.md"), "- text\n").unwrap();
    let store = Arc::new(
        tine_store::Store::open(root.path(), Default::default())
            .unwrap()
            .0,
    );
    store.stop_watcher_for_tests();
    assert_eq!(
        store.whole_graph().unwrap().page_backlink_counts().1,
        vec![("Space".to_owned(), 0)]
    );
    let wire = save(&store, "pages/Space%2FChild.md", |page| page.blocks.clear());
    assert_eq!(
        wire["pageBacklinkCounts"],
        serde_json::json!([["\0Space", null]])
    );
}

#[test]
fn a_panel_only_owner_leaves_the_unopened_metric_seed_lazy() {
    let _integration = crate::integration_lock();
    use tine_store::test_host_probes as probes;
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("pages")).unwrap();
    std::fs::write(root.path().join("pages/Target.md"), "- target\n").unwrap();
    std::fs::write(root.path().join("pages/Source.md"), "- [[Target]]\n").unwrap();
    let store = Arc::new(
        tine_store::Store::open(root.path(), Default::default())
            .unwrap()
            .0,
    );
    store.stop_watcher_for_tests();
    let view = store.whole_graph().unwrap();
    assert_eq!(view.backlinks("Target").unwrap()[0].blocks.len(), 1);
    assert!(!probes::view_day_support_built(&view));
    let wire = save(&store, "pages/Source.md", |page| {
        page.blocks[0].raw = "plain [[Target]]".to_owned()
    });
    assert!(
        wire["pageBacklinkCounts"].is_null(),
        "a pre-seed publication asks an in-flight old seed to retry"
    );
    assert!(!probes::view_day_support_built(
        &store.whole_graph().unwrap()
    ));
}

fn assert_membership_fresh(store: &tine_store::Store) {
    use tine_store::test_host_probes as probes;
    let view = store.whole_graph().unwrap();
    assert!(probes::view_scan_all_equals_fresh_backlink_counts(&view));
    let (files, references) = view.page_backlink_counts();
    let entries = probes::view_list_entries(&view);
    for (path, count) in files {
        let name = entries
            .iter()
            .find(|(_, rel, _, _)| rel.as_ref().map(|r| r.as_str()) == Some(path.as_str()))
            .unwrap()
            .3
            .clone();
        assert_eq!(
            count,
            view.backlinks(&name)
                .unwrap()
                .iter()
                .map(|group| group.blocks.len())
                .sum::<usize>(),
            "{name}"
        );
    }
    for (name, count) in references {
        assert_eq!(
            count,
            view.backlinks(&name)
                .unwrap()
                .iter()
                .map(|group| group.blocks.len())
                .sum::<usize>(),
            "{name}"
        );
    }
}

#[test]
fn memberships_follow_alias_date_property_namespace_and_removal_deltas() {
    let _integration = crate::integration_lock();
    let (root, store) = fixture(20, 1);
    save(&store, "pages/Source.md", |page| {
        page.blocks[0].raw = "[[Target]] [[Twin]] [[2026-10-27]] [[Oct 27th, 2026]] [[Space/Child]]\nprop:: [[Other]]".to_owned()
    });
    assert_membership_fresh(&store);
    let counts: HashMap<_, _> = store
        .whole_graph()
        .unwrap()
        .page_backlink_counts()
        .0
        .into_iter()
        .collect();
    assert_eq!(counts["pages/Target.md"], 1);
    assert_eq!(counts["pages/Other.md"], 1);
    assert_eq!(
        counts["journals/2026_10_27.md"], 1,
        "two date names in one block count once"
    );
    save(&store, "pages/Target.md", |page| {
        page.pre_block = Some("alias:: Replacement".to_owned())
    });
    assert_membership_fresh(&store);
    save(&store, "pages/Target.md", |page| {
        page.pre_block = Some("title:: Renamed\nalias:: Replacement".to_owned())
    });
    assert_membership_fresh(&store);
    // File creation/removal moves a fileless count to/from its file row.
    std::fs::write(root.path().join("pages/Twin.md"), "- twin\n").unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    assert_membership_fresh(&store);
    std::fs::remove_file(root.path().join("pages/Twin.md")).unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    assert_membership_fresh(&store);
    std::fs::write(
        root.path().join("logseq/config.edn"),
        "{:journal/page-title-format \"yyyy-MM-dd\"}",
    )
    .unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    assert_membership_fresh(&store);
    save(&store, "pages/Source.md", |page| {
        page.blocks[0].raw = "no references".to_owned()
    });
    assert_membership_fresh(&store);
}

/// CM D3: Question A ("which blocks reference page P") has one answerer,
/// the snapshot membership. Every All pages row, file or reference-only,
/// shows the size of the panel its name opens, on a graph with an alias,
/// date spellings, the Favorites page, self references and a property
/// key that folds to another page's title.
#[test]
fn counts_equal_panel_blocks_with_favorites_self_refs_and_folded_keys() {
    let _integration = crate::integration_lock();
    let root = tempfile::tempdir().unwrap();
    for dir in ["pages", "journals", "logseq"] {
        std::fs::create_dir(root.path().join(dir)).unwrap();
    }
    let write = |path: &str, text: &str| std::fs::write(root.path().join(path), text).unwrap();
    write("logseq/config.edn", "{:tine/favorites-page \"Favs\"}");
    write("pages/Favs.md", "- [[Hub]]\n- [[H]]\n- [[Ref only]]\n");
    write(
        "pages/Hub.md",
        "alias:: H\n\n- [[Hub]] self\n- [[H]] self by alias\n- [[Other]]\n",
    );
    write("pages/H.md", "- [[Hub]] from the alias file\n");
    write("pages/Other.md", "- [[Other]] self\n- [[Hub]]\n");
    write("pages/Done At.md", "- done at\n");
    write(
        "journals/2026_10_27.md",
        "- [[Oct 27th, 2026]] self\n- [[Hub]]\n",
    );
    write(
        "pages/Notes.md",
        concat!(
            "- [[H]] and [[Hub]]\n",
            "- on [[Oct 27th, 2026]] and [[2026-10-27]]\n",
            "- task\n  done-at:: today\n",
            "- [[Ref only]] #[[Ref only]]\n",
        ),
    );
    let store = Arc::new(
        tine_store::Store::open(root.path(), Default::default())
            .unwrap()
            .0,
    );
    store.stop_watcher_for_tests();
    // Cold: every row (file or reference-only) is its panel's size.
    assert_membership_fresh(&store);
    let view = store.whole_graph().unwrap();
    let (files, references) = view.page_backlink_counts();
    let files: HashMap<_, _> = files.into_iter().collect();
    assert_eq!(files["pages/Favs.md"], 0, "nothing links to Favorites");
    assert_eq!(
        files["pages/Hub.md"], 4,
        "Notes (once), Other, the day and H.md; not Favorites, not its own blocks"
    );
    assert_eq!(files["pages/Done At.md"], 1, "done-at:: folds to Done At");
    assert_eq!(files["journals/2026_10_27.md"], 1, "both spellings, once");
    assert_eq!(
        references,
        vec![("done-at".to_owned(), 1), ("Ref only".to_owned(), 1)],
        "the property key's own page counts its block (was 0, panel 1)"
    );
    drop(view);
    // Incremental: removing and re-adding the key patches both panels.
    save(&store, "pages/Notes.md", |page| {
        page.blocks[2].raw = "task".to_owned()
    });
    assert_membership_fresh(&store);
    let (files, references) = store.whole_graph().unwrap().page_backlink_counts();
    assert_eq!(
        files
            .iter()
            .find(|(p, _)| p == "pages/Done At.md")
            .unwrap()
            .1,
        0
    );
    assert!(!references
        .iter()
        .any(|(name, n)| name == "done-at" && *n > 0));
    save(&store, "pages/Notes.md", |page| {
        page.blocks[2].raw = "task\ndone-at:: later".to_owned()
    });
    assert_membership_fresh(&store);
    let (_, references) = store.whole_graph().unwrap().page_backlink_counts();
    assert_eq!(references[0], ("done-at".to_owned(), 1));
}

/// Fix for the outside-edit refresh with All pages counts resident (card
/// …J-F3s): the fileless-day support the counts read builds is patched from
/// the changed page alone. Neither snapshot builds the graph-wide per-page
/// referenced-name index (before the fix both did, O(graph) per snapshot),
/// for an outside edit and for an in-app save alike.
#[test]
fn an_edit_after_the_counts_read_patches_without_a_graph_wide_name_index() {
    let _integration = crate::integration_lock();
    use tine_store::test_host_probes as probes;
    let (root, store) = fixture(100, 1);
    let held = store.whole_graph().unwrap();
    assert!(
        probes::view_day_support_built(&held),
        "the counts read built it"
    );
    std::fs::write(
        root.path().join("pages/Source.md"),
        "- [[Target]] [[Twin]]\n- outside [[Other]] [[Fresh name]]\n",
    )
    .unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    let outside = store.whole_graph().unwrap();
    assert!(
        probes::view_day_support_built(&outside),
        "carried, not dropped"
    );
    save(&store, "pages/Source.md", |page| {
        page.blocks[0].raw = "plain [[Target]] [[Another name]]".to_owned()
    });
    let saved = store.whole_graph().unwrap();
    assert!(probes::view_day_support_built(&saved));
    for (label, view) in [("held", &held), ("outside", &outside), ("saved", &saved)] {
        assert!(
            !probes::view_referenced_name_index_built(view),
            "{label}: no graph-wide referenced-name index"
        );
    }
    // The patched counts equal a fresh store's on the same files.
    let patched = saved.page_backlink_counts();
    let (fresh, _, _) = tine_store::Store::open(root.path(), Default::default()).unwrap();
    fresh.stop_watcher_for_tests();
    assert_eq!(patched, fresh.whole_graph().unwrap().page_backlink_counts());
    let references: Vec<&str> = patched.1.iter().map(|(name, _)| name.as_str()).collect();
    assert!(references.contains(&"Another name"), "{references:?}");
    assert!(references.contains(&"Fresh name"), "{references:?}");
}
