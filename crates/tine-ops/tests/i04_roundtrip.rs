use crate::test_host_writer::HostWriter;
use std::fs;
use std::path::Path;
use tine_base::format::Format;
use tine_index::model::{BlockDto, PageDto};
use tine_names::{PageId, PageKind};
use tine_ops::pages;
use tine_pagehost::RestoreFile;
use tine_store::{Area, SaveBase, Store};

const CLIENT_FIXTURES: &str = "../tine-graph-features/tests/fixtures";

#[test]
fn merge_source_preamble_survives_in_lsdoc_tree() {
    let _integration_guard = crate::integration_lock();
    let root = crate::test_support::fresh_dir("tine-i04-merge-");
    for area in ["pages", "journals", "assets", "logseq"] {
        fs::create_dir_all(root.join(area)).unwrap();
    }
    fs::write(
        root.join("pages/src.md"),
        b"alias:: Source\nfree text\n- moved\n",
    )
    .unwrap();
    fs::write(root.join("pages/dst.md"), b"alias:: Destination\n- kept\n").unwrap();
    let store = std::sync::Arc::new(Store::open(&root, Default::default()).unwrap().0);
    let host = crate::test_host(&store);
    pages::merge_pages(&store, &host, "pages/src.md", "pages/dst.md").unwrap();
    drop(host);
    let bytes = fs::read_to_string(root.join("pages/dst.md")).unwrap();
    let projection = lsdoc::parse_format(&bytes, "md");
    let tree = serde_json::to_string(&projection).unwrap();
    assert!(projection.blocks.len() >= 2 && tree.contains("free text") && tree.contains("moved"),
        "I-4: merged free-text preamble and blocks must be Logseq-readable; exemplar pages::merge_pages: {tree}");
    assert!(bytes.starts_with("alias:: Destination, Source\n"),
        "I-4: merged aliases are united in the survivor header, as OG merge-pages!; exemplar pages::merge_pages");
    drop(store);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn emitted_fixture_corpus_is_accepted_by_lsdoc() {
    let _integration_guard = crate::integration_lock();
    // The client tests pin these bytes after exercising each producer. Parse
    // the same artifacts independently through the Logseq-compatible oracle.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(CLIENT_FIXTURES);
    for (emitter, rel, format) in [
        ("merge", "page_merge_delete_and_rescue_match_legacy_bytes/merge/pages/dst.md", "md"),
        ("rename", "page_rename_matches_legacy_for_refs_namespace_alias_and_title/simple/pages/Next Name.md", "md"),
        ("conflict resolve", "conflict_clients_match_legacy_values_and_disk_bytes/resolved_conflict/pages/Foo.md", "md"),
        ("PDF notes", "old_vs_new_matrix_on_identical_fixtures/first_highlight_notes/pages/hls__paper.md", "md"),
        ("Org merge", "org_merge_and_binary_rescue_match_legacy/org_merge/pages/dst.org", "org"),
    ] {
        let bytes = fs::read_to_string(root.join(rel)).unwrap();
        let parsed = lsdoc::parse_format(&bytes, format);
        assert!(!parsed.blocks.is_empty(),
            "I-4: {emitter} output must parse as Logseq blocks; exemplar store_save.rs:293; fixture {rel}");
        let json = serde_json::to_string(&parsed).unwrap();
        assert!(!json.is_empty(),
            "I-4: {emitter} output must project to a Logseq tree; exemplar store_save.rs:293; fixture {rel}");
    }
    // The Guide seed writes the bundled template bytes unchanged (pinned by
    // client.rs), so the templates themselves are the emitted artifact.
    let welcome = tine_ops::guide::GUIDE_TEMPLATES
        .iter()
        .find(|template| template.title == "Welcome to Tine")
        .expect("the Welcome page is bundled");
    let parsed = lsdoc::parse_format(welcome.markdown, "md");
    assert!(!parsed.blocks.is_empty(),
        "I-4: guide output must parse as Logseq blocks; exemplar store_save.rs:293; template Welcome to Tine");
}

#[test]
fn save_and_restore_emit_parseable_page_trees() {
    let _integration_guard = crate::integration_lock();
    let root = crate::test_support::fresh_dir("tine-i04-save-restore-");
    for area in ["pages", "journals", "assets", "logseq"] {
        fs::create_dir_all(root.join(area)).unwrap();
    }
    let store = std::sync::Arc::new(Store::open(&root, Default::default()).unwrap().0);
    let id = PageId::from("pages/Saved.md");
    let page = PageDto {
        stamp: None,
        name: "Saved".into(),
        title: "Saved".into(),
        kind: PageKind::Page,
        format: Format::Md,
        blocks: vec![BlockDto {
            raw: "saved body [[Target]]".into(),
            ..Default::default()
        }],
        pre_block: Some("alias:: Saved alias".into()),
        rev: None,
        read_only: false,
        guide: false,
    };
    HostWriter::for_store(&store)
        .save(
            tine_store::EditKind::ReplacePage,
            &id,
            SaveBase::CreateNew,
            &page,
        )
        .unwrap();
    let saved = fs::read_to_string(root.join("pages/Saved.md")).unwrap();
    let parsed = lsdoc::parse_format(&saved, "md");
    assert!(!parsed.blocks.is_empty() && parsed.refs.page.contains(&"Target".into()),
        "I-4: saved page must preserve block structure and reference identity in lsdoc; exemplar store_save.rs:293");

    let snapshot = root.join("snapshot.md");
    fs::write(&snapshot, b"title:: Restored\n- restored body [[Saved]]\n").unwrap();
    tine_pagehost::PageHost::restore(
        tine_store::EditKind::ReplacePage,
        &store,
        vec![RestoreFile {
            area: Area::Pages,
            rel: "Restored.md".into(),
            bytes: fs::read(&snapshot).unwrap(),
        }],
        None,
    )
    .unwrap();
    let restored = fs::read_to_string(root.join("pages/Restored.md")).unwrap();
    let parsed = lsdoc::parse_format(&restored, "md");
    assert!(!parsed.blocks.is_empty() && parsed.refs.page.contains(&"Saved".into()),
        "I-4: restored raw page must keep Logseq block and reference semantics; exemplar PageHost::restore");
    drop(store);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn config_and_pdf_sidecar_fixtures_remain_edn() {
    let _integration_guard = crate::integration_lock();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(CLIENT_FIXTURES);
    for (emitter, rel) in [
        (
            "config",
            "config_setters_match_legacy_values_and_bytes/workflow_typical/logseq/config.edn",
        ),
        (
            "PDF sidecar",
            "old_vs_new_matrix_on_identical_fixtures/first_highlight/assets/paper.edn",
        ),
    ] {
        let text = fs::read_to_string(root.join(rel)).unwrap();
        assert!(tine_base::edn::parse(&text).is_some(),
            "I-4: {emitter} fixture must remain Logseq-readable EDN; exemplar store_save.rs:293; fixture {rel}");
    }
}
