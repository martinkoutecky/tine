//! Tests of `model::tests` that need a page host or the write engine: they run over the
//! library build of the store, in the integration target, under the module path they had.
use crate::test_fixture_io::hosted;
use std::fs;
use std::io;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use tine_base::format::Format;
use tine_engine::transaction::WriteEngine;
use tine_index::model::BlockDto;
use tine_index::model::PageDto;
use tine_names::PageKind;
use tine_store::test_host_probes as probes;
use tine_store::WholeGraph;
use tine_text::doc;
use tine_text::doc::DocBlock;

/// The store's content revision of `s`, as the public `FileRev` spells it.
fn content_rev(s: &str) -> String {
    tine_store::FileRev::from_bytes(s.as_bytes()).into()
}

fn delete(
    store: &std::sync::Arc<tine_store::Store>,
    name: &str,
    expected_path: Option<&str>,
) -> io::Result<tine_pagehost::PageOperation> {
    let (operation, published) =
        crate::test_fixture_io::delete(store, name, PageKind::Page, expected_path)?;
    assert_ne!(published, Some(false), "a pending delete must publish");
    Ok(operation)
}

#[test]
fn native_capture_import_streams_with_limit_and_collision_rewind() {
    let _integration = crate::integration_lock();
    let dir = scratch("native-capture-import");
    let store = tine_store::Store::open(&dir, Default::default()).unwrap().0;
    let source_path = dir.join("tine_memo_source.m4a");
    fs::write(&source_path, b"bounded voice memo").unwrap();
    let mut source = fs::File::open(&source_path).unwrap();

    fs::create_dir_all(dir.join("assets")).unwrap();
    fs::write(dir.join("assets/voice.m4a"), b"existing memo").unwrap();
    let stored = tine_ops::assets::import_asset_file(
        &store,
        "voice.m4a",
        tine_engine::Content::Stream {
            source,
            max_bytes: 32 * 1024 * 1024,
        },
    )
    .unwrap();
    assert_eq!(stored, "voice_1.m4a");
    assert_eq!(
        fs::read(dir.join("assets/voice_1.m4a")).unwrap(),
        b"bounded voice memo"
    );
    assert_eq!(
        fs::read(dir.join("assets/voice.m4a")).unwrap(),
        b"existing memo",
        "collision retry must not overwrite an existing graph asset"
    );

    source = fs::File::open(&source_path).unwrap();
    assert!(tine_ops::assets::import_asset_file(
        &store,
        "too-large.m4a",
        tine_engine::Content::Stream {
            source,
            max_bytes: 4,
        },
    )
    .is_err());
    assert!(
        !dir.join("assets/too-large.m4a").exists(),
        "an over-limit stream must not leave a visible partial asset"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn merge_pages_preserves_src_page_properties() {
    let _integration = crate::integration_lock();
    // F2: reconciling a duplicate page must not silently drop src's page
    // properties (alias/tags/icon). dst wins on a key clash (no duplicate line).
    let dir = crate::test_support::fresh_dir("tine-merge-props-");
    fs::create_dir_all(dir.join("journals")).unwrap();
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(
        dir.join("pages").join("dst.md"),
        "tags:: Keep\n- dst body\n",
    )
    .unwrap();
    fs::write(
        dir.join("pages").join("src.md"),
        "alias:: Foo\ntags:: Other\n- src body\n",
    )
    .unwrap();
    let store = std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);
    let host = crate::test_fixture_io::test_host(&store);
    let _ = store.whole_graph().unwrap();
    tine_ops::pages::merge_pages(&store, &host, "pages/src.md", "pages/dst.md").unwrap();
    let merged = fs::read_to_string(dir.join("pages").join("dst.md")).unwrap();
    assert!(
        merged.contains("alias:: Foo"),
        "src alias:: preserved: {merged:?}"
    );
    assert!(
        merged.contains("tags:: Keep"),
        "dst tags:: kept: {merged:?}"
    );
    let parsed = doc::parse(&merged);
    assert!(
        !parsed
            .pre_block
            .as_deref()
            .unwrap_or("")
            .contains("tags:: Other"),
        "src tags:: must not duplicate dst's page key: {merged:?}"
    );
    assert!(
        parsed.roots.iter().any(|block| block.raw().contains("tags:: Other")),
        "I-4: conflicting source property survives as block text; exemplar pages::merge_pages: {merged:?}"
    );
    assert!(
        merged.contains("dst body") && merged.contains("src body"),
        "both bodies merged: {merged:?}"
    );
    assert!(
        !dir.join("pages").join("src.md").exists(),
        "src moved to trash"
    );
    drop(host);
    store.close();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn gh62_alias_typed_into_first_block_survives_save_and_reload() {
    let _integration = crate::integration_lock();
    let dir = scratch("gh62-save-reload");
    fs::write(
        dir.join("pages").join("books.md"),
        "- placeholder\n- I like reading\n",
    )
    .unwrap();
    fs::write(
        dir.join("pages").join("note.md"),
        "- I read a #book today\n",
    )
    .unwrap();
    let store = model_store(&dir);
    let store = std::sync::Arc::new(store);
    save_model_page(&store, "books", |page| {
        page.blocks[0].raw = "alias:: book".into()
    });

    let disk = fs::read_to_string(dir.join("pages").join("books.md")).unwrap();
    assert_eq!(disk, "alias:: book\n\n- I like reading\n");
    assert_eq!(
        {
            let view = store.whole_graph().unwrap();
            let target = view.resolve(&tine_names::persisted("book", tine_names::PageKind::Page));
            assert!(target.is_alias(), "book alias missing");
            store.page(&target.alias_owners()[0]).unwrap().doc.name
        },
        "books"
    );
    assert_eq!(
        store
            .whole_graph()
            .unwrap()
            .backlinks("books")
            .unwrap()
            .iter()
            .map(|group| group.blocks.len())
            .sum::<usize>(),
        1
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn alias_completion_case_only_save_refreshes_live_and_reloaded_spelling() {
    let _integration = crate::integration_lock();
    let dir = scratch("gh675-case-save");
    fs::write(dir.join("pages/Owner.md"), "alias:: SSE\n- body\n").unwrap();
    let store = model_store(&dir);
    let store = std::sync::Arc::new(store);
    let before = published_snapshot(&store);
    probes::view_page_aliases_nonempty(&before);
    assert_eq!(
        probes::view_quick_switch_first(&before, "sse", 8, None),
        "SSE"
    );
    save_model_page(&store, "Owner", |page| {
        page.pre_block = Some("alias:: Sse".into())
    });
    let after = published_snapshot(&store);
    assert_eq!(
        probes::view_quick_switch_first(&after, "SSE", 8, None),
        "Sse"
    );
    assert_eq!(
        probes::view_quick_switch_first(&before, "sse", 8, None),
        "SSE"
    );
    assert!((store
        .whole_graph()
        .unwrap()
        .resolve(&tine_names::persisted("sSE", tine_names::PageKind::Page)))
    .is_alias());
    store.close();
    let reopened = model_store(&dir);
    assert_eq!(
        probes::view_quick_switch_first(&published_snapshot(&reopened), "sse", 8, None),
        "Sse"
    );
    reopened.close();
    let _ = fs::remove_dir_all(dir);
}

fn scratch(tag: &str) -> PathBuf {
    let dir = crate::test_support::fresh_dir(&format!("tine-{tag}-"));
    fs::create_dir_all(dir.join("journals")).unwrap();
    fs::create_dir_all(dir.join("pages")).unwrap();
    dir
}

/// The store's published view (its snapshot is the one `whole_graph` serves).
fn published_snapshot(store: &tine_store::store::Store) -> WholeGraph {
    store.whole_graph().unwrap()
}

fn model_store(dir: &Path) -> tine_store::store::Store {
    tine_store::store::Store::open(dir, tine_store::store::OpenOptions::default())
        .unwrap()
        .0
}

fn save_on_store(
    store: &std::sync::Arc<tine_store::Store>,
    page: &PageDto,
    base: Option<&str>,
) -> Result<tine_store::FileRev, crate::test_host_writer::SaveRefused> {
    let host_writer = crate::test_host_writer::HostWriter::start(store);
    let address = match page.kind {
        PageKind::Page => tine_names::persisted(&page.name, tine_names::PageKind::Page),
        PageKind::Journal => tine_names::persisted(&page.name, tine_names::PageKind::Journal),
    };
    let view = store.whole_graph().unwrap();
    let target = view.resolve(&address);
    let id = if let Some(id) = target.claimant() {
        id.clone()
    } else if let Some(proposal) = target.proposal() {
        proposal.path().clone()
    } else {
        panic!("ambiguous page target")
    };
    let base = base
        .map(|rev| tine_store::SaveBase::Existing(rev.to_owned().into()))
        .unwrap_or(tine_store::SaveBase::CreateNew);
    host_writer.save(tine_store::EditKind::ReplacePage, &id, base, page)
}

fn saved_rev(outcome: Result<tine_store::FileRev, crate::test_host_writer::SaveRefused>) -> String {
    match outcome {
        Ok(rev) => rev.into(),
        other => panic!("page was not saved: {other:?}"),
    }
}

fn save_model_id(store: &tine_store::Store, id: &tine_names::PageId, doc: &PageDto) {
    let path = probes::root(store).join(id.as_str());
    let old = fs::read(&path).unwrap();
    let (bytes, (parsed, _)) =
        tine_engine::serialize_host_input(&store, &id.file(), doc, Some(&old), None).unwrap();
    fs::write(&path, &bytes).unwrap();
    let stamp = tine_store::host_seam::Stamp::from_metadata(&fs::symlink_metadata(&path).unwrap());
    let writing = store.host_seam().writing(false);
    writing.hold_current(id.as_str().to_owned());
    writing
        .land_held(
            id.as_str(),
            id.file(),
            Some(Arc::from(bytes.as_slice())),
            Some(Some(tine_store::host_seam::Own::Saved(&parsed))),
            stamp,
            None,
        )
        .unwrap();
    writing.release(Some(id.as_str()));
}

fn save_model_page(store: &tine_store::Store, name: &str, edit: impl FnOnce(&mut PageDto)) {
    let id = store
        .whole_graph()
        .unwrap()
        .resolve(&tine_names::persisted(name, tine_names::PageKind::Page))
        .claimant()
        .unwrap_or_else(|| panic!("missing page {name}"))
        .clone();
    let mut read = store.page(&id).unwrap();
    edit(&mut read.doc);
    save_model_id(store, &id, &read.doc);
}

#[test]
fn completion_reference_baseline_survives_live_save_and_reload() {
    let _integration = crate::integration_lock();
    for (extension, before, after) in [
        ("md", "- start\n", "[[Fz]]"),
        ("org", "* start\n", "[[Fz]]"),
    ] {
        let dir = scratch(&format!("fz-baseline-{extension}"));
        fs::write(dir.join(format!("pages/Notes.{extension}")), before).unwrap();
        fs::write(dir.join("pages/Fuzzy Existing.md"), "- body\n").unwrap();
        let store = model_store(&dir);
        let store = std::sync::Arc::new(store);
        let before = published_snapshot(&store);
        // Warm both indexes so save must refresh carried facts correctly.
        probes::view_warm_referenced_names(&before);
        save_model_page(&store, "Notes", |page| page.blocks[0].raw = after.into());
        let live = published_snapshot(&store);
        // The editor holds the key of the block it reads.
        let id = probes::view_first_block_uuid(&live, "Notes");
        assert_eq!(probes::view_quick_switch_first(&live, "Fz", 8, None), "Fz");
        assert_eq!(
            probes::view_quick_switch_first(&live, "Fz", 8, Some(("Notes", &id, "start"))),
            "Fuzzy Existing"
        );
        assert_eq!(
            probes::view_quick_switch_first(&before, "Fz", 8, None),
            "Fuzzy Existing"
        );
        store.close();
        let reopened = model_store(&dir);
        let snapshot = published_snapshot(&reopened);
        let id = probes::view_first_block_uuid(&snapshot, "Notes");
        assert_eq!(
            probes::view_quick_switch_first(&snapshot, "Fz", 8, Some(("Notes", &id, "start"))),
            "Fuzzy Existing"
        );
        assert_eq!(
            probes::view_quick_switch_first(&snapshot, "Fz", 8, Some(("Notes", &id, after))),
            "Fz"
        );
        reopened.close();
        let _ = fs::remove_dir_all(dir);
    }
}

/// The advanced bridge's answer at its 20,000-row and 32 MiB bounds (the
/// view's public `query`, which runs the snapshot's memoized advanced query).
fn advanced_result(snapshot: &WholeGraph, source: &str) -> tine_index::query::AdvancedResult {
    match snapshot
        .query(source, tine_store::QueryDialect::Advanced)
        .unwrap()
    {
        tine_store::QueryResult::Advanced(result) => result,
        _ => unreachable!(),
    }
}

fn advanced_cached_arc(
    snapshot: &WholeGraph,
    source: &str,
    max_rows: usize,
) -> Arc<tine_index::query::AdvancedResult> {
    let max_bytes = 32 * 1024 * 1024;
    match probes::view_advanced_query_memo(snapshot, source, max_rows, max_bytes) {
        Some(result) => result,
        _ => panic!("advanced answer is memoized"),
    }
}

/// The snapshot's memoized bounded reference answers, as its unit tests
/// called them, through the store's test door.
trait Bounded {
    fn run_query_bounded(
        &self,
        query: &str,
        rows: usize,
        bytes: usize,
    ) -> tine_index::model::BoundedRefGroups;
    fn backlinks_bounded(
        &self,
        name: &str,
        rows: usize,
        bytes: usize,
    ) -> tine_index::model::BoundedRefGroups;
    fn unlinked_refs_bounded(
        &self,
        name: &str,
        rows: usize,
        bytes: usize,
    ) -> tine_index::model::BoundedRefGroups;
    fn block_referrers_bounded(
        &self,
        uuid: &str,
        rows: usize,
        bytes: usize,
    ) -> tine_index::model::BoundedRefGroups;
}

impl Bounded for WholeGraph {
    fn run_query_bounded(
        &self,
        query: &str,
        rows: usize,
        bytes: usize,
    ) -> tine_index::model::BoundedRefGroups {
        probes::view_bounded(self, "simple_query", query, rows, bytes)
    }
    fn backlinks_bounded(
        &self,
        name: &str,
        rows: usize,
        bytes: usize,
    ) -> tine_index::model::BoundedRefGroups {
        probes::view_bounded(self, "backlinks", name, rows, bytes)
    }
    fn unlinked_refs_bounded(
        &self,
        name: &str,
        rows: usize,
        bytes: usize,
    ) -> tine_index::model::BoundedRefGroups {
        probes::view_bounded(self, "unlinked", name, rows, bytes)
    }
    fn block_referrers_bounded(
        &self,
        uuid: &str,
        rows: usize,
        bytes: usize,
    ) -> tine_index::model::BoundedRefGroups {
        probes::view_bounded(self, "referrers", uuid, rows, bytes)
    }
}

#[test]
fn reference_candidate_index_tracks_every_cache_seam_and_falls_back_safely() {
    let _integration = crate::integration_lock();
    use tine_store::test_host_probes as probes;
    let dir = scratch("reference-candidate-index");
    fs::write(
        dir.join("pages/Target.md"),
        "alias:: Alias\n\n- target body\n",
    )
    .unwrap();
    let source_path = dir.join("pages/Source.md");
    fs::write(&source_path, "- [[Alias]] and plain Target\n").unwrap();
    fs::write(dir.join("pages/Irrelevant.md"), "- unrelated\n").unwrap();
    let (store, _, _) = tine_store::Store::open(&dir, tine_store::OpenOptions::default()).unwrap();
    let store = std::sync::Arc::new(store);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);

    let names = vec![
        tine_names::page_key("Target").into_string(),
        tine_names::page_key("Alias").into_string(),
    ];
    probes::view_assert_reference_candidates(
        &store.whole_graph().unwrap(),
        "Target",
        &names,
        true,
        true,
    );

    // Normal save/cache-upsert removes both projections without rebuilding
    // the graph cache.
    let source_id = store
        .whole_graph()
        .unwrap()
        .resolve(&tine_names::persisted("Source", tine_names::PageKind::Page))
        .claimant()
        .expect("source page missing")
        .clone();
    let mut source = store.page(&source_id).unwrap();
    source.doc.blocks[0].raw = "nothing here".into();
    assert!(matches!(
        host_writer.save(
            tine_store::EditKind::ReplacePage,
            &source_id,
            tine_store::SaveBase::Existing(source.rev),
            &source.doc,
        ),
        Ok(_)
    ));
    probes::view_assert_reference_candidates(
        &store.whole_graph().unwrap(),
        "Target",
        &names,
        false,
        false,
    );

    // Watcher-equivalent physical replace is an upsert at the same seam.
    fs::write(&source_path, "- [[Target]] plus Target\n").unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    assert!(host_writer.quiesce_for_tests(std::time::Duration::from_secs(20)));
    probes::view_assert_reference_candidates(
        &store.whole_graph().unwrap(),
        "Target",
        &names,
        true,
        false,
    );

    fs::remove_file(&source_path).unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    probes::view_assert_reference_candidates(
        &store.whole_graph().unwrap(),
        "Target",
        &names,
        false,
        false,
    );

    // A broad invalidation reconstructs from the new physical page set.
    fs::write(&source_path, "- [[Alias]] and Target again\n").unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    probes::view_assert_reference_candidates(
        &store.whole_graph().unwrap(),
        "Target",
        &names,
        true,
        false,
    );

    fs::write(dir.join("pages/Created.md"), "- [[Target]] and Target\n").unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    probes::view_assert_reference_candidates_created_and_fallback(
        &store.whole_graph().unwrap(),
        "Target",
        &names,
    );
    drop(host_writer);
    store.close();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn parsed_doc_cache_index_does_not_serve_deleted_page() {
    let _integration = crate::integration_lock();
    let dir = scratch("doc-cache-index-delete");
    fs::write(dir.join("pages").join("Gone.md"), "- old\n").unwrap();
    let store = std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);
    let id = tine_names::PageId::from("pages/Gone.md");
    assert!(store.page(&id).is_ok());
    assert_eq!(
        delete(&store, "Gone", Some(id.as_str())).unwrap(),
        tine_pagehost::PageOperation::Applied
    );
    assert!(
        store.page(&id).is_err(),
        "stale cache/index must not serve the deleted entry"
    );
    assert!((store
        .whole_graph()
        .unwrap()
        .resolve(&tine_names::persisted("Gone", tine_names::PageKind::Page)))
    .is_absent());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn parsed_doc_cache_index_rebuilds_after_rename() {
    let _integration = crate::integration_lock();
    let dir = scratch("doc-cache-index-rename");
    fs::write(
        dir.join("pages").join("Old.md"),
        "- links [[Old]] and #Old\n",
    )
    .unwrap();
    let store = std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);
    let old_id = tine_names::PageId::from("pages/Old.md");
    assert!(store.page(&old_id).is_ok());
    hosted(&store, |_, host| {
        tine_ops::pages::rename_page_expected(&store, host, "Old", "New", None)
    })
    .unwrap();
    assert!(
        store.page(&old_id).is_err(),
        "old entry must not be served after rename"
    );
    assert!((store
        .whole_graph()
        .unwrap()
        .resolve(&tine_names::persisted("Old", tine_names::PageKind::Page)))
    .is_absent());
    let new_page = store
        .page(&tine_names::PageId::from("pages/New.md"))
        .unwrap()
        .doc;
    assert_eq!(new_page.name, "New");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn find_entry_cache_rebuilds_after_file_rescue_generation_bump() {
    let _integration = crate::integration_lock();
    let dir = scratch("find-entry-cache-rescue");
    fs::write(dir.join("journals").join("Loose.md"), "- loose\n").unwrap();
    let store = std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);
    let host = crate::test_fixture_io::test_host(&store);

    let before = store.whole_graph().unwrap();
    assert!((before.resolve(&tine_names::persisted(
        "Rescued",
        tine_names::PageKind::Page
    )))
    .is_absent());
    assert!((before.resolve(&tine_names::persisted(
        "Loose",
        tine_names::PageKind::Journal
    )))
    .is_existing());

    tine_ops::pages::rename_file_to_page(&store, &host, "journals/Loose.md", "Rescued").unwrap();
    let after = store.whole_graph().unwrap();
    assert!((after.resolve(&tine_names::persisted(
        "Loose",
        tine_names::PageKind::Journal
    )))
    .is_absent());
    assert!((after.resolve(&tine_names::persisted(
        "Rescued",
        tine_names::PageKind::Page
    )))
    .is_existing());
    drop(host);
    store.close();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn block_index_and_reference_table_carry_across_a_save() {
    let _integration = crate::integration_lock();
    let dir = scratch("lazy-snapshot-index-carry");
    fs::write(
        dir.join("pages").join("Target.md"),
        "- target\n  id:: aaaaaaaa-0000-0000-0000-000000000001\n",
    )
    .unwrap();
    fs::write(dir.join("pages").join("Refs.md"), "- see [[Target]]\n").unwrap();
    let store = model_store(&dir);
    let store = std::sync::Arc::new(store);
    let before = published_snapshot(&store);
    assert!(probes::view_warm_parts(&before).0);
    assert!(!probes::view_warm_parts(&before).1);
    assert!(probes::view_referenced_name_rows_built(&before).is_some());
    std::thread::scope(|scope| {
        for _ in 0..2 {
            let snapshot = before.clone();
            scope.spawn(move || {
                assert_eq!(
                    probes::view_block_owner_page(
                        &snapshot,
                        "aaaaaaaa-0000-0000-0000-000000000001"
                    )
                    .as_deref(),
                    Some("Target")
                );
                assert!(
                    probes::view_referenced_page_names(&snapshot).contains(&"Target".to_owned())
                );
            });
        }
    });
    assert_eq!(
        probes::view_index_full_builds(&before).0,
        1,
        "the generation built its block index once before publication"
    );
    assert_eq!(
        probes::view_index_full_builds(&before).1,
        0,
        "the resident spelling table needs no per-page cache build"
    );

    save_model_page(&store, "Target", |target| {
        // Keeps its `id::`: the block index is exact, and a dropped id
        // would rightly resolve nowhere.
        target.blocks[0].raw = "target changed\nid:: aaaaaaaa-0000-0000-0000-000000000001".into();
    });
    let after = published_snapshot(&store);
    assert!(probes::view_warm_parts(&after).0);
    assert!(!probes::view_warm_parts(&after).1);
    assert!(probes::view_referenced_name_rows_built(&after).is_some());
    assert_eq!(
        probes::view_block_owner_page(&after, "aaaaaaaa-0000-0000-0000-000000000001").as_deref(),
        Some("Target")
    );
    assert!(probes::view_referenced_page_names(&after).contains(&"Target".to_owned()));
    assert_eq!(
        probes::view_index_full_builds(&after).0,
        0,
        "a read after save must use the carried block index"
    );
    assert_eq!(
        probes::view_index_full_builds(&after).1,
        0,
        "a read after save must use the carried referenced-name index"
    );
    store.close();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn non_reference_edit_reuses_block_ref_count_index() {
    let _integration = crate::integration_lock();
    let dir = scratch("block-ref-count-scoped");
    fs::write(
        dir.join("pages").join("Target.md"),
        "- target\n  id:: aaaaaaaa-0000-0000-0000-000000000001\n",
    )
    .unwrap();
    fs::write(
        dir.join("pages").join("Refs.md"),
        "- see ((aaaaaaaa-0000-0000-0000-000000000001))\n",
    )
    .unwrap();

    let store = model_store(&dir);
    let store = std::sync::Arc::new(store);
    let before = probes::view_block_ref_counts(&published_snapshot(&store));
    save_model_page(&store, "Target", |target| {
        target.blocks[0].raw = "target edited without changing references".into();
    });
    let after = probes::view_block_ref_counts(&published_snapshot(&store));

    assert!(
        Arc::ptr_eq(&before, &after),
        "a non-reference edit must retain the already-built whole-graph count map"
    );
    assert_eq!(
        after.get("aaaaaaaa-0000-0000-0000-000000000001").copied(),
        Some(1)
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn migrate_recovers_title_named_org_journals() {
    let _integration = crate::integration_lock();
    // Regression: changing :journal/page-title-format while a stale in-memory
    // format was still active saved new journals under their title
    // ("Thursday, 25-06-2026.org") instead of the date stem, so they dropped
    // out of the feed. A reopen + migrate (now .org-aware) must recover them.
    let dir = scratch("journal-migrate-org");
    fs::create_dir_all(dir.join("logseq")).unwrap();
    fs::write(
        dir.join("logseq").join("config.edn"),
        "{:preferred-format \"Org\"\n :journal/page-title-format \"EEEE, dd-MM-yyyy\"}\n",
    )
    .unwrap();
    fs::write(
        dir.join("journals").join("Thursday, 25-06-2026.org"),
        "* bla\n",
    )
    .unwrap();
    // A canonical file for another day must be left untouched.
    fs::write(dir.join("journals").join("2026_06_24.org"), "* prior\n").unwrap();
    let store = std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);
    let host = crate::test_fixture_io::test_host(&store);
    let listed = tine_ops::journals::journal_filename_migrations(&store).unwrap();
    assert_eq!(
        tine_ops::journals::migrate_journal_filenames(&store, &host, &listed)
            .unwrap()
            .migrated,
        1,
        "exactly the title-named file renamed"
    );
    assert!(
        dir.join("journals").join("2026_06_25.org").exists(),
        "renamed to date stem"
    );
    assert!(
        !dir.join("journals")
            .join("Thursday, 25-06-2026.org")
            .exists(),
        "old name gone"
    );
    assert!(
        dir.join("journals").join("2026_06_24.org").exists(),
        "canonical file untouched"
    );

    // It's now recognized in the feed listing (name via the title format).
    let names: Vec<String> = store
        .whole_graph()
        .unwrap()
        .inventory(tine_names::inventory::InventoryScope::All)
        .0
        .iter()
        .filter(|e| e.is_journal)
        .map(|e| e.name.clone())
        .collect();
    assert!(
        names.iter().any(|n| n == "Thursday, 25-06-2026"),
        "listed: {names:?}"
    );
    drop(host);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn warmed_save_cache_upsert_keeps_future_and_duplicate_days_out_of_feed() {
    let _integration = crate::integration_lock();
    let dir = scratch("future-feed-warm-save");
    let store = tine_store::Store::open(&dir, Default::default()).unwrap().0;
    let store = std::sync::Arc::new(store);
    let _ = store.whole_graph().unwrap();

    let mut past = jdto("Jul 14th, 2030");
    past.blocks[0].raw = "past after warm cache".into();
    saved_rev(save_on_store(&store, &past, None));
    let mut today = jdto("Jul 15th, 2030");
    today.blocks[0].raw = "today after warm cache".into();
    saved_rev(save_on_store(&store, &today, None));
    let mut future = jdto("Jul 17th, 2030");
    future.blocks[0].raw = "future after warm cache".into();
    saved_rev(save_on_store(&store, &future, None));

    let cutoff = tine_names::Day::from_ordinal(20300715).unwrap();
    assert_eq!(
        tine_interface::journals::feed_journals_desc_through(&store, cutoff)
            .unwrap()
            .iter()
            .map(|(day, _)| Some(day.ordinal()))
            .collect::<Vec<_>>(),
        vec![Some(20300715), Some(20300714)],
        "guarded save/cache-upsert must not leak a future day into warm feed membership"
    );
    assert!(
        (store.whole_graph().unwrap().resolve(&tine_names::persisted(
            "Jul 17th, 2030",
            tine_names::PageKind::Journal
        )))
        .is_existing()
    );
    assert!(store
        .whole_graph()
        .unwrap()
        .inventory(tine_names::inventory::InventoryScope::All)
        .0
        .iter()
        .any(|e| e.name == "Jul 17th, 2030"));

    // The raw inventory retains duplicate future files for conflict discovery,
    // while date deduplication still leaves no future feed row at all.
    fs::write(dir.join("journals/2030_07_17.org"), "* future twin\n").unwrap();
    let duplicate = tine_store::Store::open(&dir, Default::default()).unwrap().0;
    assert_eq!(
        duplicate
            .whole_graph()
            .unwrap()
            .inventory(tine_names::inventory::InventoryScope::All)
            .0
            .iter()
            .filter(|e| e.day == Some(tine_names::Day::from_ordinal(20300717).unwrap()))
            .count(),
        1
    );
    assert!(
        tine_interface::journals::feed_journals_desc_through(&duplicate, cutoff)
            .unwrap()
            .iter()
            .all(|(day, _)| day.ordinal() != 20300717)
    );
    assert!(
        !duplicate
            .whole_graph()
            .unwrap()
            .resolve(&tine_names::persisted(
                "Jul 17th, 2030",
                tine_names::PageKind::Journal
            ))
            .alternates()
            .is_empty(),
        "future duplicate remains discoverable outside feed"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn rename_transaction_moves_file_and_rewrites_refs() {
    let _integration = crate::integration_lock();
    let dir = scratch("rename");
    fs::write(dir.join("pages").join("Alpha.md"), "- alpha body\n").unwrap();
    fs::write(dir.join("pages").join("Other.md"), "- see [[Alpha]] here\n").unwrap();
    let store = std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);
    hosted(&store, |_, host| {
        tine_ops::pages::rename_page_expected(&store, host, "Alpha", "Beta", None)
    })
    .unwrap();
    // The page file moved (content preserved) and the old file is gone.
    assert!(!dir.join("pages").join("Alpha.md").exists());
    assert_eq!(
        fs::read_to_string(dir.join("pages").join("Beta.md")).unwrap(),
        "- alpha body\n"
    );
    // Every reference was rewritten across the graph.
    let other = fs::read_to_string(dir.join("pages").join("Other.md")).unwrap();
    assert!(other.contains("[[Beta]]"), "ref rewritten to [[Beta]]");
    assert!(!other.contains("[[Alpha]]"), "no stale [[Alpha]] left");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn rename_falls_back_when_a_non_candidate_changed_on_disk() {
    let _integration = crate::integration_lock();
    let dir = scratch("rename-stale-non-candidate");
    fs::write(dir.join("pages/Old.md"), "- old body\n").unwrap();
    let referrer = dir.join("pages/Referrer.md");
    fs::write(&referrer, "- unrelated\n").unwrap();
    let store = std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);
    let old_view = store.whole_graph().unwrap();
    let names = vec!["Old".to_owned()];
    let initial_candidates = old_view.explicit_referrers(&names);
    assert!(!initial_candidates
        .iter()
        .any(|id| id.as_str() == "pages/Referrer.md"));

    fs::write(&referrer, "- newly landed [[Old]] reference\n").unwrap();
    assert!(
        !old_view
            .explicit_referrers(&names)
            .iter()
            .any(|id| id.as_str() == "pages/Referrer.md"),
        "the held production view must remain unchanged after a disk edit"
    );

    hosted(&store, |_, host| {
        tine_ops::pages::rename_page_expected(&store, host, "Old", "New", None)
    })
    .unwrap();
    let rewritten = fs::read_to_string(&referrer).unwrap();
    assert!(rewritten.contains("[[New]]"));
    assert!(!rewritten.contains("[[Old]]"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn asset_move_rolls_back_destination_when_source_remove_fails() {
    let _integration = crate::integration_lock();
    let dir = scratch("rename-remove-failure");
    fs::create_dir_all(dir.join("assets")).unwrap();
    let original = "alpha body\n";
    let ref_original = "- see [[Alpha]] here\n";
    fs::write(dir.join("assets/Alpha.txt"), original).unwrap();
    fs::write(dir.join("pages/Other.md"), ref_original).unwrap();
    let store = loaded_store(&dir);
    let from = tine_names::FileId::from("assets/Alpha.txt".to_owned());
    let to = tine_names::FileId::from("assets/Beta.txt".to_owned());
    let rev = store.read(&from, None).unwrap().1;
    store.inject_fault(tine_store::FaultPoint::MidStepIo);
    store.inject_fault(tine_store::FaultPoint::UndoLiveWrite);
    let tx = store.transaction(None).move_file(&from, rev, &to, None);
    assert!(matches!(
        tx.commit(),
        tine_engine::TxOutcome::NotCommitted { .. }
    ));
    assert_eq!(
        fs::read_to_string(dir.join("assets/Alpha.txt")).unwrap(),
        original
    );
    assert_eq!(
        fs::read_to_string(dir.join("assets/Beta.txt")).unwrap(),
        "external during undo",
        "rollback must not unlink a destination replaced after its check"
    );
    assert_eq!(
        fs::read_to_string(dir.join("pages/Other.md")).unwrap(),
        ref_original
    );
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn rename_namespace_rewrites_all_descendant_refs_in_one_pass() {
    let _integration = crate::integration_lock();
    // A namespace rename (`Project` -> `Archive`) moves the primary page AND
    // every file-backed descendant, and rewrites every reference to ANY of
    // them across the graph in a SINGLE multi-target pass per file (perf
    // Codex#2). Default file-name format is Legacy, so `Project/Alpha` lives
    // on disk as `Project%2FAlpha.md`.
    let dir = scratch("rename-ns");
    fs::write(dir.join("pages").join("Project.md"), "- project body\n").unwrap();
    fs::write(
        dir.join("pages").join("Project%2FAlpha.md"),
        "- alpha body\n",
    )
    .unwrap();
    fs::write(dir.join("pages").join("Project%2FBeta.md"), "- beta body\n").unwrap();
    // One file references the primary AND both descendants (inline) plus two
    // bare `tags::` values — all rewritten in the single multi-target pass.
    fs::write(
        dir.join("pages").join("Refs.md"),
        "tags:: Project, Project/Beta\n- see [[Project]], [[Project/Alpha]] and #[[Project/Beta]]\n",
    )
    .unwrap();
    let store = std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);
    hosted(&store, |_, host| {
        tine_ops::pages::rename_page_expected(&store, host, "Project", "Archive", None)
    })
    .unwrap();

    // Primary + every descendant file moved (content preserved), old names gone.
    assert!(!dir.join("pages").join("Project.md").exists());
    assert!(!dir.join("pages").join("Project%2FAlpha.md").exists());
    assert!(!dir.join("pages").join("Project%2FBeta.md").exists());
    assert_eq!(
        fs::read_to_string(dir.join("pages").join("Archive.md")).unwrap(),
        "- project body\n"
    );
    assert_eq!(
        fs::read_to_string(dir.join("pages").join("Archive%2FAlpha.md")).unwrap(),
        "- alpha body\n"
    );
    assert_eq!(
        fs::read_to_string(dir.join("pages").join("Archive%2FBeta.md")).unwrap(),
        "- beta body\n"
    );

    // Every inline ref AND both bare tag values rewritten; no stale `Project`.
    let refs = fs::read_to_string(dir.join("pages").join("Refs.md")).unwrap();
    assert!(refs.contains("[[Archive]]"), "primary inline ref: {refs:?}");
    assert!(
        refs.contains("[[Archive/Alpha]]"),
        "descendant inline ref: {refs:?}"
    );
    // CM §5.2 retains protected native wrappers, unlike OG's collapse to
    // a bare tag when the new name is bare-tag-safe.
    assert!(
        refs.contains("#[[Archive/Beta]]"),
        "descendant tag ref: {refs:?}"
    );
    assert!(
        refs.contains("tags:: Archive, Archive/Beta"),
        "bare tags rewritten: {refs:?}"
    );
    assert!(
        !refs.contains("Project"),
        "no stale Project anywhere: {refs:?}"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn org_autosaved_soft_newline_does_not_become_file_trivia() {
    let _integration = crate::integration_lock();
    let dir = scratch("org-drawer-autosave");
    let path = dir.join("pages/ManualOrg.org");
    fs::write(&path, "* plain\n").unwrap();
    let store = tine_store::Store::open(&dir, Default::default()).unwrap().0;
    let store = std::sync::Arc::new(store);
    let id = tine_names::PageId::from("pages/ManualOrg.org");
    let mut dto = store.page(&id).unwrap().doc;
    let mut rev = dto.rev.clone().unwrap();
    let typed = "plain\n:LOGBOOK:\nCLOCK: [2026-10-21 Wed 08:54:45]\n:END: suffix";
    for end in 6..=typed.len() {
        dto.blocks[0].raw = typed[..end].to_string();
        rev = saved_rev(save_on_store(&store, &dto, Some(&rev)));
    }
    let expected = format!("* {typed}\n");
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    drop(store);
    let reopened = tine_store::Store::open(&dir, Default::default()).unwrap().0;
    assert_eq!(reopened.page(&id).unwrap().doc.blocks[0].raw, typed);
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn org_page_lists_loads_edits_and_round_trips() {
    let _integration = crate::integration_lock();
    let dir = scratch("org-page");
    let src = "* TODO Buy milk\nSCHEDULED: <2026-06-25 Thu>\n* second block\n";
    fs::write(dir.join("pages").join("Org Notes.org"), src).unwrap();
    let store = tine_store::Store::open(&dir, Default::default()).unwrap().0;
    let store = std::sync::Arc::new(store);
    let id = tine_names::PageId::from("pages/Org Notes.org");

    // Listed, recognized as an org page.
    let view = store.whole_graph().unwrap();
    let entry = view.resolve(&tine_names::persisted(
        "Org Notes",
        tine_names::PageKind::Page,
    ));
    assert_eq!(entry.claimant(), Some(&id));
    assert_eq!(Format::from_path(&dir.join(id.as_str())), Format::Org);

    // Loaded: format=org, editable, headlines decomposed into blocks.
    let read = store.page(&id).unwrap();
    let dto = read.doc;
    assert_eq!(dto.format, Format::Org);
    assert!(!dto.read_only);
    assert_eq!(dto.blocks.len(), 2);
    assert_eq!(
        dto.blocks[0].raw,
        "TODO Buy milk\nSCHEDULED: <2026-06-25 Thu>"
    );
    assert_eq!(dto.blocks[1].raw, "second block");

    // No-op save leaves the file byte-identical (no churn).
    let rev = saved_rev(save_on_store(&store, &dto, dto.rev.as_deref()));
    assert_eq!(
        fs::read_to_string(dir.join("pages").join("Org Notes.org")).unwrap(),
        src
    );

    // Edit a block and save → file updated, still org, byte-faithful.
    let mut edited = dto.clone();
    edited.blocks[1].raw = "second block edited".into();
    saved_rev(save_on_store(&store, &edited, Some(&rev)));
    let on_disk = fs::read_to_string(dir.join("pages").join("Org Notes.org")).unwrap();
    assert_eq!(
        on_disk,
        "* TODO Buy milk\nSCHEDULED: <2026-06-25 Thu>\n* second block edited\n"
    );
    // No stray .md twin was created.
    assert!(!dir.join("pages").join("Org Notes.md").exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn guide_flagged_pages_are_never_written_to_graph_files() {
    let _integration = crate::integration_lock();
    let dir = scratch("guide-no-save");
    let store = tine_store::Store::open(&dir, Default::default()).unwrap().0;
    let store = std::sync::Arc::new(store);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    let page = PageDto {
        name: "Tine-guide/Features/Sheets".into(),
        kind: PageKind::Page,
        title: "Features/Sheets".into(),
        pre_block: None,
        blocks: vec![BlockDto {
            id: "guide-block".into(),
            raw: "This is an ephemeral guide block".into(),
            collapsed: false,
            ..Default::default()
        }],
        rev: None,
        format: Format::Md,
        read_only: true,

        guide: true,
    };

    assert!(matches!(
        host_writer.save(
            tine_store::EditKind::ReplacePage,
            &tine_names::PageId::from("pages/Guide.md"),
            tine_store::SaveBase::CreateNew,
            &page,
        ),
        Err(crate::test_host_writer::SaveRefused::Planned(
            tine_store::Why::Refused(tine_store::Refusal::InvalidTarget(_))
        ))
    ));
    let files: Vec<_> = fs::read_dir(dir.join("pages"))
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    assert!(
        files.is_empty(),
        "guide save guard must be load-bearing; wrote files: {files:?}"
    );
    store.close();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn non_round_trip_org_is_read_only_and_save_refused() {
    let _integration = crate::integration_lock();
    let dir = scratch("org-ro");
    // Skipped heading level (`*` then `***`) cannot be reproduced from tree
    // depth → not round-trip safe → must load read-only and refuse writes.
    let src = "* a\n*** c\n";
    fs::write(dir.join("pages").join("Weird.org"), src).unwrap();
    let store = tine_store::Store::open(&dir, Default::default()).unwrap().0;
    let id = tine_names::PageId::from("pages/Weird.org");
    let read = store.page(&id).unwrap();
    let dto = read.doc;
    assert_eq!(dto.format, Format::Org);
    assert!(dto.read_only, "non-round-tripping org loads read-only");
    let store = std::sync::Arc::new(store);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    assert!(matches!(
        host_writer.save(
            tine_store::EditKind::ReplacePage,
            &id,
            tine_store::SaveBase::Existing(read.rev),
            &dto,
        ),
        Err(crate::test_host_writer::SaveRefused::Planned(
            tine_store::Why::Refused(tine_store::Refusal::ReadOnly(_))
        ))
    ));
    assert_eq!(
        fs::read_to_string(dir.join("pages").join("Weird.org")).unwrap(),
        src
    );
    store.close();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn twin_md_org_refuses_writes() {
    let _integration = crate::integration_lock();
    // The unpinned save has no production input. Creation refusal and
    // pinned keep-mine behavior are tested in pages_snapshot_tests.
    let dir = scratch("org-twin");
    fs::write(dir.join("pages").join("Foo.md"), "- md body\n").unwrap();
    fs::write(dir.join("pages").join("Foo.org"), "* org body\n").unwrap();
    let store = std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);
    assert!(
        hosted(&store, |_, host| {
            tine_ops::pages::rename_page_expected(&store, host, "Foo", "Bar", None)
        })
        .is_err(),
        "rename refused on twin"
    );
    assert!(
        delete(&store, "Foo", None).is_err(),
        "delete refused on twin"
    );
    // Both files are byte-intact (nothing was written/moved/trashed).
    assert_eq!(
        fs::read_to_string(dir.join("pages").join("Foo.md")).unwrap(),
        "- md body\n"
    );
    assert_eq!(
        fs::read_to_string(dir.join("pages").join("Foo.org")).unwrap(),
        "* org body\n"
    );
    store.close();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn import_asset_uses_given_name() {
    let _integration = crate::integration_lock();
    let dir = scratch("import-name");
    let src = dir.join("source.png");
    fs::write(&src, b"img").unwrap();
    let store = tine_store::Store::open(&dir, Default::default()).unwrap().0;
    let saved = tine_ops::assets::import_asset(
        &store,
        "source_20260626_120000.png",
        tine_engine::Content::Stream {
            source: fs::File::open(&src).unwrap(),
            max_bytes: u64::MAX,
        },
    )
    .unwrap();
    assert_eq!(saved, "source_20260626_120000.png");
    assert!(dir.join("assets").join(&saved).exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn rename_aborts_on_readonly_org_referrer() {
    let _integration = crate::integration_lock();
    // H1: a rename must NOT rewrite a read-only (non-round-tripping) .org file.
    let dir = scratch("org-rename-ro");
    fs::write(dir.join("pages").join("Alpha.md"), "- alpha\n").unwrap();
    // `* a\n*** c` skips a heading level → not round-trip-safe → read-only.
    let ro = "* a\n*** c referencing [[Alpha]]\n";
    fs::write(dir.join("pages").join("Weird.org"), ro).unwrap();
    let store = std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);
    let err = hosted(&store, |_, host| {
        tine_ops::pages::rename_page_expected(&store, host, "Alpha", "Beta", None)
    })
    .unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
    // All-or-nothing: neither file moved/changed.
    assert!(
        dir.join("pages").join("Alpha.md").exists(),
        "rename rolled back"
    );
    assert_eq!(
        fs::read_to_string(dir.join("pages").join("Weird.org")).unwrap(),
        ro
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn rename_org_skips_refs_in_src_block() {
    let _integration = crate::integration_lock();
    // H2 end-to-end: renaming a page leaves a `[[Old]]` literal inside an org
    // src block untouched while rewriting a real ref outside it.
    let dir = scratch("org-rename-src");
    fs::write(dir.join("pages").join("Old.md"), "- old body\n").unwrap();
    let org = "* note\nsee [[Old]]\n#+BEGIN_SRC clojure\n\"[[Old]]\"\n#+END_SRC\n";
    fs::write(dir.join("pages").join("Ref.org"), org).unwrap();
    let store = std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);
    hosted(&store, |_, host| {
        tine_ops::pages::rename_page_expected(&store, host, "Old", "New", None)
    })
    .unwrap();
    let got = fs::read_to_string(dir.join("pages").join("Ref.org")).unwrap();
    assert_eq!(
        got,
        "* note\nsee [[New]]\n#+BEGIN_SRC clojure\n\"[[Old]]\"\n#+END_SRC\n"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn org_save_with_typed_headline_caches_disk_tree() {
    let _integration = crate::integration_lock();
    // H4: typing a column-0 `* ` line into a block body makes the saved bytes
    // re-parse to a DIFFERENT tree; the cache must reflect what's on disk, not
    // the (now-stale) frontend doc — so reads after the save see the real shape.
    let dir = scratch("org-h4");
    fs::write(dir.join("pages").join("P.org"), "* one\n* two\n").unwrap();
    let store = tine_store::Store::open(&dir, Default::default()).unwrap().0;
    let store = std::sync::Arc::new(store);
    let id = tine_names::PageId::from("pages/P.org");
    let dto = store.page(&id).unwrap().doc;
    assert_eq!(dto.blocks.len(), 2);
    // Edit block 0's body to contain a column-0 headline marker.
    let mut edited = dto.clone();
    edited.blocks[0].raw = "one\n* injected".into();
    let rev = saved_rev(save_on_store(&store, &edited, dto.rev.as_deref()));
    // Disk now has THREE headlines.
    let disk = fs::read_to_string(dir.join("pages").join("P.org")).unwrap();
    assert_eq!(disk, "* one\n* injected\n* two\n");
    // A fresh load (served from cache) must reflect the 3-block disk structure,
    // not the 2-block frontend doc that produced it.
    let again = store.page(&id).unwrap().doc;
    assert_eq!(
        again.blocks.len(),
        3,
        "cache reflects disk structure after H4 reparse"
    );
    assert_eq!(again.rev.as_deref(), Some(rev.as_str()));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn new_page_uses_preferred_format_org() {
    let _integration = crate::integration_lock();
    let dir = scratch("org-pref");
    fs::create_dir_all(dir.join("logseq")).unwrap();
    fs::write(
        dir.join("logseq").join("config.edn"),
        "{:preferred-format \"Org\"}\n",
    )
    .unwrap();
    let g = tine_store::Store::open(&dir, Default::default()).unwrap().0;
    assert_eq!(g.config().config.preferred_format, Format::Org);
    g.close();
    // Create a brand-new page via save (no baseline) — it must land as .org.
    let page = PageDto {
        name: "Fresh".into(),
        kind: PageKind::Page,
        title: "Fresh".into(),
        pre_block: None,
        blocks: vec![BlockDto {
            id: "x".into(),
            raw: "hello org".into(),
            ..Default::default()
        }],
        rev: None,
        format: Format::Org,
        read_only: false,

        guide: false,
    };
    let store = tine_store::Store::open(&dir, Default::default()).unwrap().0;
    let store = std::sync::Arc::new(store);
    saved_rev(save_on_store(&store, &page, None));
    assert!(
        dir.join("pages").join("Fresh.org").exists(),
        "new page created as .org"
    );
    assert!(!dir.join("pages").join("Fresh.md").exists());
    assert_eq!(
        fs::read_to_string(dir.join("pages").join("Fresh.org")).unwrap(),
        "* hello org\n"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn save_skips_rewrite_when_only_whitespace_trivia_differs() {
    let _integration = crate::integration_lock();
    // The file has an empty bullet written `- ` (trailing space); the
    // serializer would re-emit it as `-`. A5: a load→save with no real edit
    // must NOT rewrite the file (no Syncthing churn) and must not bump the
    // cache generation — the parsed structure is identical.
    let dir = scratch("noop");
    let path = dir.join("pages").join("A.md");
    let original = "- a\n- \n"; // second bullet: dash + trailing space
    fs::write(&path, original).unwrap();
    let store = tine_store::Store::open(&dir, Default::default()).unwrap().0;
    let store = std::sync::Arc::new(store);
    let dto = store
        .page(&tine_names::PageId::from("pages/A.md"))
        .unwrap()
        .doc;
    let gen_before = store.whole_graph().unwrap().rev();
    let rev = saved_rev(save_on_store(&store, &dto, dto.rev.as_deref()));
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        original,
        "bytes left untouched"
    );
    assert_eq!(
        rev,
        content_rev(original),
        "returned rev is the on-disk rev"
    );
    assert_eq!(
        store.whole_graph().unwrap().rev(),
        gen_before,
        "no cache_gen bump on a trivia-only no-op"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn save_refuses_page_header_properties_reclassified_as_outline() {
    let _integration = crate::integration_lock();
    // GH #163's v0.5.9 Windows follow-up.  The pure property-line helper was
    // innocent; the damaging shape arrived at the native save boundary.
    // Prove that even a contradictory frontend DTO cannot turn B/C into a
    // bullet and continuation line, for either common line-ending family.
    for (label, original) in [
        ("lf", "A:: XX\nB:: XX\nC:: XX\n"),
        ("crlf", "A:: XX\r\nB:: XX\r\nC:: XX\r\n"),
        ("unicode", "A:: XX\nklíč:: hodnota\nC:: XX\n"),
    ] {
        let dir = scratch(&format!("page-property-firewall-{label}"));
        let path = dir.join("pages").join("Property.md");
        fs::write(&path, original).unwrap();
        let store = tine_store::Store::open(&dir, Default::default()).unwrap().0;
        let store = std::sync::Arc::new(store);
        let host_writer = crate::test_host_writer::HostWriter::start(&store);
        let id = tine_names::PageId::from("pages/Property.md");
        let read = store.page(&id).unwrap();
        let mut dto = read.doc;
        let normalized = original.replace("\r\n", "\n");
        let normalized = normalized.trim_end_matches('\n');
        assert_eq!(dto.pre_block.as_deref(), Some(normalized));
        assert!(dto.blocks.is_empty());

        let (kept, moved) = normalized.split_once('\n').unwrap();
        dto.pre_block = Some(kept.into());
        dto.blocks = vec![BlockDto {
            id: "corrupt-shape".into(),
            raw: moved.into(),
            ..Default::default()
        }];

        let err = match host_writer.save(
            tine_store::EditKind::ReplacePage,
            &id,
            tine_store::SaveBase::Existing(read.rev),
            &dto,
        ) {
            Err(crate::test_host_writer::SaveRefused::Planned(tine_store::Why::Failed(error))) => {
                error
            }
            outcome => panic!("header rewrite was accepted: {outcome:?}"),
        };
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        assert!(err.to_string().contains("page-header property"));
        assert_eq!(fs::read_to_string(&path).unwrap(), original);

        store.close();
        let _ = fs::remove_dir_all(&dir);
    }
}

#[test]
fn save_refuses_changed_page_header_properties_reclassified_as_outline() {
    let _integration = crate::integration_lock();
    // H7: the preservation firewall is structural, not an exact-text check.
    // A stale/buggy DTO must not evade it by changing the moved property's
    // value or key while reclassifying it as outline content. Exercise both
    // ordinary save and keep-mine through the production feature boundary.
    for (shape, original, kept, moved, childful) in [
        (
            "partial-value",
            "A:: old\nB:: old\n",
            Some("A:: old"),
            "B:: changed",
            false,
        ),
        (
            "partial-key",
            "A:: old\nB:: old\n",
            Some("A:: old"),
            "Renamed:: old",
            false,
        ),
        (
            "whole-key-value",
            "A:: old\nB:: old\n",
            None,
            "Renamed:: changed\nC:: newer",
            true,
        ),
        (
            "crlf",
            "A:: old\r\nB:: old\r\n",
            Some("A:: old"),
            "B:: changed",
            false,
        ),
        (
            "unicode-plugin",
            "A:: old\n插件/键:: old\n",
            Some("A:: old"),
            "插件/新:: changed",
            false,
        ),
    ] {
        for forced in [false, true] {
            let dir = scratch(&format!("page-property-firewall-changed-{shape}-{forced}"));
            let path = dir.join("pages").join("Property.md");
            fs::write(&path, original).unwrap();
            let store = tine_store::Store::open(&dir, Default::default()).unwrap().0;
            let id = tine_names::PageId::from("pages/Property.md");
            let cached_before = store.page(&id).unwrap();
            let mut dto = cached_before.doc.clone();
            let generation_before = store.whole_graph().unwrap().rev();
            dto.pre_block = kept.map(str::to_string);
            dto.blocks = vec![BlockDto {
                id: "reclassified-header".into(),
                raw: moved.into(),
                children: childful
                    .then(|| BlockDto {
                        id: "body".into(),
                        raw: "Body".into(),
                        ..Default::default()
                    })
                    .into_iter()
                    .collect(),
                ..Default::default()
            }];

            // A forced save takes its base from the bytes now on disk.
            let base = if forced {
                store.read(&id.file(), None).unwrap().1
            } else {
                cached_before.rev.clone()
            };
            let store = std::sync::Arc::new(store);
            let host_writer = crate::test_host_writer::HostWriter::start(&store);
            let outcome = host_writer.save(
                tine_store::EditKind::ReplacePage,
                &id,
                tine_store::SaveBase::Existing(base),
                &dto,
            );
            let err = match outcome {
                Err(crate::test_host_writer::SaveRefused::Planned(tine_store::Why::Failed(
                    error,
                ))) => error,
                other => panic!("header rewrite was accepted: {other:?}"),
            };
            assert_eq!(err.kind(), io::ErrorKind::InvalidData);
            assert_eq!(fs::read_to_string(&path).unwrap(), original);
            assert_eq!(store.whole_graph().unwrap().rev(), generation_before);
            let cached_after = store.page(&id).unwrap();
            assert_eq!(cached_after.doc.pre_block, cached_before.doc.pre_block);
            assert_eq!(
                cached_after.doc.blocks.len(),
                cached_before.doc.blocks.len()
            );
            assert_eq!(cached_after.rev, cached_before.rev);
            store.close();
            let _ = fs::remove_dir_all(&dir);
        }
    }
}

#[test]
fn existing_outline_property_root_remains_editable_beside_page_header() {
    let _integration = crate::integration_lock();
    // An outline block that already had page-property-shaped syntax is not a
    // reclassified header. Its structural provenance permits a duplicate
    // header line to be deleted without blaming the already-existing root,
    // and the root remains ordinarily editable afterwards.
    let dir = scratch("page-property-existing-outline-provenance");
    let path = dir.join("pages").join("Property.md");
    fs::write(&path, "A:: header\nB:: shared\n\n- B:: shared\n").unwrap();
    let store = tine_store::Store::open(&dir, Default::default()).unwrap().0;
    let store = std::sync::Arc::new(store);
    let id = tine_names::PageId::from("pages/Property.md");
    let mut dto = store.page(&id).unwrap().doc;
    dto.pre_block = Some("A:: edited header".into());
    saved_rev(save_on_store(&store, &dto, dto.rev.as_deref()));
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "A:: edited header\n\n- B:: shared\n"
    );
    let mut warm = store.page(&id).unwrap().doc;
    assert_eq!(warm.pre_block.as_deref(), Some("A:: edited header"));
    assert_eq!(warm.blocks[0].raw, "B:: shared");
    warm.blocks[0].raw = "Renamed:: edited outline".into();
    saved_rev(save_on_store(&store, &warm, warm.rev.as_deref()));
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "A:: edited header\n\n- Renamed:: edited outline\n"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn page_header_property_save_reopens_as_metadata_with_original_line_endings() {
    let _integration = crate::integration_lock();
    // Complements the real gear-panel E2E: drive the native save and a fresh
    // Graph/parser instance so success cannot come from the just-written
    // frontend store or Graph cache.
    for (label, original, expected) in [
        (
            "lf",
            "A:: XX\nB:: XX\nC:: XX\n",
            "icon:: ★\nA:: XX\nB:: XX\nC:: XX\n",
        ),
        (
            "crlf",
            "A:: XX\r\nB:: XX\r\nC:: XX\r\n",
            "icon:: ★\r\nA:: XX\r\nB:: XX\r\nC:: XX\r\n",
        ),
    ] {
        let dir = scratch(&format!("page-property-positive-{label}"));
        let path = dir.join("pages").join("Property.md");
        fs::write(&path, original).unwrap();
        let store = tine_store::Store::open(&dir, Default::default()).unwrap().0;
        let store = std::sync::Arc::new(store);
        let id = tine_names::PageId::from("pages/Property.md");
        let mut dto = store.page(&id).unwrap().doc;
        dto.pre_block = Some("icon:: ★\nA:: XX\nB:: XX\nC:: XX".into());
        saved_rev(save_on_store(&store, &dto, dto.rev.as_deref()));
        assert_eq!(fs::read_to_string(&path).unwrap(), expected);
        store.close();

        let reopened_store = tine_store::Store::open(&dir, Default::default()).unwrap().0;
        let reopened = reopened_store.page(&id).unwrap().doc;
        assert_eq!(
            reopened.pre_block.as_deref(),
            Some("icon:: ★\nA:: XX\nB:: XX\nC:: XX")
        );
        assert!(reopened.blocks.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }
}

#[test]
fn new_property_only_first_root_becomes_canonical_page_header() {
    let _integration = crate::integration_lock();
    let dir = scratch("page-property-authoring");
    let store = tine_store::Store::open(&dir, Default::default()).unwrap().0;
    let store = std::sync::Arc::new(store);
    let _ = store.whole_graph().unwrap();
    let page = PageDto {
        name: "Property Authoring".into(),
        kind: PageKind::Page,
        title: "Property Authoring".into(),
        pre_block: None,
        blocks: vec![
            BlockDto {
                id: "transient-header".into(),
                raw: "alias:: book\nklíč:: hodnota".into(),
                ..Default::default()
            },
            BlockDto {
                id: "body".into(),
                raw: "Reading list".into(),
                ..Default::default()
            },
        ],
        rev: None,
        format: Format::Md,
        read_only: false,

        guide: false,
    };
    saved_rev(save_on_store(&store, &page, None));
    let path = dir.join("pages").join("Property Authoring.md");
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "alias:: book\nklíč:: hodnota\n\n- Reading list\n"
    );

    let id = tine_names::PageId::from("pages/Property Authoring.md");
    let warm = store.page(&id).unwrap().doc;
    assert_eq!(
        warm.pre_block.as_deref(),
        Some("alias:: book\nklíč:: hodnota")
    );
    assert_eq!(warm.blocks.len(), 1);
    assert_eq!(warm.blocks[0].raw, "Reading list");
    store.close();
    let reopened_store = tine_store::Store::open(&dir, Default::default()).unwrap().0;
    let cold = reopened_store.page(&id).unwrap().doc;
    assert_eq!(cold.pre_block, warm.pre_block);
    assert_eq!(
        cold.blocks[0].id, warm.blocks[0].id,
        "normalization changed the body root identity"
    );
    assert_eq!(cold.blocks.len(), warm.blocks.len());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_saved_page_keeps_its_ids_in_a_later_read() {
    let _integration = crate::integration_lock();
    let dir = scratch("dto-save-runtime-ids");
    let store = tine_store::Store::open(&dir, Default::default()).unwrap().0;
    let store = std::sync::Arc::new(store);
    let _ = store.whole_graph().unwrap();
    let id = tine_names::PageId::from("pages/Runtime.md");
    let mut dto = PageDto {
        name: "Runtime".into(),
        kind: PageKind::Page,
        title: "Runtime".into(),
        pre_block: None,
        blocks: vec![BlockDto {
            id: "live-parent".into(),
            raw: "Parent".into(),
            children: vec![BlockDto {
                id: "live-child".into(),
                raw: "Child".into(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        rev: None,
        format: Format::Md,
        read_only: false,
        guide: false,
    };
    saved_rev(save_on_store(&store, &dto, None));
    let first = store.page(&id).unwrap().doc;
    assert_eq!(first.blocks[0].raw, "Parent");
    assert_eq!(first.blocks[0].children[0].raw, "Child");

    dto.blocks[0].raw = "Parent edited".into();
    saved_rev(save_on_store(&store, &dto, first.rev.as_deref()));
    let second = store.page(&id).unwrap().doc;
    assert_eq!(second.blocks[0].raw, "Parent edited");
    assert_eq!(second.blocks[0].children[0].raw, "Child");
    // Publication reads the bytes it wrote: a caller's runtime ids stay in the
    // caller's own buffer, and the block nobody edited keeps its key.
    assert_ne!(second.blocks[0].id, "live-parent");
    assert_ne!(second.blocks[0].children[0].id, "live-child");
    assert_eq!(
        second.blocks[0].children[0].id,
        first.blocks[0].children[0].id
    );
    store.refresh(tine_store::Depth::Rebuild).unwrap();
    let again = store.page(&id).unwrap().doc;
    assert_eq!(again.blocks[0].id, second.blocks[0].id);
    assert_eq!(
        again.blocks[0].children[0].id,
        second.blocks[0].children[0].id
    );
    store.close();

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn gh198_canonical_preamble_dto_resaves_cleanly_over_existing_preamble() {
    let _integration = crate::integration_lock();
    // GH #198 persistence-boundary complement. The store fix (pageToDto folds
    // a flagless properties-only first bullet into pre_block) makes the frontend
    // emit pre_block=properties + no bullet. Prove that this corrected DTO
    // shape resaves without tripping the GH #163 preservation firewall even
    // when disk already carries the identical unbulleted preamble — the exact
    // second-save that previously jammed the queue with "will retry".
    let dir = scratch("gh198-canonical-resave");
    let path = dir.join("pages").join("The Nazi Mind.md");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "title:: The Nazi Mind\ntags:: books\n").unwrap();
    let store = tine_store::Store::open(&dir, Default::default()).unwrap().0;
    let store = std::sync::Arc::new(store);
    let loaded = store
        .page(&tine_names::PageId::from("pages/The Nazi Mind.md"))
        .unwrap()
        .doc;
    assert_eq!(
        loaded.pre_block.as_deref(),
        Some("title:: The Nazi Mind\ntags:: books")
    );
    assert!(loaded.blocks.is_empty());

    let dto = PageDto {
        name: "The Nazi Mind".into(),
        kind: PageKind::Page,
        title: "The Nazi Mind".into(),
        pre_block: Some("title:: The Nazi Mind\ntags:: books".into()),
        blocks: vec![],
        rev: None,
        format: Format::Md,
        read_only: false,

        guide: false,
    };
    saved_rev(save_on_store(&store, &dto, loaded.rev.as_deref()));
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "title:: The Nazi Mind\ntags:: books\n"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn page_header_authoring_is_bounded_and_preserves_existing_preambles() {
    let _integration = crate::integration_lock();
    // An indented property line is a page property to OG (mldoc 1.5.9).
    for valid in ["alias:: book\ne\u{301}/plugin.key:: value", " alias:: x"] {
        assert!(
            tine_text::block_regions::page_header_only(valid).is_some(),
            "refused {valid:?}"
        );
    }
    for invalid in [
        // OG reads only the first property node: promoting this would turn
        // the line after the blank one into prose, so it stays a block.
        "alias:: book\n\ne\u{301}/plugin.key:: value",
        "#alias:: x",
        "alias key:: x",
        "alias:: x\nprose",
        "```\nalias:: x\n```",
        "alias:: x\n",
        // I-12 (Martin 2026-10-01): no-space `key::value` is prose to the parser.
        "alias:: book\n\ne\u{301}/plugin.key::value",
        "klic::value",
    ] {
        assert!(
            tine_text::block_regions::page_header_only(invalid).is_none(),
            "accepted {invalid:?}"
        );
    }

    // A headerless CRLF page can add a canonical header; both the warm cache
    // and a fresh parser expose exactly the normalized document shape.
    let dir = scratch("page-property-existing-headerless");
    let path = dir.join("pages").join("Existing.md");
    fs::write(&path, "- Body\r\n").unwrap();
    let store = tine_store::Store::open(&dir, Default::default()).unwrap().0;
    let store = std::sync::Arc::new(store);
    let id = tine_names::PageId::from("pages/Existing.md");
    let mut dto = store.page(&id).unwrap().doc;
    dto.blocks.insert(
        0,
        BlockDto {
            id: "transient-header".into(),
            raw: "custom/key:: exact value".into(),
            ..Default::default()
        },
    );
    saved_rev(save_on_store(&store, &dto, dto.rev.as_deref()));
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "custom/key:: exact value\r\n\r\n- Body\r\n"
    );
    let warm = store.page(&id).unwrap().doc;
    assert_eq!(warm.pre_block.as_deref(), Some("custom/key:: exact value"));
    assert_eq!(warm.blocks.len(), 1);
    store.close();
    let cold_store = tine_store::Store::open(&dir, Default::default()).unwrap().0;
    let cold = cold_store.page(&id).unwrap().doc;
    assert_eq!(cold.pre_block, warm.pre_block);
    assert_eq!(cold.blocks.len(), warm.blocks.len());
    let _ = fs::remove_dir_all(&dir);

    // A non-property preamble may only move through GH #85's explicit prose
    // promotion. A property candidate cannot make that preamble disappear,
    // and the warm cache stays on the disk version. Store-backed keep-mine
    // is covered in pages_snapshot_tests.
    let dir = scratch("page-property-preamble-loss");
    let path = dir.join("pages").join("Imported.md");
    let original = "Intro before outline\n\n- Body\n";
    fs::write(&path, original).unwrap();
    let store = tine_store::Store::open(&dir, Default::default()).unwrap().0;
    let store = std::sync::Arc::new(store);
    let id = tine_names::PageId::from("pages/Imported.md");
    let mut dto = store.page(&id).unwrap().doc;
    dto.pre_block = None;
    dto.blocks.insert(
        0,
        BlockDto {
            id: "candidate".into(),
            raw: "alias:: book".into(),
            ..Default::default()
        },
    );
    let outcome = save_on_store(&store, &dto, dto.rev.as_deref());
    assert!(
        matches!(outcome, Err(crate::test_host_writer::SaveRefused::Planned(tine_store::Why::Failed(ref err))) if err.kind() == io::ErrorKind::InvalidData && err.to_string().contains("existing page preamble"))
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    let cached = store.page(&id).unwrap().doc;
    assert_eq!(cached.pre_block.as_deref(), Some("Intro before outline"));
    assert_eq!(cached.blocks.len(), 1);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn page_header_authoring_never_promotes_unsafe_or_nonfirst_roots() {
    let _integration = crate::integration_lock();
    let cases: Vec<(&str, Format, Vec<BlockDto>)> = vec![
        (
            "later",
            Format::Md,
            vec![
                BlockDto {
                    id: "body".into(),
                    raw: "Body".into(),
                    ..Default::default()
                },
                BlockDto {
                    id: "prop".into(),
                    raw: "alias:: book".into(),
                    ..Default::default()
                },
            ],
        ),
        (
            "mixed",
            Format::Md,
            vec![BlockDto {
                id: "mixed".into(),
                raw: "alias:: book\nprose".into(),
                ..Default::default()
            }],
        ),
        (
            "fenced",
            Format::Md,
            vec![BlockDto {
                id: "fenced".into(),
                raw: "```\nalias:: book\n```".into(),
                ..Default::default()
            }],
        ),
        (
            "empty",
            Format::Md,
            vec![BlockDto {
                id: "empty".into(),
                raw: "".into(),
                ..Default::default()
            }],
        ),
        // OG transform-content decides pre-block status from the FIRST
        // content line before trimming. A cleared block keeps that empty
        // title line, so its retained card/configured metadata stays a bullet.
        (
            "cleared-hidden-metadata",
            Format::Md,
            vec![BlockDto {
                id: "cleared".into(),
                raw: tine_text::editor_text::set_text_with_policy(
                    "Question\ncard-repeats:: 2\nsecret:: opaque",
                    false,
                    "",
                    &tine_text::editor_text::HidePolicy::Configured {
                        keys: vec!["secret".into()],
                        sheet_cell: false,
                    },
                )
                .unwrap(),
                ..Default::default()
            }],
        ),
        (
            "childful",
            Format::Md,
            vec![BlockDto {
                id: "parent".into(),
                raw: "alias:: book".into(),
                children: vec![BlockDto {
                    id: "child".into(),
                    raw: "Child".into(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
        ),
        (
            "id-bearing",
            Format::Md,
            vec![BlockDto {
                id: "durable".into(),
                raw: "id:: 11111111-1111-4111-8111-111111111111".into(),
                ..Default::default()
            }],
        ),
        (
            "org",
            Format::Org,
            vec![BlockDto {
                id: "org".into(),
                raw: "alias:: book".into(),
                ..Default::default()
            }],
        ),
    ];
    for (label, format, blocks) in cases {
        let dir = scratch(&format!("page-property-negative-{label}"));
        if format == Format::Org {
            fs::create_dir_all(dir.join("logseq")).unwrap();
            fs::write(
                dir.join("logseq").join("config.edn"),
                "{:preferred-format \"Org\"}\n",
            )
            .unwrap();
        }
        let store = tine_store::Store::open(&dir, Default::default()).unwrap().0;
        let store = std::sync::Arc::new(store);
        let page = PageDto {
            name: format!("Negative {label}"),
            kind: PageKind::Page,
            title: format!("Negative {label}"),
            pre_block: None,
            blocks: blocks.clone(),
            rev: None,
            format,
            read_only: false,

            guide: false,
        };
        saved_rev(save_on_store(&store, &page, None));
        let id = store
            .whole_graph()
            .unwrap()
            .resolve(&tine_names::persisted(
                &page.name,
                tine_names::PageKind::Page,
            ))
            .claimant()
            .expect("saved page missing")
            .clone();
        let reopened = store.page(&id).unwrap().doc;
        assert!(reopened.pre_block.is_none(), "promoted unsafe case {label}");
        if label == "cleared-hidden-metadata" {
            assert_eq!(
                reopened.blocks[0].raw, blocks[0].raw,
                "the empty title must survive reload and prevent promotion on the next save"
            );
        }
        assert_eq!(
            reopened.blocks.len(),
            blocks.len(),
            "changed root count for {label}"
        );
        if label == "id-bearing" {
            assert!(
                store
                    .whole_graph()
                    .unwrap()
                    .blocks(&["11111111-1111-4111-8111-111111111111".into()], true)
                    .unwrap()[0]
                    .is_some(),
                "ID-bearing root lost addressability"
            );
        }
        let _ = fs::remove_dir_all(&dir);
    }
}

fn mkhl(id: &str, page: i64, text: Option<&str>) -> tine_ops::pdf::Highlight {
    let r = tine_ops::pdf::Rect {
        top: 1.0,
        left: 2.0,
        width: 3.0,
        height: 4.0,
        source_width: None,
        source_height: None,
    };
    tine_ops::pdf::Highlight {
        id: id.into(),
        page,
        position: tine_ops::pdf::Position {
            page,
            bounding: r.clone(),
            rects: vec![r],
        },
        color: "yellow".into(),
        text: text.map(String::from),
        image: None,
    }
}

#[test]
fn write_highlights_refuses_unreadable_artifacts_without_partial_commit() {
    let _integration = crate::integration_lock();
    let dir = scratch("highlights-invalid-utf8");
    let store = std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);
    let host = crate::test_fixture_io::test_host(&store);
    let key = tine_ops::pdf::asset_key("paper.pdf");
    let edn_path = dir.join("assets").join(format!("{key}.edn"));
    fs::create_dir_all(dir.join("assets")).unwrap();
    let unknown = b"\xff\xfeunknown sidecar bytes";
    fs::write(&edn_path, unknown).unwrap();
    let h = mkhl("11111111-1111-1111-1111-111111111111", 1, Some("text"));

    let err = tine_ops::pdf_graph::write_highlights(&store, &host, "paper.pdf", "Paper", &[h], &[])
        .unwrap_err();

    assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    assert_eq!(fs::read(&edn_path).unwrap(), unknown);
    assert!(!dir.join("pages").join(format!("hls__{key}.md")).exists());
    drop(host);
    store.close();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn first_annotation_creates_og_artifacts_in_preferred_org_format() {
    let _integration = crate::integration_lock();
    let dir = scratch("pdf-open-org");
    fs::create_dir_all(dir.join("logseq")).unwrap();
    fs::write(
        dir.join("logseq").join("config.edn"),
        "{:preferred-format \"Org\"}\n",
    )
    .unwrap();
    let store = std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);
    let host = crate::test_fixture_io::test_host(&store);
    let state = tine_ops::pdf_graph::open_pdf(&store, "paper.pdf", "Paper").unwrap();
    assert!(state.highlights.is_empty());
    assert_eq!(state.page, None);
    assert_eq!(state.scale, None);
    // AP5 (2026-10-04): opening reads only; the first annotation creates
    // the sidecar and the hls page in the preferred format.
    assert!(!dir.join("assets").join("paper.edn").exists());
    assert!(!dir.join("pages").join("hls__paper.org").exists());
    let h = mkhl("11111111-1111-1111-1111-111111111111", 1, Some("text"));
    tine_ops::pdf_graph::write_highlights(&store, &host, "paper.pdf", "Paper", &[h], &[]).unwrap();

    let sidecar = fs::read_to_string(dir.join("assets").join("paper.edn")).unwrap();
    assert_eq!(tine_ops::pdf::parse_pdf_state(&sidecar).highlights.len(), 1);
    let org_path = dir.join("pages").join("hls__paper.org");
    assert!(org_path.exists());
    assert!(!dir.join("pages").join("hls__paper.md").exists());
    let org = fs::read_to_string(org_path).unwrap();
    assert!(
        org.contains("#+FILE: [[../assets/paper.pdf][Paper]]"),
        "{org}"
    );
    assert!(org.contains("#+FILE-PATH: ../assets/paper.pdf"), "{org}");
    drop(host);
    store.close();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn highlight_write_preserves_view_state_and_foreign_edn() {
    let _integration = crate::integration_lock();
    let dir = scratch("pdf-view-state");
    let store = std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);
    let host = crate::test_fixture_io::test_host(&store);
    let key = tine_ops::pdf::asset_key("paper.pdf");
    let sidecar_path = dir.join("assets").join(format!("{key}.edn"));
    fs::create_dir_all(dir.join("assets")).unwrap();
    let h = mkhl("11111111-1111-1111-1111-111111111111", 3, Some("text"));
    let original = tine_ops::pdf::write_highlights(
        &[h.clone()],
        "{:extra {:page 8 :scale 1.9 :plugin \"keep\"}}",
    );
    fs::write(&sidecar_path, original).unwrap();
    let h2 = mkhl("22222222-2222-2222-2222-222222222222", 4, Some("more"));

    tine_ops::pdf_graph::write_highlights(
        &store,
        &host,
        "paper.pdf",
        "Paper",
        &[h.clone(), h2.clone()],
        &[h.clone()],
    )
    .unwrap();

    let written = fs::read_to_string(&sidecar_path).unwrap();
    let state = tine_ops::pdf::parse_pdf_state(&written);
    assert_eq!(state.highlights, vec![h, h2]);
    assert_eq!(state.page, Some(8));
    assert_eq!(state.scale, Some(1.9));
    let root = tine_base::edn::parse_strict(&written).unwrap();
    assert_eq!(
        root.get("extra")
            .unwrap()
            .get("plugin")
            .and_then(tine_base::edn::Edn::as_str),
        Some("keep")
    );
    drop(host);
    store.close();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn highlight_write_keeps_existing_hls_format_and_uses_org_drawers() {
    let _integration = crate::integration_lock();
    let dir = scratch("pdf-highlight-org");
    fs::create_dir_all(dir.join("logseq")).unwrap();
    fs::write(
        dir.join("logseq").join("config.edn"),
        "{:preferred-format \"Org\"}\n",
    )
    .unwrap();
    let store = std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);
    let host = crate::test_fixture_io::test_host(&store);
    let h = mkhl("11111111-1111-1111-1111-111111111111", 3, Some("text"));
    tine_ops::pdf_graph::write_highlights(&store, &host, "paper.pdf", "Paper", &[h], &[]).unwrap();
    let org_path = dir.join("pages").join("hls__paper.org");
    let org = fs::read_to_string(&org_path).unwrap();
    assert!(org.contains("* text"), "{org}");
    assert!(org.contains(":PROPERTIES:"), "{org}");
    assert!(org.contains(":hl-page: 3"), "{org}");
    assert!(tine_text::org::org_round_trips(&org));

    // Preferred format changes later must not fork the existing annotation
    // page into a second extension.
    fs::write(
        dir.join("logseq").join("config.edn"),
        "{:preferred-format \"Markdown\"}\n",
    )
    .unwrap();
    drop(host);
    store.close();
    let reopened =
        std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);
    let host = crate::test_fixture_io::test_host(&reopened);
    let h2 = mkhl("22222222-2222-2222-2222-222222222222", 4, Some("more"));
    tine_ops::pdf_graph::write_highlights(&reopened, &host, "paper.pdf", "Paper", &[h2], &[])
        .unwrap();
    assert!(org_path.exists());
    assert!(!dir.join("pages").join("hls__paper.md").exists());
    drop(host);
    reopened.close();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn write_highlights_checks_notes_page_before_sidecar_commit() {
    let _integration = crate::integration_lock();
    let dir = scratch("highlights-invalid-page");
    let store = std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);
    let host = crate::test_fixture_io::test_host(&store);
    let key = tine_ops::pdf::asset_key("paper.pdf");
    let page_path = dir.join("pages").join(format!("hls__{key}.md"));
    let unknown = b"\xff\xfeunknown notes bytes";
    fs::write(&page_path, unknown).unwrap();
    let h = mkhl("11111111-1111-1111-1111-111111111111", 1, Some("text"));

    let err = tine_ops::pdf_graph::write_highlights(&store, &host, "paper.pdf", "Paper", &[h], &[])
        .unwrap_err();

    assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    assert_eq!(fs::read(&page_path).unwrap(), unknown);
    assert!(!dir.join("assets").join(format!("{key}.edn")).exists());
    drop(host);
    store.close();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn write_highlights_checks_read_only_org_page_before_sidecar_commit() {
    let _integration = crate::integration_lock();
    let dir = scratch("highlights-readonly-org-page");
    fs::create_dir_all(dir.join("logseq")).unwrap();
    fs::write(
        dir.join("logseq").join("config.edn"),
        "{:preferred-format \"Org\"}\n",
    )
    .unwrap();
    let key = tine_ops::pdf::asset_key("paper.pdf");
    let page_path = dir.join("pages").join(format!("hls__{key}.org"));
    fs::write(&page_path, "* a\n*** c\n").unwrap();
    let sidecar_path = dir.join("assets").join(format!("{key}.edn"));
    fs::create_dir_all(dir.join("assets")).unwrap();
    let original = "{:highlights [] :extra {:plugin \"keep\"}}\n";
    fs::write(&sidecar_path, original).unwrap();
    let h = mkhl("11111111-1111-1111-1111-111111111111", 1, Some("text"));

    let store = std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);
    let host = crate::test_fixture_io::test_host(&store);
    let err = tine_ops::pdf_graph::write_highlights(&store, &host, "paper.pdf", "Paper", &[h], &[])
        .unwrap_err();

    assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
    assert_eq!(fs::read_to_string(&sidecar_path).unwrap(), original);
    assert_eq!(fs::read_to_string(&page_path).unwrap(), "* a\n*** c\n");
    drop(host);
    store.close();
    let _ = fs::remove_dir_all(&dir);
}

/// The sidecar is saved before the annotation page's host operation
/// (host-only-writer DESIGN §3.4 pre), so a page that cannot be written
/// leaves the highlights saved and the page update pending: the error
/// says so, and the update lands once the page can be written. (The
/// deleted no-host transaction rolled the sidecar back instead.)
#[cfg(unix)]
#[test]
fn write_highlights_keeps_the_saved_sidecar_when_the_notes_page_write_fails() {
    let _integration = crate::integration_lock();
    use std::os::unix::fs::PermissionsExt;

    let dir = scratch("highlights-page-commit-rollback");
    let key = tine_ops::pdf::asset_key("paper.pdf");
    let page_path = dir.join("pages").join(format!("hls__{key}.md"));
    let page_before = "- Existing annotation note\n";
    fs::write(&page_path, page_before).unwrap();
    let sidecar_path = dir.join("assets").join(format!("{key}.edn"));
    fs::create_dir_all(dir.join("assets")).unwrap();
    let sidecar_before = "{:highlights [] :extra {:plugin \"keep\"}}\n";
    fs::write(&sidecar_path, sidecar_before).unwrap();
    let h = mkhl("11111111-1111-1111-1111-111111111111", 1, Some("text"));
    let store = std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);
    let host = crate::test_fixture_io::test_host(&store);

    let pages = dir.join("pages");
    let original_permissions = fs::metadata(&pages).unwrap().permissions();
    let mut read_only = original_permissions.clone();
    read_only.set_mode(0o555);
    fs::set_permissions(&pages, read_only).unwrap();
    let result =
        tine_ops::pdf_graph::write_highlights(&store, &host, "paper.pdf", "Paper", &[h], &[]);
    assert_eq!(fs::read_to_string(&page_path).unwrap(), page_before);
    fs::set_permissions(&pages, original_permissions).unwrap();

    let error = result.expect_err("the notes page cannot be written in a read-only directory");
    assert_eq!(error.kind(), io::ErrorKind::WouldBlock, "{error}");
    assert!(
        error
            .to_string()
            .starts_with("The highlights were saved, but "),
        "{error}"
    );
    let sidecar = fs::read_to_string(&sidecar_path).unwrap();
    assert!(
        sidecar.contains("11111111-1111-1111-1111-111111111111")
            && sidecar.contains(":plugin \"keep\""),
        "{sidecar}"
    );
    page_update_lands(&page_path);
    drop(host);
    store.close();
    let _ = fs::remove_dir_all(&dir);
}

/// The pending annotation page update of a highlight save completes
/// once the page can be written.
#[cfg(unix)]
fn page_update_lands(page_path: &Path) {
    let deadline = tine_base::clock::Instant::now() + std::time::Duration::from_secs(30);
    while !fs::read_to_string(page_path)
        .unwrap()
        .contains("id:: 11111111-1111-1111-1111-111111111111")
    {
        assert!(
            tine_base::clock::Instant::now() < deadline,
            "the pending annotation page update never landed"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// As above, with no sidecar before the save: the new sidecar is saved
/// and stays (the deleted no-host transaction quarantined it).
#[cfg(unix)]
#[test]
fn write_highlights_keeps_a_new_sidecar_when_the_notes_page_write_fails() {
    let _integration = crate::integration_lock();
    use std::os::unix::fs::PermissionsExt;

    let dir = scratch("highlights-new-sidecar-page-failure");
    let key = tine_ops::pdf::asset_key("paper.pdf");
    let page_path = dir.join("pages").join(format!("hls__{key}.md"));
    let page_before = "- Existing annotation note\n";
    fs::write(&page_path, page_before).unwrap();
    fs::create_dir_all(dir.join("assets")).unwrap();
    let sidecar_path = dir.join("assets").join(format!("{key}.edn"));
    let h = mkhl("11111111-1111-1111-1111-111111111111", 1, Some("text"));
    let store = std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);
    let host = crate::test_fixture_io::test_host(&store);

    let pages = dir.join("pages");
    let original_permissions = fs::metadata(&pages).unwrap().permissions();
    let mut read_only = original_permissions.clone();
    read_only.set_mode(0o555);
    fs::set_permissions(&pages, read_only).unwrap();
    let result =
        tine_ops::pdf_graph::write_highlights(&store, &host, "paper.pdf", "Paper", &[h], &[]);
    assert_eq!(fs::read_to_string(&page_path).unwrap(), page_before);
    fs::set_permissions(&pages, original_permissions).unwrap();

    let error = result.expect_err("the notes page cannot be written in a read-only directory");
    assert_eq!(error.kind(), io::ErrorKind::WouldBlock, "{error}");
    assert!(
        fs::read_to_string(&sidecar_path)
            .unwrap()
            .contains("11111111-1111-1111-1111-111111111111"),
        "the new sidecar is saved"
    );
    page_update_lands(&page_path);
    drop(host);
    store.close();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn write_highlights_preserves_malformed_utf8_sidecar() {
    let _integration = crate::integration_lock();
    let dir = scratch("highlights-malformed-edn");
    let store = std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);
    let host = crate::test_fixture_io::test_host(&store);
    let key = tine_ops::pdf::asset_key("paper.pdf");
    let edn_path = dir.join("assets").join(format!("{key}.edn"));
    fs::create_dir_all(dir.join("assets")).unwrap();
    let malformed = "{:highlights [BROKEN :sentinel \"keep me\"";
    fs::write(&edn_path, malformed).unwrap();
    let h = mkhl("11111111-1111-1111-1111-111111111111", 1, Some("text"));

    let err = tine_ops::pdf_graph::write_highlights(&store, &host, "paper.pdf", "Paper", &[h], &[])
        .unwrap_err();

    assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    assert_eq!(fs::read_to_string(&edn_path).unwrap(), malformed);
    assert!(!dir.join("pages").join(format!("hls__{key}.md")).exists());
    drop(host);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn write_highlights_rejects_valid_map_with_trailing_sync_data() {
    let _integration = crate::integration_lock();
    let dir = scratch("highlights-trailing-edn");
    let store = std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);
    let host = crate::test_fixture_io::test_host(&store);
    let key = tine_ops::pdf::asset_key("paper.pdf");
    let edn_path = dir.join("assets").join(format!("{key}.edn"));
    fs::create_dir_all(dir.join("assets")).unwrap();
    let malformed = "{:highlights [] :extra {}} TRAILING-SYNC-DATA";
    fs::write(&edn_path, malformed).unwrap();
    let h = mkhl("11111111-1111-1111-1111-111111111111", 1, Some("text"));

    let err = tine_ops::pdf_graph::write_highlights(&store, &host, "paper.pdf", "Paper", &[h], &[])
        .unwrap_err();

    assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    assert_eq!(fs::read_to_string(&edn_path).unwrap(), malformed);
    drop(host);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn write_highlights_migrates_legacy_key_forward() {
    let _integration = crate::integration_lock();
    // Old Tine wrote highlight files under a lowercase+underscore key
    // (`my_paper`); the OG-compatible key for "My Paper.pdf" is "My Paper". A
    // read must find the legacy file, and the next write must migrate the
    // artifacts to the new key (removing the stale legacy ones).
    let dir = scratch("hlmig");
    let pdf = "My Paper.pdf";
    let legacy_key = tine_ops::pdf::legacy_asset_key(pdf); // "my_paper"
    let new_key = tine_ops::pdf::asset_key(pdf); // "My Paper"
    assert_ne!(legacy_key, new_key);
    let assets = dir.join("assets");
    fs::create_dir_all(&assets).unwrap();
    let h1 = mkhl(
        "11111111-1111-1111-1111-111111111111",
        3,
        Some("legacy text"),
    );
    fs::write(
        assets.join(format!("{legacy_key}.edn")),
        tine_ops::pdf::write_highlights(&[h1.clone()], ""),
    )
    .unwrap();
    let legacy_page =
        tine_ops::pdf::hls_page_document_for_format(pdf, "My Paper", &[h1.clone()], Format::Md);
    fs::write(
        dir.join("pages").join(format!("hls__{legacy_key}.md")),
        doc::serialize(&legacy_page),
    )
    .unwrap();

    let store = std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);
    let host = crate::test_fixture_io::test_host(&store);
    // Read-fallback: the legacy file is found under the new-key lookup.
    let read = tine_ops::pdf_graph::read_highlights(&store, pdf);
    assert_eq!(read.len(), 1);
    assert_eq!(read[0].id, h1.id);

    // Write H1 + a newly-added H2 (editor baseline = [H1]).
    let h2 = mkhl("22222222-2222-2222-2222-222222222222", 4, Some("new text"));
    tine_ops::pdf_graph::write_highlights(
        &store,
        &host,
        pdf,
        "My Paper",
        &[h1.clone(), h2.clone()],
        &[h1.clone()],
    )
    .unwrap();

    // New-key artifacts exist with both highlights; the legacy ones are gone.
    let new_edn = assets.join(format!("{new_key}.edn"));
    assert!(new_edn.exists(), "new-key edn written");
    let migrated = tine_ops::pdf::parse_highlights(&fs::read_to_string(&new_edn).unwrap());
    assert_eq!(migrated.len(), 2, "both highlights carried forward");
    assert!(
        dir.join("pages")
            .join(format!("hls__{new_key}.md"))
            .exists(),
        "new hls page"
    );
    assert!(
        !assets.join(format!("{legacy_key}.edn")).exists(),
        "legacy edn removed"
    );
    assert!(
        !dir.join("pages")
            .join(format!("hls__{legacy_key}.md"))
            .exists(),
        "legacy hls page removed"
    );
    drop(host);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn legacy_hls_migration_preserves_page_format_when_preference_changed() {
    let _integration = crate::integration_lock();
    let dir = scratch("hlmig-format");
    fs::create_dir_all(dir.join("logseq")).unwrap();
    fs::create_dir_all(dir.join("assets")).unwrap();
    fs::write(
        dir.join("logseq").join("config.edn"),
        "{:preferred-format \"Org\"}\n",
    )
    .unwrap();
    let pdf = "My Paper.pdf";
    let legacy_key = tine_ops::pdf::legacy_asset_key(pdf);
    let new_key = tine_ops::pdf::asset_key(pdf);
    let h = mkhl("11111111-1111-1111-1111-111111111111", 3, Some("legacy"));
    fs::write(
        dir.join("assets").join(format!("{legacy_key}.edn")),
        tine_ops::pdf::write_highlights(&[h.clone()], ""),
    )
    .unwrap();
    let mut legacy_page =
        tine_ops::pdf::hls_page_document_for_format(pdf, "Paper", &[h.clone()], Format::Md);
    legacy_page.roots[0]
        .children
        .push(DocBlock::new("private note"));
    fs::write(
        dir.join("pages").join(format!("hls__{legacy_key}.md")),
        doc::serialize(&legacy_page),
    )
    .unwrap();

    let store = std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);
    let host = crate::test_fixture_io::test_host(&store);
    tine_ops::pdf_graph::write_highlights(&store, &host, pdf, "Paper", &[h.clone()], &[h.clone()])
        .unwrap();

    let migrated = dir.join("pages").join(format!("hls__{new_key}.md"));
    assert!(migrated.exists(), "legacy .md format should be retained");
    assert!(!dir
        .join("pages")
        .join(format!("hls__{new_key}.org"))
        .exists());
    assert!(fs::read_to_string(migrated)
        .unwrap()
        .contains("private note"));
    drop(host);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn write_highlights_does_not_migrate_legacy_key_used_by_another_pdf() {
    let _integration = crate::integration_lock();
    let dir = scratch("hl-legacy-collision");
    let assets = dir.join("assets");
    fs::create_dir_all(&assets).unwrap();

    let lower_pdf = "my_paper.pdf";
    let spaced_pdf = "My Paper.pdf";
    fs::write(assets.join(lower_pdf), b"lower pdf").unwrap();
    fs::write(assets.join(spaced_pdf), b"spaced pdf").unwrap();

    let lower_key = tine_ops::pdf::asset_key(lower_pdf);
    let spaced_key = tine_ops::pdf::asset_key(spaced_pdf);
    let spaced_legacy_key = tine_ops::pdf::legacy_asset_key(spaced_pdf);
    assert_eq!(lower_key, spaced_legacy_key);
    assert_ne!(spaced_key, spaced_legacy_key);

    let lower_highlight = mkhl(
        "33333333-3333-3333-3333-333333333333",
        3,
        Some("lower pdf highlight"),
    );
    let lower_edn = tine_ops::pdf::write_highlights(&[lower_highlight.clone()], "");
    let lower_edn_path = assets.join(format!("{lower_key}.edn"));
    fs::write(&lower_edn_path, &lower_edn).unwrap();

    let mut lower_page = tine_ops::pdf::hls_page_document_for_format(
        lower_pdf,
        "Lower Paper",
        &[lower_highlight.clone()],
        Format::Md,
    );
    lower_page.roots[0]
        .children
        .push(DocBlock::new("lower pdf private note"));
    let lower_page_bytes = doc::serialize(&lower_page);
    let lower_page_path = dir
        .join("pages")
        .join(format!("{}.md", tine_ops::pdf::hls_page_name(&lower_key)));
    fs::write(&lower_page_path, &lower_page_bytes).unwrap();

    let store = std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);
    let host = crate::test_fixture_io::test_host(&store);
    let spaced_highlight = mkhl(
        "44444444-4444-4444-4444-444444444444",
        4,
        Some("spaced pdf highlight"),
    );
    tine_ops::pdf_graph::write_highlights(
        &store,
        &host,
        spaced_pdf,
        "My Paper",
        &[spaced_highlight],
        &[],
    )
    .unwrap();

    assert!(
        lower_edn_path.exists(),
        "live colliding pdf edn must not be deleted"
    );
    assert_eq!(
        fs::read_to_string(&lower_edn_path).unwrap(),
        lower_edn,
        "live colliding pdf edn must remain byte-for-byte intact"
    );
    assert!(
        lower_page_path.exists(),
        "live colliding pdf hls page must not be deleted"
    );
    assert_eq!(
        fs::read_to_string(&lower_page_path).unwrap(),
        lower_page_bytes,
        "live colliding pdf hls page must remain byte-for-byte intact"
    );

    let spaced_edn_path = assets.join(format!("{spaced_key}.edn"));
    let spaced_edn = fs::read_to_string(&spaced_edn_path).unwrap();
    let spaced_highlights = tine_ops::pdf::parse_highlights(&spaced_edn);
    assert_eq!(spaced_highlights.len(), 1);
    assert_eq!(
        spaced_highlights[0].id,
        "44444444-4444-4444-4444-444444444444"
    );

    let spaced_page_path = dir
        .join("pages")
        .join(format!("{}.md", tine_ops::pdf::hls_page_name(&spaced_key)));
    let spaced_page = fs::read_to_string(&spaced_page_path).unwrap();
    assert!(
        !spaced_page.contains("lower pdf private note"),
        "colliding pdf note must not be merged into the spaced pdf hls page"
    );
    assert!(
        !spaced_page.contains(&lower_highlight.id),
        "colliding pdf highlight must not be merged into the spaced pdf hls page"
    );
    drop(host);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn deleting_highlight_write_is_not_seen_as_external() {
    let _integration = crate::integration_lock();
    // Repro for the "someone else edited the note" warning when deleting a
    // highlight while its hls__ page is open: the hls page write (and the
    // delete-rewrite) must be recognized as Tine's OWN write by the watcher,
    // not flagged as an external change.
    let dir = scratch("hldel");
    let store = std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);
    let host = crate::test_fixture_io::test_host(&store);
    let changes = store.subscribe();
    let h1 = mkhl("aaaaaaaa-0000-0000-0000-000000000001", 1, Some("one"));
    let h2 = mkhl("bbbbbbbb-0000-0000-0000-000000000002", 2, Some("two"));
    let page_path = dir.join("pages").join("hls__paper.md");
    tine_ops::pdf_graph::write_highlights(
        &store,
        &host,
        "paper.pdf",
        "Paper",
        &[h1.clone(), h2.clone()],
        &[],
    )
    .unwrap();
    assert!(page_path.exists());
    store.refresh(tine_store::Depth::Stamps).unwrap();
    while let Some(change) = changes.try_recv().unwrap() {
        assert!(
            change.origin != tine_store::Origin::External
                || !change
                    .files
                    .iter()
                    .any(|(file, _, _)| file.as_str() == "pages/hls__paper.md"),
            "initial highlight write looked external: {change:?}"
        );
    }
    // Delete h2 (write just h1; baseline = both) — the rewrite must also be ours.
    tine_ops::pdf_graph::write_highlights(
        &store,
        &host,
        "paper.pdf",
        "Paper",
        &[h1.clone()],
        &[h1.clone(), h2.clone()],
    )
    .unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    while let Some(change) = changes.try_recv().unwrap() {
        assert!(
            change.origin != tine_store::Origin::External
                || !change
                    .files
                    .iter()
                    .any(|(file, _, _)| file.as_str() == "pages/hls__paper.md"),
            "delete-rewrite looked external (false conflict): {change:?}"
        );
    }
    drop(host);
    let _ = fs::remove_dir_all(&dir);
}

fn jdto(name: &str) -> PageDto {
    PageDto {
        name: name.into(),
        kind: PageKind::Journal,
        title: name.into(),
        pre_block: None,
        blocks: vec![BlockDto {
            id: String::new(),
            raw: "hi".into(),
            collapsed: false,
            children: vec![],
            breadcrumb: vec![],
            ..Default::default()
        }],
        rev: None,
        format: Format::Md,
        read_only: false,

        guide: false,
    }
}

#[test]
fn custom_journal_format_creates_in_user_format() {
    let _integration = crate::integration_lock();
    let dir = scratch("jfmt");
    fs::create_dir_all(dir.join("logseq")).unwrap();
    fs::write(
        dir.join("logseq").join("config.edn"),
        "{:journal/file-name-format \"yyyy-MM-dd\"}\n",
    )
    .unwrap();
    let store = tine_store::Store::open(&dir, Default::default()).unwrap().0;
    let store = std::sync::Arc::new(store);
    // A custom filename format now creates today's journal at the CORRECT path
    // (the user's format) — not a misplaced default `yyyy_MM_dd` duplicate.
    saved_rev(save_on_store(&store, &jdto("Jun 24th, 2026"), None));
    assert!(dir.join("journals").join("2026-06-24.md").exists());
    assert!(!dir.join("journals").join("2026_06_24.md").exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn default_journal_format_creates_journal() {
    let _integration = crate::integration_lock();
    let dir = scratch("jfmt-default");
    // No config.edn → defaults → creation proceeds as before.
    let store = tine_store::Store::open(&dir, Default::default()).unwrap().0;
    let store = std::sync::Arc::new(store);
    saved_rev(save_on_store(&store, &jdto("Jun 24th, 2026"), None));
    assert!(dir.join("journals").join("2026_06_24.md").exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn advanced_query_reuses_cached_result_until_graph_changes() {
    let _integration = crate::integration_lock();
    let dir = scratch("adv-memo");
    fs::write(dir.join("pages").join("P.md"), "- TODO ship\n").unwrap();
    fs::write(
        dir.join("pages").join("Notes.md"),
        "alias:: Scratch\n- ordinary note\n",
    )
    .unwrap();
    let store = model_store(&dir);
    let store = std::sync::Arc::new(store);
    let mut snapshot = published_snapshot(&store);
    let q = r#"[:find (pull ?b [*]) :where (task ?b #{"TODO"})]"#;

    let first = advanced_cached_arc(&snapshot, q, 20_000);
    let second = advanced_cached_arc(&snapshot, q, 20_000);
    assert!(
        Arc::ptr_eq(&first, &second),
        "identical advanced query should be served from the memo cache"
    );
    assert_eq!(first.groups.len(), 1);
    let bounded_first = advanced_cached_arc(&snapshot, q, 19_999);

    save_model_page(&store, "Notes", |page| {
        page.blocks[0].raw = "still unrelated".into()
    });
    snapshot = published_snapshot(&store);
    let after_unrelated = advanced_cached_arc(&snapshot, q, 20_000);
    let bounded_after_unrelated = advanced_cached_arc(&snapshot, q, 19_999);
    assert!(
        Arc::ptr_eq(&first, &after_unrelated),
        "an unrelated edit must retain the advanced-query memo"
    );
    assert!(Arc::ptr_eq(&bounded_first, &bounded_after_unrelated));

    save_model_page(&store, "Notes", |page| {
        page.pre_block = Some("alias:: Renamed Scratch\n".into())
    });
    snapshot = published_snapshot(&store);
    let after_alias_change = advanced_cached_arc(&snapshot, q, 20_000);
    assert!(
        !Arc::ptr_eq(&first, &after_alias_change),
        "a semantic alias change must invalidate graph-wide derived results"
    );

    save_model_page(&store, "P", |page| {
        page.blocks[0].raw = page.blocks[0].raw.replace("TODO", "DONE")
    });
    snapshot = published_snapshot(&store);

    let third = advanced_cached_arc(&snapshot, q, 20_000);
    let bounded_after_affected = advanced_cached_arc(&snapshot, q, 19_999);
    assert!(
        !Arc::ptr_eq(&first, &third),
        "graph mutation must invalidate the advanced-query memo"
    );
    assert!(!Arc::ptr_eq(&bounded_first, &bounded_after_affected));
    assert!(third.groups.is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn bounded_query_memo_survives_unrelated_edits_and_recomputes_affected_pages() {
    let _integration = crate::integration_lock();
    let dir = scratch("bounded-query-scoped-memo");
    fs::write(dir.join("pages").join("Tasks.md"), "- TODO ship\n").unwrap();
    fs::write(
        dir.join("pages").join("Notes.md"),
        "alias:: Scratch\n- ordinary note\n",
    )
    .unwrap();
    let store = model_store(&dir);
    let store = std::sync::Arc::new(store);
    let mut snapshot = published_snapshot(&store);

    let first = snapshot.run_query_bounded("(task TODO)", 20_000, 32 * 1024 * 1024);
    let second = snapshot.run_query_bounded("(task TODO)", 20_000, 32 * 1024 * 1024);
    assert!(Arc::ptr_eq(&first.groups, &second.groups));

    save_model_page(&store, "Notes", |page| {
        page.blocks[0].raw = "still an ordinary note".into()
    });
    snapshot = published_snapshot(&store);
    let after_unrelated = snapshot.run_query_bounded("(task TODO)", 20_000, 32 * 1024 * 1024);
    assert!(
        Arc::ptr_eq(&first.groups, &after_unrelated.groups),
        "an unrelated edit must retain the scoped bounded-query memo"
    );

    save_model_page(&store, "Tasks", |page| {
        page.blocks[0].raw = "DONE ship".into()
    });
    snapshot = published_snapshot(&store);
    let after_affected = snapshot.run_query_bounded("(task TODO)", 20_000, 32 * 1024 * 1024);
    assert!(!Arc::ptr_eq(&first.groups, &after_affected.groups));
    assert!(after_affected.groups.is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn bounded_reference_memos_survive_unrelated_edits_and_recompute_all_families() {
    let _integration = crate::integration_lock();
    const TARGET: &str = "12345678-1234-1234-1234-123456789abc";
    let dir = scratch("bounded-reference-scoped-memos");
    fs::write(
        dir.join("pages").join("Referrer.md"),
        format!("- See [[Target]], plain Target, and (({TARGET}))\n"),
    )
    .unwrap();
    fs::write(dir.join("pages").join("Target.md"), "- target page\n").unwrap();
    fs::write(
        dir.join("pages").join("Notes.md"),
        "alias:: Scratch\n- ordinary note\n",
    )
    .unwrap();
    let store = model_store(&dir);
    let store = std::sync::Arc::new(store);
    let mut snapshot = published_snapshot(&store);

    let first_block = snapshot.block_referrers_bounded(TARGET, 20_000, 32 * 1024 * 1024);
    let first_backlink = snapshot.backlinks_bounded("Target", 20_000, 32 * 1024 * 1024);
    let first_unlinked = snapshot.unlinked_refs_bounded("Target", 20_000, 32 * 1024 * 1024);
    assert_eq!(first_block.total, 1);
    assert_eq!(first_backlink.total, 1);
    assert_eq!(first_unlinked.total, 1);

    save_model_page(&store, "Notes", |page| {
        page.blocks[0].raw = "still unrelated".into()
    });
    snapshot = published_snapshot(&store);
    let after_block = snapshot.block_referrers_bounded(TARGET, 20_000, 32 * 1024 * 1024);
    let after_backlink = snapshot.backlinks_bounded("Target", 20_000, 32 * 1024 * 1024);
    let after_unlinked = snapshot.unlinked_refs_bounded("Target", 20_000, 32 * 1024 * 1024);
    assert!(Arc::ptr_eq(&first_block.groups, &after_block.groups));
    assert!(Arc::ptr_eq(&first_backlink.groups, &after_backlink.groups));
    assert!(Arc::ptr_eq(&first_unlinked.groups, &after_unlinked.groups));

    save_model_page(&store, "Referrer", |page| {
        page.blocks[0].raw = "No longer a referrer".into()
    });
    snapshot = published_snapshot(&store);
    let affected_block = snapshot.block_referrers_bounded(TARGET, 20_000, 32 * 1024 * 1024);
    let affected_backlink = snapshot.backlinks_bounded("Target", 20_000, 32 * 1024 * 1024);
    let affected_unlinked = snapshot.unlinked_refs_bounded("Target", 20_000, 32 * 1024 * 1024);
    assert!(!Arc::ptr_eq(&first_block.groups, &affected_block.groups));
    assert!(!Arc::ptr_eq(
        &first_backlink.groups,
        &affected_backlink.groups
    ));
    assert!(!Arc::ptr_eq(
        &first_unlinked.groups,
        &affected_unlinked.groups
    ));
    assert_eq!(affected_block.total, 0);
    assert_eq!(affected_backlink.total, 0);
    assert_eq!(affected_unlinked.total, 0);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn scoped_reference_invalidation_uses_real_page_before_colliding_alias() {
    let _integration = crate::integration_lock();
    let dir = scratch("reference-invalidation-real-page-first");
    fs::write(dir.join("pages").join("X.md"), "alias:: Q\n\n- real X\n").unwrap();
    fs::write(
        dir.join("pages").join("Y.md"),
        "alias:: X\n\n- alias owner\n",
    )
    .unwrap();
    fs::write(dir.join("pages").join("Source.md"), "- unrelated\n").unwrap();
    let store = model_store(&dir);
    let store = std::sync::Arc::new(store);
    let mut snapshot = published_snapshot(&store);

    let first_linked = snapshot
        .backlinks_bounded("X", 20_000, 32 * 1024 * 1024)
        .groups;
    let first_unlinked = snapshot
        .unlinked_refs_bounded("X", 20_000, 32 * 1024 * 1024)
        .groups;
    assert!(!first_linked.iter().any(|group| group.page == "Source"));
    assert!(!first_unlinked.iter().any(|group| group.page == "Source"));

    save_model_page(&store, "Source", |page| {
        page.blocks[0].raw = "Q and [[Q]]".into()
    });
    snapshot = published_snapshot(&store);

    let linked = snapshot
        .backlinks_bounded("X", 20_000, 32 * 1024 * 1024)
        .groups;
    let unlinked = snapshot
        .unlinked_refs_bounded("X", 20_000, 32 * 1024 * 1024)
        .groups;
    assert!(!Arc::ptr_eq(&first_linked, &linked));
    assert!(!Arc::ptr_eq(&first_unlinked, &unlinked));
    assert!(linked.iter().any(|group| group.page == "Source"));
    assert!(unlinked.iter().any(|group| group.page == "Source"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn overflowed_bounded_memo_recomputes_when_an_omitted_match_stops_matching() {
    let _integration = crate::integration_lock();
    let dir = scratch("bounded-overflow-negative-transition");
    fs::write(dir.join("pages").join("A.md"), "- TODO first\n").unwrap();
    fs::write(dir.join("pages").join("B.md"), "- TODO second\n").unwrap();
    fs::write(dir.join("pages").join("Notes.md"), "- unrelated\n").unwrap();
    let store = model_store(&dir);
    let store = std::sync::Arc::new(store);
    let mut snapshot = published_snapshot(&store);

    let first = snapshot.run_query_bounded("(task TODO)", 1, 32 * 1024 * 1024);
    assert!(first.exceeded);
    assert_eq!(first.total, 2);
    save_model_page(&store, "Notes", |page| {
        page.blocks[0].raw = "still unrelated".into()
    });
    snapshot = published_snapshot(&store);
    let after_unrelated = snapshot.run_query_bounded("(task TODO)", 1, 32 * 1024 * 1024);
    assert!(Arc::ptr_eq(&first.groups, &after_unrelated.groups));
    assert!(after_unrelated.exceeded);
    assert_eq!(after_unrelated.total, 2);

    let admitted = first.groups[0].page.clone();
    let omitted = if admitted == "A" { "B" } else { "A" };
    save_model_page(&store, omitted, |page| {
        page.blocks[0].raw = "DONE no longer matches".into()
    });
    snapshot = published_snapshot(&store);

    let after = snapshot.run_query_bounded("(task TODO)", 1, 32 * 1024 * 1024);
    assert!(!Arc::ptr_eq(&first.groups, &after.groups));
    assert!(!after.exceeded);
    assert_eq!(after.total, 1);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn advanced_cache_invalidation_preserves_nul_inside_opaque_query_source() {
    let _integration = crate::integration_lock();
    let dir = scratch("advanced-cache-nul-query");
    fs::write(dir.join("pages").join("P.md"), "- DONE ship\n").unwrap();
    let store = model_store(&dir);
    let store = std::sync::Arc::new(store);
    let original = published_snapshot(&store);
    let query = "[:find (pull ?b [*]) :where (task ?b #{\"TODO\"})] :note \"\0\"";
    let first = advanced_result(&original, query);
    assert!(first.groups.is_empty());

    save_model_page(&store, "P", |page| page.blocks[0].raw = "TODO ship".into());
    let warm = advanced_result(&published_snapshot(&store), query);
    let fresh_store = model_store(&dir);
    let fresh = advanced_result(&published_snapshot(&fresh_store), query);
    assert_eq!(warm.groups.len(), 1);
    assert_eq!(warm.groups.len(), fresh.groups.len());
    let _ = fs::remove_dir_all(&dir);
}

/// A graph with a canonical day file AND a title-named stray for the same day,
/// in the user's `EEEE, dd-MM-yyyy` title format. Both resolve to the journal
/// name "Friday, 26-06-2026" — the collision #21 makes addressable by path.
fn dup_day_graph(tag: &str) -> PathBuf {
    let dir = scratch(tag);
    fs::create_dir_all(dir.join("logseq")).unwrap();
    fs::write(
        dir.join("logseq").join("config.edn"),
        "{:preferred-format \"Org\"\n :journal/page-title-format \"EEEE, dd-MM-yyyy\"}\n",
    )
    .unwrap();
    fs::write(
        dir.join("journals").join("2026_06_26.org"),
        "* canonical body\n",
    )
    .unwrap();
    fs::write(
        dir.join("journals").join("Friday, 26-06-2026.org"),
        "* stray body\n",
    )
    .unwrap();
    dir
}

#[test]
fn journal_filename_format_cannot_escape_graph_on_save() {
    let _integration = crate::integration_lock();
    let dir = scratch("journal-format-escape");
    fs::create_dir_all(dir.join("logseq")).unwrap();
    fs::write(
        dir.join("logseq/config.edn"),
        "{:journal/file-name-format \"../../yyyy_MM_dd\"}\n",
    )
    .unwrap();
    let store = tine_store::Store::open(&dir, Default::default()).unwrap().0;
    let store = std::sync::Arc::new(store);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    let page = PageDto {
        name: "Jul 10th, 2026".into(),
        kind: PageKind::Journal,
        title: "Jul 10th, 2026".into(),
        pre_block: None,
        blocks: vec![],
        format: Format::Md,
        rev: None,
        read_only: false,

        guide: false,
    };
    let id = store.day_file_or_proposal(tine_names::Day::from_ordinal(20260710).unwrap());
    assert!(matches!(
        host_writer.save(
            tine_store::EditKind::ReplacePage,
            &id,
            tine_store::SaveBase::CreateNew,
            &page
        ),
        Err(crate::test_host_writer::SaveRefused::Planned(
            tine_store::Why::Refused(tine_store::Refusal::InvalidTarget(_))
        ))
    ));
    assert!(!dir.parent().unwrap().join("2026_07_10.md").exists());
    let _ = fs::remove_dir_all(&dir);
}

/// Open a store over `dir` and wait for its initial load, so tests can
/// read with `Store::page` by `PageId` and inspect the graph.
fn loaded_store(dir: &Path) -> tine_store::Store {
    let store = tine_store::Store::open(dir, Default::default()).unwrap().0;
    store.whole_graph().unwrap();
    store
}

#[test]
fn save_with_path_writes_the_pinned_file_and_leaves_canonical_intact() {
    let _integration = crate::integration_lock();
    // The core regression for #21: editing a stray saved by its own id must
    // write the stray file, NOT be re-resolved by name onto the canonical one.
    let dir = dup_day_graph("savepinned");
    let store = std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);
    store.whole_graph().unwrap();
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    let id = tine_names::PageId::from("journals/Friday, 26-06-2026.org");
    let read = store.page(&id).unwrap();
    let mut stray = read.doc;
    stray.blocks[0].raw = "stray body edited".into();
    let rev = match host_writer.save(
        tine_store::EditKind::ReplacePage,
        &id,
        tine_store::SaveBase::Existing(read.rev),
        &stray,
    ) {
        Ok(rev) => rev,
        other => panic!("stray save must succeed, got {other:?}"),
    };
    assert_eq!(
        rev,
        tine_store::FileRev::from_bytes(
            &fs::read(dir.join("journals").join("Friday, 26-06-2026.org")).unwrap()
        )
    );

    // The stray file got the edit; the canonical file is byte-for-byte untouched.
    assert_eq!(
        fs::read_to_string(dir.join("journals").join("Friday, 26-06-2026.org")).unwrap(),
        "* stray body edited\n"
    );
    assert_eq!(
        fs::read_to_string(dir.join("journals").join("2026_06_26.org")).unwrap(),
        "* canonical body\n"
    );
    // And name-resolution still serves the canonical (the stray didn't poison
    // the (kind,name) cache slot).
    let by_name = tine_store::test_host_probes::load_named_first_raw(
        &store,
        "Friday, 26-06-2026",
        PageKind::Journal,
    )
    .unwrap();
    assert_eq!(by_name, "canonical body");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn save_rejects_pinned_path_that_escapes_the_graph() {
    let _integration = crate::integration_lock();
    let dir = dup_day_graph("savebadpath");
    let store = std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);
    store.whole_graph().unwrap();
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    let read = store
        .page(&tine_names::PageId::from("journals/Friday, 26-06-2026.org"))
        .unwrap();
    let bad = tine_names::PageId::from("../escape.md");
    assert!(
        matches!(
            host_writer.save(
                tine_store::EditKind::ReplacePage,
                &bad,
                tine_store::SaveBase::Existing(read.rev),
                &read.doc
            ),
            Err(crate::test_host_writer::SaveRefused::Planned(
                tine_store::Why::Refused(tine_store::Refusal::InvalidTarget(_))
            ))
        ),
        "save must refuse an out-of-graph path"
    );
    assert!(!dir.parent().unwrap().join("escape.md").exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn nested_page_edit_saves_in_place_with_no_flat_twin() {
    let _integration = crate::integration_lock();
    // The data-safety invariant: editing a nested page must write back to its
    // own file — never re-resolve by name and create a flat `pages/foo.md` twin.
    let dir = scratch("nested-roundtrip");
    fs::create_dir_all(dir.join("pages").join("client-a")).unwrap();
    fs::write(
        dir.join("pages").join("client-a").join("foo.md"),
        "- before\n",
    )
    .unwrap();
    let store = std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);
    store.whole_graph().unwrap();
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    let id = store
        .whole_graph()
        .unwrap()
        .resolve(&tine_names::persisted("foo", tine_names::PageKind::Page))
        .claimant()
        .expect("nested page must resolve by name to an existing page")
        .clone();
    assert_eq!(id.as_str(), "pages/client-a/foo.md");
    let read = store.page(&id).unwrap();
    let mut dto = read.doc;
    dto.blocks[0].raw = "after".into();
    assert!(matches!(
        host_writer.save(
            tine_store::EditKind::ReplacePage,
            &id,
            tine_store::SaveBase::Existing(read.rev),
            &dto
        ),
        Ok(_)
    ));

    // The nested file got the edit…
    assert_eq!(
        fs::read_to_string(dir.join("pages").join("client-a").join("foo.md")).unwrap(),
        "- after\n"
    );
    // …and NO flat twin was created.
    assert!(
        !dir.join("pages").join("foo.md").exists(),
        "save must not create a flat pages/foo.md twin"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn colliding_nested_pages_round_trip_by_path_without_flat_twin() {
    let _integration = crate::integration_lock();
    let dir = scratch("nested-collision-roundtrip");
    fs::create_dir_all(dir.join("pages").join("client-a")).unwrap();
    fs::create_dir_all(dir.join("pages").join("client-b")).unwrap();
    fs::write(
        dir.join("pages").join("client-a").join("foo.md"),
        "- before a\n",
    )
    .unwrap();
    fs::write(
        dir.join("pages").join("client-b").join("foo.md"),
        "- before b\n",
    )
    .unwrap();
    let store = std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);
    store.whole_graph().unwrap();
    let host_writer = crate::test_host_writer::HostWriter::start(&store);

    let a_id = tine_names::PageId::from("pages/client-a/foo.md");
    let b_id = tine_names::PageId::from("pages/client-b/foo.md");
    let a = store.page(&a_id).unwrap();
    let b = store.page(&b_id).unwrap();
    assert_eq!(a.doc.name, "foo");
    assert_eq!(b.doc.name, "foo");
    assert_eq!(a.id, a_id);
    assert_eq!(b.id, b_id);

    let (mut a_doc, mut b_doc) = (a.doc, b.doc);
    a_doc.blocks[0].raw = "after a".into();
    b_doc.blocks[0].raw = "after b".into();
    assert!(matches!(
        host_writer.save(
            tine_store::EditKind::ReplacePage,
            &a_id,
            tine_store::SaveBase::Existing(a.rev),
            &a_doc
        ),
        Ok(_)
    ));
    assert!(matches!(
        host_writer.save(
            tine_store::EditKind::ReplacePage,
            &b_id,
            tine_store::SaveBase::Existing(b.rev),
            &b_doc
        ),
        Ok(_)
    ));

    assert_eq!(
        fs::read_to_string(dir.join("pages").join("client-a").join("foo.md")).unwrap(),
        "- after a\n"
    );
    assert_eq!(
        fs::read_to_string(dir.join("pages").join("client-b").join("foo.md")).unwrap(),
        "- after b\n"
    );
    assert!(
        !dir.join("pages").join("foo.md").exists(),
        "id-addressed saves must not create a flat pages/foo.md twin"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn warmed_duplicate_name_cache_keeps_physical_owners_distinct() {
    let _integration = crate::integration_lock();
    // Store::open canonicalizes the root (on Windows: `\\?\` and long
    // names), so compare paths under the canonical root.
    let dir = fs::canonicalize(scratch("warmed-duplicate-name-owners")).unwrap();
    fs::create_dir_all(dir.join("pages").join("duplicates")).unwrap();
    let flat = dir.join("pages").join("Exact Storage Twin.md");
    let nested = dir
        .join("pages")
        .join("duplicates")
        .join("Exact Storage Twin.md");
    fs::write(&flat, "- flat original sentinel\n").unwrap();
    fs::write(&nested, "- nested original sentinel\n").unwrap();

    let store = loaded_store(&dir);
    assert!(probes::warm_cache(&store));
    // An entry's `rel_path` is its path under the (canonical) graph root.
    let rel_of = |path: &Path| -> String {
        path.strip_prefix(&dir)
            .unwrap()
            .to_str()
            .unwrap()
            .replace('\\', "/")
    };
    let logical_winner_path = probes::find_entry_path(&store, "Exact Storage Twin", PageKind::Page)
        .expect("one duplicate is the stable name winner");
    let logical_winner_rel = rel_of(&logical_winner_path);
    let non_winner_path = if logical_winner_path == flat {
        &nested
    } else {
        &flat
    };
    probes::entry_for_path(&store, non_winner_path)
        .expect("non-winning duplicate is addressable by path");
    let non_winner_rel = rel_of(non_winner_path);
    let winner_original = fs::read_to_string(&logical_winner_path).unwrap();

    // Save through the duplicate's own id after both entries have been
    // warmed. The name winner must remain stable while the other physical
    // owner receives its own cached document and revision.
    let non_winner_id = tine_names::PageId::from(non_winner_rel.as_str());
    let read = store.page(&non_winner_id).unwrap();
    let mut non_winner = read.doc;
    non_winner.blocks[0].raw = "nested saved sentinel".into();
    save_model_id(&store, &non_winner_id, &non_winner);

    assert_eq!(
        probes::find_entry_path(&store, "Exact Storage Twin", PageKind::Page)
            .expect("name winner remains present"),
        logical_winner_path,
        "id-addressed save must not repoint the logical first winner"
    );

    let winner_loaded = probes::load_page_first_raw_by_path(&store, &logical_winner_path).1;
    assert_eq!(
        winner_loaded,
        winner_original.trim_start_matches("- ").trim_end(),
        "the name winner retains its own warmed bytes"
    );
    let non_winner_loaded = probes::load_page_first_raw_by_path(&store, non_winner_path).1;
    assert_eq!(non_winner_loaded, "nested saved sentinel");
    assert_eq!(
        store.page(&non_winner_id).unwrap().id,
        tine_names::PageId::from(non_winner_rel.as_str())
    );

    let cached: Vec<_> = probes::cached_first_roots(&store)
        .into_iter()
        .filter(|(_, name, _)| name == "Exact Storage Twin")
        .map(|(path, _, raw)| (path, raw.unwrap()))
        .collect();
    assert!(cached.iter().any(|(path, raw)| {
        *path == logical_winner_path && raw == winner_original.trim_start_matches("- ").trim_end()
    }));
    assert!(cached
        .iter()
        .any(|(path, raw)| *path == *non_winner_path && raw == "nested saved sentinel"));

    for (needle, path) in [
        (
            winner_original.trim_start_matches("- ").trim_end(),
            logical_winner_rel.as_str(),
        ),
        ("nested saved sentinel", non_winner_rel.as_str()),
    ] {
        let hits = store
            .whole_graph()
            .unwrap()
            .search(
                &tine_store::SearchRequest {
                    text: needle.to_owned(),
                    transliteration: false,
                    within: None,
                    page_limit: 0,
                    block_limit: 8,
                    explain: false,
                    page_match_scope: None,
                    page_view: None,
                    block_view: None,
                },
                &tine_store::Cancel::default(),
            )
            .unwrap()
            .hits;
        assert_eq!(
            hits.iter().any(|hit| matches!(
                hit,
                tine_index::query_plan::QueryHit::Block { path: hit_path, .. } if hit_path == path
            )),
            path == logical_winner_rel,
            "search includes only the active claimant; physical reads still retain {path:?}"
        );
    }

    // Give the winner the non-winner's current bytes. A name-keyed revision
    // map incorrectly treats that as already fresh and suppresses its reload.
    //
    // This step drives the reconcile directly, so stop the store's live
    // file watcher first: otherwise its 200 ms-debounced reconcile can
    // consume this external write before the call below (any stall of
    // this thread longer than the debounce), leaving the direct call a
    // correct `Reconciled(_, None)` no-op and failing the assertion
    // for a reason unrelated to the revision map. `stop` joins the watcher
    // thread, so no reconcile is in flight past this line.
    store.stop_watcher_for_tests();
    fs::write(&logical_winner_path, "- nested saved sentinel\n").unwrap();
    assert!(
        probes::sync_file_reconciled(&store, &logical_winner_path)
            == Some(Some(logical_winner_path.clone())),
        "one duplicate's revision must not mark the other duplicate fresh"
    );
    assert!(
        probes::cached_first_roots(&store)
            .iter()
            .any(|(path, _, raw)| *path == logical_winner_path
                && raw.as_deref() == Some("nested saved sentinel")),
        "the reconciled winner must serve its new bytes from its own cache slot"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn rename_refuses_colliding_nested_page_identities_without_losing_either() {
    let _integration = crate::integration_lock();
    let dir = scratch("nested-collision-rename");
    fs::create_dir_all(dir.join("pages/client-a")).unwrap();
    fs::create_dir_all(dir.join("pages/client-b")).unwrap();
    let a = dir.join("pages/client-a/foo.md");
    let b = dir.join("pages/client-b/foo.md");
    fs::write(&a, "- body a\n").unwrap();
    fs::write(&b, "- body b\n").unwrap();
    let store = std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);

    let err = hosted(&store, |_, host| {
        tine_ops::pages::rename_page_expected(&store, host, "foo", "bar", None)
    })
    .unwrap_err();

    assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read_to_string(&a).unwrap(), "- body a\n");
    assert_eq!(fs::read_to_string(&b).unwrap(), "- body b\n");
    assert!(!dir.join("pages/bar.md").exists());
    store.close();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn delete_refuses_ambiguous_nested_page_identity() {
    let _integration = crate::integration_lock();
    let dir = scratch("nested-collision-delete");
    fs::create_dir_all(dir.join("pages/client-a")).unwrap();
    fs::create_dir_all(dir.join("pages/client-b")).unwrap();
    let a = dir.join("pages/client-a/foo.md");
    let b = dir.join("pages/client-b/foo.md");
    fs::write(&a, "- body a\n").unwrap();
    fs::write(&b, "- body b\n").unwrap();
    let store = std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);

    let err = delete(&store, "foo", None).unwrap_err();

    assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read_to_string(&a).unwrap(), "- body a\n");
    assert_eq!(fs::read_to_string(&b).unwrap(), "- body b\n");
    store.close();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn page_mutations_require_the_captured_exact_owner_and_still_refuse_duplicates() {
    let _integration = crate::integration_lock();
    let dir = scratch("expected-page-owner");
    fs::create_dir_all(dir.join("pages/client-a")).unwrap();
    fs::create_dir_all(dir.join("pages/client-b")).unwrap();
    let a = dir.join("pages/client-a/Twin.md");
    let b = dir.join("pages/client-b/Twin.md");
    fs::write(&a, "- client a\n").unwrap();
    let store = std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);

    let stale = delete(&store, "Twin", Some("pages/client-b/Twin.md")).unwrap();
    assert_eq!(stale, tine_pagehost::PageOperation::Stale);
    assert_eq!(fs::read_to_string(&a).unwrap(), "- client a\n");

    fs::write(&b, "- client b\n").unwrap();
    let ambiguous = hosted(&store, |_, host| {
        tine_ops::pages::rename_page_expected(
            &store,
            host,
            "Twin",
            "Renamed",
            Some("pages/client-b/Twin.md"),
        )
    })
    .unwrap_err();
    assert_eq!(ambiguous.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read_to_string(&a).unwrap(), "- client a\n");
    assert_eq!(fs::read_to_string(&b).unwrap(), "- client b\n");
    assert!(!dir.join("pages/Renamed.md").exists());
    store.close();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn rename_refuses_target_that_exists_in_other_format() {
    let _integration = crate::integration_lock();
    let dir = scratch("rename-cross-format-target");
    let old = dir.join("pages/Old.org");
    let target = dir.join("pages/New.md");
    fs::write(&old, "* old body\n").unwrap();
    fs::write(&target, "- existing target\n").unwrap();
    let store = std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);

    let err = hosted(&store, |_, host| {
        tine_ops::pages::rename_page_expected(&store, host, "Old", "New", None)
    })
    .unwrap_err();

    assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read_to_string(&old).unwrap(), "* old body\n");
    assert_eq!(fs::read_to_string(&target).unwrap(), "- existing target\n");
    assert!(!dir.join("pages/New.org").exists());
    store.close();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn rename_refuses_logical_target_in_nested_directory() {
    let _integration = crate::integration_lock();
    let dir = scratch("rename-nested-target");
    fs::create_dir_all(dir.join("pages/client")).unwrap();
    let old = dir.join("pages/Old.org");
    let target = dir.join("pages/client/New.md");
    fs::write(&old, "* old body\n").unwrap();
    fs::write(&target, "- nested target\n").unwrap();
    let store = std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);

    let err = hosted(&store, |_, host| {
        tine_ops::pages::rename_page_expected(&store, host, "Old", "New", None)
    })
    .unwrap_err();

    assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read_to_string(&old).unwrap(), "* old body\n");
    assert_eq!(fs::read_to_string(&target).unwrap(), "- nested target\n");
    assert!(!dir.join("pages/New.org").exists());
    store.close();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn merge_pages_appends_stray_into_canonical_and_trashes_stray() {
    let _integration = crate::integration_lock();
    let dir = dup_day_graph("merge");
    let store = std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);
    let host = crate::test_fixture_io::test_host(&store);
    let _ = store.whole_graph().unwrap();
    tine_ops::pages::merge_pages(
        &store,
        &host,
        "journals/Friday, 26-06-2026.org",
        "journals/2026_06_26.org",
    )
    .unwrap();

    // Canonical now holds both bodies; the stray is gone (moved to trash).
    let merged = fs::read_to_string(dir.join("journals").join("2026_06_26.org")).unwrap();
    assert!(
        merged.contains("canonical body"),
        "canonical kept: {merged:?}"
    );
    assert!(merged.contains("stray body"), "stray appended: {merged:?}");
    assert!(
        !dir.join("journals").join("Friday, 26-06-2026.org").exists(),
        "stray trashed"
    );
    // Recoverable, not hard-deleted.
    let trash = dir.join("logseq").join(".recycle");
    let kept = fs::read_dir(&trash).unwrap().flatten().count();
    assert_eq!(kept, 1, "stray sits in the recoverable trash");
    drop(host);
    store.close();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn rename_file_to_page_rescues_stray_and_refuses_collision() {
    let _integration = crate::integration_lock();
    let dir = dup_day_graph("renamefile");
    let store = std::sync::Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);
    let host = crate::test_fixture_io::test_host(&store);
    let _ = store.whole_graph().unwrap();
    tine_ops::pages::rename_file_to_page(
        &store,
        &host,
        "journals/Friday, 26-06-2026.org",
        "Old Friday",
    )
    .unwrap();

    // The stray became a normal page, reachable by its new unique name.
    assert!(!dir.join("journals").join("Friday, 26-06-2026.org").exists());
    let id = store
        .whole_graph()
        .unwrap()
        .resolve(&tine_names::persisted(
            "Old Friday",
            tine_names::PageKind::Page,
        ))
        .claimant()
        .expect("rescue did not publish page")
        .clone();
    let page = store.page(&id).unwrap().doc;
    assert_eq!(page.blocks[0].raw, "stray body");
    assert_eq!(page.kind, PageKind::Page);

    // A second rescue onto an existing page name is refused (never clobbers).
    fs::write(
        dir.join("journals").join("Saturday, 27-06-2026.org"),
        "* s\n",
    )
    .unwrap();
    assert!(
        tine_ops::pages::rename_file_to_page(
            &store,
            &host,
            "journals/Saturday, 27-06-2026.org",
            "Old Friday",
        )
        .is_err(),
        "collision refused"
    );
    assert!(
        dir.join("journals")
            .join("Saturday, 27-06-2026.org")
            .exists(),
        "source left intact on refusal"
    );
    drop(host);
    store.close();
    let _ = fs::remove_dir_all(&dir);
}
