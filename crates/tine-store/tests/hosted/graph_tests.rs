//! Tests of `graph_tests` that need a page host or the write engine: they run over the
//! library build of the store, in the integration target, under the module path they had.
use crate::test_fixture_io::hosted;
use std::sync::Arc;
use tine_names::PageId;
use tine_ops::pages;
use tine_pagehost::conflicts;
use tine_store::{Cancel, SaveBase, SearchRequest, Store};

/// The store's content revision of `s`, as the public `FileRev` spells it.
fn content_rev(s: &str) -> String {
    tine_store::FileRev::from_bytes(s.as_bytes()).into()
}

fn store_at(root: &std::path::Path) -> Store {
    Store::open(root, tine_store::OpenOptions::default())
        .unwrap()
        .0
}

fn save_named(
    store: &std::sync::Arc<Store>,
    name: &str,
    edit: impl FnOnce(&mut tine_index::model::PageDto),
) {
    let host_writer = crate::test_host_writer::HostWriter::start(store);
    let id = store
        .whole_graph()
        .unwrap()
        .resolve(&tine_names::persisted(name, tine_names::PageKind::Page))
        .claimant()
        .unwrap_or_else(|| panic!("missing page {name}"))
        .clone();
    let mut read = store.page(&id).unwrap();
    edit(&mut read.doc);
    host_writer
        .save(
            tine_store::EditKind::ReplacePage,
            &id,
            SaveBase::Existing(read.rev),
            &read.doc,
        )
        .unwrap();
}

fn search_count(store: &Store, query: &str) -> usize {
    store
        .whole_graph()
        .unwrap()
        .search(
            &SearchRequest {
                transliteration: false,
                text: query.into(),
                within: None,
                page_limit: 10,
                block_limit: 10,
                explain: false,
                page_match_scope: None,
                page_view: None,
                block_view: None,
            },
            &Cancel(Arc::new(std::sync::atomic::AtomicBool::new(false))),
        )
        .unwrap()
        .hits
        .len()
}

#[test]
fn unlinked_references_include_plain_text_alias_mentions() {
    let _integration = crate::integration_lock();
    let root = crate::test_support::fresh_dir("tine-unlinked-alias-test-");
    std::fs::create_dir_all(root.join("journals")).unwrap();
    std::fs::create_dir_all(root.join("pages")).unwrap();
    std::fs::write(
        root.join("pages/20260713145345.md"),
        "alias:: 20260713150352\n\n- Alias target page\n",
    )
    .unwrap();
    std::fs::write(
        root.join("pages/Alias Mention Test.md"),
        "- No matching text yet.\n- The alias is already linked as [[20260713150352]].\n",
    )
    .unwrap();

    let store = store_at(&root);
    let store = std::sync::Arc::new(store);
    assert!(
        store
            .whole_graph()
            .unwrap()
            .unlinked_references("20260713145345")
            .unwrap()
            .is_empty(),
        "warm the derived cache before the source edit"
    );
    save_named(&store, "Alias Mention Test", |page| {
        page.blocks[0].raw = "This block mentions 20260713150352 as plain text.".into();
    });
    let groups = store
        .whole_graph()
        .unwrap()
        .unlinked_references("20260713145345")
        .unwrap();
    assert_eq!(
        groups
            .iter()
            .map(|group| group.page.as_str())
            .collect::<Vec<_>>(),
        vec!["Alias Mention Test"],
        "an alias is another plain-text name for the canonical target: {groups:?}"
    );
    assert_eq!(groups[0].blocks.len(), 1, "linked aliases stay excluded");
    assert_eq!(
        groups[0].blocks[0].raw,
        "This block mentions 20260713150352 as plain text."
    );

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn backlinks_include_explicit_links_in_page_properties() {
    let _integration = crate::integration_lock();
    let root = crate::test_support::fresh_dir("tine-page-property-backlink-test-");
    std::fs::create_dir_all(root.join("journals")).unwrap();
    std::fs::create_dir_all(root.join("pages")).unwrap();
    std::fs::write(
        root.join("pages/A.md"),
        "created:: none\n\n- Page containing a linked reference inside a page property.\n",
    )
    .unwrap();
    std::fs::write(
        root.join("journals/2026_07_13.md"),
        "- Reference target journal page.\n",
    )
    .unwrap();

    let store = store_at(&root);
    let store = std::sync::Arc::new(store);
    assert!(
        store
            .whole_graph()
            .unwrap()
            .backlinks("Jul 13th, 2026")
            .unwrap()
            .is_empty(),
        "warm the derived cache before the page-property edit"
    );
    save_named(&store, "A", |page| {
        page.pre_block = Some("created:: [[Jul 13th, 2026]]".into());
    });
    let groups = store
        .whole_graph()
        .unwrap()
        .backlinks("Jul 13th, 2026")
        .unwrap();
    let source = groups
        .iter()
        .find(|group| group.page == "A")
        .expect("page-property source should be a backlink group");
    assert_eq!(source.blocks.len(), 1, "one page entity counts once");
    assert_eq!(source.blocks[0].raw, "created:: [[Jul 13th, 2026]]");

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn backlinks_include_bare_tags_page_properties() {
    let _integration = crate::integration_lock();
    let root = crate::test_support::fresh_dir("tine-page-property-tags-backlink-test-");
    std::fs::create_dir_all(root.join("journals")).unwrap();
    std::fs::create_dir_all(root.join("pages")).unwrap();
    std::fs::write(root.join("pages/page1.md"), "- Reference target page.\n").unwrap();
    std::fs::write(
        root.join("pages/page2.md"),
        "tags:: unrelated\n\n- Page tagged with the target after load.\n",
    )
    .unwrap();

    let store = store_at(&root);
    let store = std::sync::Arc::new(store);
    assert!(
        store
            .whole_graph()
            .unwrap()
            .backlinks("page1")
            .unwrap()
            .is_empty(),
        "warm the derived cache before the bare tags property edit"
    );
    save_named(&store, "page2", |page| {
        page.pre_block = Some("tags:: page1".into());
    });

    let groups = store.whole_graph().unwrap().backlinks("page1").unwrap();
    let source = groups
        .iter()
        .find(|group| group.page == "page2")
        .expect("a bare tags:: value should create a Linked Reference group");
    assert_eq!(source.blocks.len(), 1, "one property source counts once");
    assert_eq!(source.blocks[0].raw, "tags:: page1");
    assert!(source.blocks[0].page_property);
    assert_eq!(source.evidence.len(), 1);
    assert_eq!(source.evidence[0].occurrences.len(), 1);
    let occurrence = &source.evidence[0].occurrences[0];
    assert_eq!(occurrence.matched_name, "page1");
    assert_eq!(occurrence.canonical, "page1");
    assert_eq!(occurrence.span.start, "tags:: ".encode_utf16().count());
    assert_eq!(occurrence.span.end, "tags:: page1".encode_utf16().count());
    assert_eq!(occurrence.rule, "implicit_linkable_property");

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn search_cache_reflects_saves_and_deletes() {
    let _integration = crate::integration_lock();
    use tine_index::model::{BlockDto, PageDto};
    use tine_names::PageKind;

    // Isolated temp graph so we can mutate it freely.
    let root = crate::test_support::fresh_dir("tine-cache-test-");
    std::fs::create_dir_all(root.join("journals")).unwrap();
    std::fs::create_dir_all(root.join("pages")).unwrap();
    std::fs::write(root.join("pages").join("Seed.md"), "- a seed block\n").unwrap();

    let store = Arc::new(Store::open(&root, Default::default()).unwrap().0);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    let cancel = tine_store::Cancel(Arc::new(std::sync::atomic::AtomicBool::new(false)));
    let find = || {
        store
            .whole_graph()
            .unwrap()
            .find_blocks("zonkwort", 10, &cancel)
            .unwrap()
    };
    assert_eq!(find().len(), 0, "token absent initially");

    // Saving a page with the token must be visible to a subsequent search
    // without any disk re-scan (cache upsert).
    let page = PageDto {
        stamp: None,
        name: "Fresh".into(),
        kind: PageKind::Page,
        title: "Fresh".into(),
        pre_block: None,
        blocks: vec![BlockDto {
            id: "x".into(),
            raw: "contains zonkwort here".into(),
            ..Default::default()
        }],
        rev: None,
        format: Default::default(),
        read_only: false,

        guide: false,
    };
    host_writer
        .save(
            tine_store::EditKind::ReplacePage,
            &PageId::from("pages/Fresh.md"),
            SaveBase::CreateNew,
            &page,
        )
        .unwrap();
    let hits = find();
    assert_eq!(hits.len(), 1, "saved page should be searchable");
    assert_eq!(hits[0].page, "Fresh");

    // Deleting the page removes it from the cache too.
    let (deleted, published) =
        crate::test_fixture_io::delete(&store, "Fresh", PageKind::Page, Some("pages/Fresh.md"))
            .unwrap();
    assert_eq!(
        (deleted, published),
        (tine_pagehost::PageOperation::Applied, Some(true))
    );
    assert_eq!(find().len(), 0, "deleted page should drop out");

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn search_finds_user_properties_but_ignores_hidden_metadata() {
    let _integration = crate::integration_lock();
    use tine_index::model::{BlockDto, PageDto};
    use tine_names::PageKind;

    let root = crate::test_support::fresh_dir("tine-search-meta-");
    std::fs::create_dir_all(root.join("journals")).unwrap();
    std::fs::create_dir_all(root.join("pages")).unwrap();
    let store = store_at(&root);
    let store = std::sync::Arc::new(store);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);

    // GH #870 / D-20261105-SP: user properties count; hidden OG metadata does not.
    let page = PageDto {
        stamp: None,
        name: "Meta".into(),
        kind: PageKind::Page,
        title: "Meta".into(),
        pre_block: None,
        blocks: vec![BlockDto {
            id: "x".into(),
            raw: "a perfectly ordinary block\nsome-prop:: qzxuser\nhl-color:: qzxmeta".into(),
            ..Default::default()
        }],
        rev: None,
        format: Default::default(),
        read_only: false,

        guide: false,
    };
    let id = PageId::from("pages/Meta.md");
    host_writer
        .save(
            tine_store::EditKind::ReplacePage,
            &id,
            SaveBase::CreateNew,
            &page,
        )
        .unwrap();
    assert_eq!(
        search_count(&store, "qzxmeta"),
        0,
        "token only in hidden metadata should not be a search hit"
    );
    assert_eq!(
        search_count(&store, "qzxuser"),
        1,
        "user property values are searchable"
    );
    // But the visible body is still searchable.
    assert_eq!(
        search_count(&store, "ordinary"),
        1,
        "visible body still matches"
    );

    // Property-only saves must invalidate the full search text even though
    // the visible body is unchanged (the report's edit-then-search journey).
    let mut read = store.page(&id).unwrap();
    read.doc.blocks[0].raw = read.doc.blocks[0].raw.replace("qzxuser", "qzxreplacement");
    host_writer
        .save(
            tine_store::EditKind::ReplacePage,
            &id,
            SaveBase::Existing(read.rev),
            &read.doc,
        )
        .unwrap();
    assert_eq!(search_count(&store, "qzxuser"), 0);
    assert_eq!(search_count(&store, "qzxreplacement"), 1);
    assert_eq!(search_count(&store, "qzxmeta"), 0);

    store.close();
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn save_preserves_file_format_no_churn() {
    let _integration = crate::integration_lock();
    let root = crate::test_support::fresh_dir("tine-fmt-test-");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    // Logseq style: no trailing newline. Plus one with a newline, and a
    // space-indented file (Tine emits tabs by default — must preserve spaces).
    let no_nl = "- alpha\n\t- beta";
    let with_nl = "- gamma\n";
    let spaces = "- root\n  - two-space child\n    - grandchild";
    std::fs::write(root.join("pages").join("A.md"), no_nl).unwrap();
    std::fs::write(root.join("pages").join("B.md"), with_nl).unwrap();
    std::fs::write(root.join("pages").join("C.md"), spaces).unwrap();

    let store = store_at(&root);
    let store = std::sync::Arc::new(store);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    // Load then save unchanged must be byte-identical (no churn): each file's
    // trailing-newline + indent convention is preserved.
    for name in ["A", "B", "C"] {
        let id = PageId::from(format!("pages/{name}.md"));
        let read = store.page(&id).unwrap();
        assert!(matches!(
            host_writer.save(
                tine_store::EditKind::ReplacePage,
                &id,
                SaveBase::Existing(read.rev),
                &read.doc
            ),
            Ok(_)
        ));
    }
    assert_eq!(
        std::fs::read_to_string(root.join("pages").join("A.md")).unwrap(),
        no_nl
    );
    assert_eq!(
        std::fs::read_to_string(root.join("pages").join("B.md")).unwrap(),
        with_nl
    );
    assert_eq!(
        std::fs::read_to_string(root.join("pages").join("C.md")).unwrap(),
        spaces
    );

    store.close();
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn sheet_field_rename_org_saves_and_reparses_every_dependency() {
    let _integration = crate::integration_lock();
    use tine_base::format::Format;

    let root = crate::test_support::fresh_dir("tine-sheet-field-rename-org-");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    std::fs::create_dir_all(root.join("journals")).unwrap();
    let path = root.join("pages").join("Sheet.org");
    let before = [
        "* Table",
        ":PROPERTIES:",
        ":tine.view: table",
        ":tine.fields: severity=number;occurrence=number;detection=number",
        ":tine.formula.rpn: severity * occurrence * detection + if(label == \"occurrence\", formula.occurrence, 0)",
        ":tine.filter: occurrence > 1",
        ":tine.group-by: prop:occurrence",
        ":tine.col-aggregates: prop:occurrence=sum;prop:severity=max",
        ":END:",
        "** Row",
        ":PROPERTIES:",
        ":severity: 2",
        ":occurrence: 2",
        ":detection: 2",
        ":label: other",
        ":END:",
        "",
    ]
    .join("\n");
    std::fs::write(&path, &before).unwrap();

    // This DTO is the exact write shape produced by the frontend's already-unit-
    // tested rename plan. Exercise the guarded Store save, inspect bytes,
    // then reopen Store so this cannot pass on an in-memory document.
    let store = store_at(&root);
    let store = std::sync::Arc::new(store);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    let id = PageId::from("pages/Sheet.org");
    let read = store.page(&id).expect("org sheet");
    let mut page = read.doc;
    assert_eq!(page.format, Format::Org);
    assert!(!page.read_only, "canonical Org fixture must be writable");
    let owner = &mut page.blocks[0];
    owner.raw = owner
        .raw
        .replace(
            ":tine.fields: severity=number;occurrence=number;detection=number",
            ":tine.fields: severity=number;OCC=number;detection=number",
        )
        .replace(
            ":tine.formula.rpn: severity * occurrence * detection + if(label == \"occurrence\", formula.occurrence, 0)",
            ":tine.formula.rpn: severity * OCC * detection + if(label == \"occurrence\", formula.occurrence, 0)",
        )
        .replace(":tine.filter: occurrence > 1", ":tine.filter: OCC > 1")
        .replace(
            ":tine.group-by: prop:occurrence",
            ":tine.group-by: prop:OCC",
        )
        .replace(
            ":tine.col-aggregates: prop:occurrence=sum;prop:severity=max",
            ":tine.col-aggregates: prop:OCC=sum;prop:severity=max",
        );
    owner.children[0].raw = owner.children[0].raw.replace(":occurrence: 2", ":OCC: 2");
    host_writer
        .save(
            tine_store::EditKind::ReplacePage,
            &id,
            SaveBase::Existing(read.rev),
            &page,
        )
        .unwrap();

    let disk = std::fs::read_to_string(&path).unwrap();
    assert!(disk.contains(":tine.fields: severity=number;OCC=number;detection=number"));
    assert!(disk.contains(
        ":tine.formula.rpn: severity * OCC * detection + if(label == \"occurrence\", formula.occurrence, 0)"
    ));
    assert!(disk.contains(":tine.filter: OCC > 1"));
    assert!(disk.contains(":tine.group-by: prop:OCC"));
    assert!(disk.contains(":tine.col-aggregates: prop:OCC=sum;prop:severity=max"));
    assert!(disk.contains(":OCC: 2"));
    assert!(!disk.contains("occurrence=number"));
    assert!(!disk.contains("severity * occurrence * detection"));
    assert!(!disk.contains(":tine.filter: occurrence > 1"));
    assert!(!disk.contains("prop:occurrence"));
    assert!(!disk.contains(":occurrence: 2"));
    assert!(
        disk.contains("if(label == \"occurrence\", formula.occurrence, 0)"),
        "string literal and formula member are not field identities"
    );

    store.close();
    let reopened_store = store_at(&root);
    let reopened = reopened_store.page(&id).expect("reparsed org sheet").doc;
    assert_eq!(reopened.format, Format::Org);
    assert!(
        !reopened.read_only,
        "renamed Org bytes must remain writable"
    );
    assert_eq!(reopened.blocks[0].raw, page.blocks[0].raw);
    assert_eq!(
        reopened.blocks[0].children[0].raw,
        page.blocks[0].children[0].raw
    );
    assert!(
        reopened.blocks[0]
            .properties
            .iter()
            .any(|(key, value)| key.eq_ignore_ascii_case("tine.fields")
                && value.contains("OCC=number")),
        "fresh parser recognizes the renamed schema"
    );
    assert!(
        reopened.blocks[0].children[0]
            .properties
            .iter()
            .any(|(key, value)| key.eq_ignore_ascii_case("OCC") && value == "2"),
        "fresh parser recognizes the renamed row property"
    );

    reopened_store.close();
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn save_refuses_to_clobber_external_change() {
    let _integration = crate::integration_lock();
    let root = crate::test_support::fresh_dir("tine-conflict-test-");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    // Production `Store::open` binds the canonical root; the write-target
    // guard compares canonical targets against it. On Windows and macOS the
    // temp dir is not canonical (`\\?\`/8.3 names, `/var` -> `/private/var`).
    let root = std::fs::canonicalize(&root).unwrap();
    let path = root.join("pages").join("N.md");
    std::fs::write(&path, "- one").unwrap();

    let store = std::sync::Arc::new(store_at(&root));
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    let id = PageId::from("pages/N.md");
    // Build the cache (Tine now "knows" N = "- one"), then load it for editing.
    store.whole_graph().unwrap();
    let read = store.page(&id).unwrap();
    let dto = read.doc;

    // An external writer (another app / Syncthing) changes the file.
    crate::test_fixture_io::atomic_write(&path, "- EXTERNAL EDIT").unwrap();

    // Saving the now-stale page must fail with a conflict and NOT overwrite.
    let outcome = host_writer.save(
        tine_store::EditKind::ReplacePage,
        &id,
        tine_store::SaveBase::Existing(read.rev),
        &dto,
    );
    assert!(
        matches!(
            outcome,
            Err(crate::test_host_writer::SaveRefused::Planned(
                tine_store::Why::Conflict { disk: Some(_), .. }
            ))
        ),
        "stale save over an external edit: {outcome:?}"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "- EXTERNAL EDIT");

    // "Keep mine" force-saves over it.
    let (_, disk_rev) = store.read(&id.file(), None).unwrap();
    host_writer
        .save(
            tine_store::EditKind::ReplacePage,
            &id,
            tine_store::SaveBase::Existing(disk_rev),
            &dto,
        )
        .unwrap();
    assert!(std::fs::read_to_string(&path).unwrap().contains("one"));

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn save_conflicts_when_file_deleted_externally() {
    let _integration = crate::integration_lock();
    let root = crate::test_support::fresh_dir("tine-del-");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    // Canonical like production `Store::open` (see save_refuses_to_clobber_external_change).
    let root = std::fs::canonicalize(&root).unwrap();
    let path = root.join("pages").join("N.md");
    std::fs::write(&path, "- one").unwrap();
    let store = std::sync::Arc::new(store_at(&root));
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    let id = PageId::from("pages/N.md");
    store.whole_graph().unwrap(); // warm cache
    let read = store.page(&id).unwrap();

    // The file is deleted on disk (Syncthing / Logseq) after we loaded it.
    std::fs::remove_file(&path).unwrap();

    // Saving must conflict, NOT silently resurrect the deleted note.
    let outcome = host_writer.save(
        tine_store::EditKind::ReplacePage,
        &id,
        tine_store::SaveBase::Existing(read.rev),
        &read.doc,
    );
    assert!(
        matches!(
            outcome,
            Err(crate::test_host_writer::SaveRefused::Planned(
                tine_store::Why::Conflict { disk: None, .. }
            ))
        ),
        "stale save over an external delete: {outcome:?}"
    );
    assert!(
        !path.exists(),
        "deleted file must stay deleted on a conflicting save"
    );
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn load_reflects_external_change_then_save_is_clean() {
    let _integration = crate::integration_lock();
    let root = crate::test_support::fresh_dir("tine-reconcile-");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    let path = root.join("pages").join("N.md");
    std::fs::write(&path, "- one").unwrap();
    let store = store_at(&root);
    let store = std::sync::Arc::new(store);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    let id = PageId::from("pages/N.md");
    let _ = store.whole_graph().unwrap();
    let _ = store.page(&id).unwrap();

    // External writer changes the file; the 3s watcher hasn't run yet.
    std::fs::write(&path, "- TWO external").unwrap();

    // Store::page must serve the NEW content (not the stale cache),
    // and the rev it returns must match disk so a save doesn't spuriously conflict.
    let read = store.page(&id).unwrap();
    assert!(
        read.doc.blocks[0].raw.contains("TWO external"),
        "load reflects external change"
    );
    assert!(matches!(
        host_writer.save(
            tine_store::EditKind::ReplacePage,
            &id,
            SaveBase::Existing(read.rev),
            &read.doc
        ),
        Ok(_)
    ));
    store.close();
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn consecutive_self_saves_do_not_conflict() {
    let _integration = crate::integration_lock();
    // Regression: inserting a SCHEDULED date then deleting it (consecutive saves
    // with no external writer) must not raise a spurious "changed on disk"
    // conflict. Each save returns the new baseline rev, which the next save passes
    // back (exactly what the frontend does) — so our own write is never mistaken
    // for an external edit.
    use tine_index::model::{BlockDto, PageDto};
    use tine_names::PageKind;

    let root = crate::test_support::fresh_dir("tine-selfsave-");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    let store = store_at(&root);
    let store = std::sync::Arc::new(store);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    let mk = |raw: &str| PageDto {
        stamp: None,
        name: "D".into(),
        kind: PageKind::Page,
        title: "D".into(),
        pre_block: None,
        blocks: vec![BlockDto {
            id: "b1".into(),
            raw: raw.into(),
            ..Default::default()
        }],
        rev: None,
        format: Default::default(),
        read_only: false,

        guide: false,
    };
    // 1) date picker inserts a SCHEDULED line (page is new — no baseline yet).
    let id = PageId::from("pages/D.md");
    let r1 = match host_writer.save(
        tine_store::EditKind::ReplacePage,
        &id,
        SaveBase::CreateNew,
        &mk("TODO task\nSCHEDULED: <2026-06-16 Tue>"),
    ) {
        Ok(rev) => rev,
        outcome => panic!("first save failed: {outcome:?}"),
    };
    // 2) user deletes the inserted text — must NOT be read as an external edit.
    let r2 = match host_writer.save(
        tine_store::EditKind::ReplacePage,
        &id,
        SaveBase::Existing(r1),
        &mk("TODO task"),
    ) {
        Ok(rev) => rev,
        outcome => panic!("second save failed: {outcome:?}"),
    };
    // 3) and a further edit still saves cleanly.
    host_writer
        .save(
            tine_store::EditKind::ReplacePage,
            &id,
            SaveBase::Existing(r2),
            &mk("TODO task edited"),
        )
        .unwrap();
    assert!(std::fs::read_to_string(root.join("pages").join("D.md"))
        .unwrap()
        .contains("edited"));

    store.close();
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn noop_save_does_not_bump_cache_generation() {
    let _integration = crate::integration_lock();
    // A save whose serialized bytes match disk (focus/blur, forced flush of an
    // unchanged page) must NOT bump cache_gen — that key invalidates every
    // memoized query/backlink/derived result, so a no-op re-save would force a
    // whole-graph requery on every open dashboard. A real edit still bumps it.
    use tine_index::model::{BlockDto, PageDto};
    use tine_names::PageKind;

    let root = crate::test_support::fresh_dir("tine-noopgen-");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    let store = store_at(&root);
    let store = std::sync::Arc::new(store);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    let _ = store.whole_graph().unwrap();
    let mk = |raw: &str| PageDto {
        stamp: None,
        name: "N".into(),
        kind: PageKind::Page,
        title: "N".into(),
        pre_block: None,
        blocks: vec![BlockDto {
            id: "b1".into(),
            raw: raw.into(),
            ..Default::default()
        }],
        rev: None,
        format: Default::default(),
        read_only: false,

        guide: false,
    };
    let id = PageId::from("pages/N.md");
    let r1 = match host_writer.save(
        tine_store::EditKind::ReplacePage,
        &id,
        SaveBase::CreateNew,
        &mk("hello"),
    ) {
        Ok(rev) => rev,
        outcome => panic!("first save failed: {outcome:?}"),
    };
    let rev1 = store.whole_graph().unwrap().rev();
    // Re-save byte-identical content (no-op) with the returned baseline.
    let r2 = match host_writer.save(
        tine_store::EditKind::ReplacePage,
        &id,
        SaveBase::Existing(r1.clone()),
        &mk("hello"),
    ) {
        Ok(rev) => rev,
        outcome => panic!("unchanged save failed: {outcome:?}"),
    };
    assert_eq!(r1, r2, "rev must be stable across a no-op save");
    assert_eq!(
        store.whole_graph().unwrap().rev(),
        rev1,
        "no-op save must not publish a new graph view"
    );
    // A real edit DOES bump it.
    host_writer
        .save(
            tine_store::EditKind::ReplacePage,
            &id,
            SaveBase::Existing(r2),
            &mk("hello world"),
        )
        .unwrap();
    assert!(
        store.whole_graph().unwrap().rev() > rev1,
        "a real edit must publish a new graph view"
    );

    store.close();
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn self_write_marker_does_not_outlive_its_save() {
    let _integration = crate::integration_lock();
    // The self-write marker only covers the rename→cache_upsert window and is
    // dropped by the writer once the write is published, so it can't linger and
    // later suppress a REAL external change that restores Tine's earlier bytes
    // (a delete+recreate). Before this fix, the stale marker made
    // the recreate look like our own write and it was silently dropped.
    use tine_index::model::{BlockDto, PageDto};
    use tine_names::PageKind;

    let root = crate::test_support::fresh_dir("tine-marker-life-");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    let store = store_at(&root);
    let store = std::sync::Arc::new(store);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    let _ = store.whole_graph().unwrap();
    let page = PageDto {
        stamp: None,
        name: "C".into(),
        kind: PageKind::Page,
        title: "C".into(),
        pre_block: None,
        blocks: vec![BlockDto {
            id: "b1".into(),
            raw: "noted".into(),
            ..Default::default()
        }],
        rev: None,
        format: Default::default(),
        read_only: false,

        guide: false,
    };
    let id = PageId::from("pages/C.md");
    host_writer
        .save(
            tine_store::EditKind::ReplacePage,
            &id,
            SaveBase::CreateNew,
            &page,
        )
        .unwrap();
    let path = root.join("pages").join("C.md");
    let saved_bytes = std::fs::read(&path).unwrap();
    let saved_rev = store.whole_graph().unwrap().rev();
    std::fs::remove_file(&path).unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    // The page's host publishes what it observes, on its own thread.
    assert!(host_writer.quiesce_for_tests(std::time::Duration::from_secs(20)));
    let removed_rev = store.whole_graph().unwrap().rev();
    assert!(removed_rev > saved_rev, "page deletion must be published");
    assert!(matches!(
        store.page(&id),
        Err(tine_store::StoreError::NotFound(_))
    ));
    std::fs::write(&path, saved_bytes).unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    assert!(
        store.whole_graph().unwrap().rev() > removed_rev,
        "a stale self-write marker must not suppress the page reappearing"
    );
    assert_eq!(store.page(&id).unwrap().doc.blocks[0].raw, "noted");

    store.close();
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn disk_rev_fast_path_is_fresh_and_detects_external_change() {
    let _integration = crate::integration_lock();
    // B1: an unchanged file syncs to a no-op via the disk_rev fast-path (no
    // reparse), but a genuine external edit is still detected — the rev must
    // never mask a change, and the served content must update.
    use tine_index::model::{BlockDto, PageDto};
    use tine_names::PageKind;

    let root = crate::test_support::fresh_dir("tine-diskrev-");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    let store = store_at(&root);
    let store = std::sync::Arc::new(store);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    let _ = store.whole_graph().unwrap();
    let page = PageDto {
        stamp: None,
        name: "R".into(),
        kind: PageKind::Page,
        title: "R".into(),
        pre_block: None,
        blocks: vec![BlockDto {
            id: "b1".into(),
            raw: "alpha".into(),
            ..Default::default()
        }],
        rev: None,
        format: Default::default(),
        read_only: false,

        guide: false,
    };
    let id = PageId::from("pages/R.md");
    host_writer
        .save(
            tine_store::EditKind::ReplacePage,
            &id,
            SaveBase::CreateNew,
            &page,
        )
        .unwrap();
    let path = root.join("pages").join("R.md");
    let saved = store.whole_graph().unwrap().rev();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    assert_eq!(
        store.whole_graph().unwrap().rev(),
        saved,
        "unchanged save → suppressed via disk_rev fast-path"
    );
    store.refresh(tine_store::Depth::Stamps).unwrap();
    assert_eq!(
        store.whole_graph().unwrap().rev(),
        saved,
        "still unchanged → disk_rev fast-path again"
    );

    // A real external edit must still be detected (not masked by disk_revs).
    std::fs::write(&path, "- beta\n").unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    assert!(host_writer.quiesce_for_tests(std::time::Duration::from_secs(20)));
    assert!(
        store.whole_graph().unwrap().rev() > saved,
        "external change detected despite disk_revs entry"
    );
    assert_eq!(store.page(&id).unwrap().doc.name, "R");
    // The cache now serves the new content (load_page goes through sync_file_content).
    let dto = store.page(&id).unwrap().doc;
    assert!(
        dto.blocks.iter().any(|b| b.raw.contains("beta")),
        "served stale after external edit"
    );

    store.close();
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn self_write_is_not_reported_as_external_change() {
    let _integration = crate::integration_lock();
    // Regression for the false "changed on disk" conflict seen during normal
    // typing (no external writer): a watcher poll after Tine's own save must not
    // report a false external change. Post-save, disk_revs reflects the write and
    // suppresses the poll (the short-lived marker covers only the in-flight
    // window). Uses the multi-line `> quote` shape that surfaced the original bug.
    use tine_index::model::{BlockDto, PageDto};
    use tine_names::PageKind;

    let root = crate::test_support::fresh_dir("tine-selfwrite-");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    let store = store_at(&root);
    let store = std::sync::Arc::new(store);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    let _ = store.whole_graph().unwrap();

    let path = root.join("pages").join("W.md");
    let page = PageDto {
        stamp: None,
        name: "W".into(),
        kind: PageKind::Page,
        title: "W".into(),
        pre_block: None,
        blocks: vec![BlockDto {
            id: "b1".into(),
            raw: "hello\n> quote".into(),
            ..Default::default()
        }],
        rev: None,
        format: Default::default(),
        read_only: false,

        guide: false,
    };
    let id = PageId::from("pages/W.md");
    host_writer
        .save(
            tine_store::EditKind::ReplacePage,
            &id,
            SaveBase::CreateNew,
            &page,
        )
        .unwrap();
    assert!(std::fs::read_to_string(&path).unwrap().contains("hello"));

    // A watcher poll right after our own save must emit nothing.
    let saved = store.whole_graph().unwrap().rev();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    assert_eq!(
        store.whole_graph().unwrap().rev(),
        saved,
        "Tine's own save must not be reported as an external change"
    );

    store.close();
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn rename_page_moves_file_and_updates_refs() {
    let _integration = crate::integration_lock();
    let root = crate::test_support::fresh_dir("tine-rename-test-");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    std::fs::create_dir_all(root.join("journals")).unwrap();
    std::fs::write(root.join("pages").join("Old Name.md"), "- the page body\n").unwrap();
    std::fs::write(
        root.join("pages").join("Other.md"),
        "- see [[Old Name]] and #[[Old Name]]\n",
    )
    .unwrap();
    std::fs::write(
        root.join("journals").join("2026_06_15.md"),
        "- ref [[Old Name]]\n",
    )
    .unwrap();

    hosted(
        &Arc::new(Store::open(&root, Default::default()).unwrap().0),
        |store, host| pages::rename_page_expected(store, host, "Old Name", "New Name", None),
    )
    .unwrap();

    // File moved.
    assert!(!root.join("pages").join("Old Name.md").exists());
    assert!(root.join("pages").join("New Name.md").exists());
    // References rewritten everywhere.
    let other = std::fs::read_to_string(root.join("pages").join("Other.md")).unwrap();
    assert!(other.contains("[[New Name]]"), "{other}");
    assert!(other.contains("#[[New Name]]"), "{other}");
    assert!(!other.contains("Old Name"), "{other}");
    let journal = std::fs::read_to_string(root.join("journals").join("2026_06_15.md")).unwrap();
    assert!(journal.contains("[[New Name]]"));

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn rename_cascades_namespace_and_rewrites_self_refs() {
    let _integration = crate::integration_lock();
    // F2 (namespace cascade) + F3 (self-refs): renaming `Proj` must move every
    // `Proj/*` page to `Renamed/*`, rewrite refs to all of them everywhere, and
    // rewrite the renamed pages' OWN refs.
    let root = crate::test_support::fresh_dir("tine-ns-rename-");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    std::fs::create_dir_all(root.join("journals")).unwrap();
    std::fs::create_dir_all(root.join("logseq")).unwrap();
    // These namespace pages use the `___` separator, so the graph must be pinned
    // to :triple-lowbar (the modern format) — otherwise (legacy default) `___`
    // isn't a separator and the cascade wouldn't see them as `Proj/*` children.
    std::fs::write(
        root.join("logseq").join("config.edn"),
        "{:file/name-format :triple-lowbar}\n",
    )
    .unwrap();
    std::fs::write(
        root.join("pages").join("Proj.md"),
        "- root, see [[Proj]] self\n",
    )
    .unwrap();
    std::fs::write(
        root.join("pages").join("Proj___Child.md"),
        "- child of [[Proj]]\n",
    )
    .unwrap();
    std::fs::write(
        root.join("pages").join("Proj___Child___Deep.md"),
        "- deep\n",
    )
    .unwrap();
    std::fs::write(
        root.join("pages").join("Other.md"),
        "- [[Proj]] and [[Proj/Child]]\n",
    )
    .unwrap();
    std::fs::write(
        root.join("journals").join("2026_06_15.md"),
        "- note [[Proj/Child/Deep]]\n",
    )
    .unwrap();

    hosted(
        &Arc::new(Store::open(&root, Default::default()).unwrap().0),
        |store, host| pages::rename_page_expected(store, host, "Proj", "Renamed", None),
    )
    .unwrap();

    let p = root.join("pages");
    // Subtree moved.
    assert!(!p.join("Proj.md").exists());
    assert!(!p.join("Proj___Child.md").exists());
    assert!(!p.join("Proj___Child___Deep.md").exists());
    assert!(p.join("Renamed.md").exists());
    assert!(p.join("Renamed___Child.md").exists());
    assert!(p.join("Renamed___Child___Deep.md").exists());
    // F3: the renamed page's own self-ref rewritten.
    let renamed = std::fs::read_to_string(p.join("Renamed.md")).unwrap();
    assert!(renamed.contains("[[Renamed]]"), "self-ref: {renamed}");
    // Child's ref to its parent rewritten.
    let child = std::fs::read_to_string(p.join("Renamed___Child.md")).unwrap();
    assert!(child.contains("[[Renamed]]"), "child→parent ref: {child}");
    // Refs everywhere rewritten, parent and namespaced child both.
    let other = std::fs::read_to_string(p.join("Other.md")).unwrap();
    assert!(
        other.contains("[[Renamed]]") && other.contains("[[Renamed/Child]]"),
        "{other}"
    );
    assert!(!other.contains("Proj"), "{other}");
    let journal = std::fs::read_to_string(root.join("journals").join("2026_06_15.md")).unwrap();
    assert!(journal.contains("[[Renamed/Child/Deep]]"), "{journal}");

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn legacy_namespace_file_round_trips() {
    let _integration = crate::integration_lock();
    // No :file/name-format ⇒ legacy (OG's default). A `%2F`-encoded namespace
    // file (what OG writes on a legacy graph) must be discoverable under its
    // slashed name and save back to the SAME file — never silently forked into a
    // `___` twin. This is the G1/G2 fix: Tine used to always use/expect `___`.
    let root = crate::test_support::fresh_dir("tine-ns-legacy-");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    std::fs::create_dir_all(root.join("journals")).unwrap();
    std::fs::write(
        root.join("pages").join("math%2Falgebra.md"),
        "- legacy ns page\n",
    )
    .unwrap();

    let store = store_at(&root);
    let store = std::sync::Arc::new(store);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    // Discoverable under the decoded, slashed name.
    let id = store
        .whole_graph()
        .unwrap()
        .resolve(&tine_names::persisted(
            "math/algebra",
            tine_names::PageKind::Page,
        ))
        .claimant()
        .expect("legacy %2F file should resolve under its slashed name")
        .clone();
    let read = store.page(&id).unwrap();
    assert_eq!(read.doc.name, "math/algebra");
    // An edited save round-trips to the SAME file; no `___` twin appears.
    assert!(matches!(
        host_writer.save(
            tine_store::EditKind::ReplacePage,
            &id,
            SaveBase::Existing(read.rev),
            &read.doc
        ),
        Ok(_)
    ));
    assert!(root.join("pages").join("math%2Falgebra.md").exists());
    assert!(
        !root.join("pages").join("math___algebra.md").exists(),
        "must not fork a triple-lowbar twin"
    );

    store.close();
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn rename_rewrites_bare_tags_property() {
    let _integration = crate::integration_lock();
    // F1: a page referencing the renamed page only through a bare `tags::` value
    // (no inline [[..]]) must have that value rewritten; siblings preserved.
    let root = crate::test_support::fresh_dir("tine-tags-rename-");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    std::fs::create_dir_all(root.join("journals")).unwrap();
    std::fs::write(root.join("pages").join("Old.md"), "- old page body\n").unwrap();
    std::fs::write(
        root.join("pages").join("Note.md"),
        "tags:: Old, keep\n\n- body\n",
    )
    .unwrap();

    hosted(
        &Arc::new(Store::open(&root, Default::default()).unwrap().0),
        |store, host| pages::rename_page_expected(store, host, "Old", "New", None),
    )
    .unwrap();

    assert!(!root.join("pages").join("Old.md").exists());
    assert!(root.join("pages").join("New.md").exists());
    let note = std::fs::read_to_string(root.join("pages").join("Note.md")).unwrap();
    assert!(
        note.contains("tags:: New, keep"),
        "bare tag rewritten + sibling kept: {note}"
    );
    assert!(!note.contains("Old"), "{note}");

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn rename_aborts_on_target_collision_without_changes() {
    let _integration = crate::integration_lock();
    // Renaming onto an existing page name aborts with NO change (Tine doesn't
    // merge). Both files must be byte-identical afterwards.
    let root = crate::test_support::fresh_dir("tine-collide-rename-");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    std::fs::create_dir_all(root.join("journals")).unwrap();
    std::fs::write(root.join("pages").join("A.md"), "- a body [[B]]\n").unwrap();
    std::fs::write(root.join("pages").join("B.md"), "- b body\n").unwrap();

    assert!(
        hosted(
            &Arc::new(Store::open(&root, Default::default()).unwrap().0),
            |store, host| pages::rename_page_expected(store, host, "A", "B", None)
        )
        .is_err(),
        "rename onto existing page must fail"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("pages").join("A.md")).unwrap(),
        "- a body [[B]]\n"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("pages").join("B.md")).unwrap(),
        "- b body\n"
    );

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn rename_ref_only_page_rewrites_refs_without_a_file() {
    let _integration = crate::integration_lock();
    // A page that exists only via references (no file of its own) still has its
    // refs rewritten across the graph.
    let root = crate::test_support::fresh_dir("tine-refonly-rename-");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    std::fs::create_dir_all(root.join("journals")).unwrap();
    std::fs::write(
        root.join("pages").join("Ref.md"),
        "- mentions [[Ghost]] here\n",
    )
    .unwrap();

    hosted(
        &Arc::new(Store::open(&root, Default::default()).unwrap().0),
        |store, host| pages::rename_page_expected(store, host, "Ghost", "Spirit", None),
    )
    .unwrap();

    assert!(!root.join("pages").join("Ghost.md").exists());
    let r = std::fs::read_to_string(root.join("pages").join("Ref.md")).unwrap();
    assert!(r.contains("[[Spirit]]") && !r.contains("Ghost"), "{r}");

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn rename_superstring_rewrites_journal_and_nonjournal_refs() {
    let _integration = crate::integration_lock();
    // Regression for the reported case: the new name CONTAINS the old name, and
    // the old name is referenced from BOTH a non-journal page and a journal, with
    // the cache already warm + a backlinks query run first (as in live use).
    let root = crate::test_support::fresh_dir("tine-rename-ss-");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    std::fs::create_dir_all(root.join("journals")).unwrap();
    std::fs::write(root.join("pages").join("Testtest.md"), "- the page\n").unwrap();
    std::fs::write(
        root.join("pages").join("MyPage.md"),
        "- see [[Testtest]] here\n",
    )
    .unwrap();
    std::fs::write(
        root.join("journals").join("2026_06_15.md"),
        "- ref [[Testtest]]\n",
    )
    .unwrap();

    let store = std::sync::Arc::new(Store::open(&root, Default::default()).unwrap().0);
    let _ = store.whole_graph().unwrap().backlinks("Testtest").unwrap();

    hosted(&store, |store, host| {
        pages::rename_page_expected(store, host, "Testtest", "TesttestTest", None)
    })
    .unwrap();

    let my = std::fs::read_to_string(root.join("pages").join("MyPage.md")).unwrap();
    let jr = std::fs::read_to_string(root.join("journals").join("2026_06_15.md")).unwrap();
    assert!(
        my.contains("[[TesttestTest]]") && !my.contains("[[Testtest]]"),
        "non-journal: {my}"
    );
    assert!(jr.contains("[[TesttestTest]]"), "journal: {jr}");
    let bl = store
        .whole_graph()
        .unwrap()
        .backlinks("TesttestTest")
        .unwrap();
    let after: Vec<&str> = bl.iter().map(|x| x.page.as_str()).collect();
    assert!(
        after.contains(&"MyPage"),
        "backlinks miss non-journal: {after:?}"
    );
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn rename_rewrites_nested_ref_in_open_page() {
    let _integration = crate::integration_lock();
    // Mirror the reported "Tine" page: a NESTED ref (sub-bullet) with a block
    // id::, the page already LOADED (open/pinned), cache warm + backlinks queried.
    let root = crate::test_support::fresh_dir("tine-rename-nested-");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    std::fs::create_dir_all(root.join("journals")).unwrap();
    std::fs::write(root.join("pages").join("Testtest.md"), "- the page\n").unwrap();
    std::fs::write(
        root.join("pages").join("Tine.md"),
        "- Tine notes\n\t- see [[Testtest]] in a sub-bullet\n\t  id:: 1111aaaa-bbbb-cccc-dddd-eeeeeeeeeeee\n",
    )
    .unwrap();
    std::fs::write(
        root.join("journals").join("2026_06_15.md"),
        "- ref [[Testtest]]\n",
    )
    .unwrap();

    let store = std::sync::Arc::new(Store::open(&root, Default::default()).unwrap().0);
    let _ = store.page(&PageId::from("pages/Tine.md")).unwrap();
    let _ = store.whole_graph().unwrap().backlinks("Testtest").unwrap();

    hosted(&store, |store, host| {
        pages::rename_page_expected(store, host, "Testtest", "TesttestTest", None)
    })
    .unwrap();

    let tine = std::fs::read_to_string(root.join("pages").join("Tine.md")).unwrap();
    assert!(
        tine.contains("[[TesttestTest]]"),
        "nested ref NOT rewritten: {tine:?}"
    );
    assert!(!tine.contains("[[Testtest]]"), "old ref remains: {tine:?}");
    let bl = store
        .whole_graph()
        .unwrap()
        .backlinks("TesttestTest")
        .unwrap();
    let pages: Vec<&str> = bl.iter().map(|x| x.page.as_str()).collect();
    assert!(pages.contains(&"Tine"), "backlinks miss Tine: {pages:?}");
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn resolve_sync_conflict_merges_and_trashes() {
    let _integration = crate::integration_lock();
    use std::collections::HashMap;
    let root = crate::test_support::fresh_dir("tine-resolveconflict-");
    std::fs::create_dir_all(root.join("journals")).unwrap();
    let pages = root.join("pages");
    std::fs::create_dir_all(&pages).unwrap();
    let winner = "- alpha\n- beta line here\n  id:: aaaaaaaa-0000-0000-0000-0000000000b0\n";
    std::fs::write(pages.join("Foo.md"), winner).unwrap();
    let conflict = "- alpha\n- beta line there\n  id:: aaaaaaaa-0000-0000-0000-0000000000b0\n- extra from other device\n";
    let conflict_name = "Foo.sync-conflict-20260705-120000-ABCDEFG.md";
    std::fs::write(pages.join(conflict_name), conflict).unwrap();

    let store = std::sync::Arc::new(Store::open(&root, Default::default()).unwrap().0);
    let host = crate::test_fixture_io::test_host(&store);
    let win_rel = "pages/Foo.md";
    let conf_rel = format!("pages/{conflict_name}");

    // Diff to discover the row ids.
    let diff = conflicts::sync_conflict_diff(&store, win_rel, &conf_rel, &[])
        .unwrap()
        .expect("a diff");
    let modified = diff
        .rows
        .iter()
        .find(|r| format!("{:?}", r.kind) == "Modified")
        .expect("modified row");
    let removed = diff
        .rows
        .iter()
        .find(|r| format!("{:?}", r.kind) == "Removed")
        .expect("removed row");

    assert_eq!(diff.base_rev, content_rev(winner));
    // Guard: decisions from the diff must not apply after the winner changes.
    let changed_winner = winner.replace("beta line here", "beta line NEW!");
    crate::test_fixture_io::atomic_write(pages.join("Foo.md"), &changed_winner).unwrap();
    let err = conflicts::resolve_sync_conflict(
        &store,
        &host,
        win_rel,
        &conf_rel,
        &HashMap::new(),
        &diff.base_rev,
        &diff.conflict_rev,
        None,
        &[],
        "union",
    )
    .unwrap_err();
    assert_eq!(
        err.kind(),
        std::io::ErrorKind::AlreadyExists,
        "stale base_rev should conflict"
    );
    assert_eq!(
        std::fs::read_to_string(pages.join("Foo.md")).unwrap(),
        changed_winner,
        "winner untouched on guard"
    );
    crate::test_fixture_io::atomic_write(pages.join("Foo.md"), winner).unwrap();

    // The conflict side is revision-bound too. Otherwise decisions aligned to
    // an old copy could silently merge after a sync tool rewrites that copy.
    let changed_conflict = conflict.replace("beta line there", "beta line LATER");
    crate::test_fixture_io::atomic_write(pages.join(conflict_name), &changed_conflict).unwrap();
    let err = conflicts::resolve_sync_conflict(
        &store,
        &host,
        win_rel,
        &conf_rel,
        &HashMap::new(),
        &diff.base_rev,
        &diff.conflict_rev,
        None,
        &[],
        "union",
    )
    .unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(
        std::fs::read_to_string(pages.join(conflict_name)).unwrap(),
        changed_conflict
    );
    assert_eq!(
        std::fs::read_to_string(pages.join("Foo.md")).unwrap(),
        winner
    );
    crate::test_fixture_io::atomic_write(pages.join(conflict_name), conflict).unwrap();

    // Resolve: take theirs for the modified block, pull in the removed one.
    let decisions = HashMap::from([
        (modified.id.clone(), "theirs".to_string()),
        (removed.id.clone(), "theirs".to_string()),
    ]);
    let base = content_rev(winner);
    let conflict_rev = content_rev(conflict);
    conflicts::resolve_sync_conflict(
        &store,
        &host,
        win_rel,
        &conf_rel,
        &decisions,
        &base,
        &conflict_rev,
        None,
        &[],
        "union",
    )
    .unwrap();

    let merged = std::fs::read_to_string(pages.join("Foo.md")).unwrap();
    assert!(merged.contains("beta line there"), "merged: {merged:?}");
    assert!(
        !merged.contains("beta line here"),
        "old winner text remains: {merged:?}"
    );
    assert!(
        merged.contains("extra from other device"),
        "removed block not pulled in: {merged:?}"
    );

    // Conflict copy is gone from pages/ and from the conflicts list, and lives in trash.
    assert!(
        !pages.join(conflict_name).exists(),
        "conflict copy not moved"
    );
    assert!(
        conflicts::list_sync_conflicts(&store).unwrap().is_empty(),
        "conflict still listed"
    );
    let trash = root.join("logseq").join(".recycle");
    let trashed: Vec<_> = std::fs::read_dir(&trash).unwrap().flatten().collect();
    assert!(
        trashed
            .iter()
            .any(|e| e.file_name().to_string_lossy().contains("sync-conflict")),
        "conflict copy not in trash: {trashed:?}"
    );

    drop(host);
    std::fs::remove_dir_all(&root).ok();
}
