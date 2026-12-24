//! Port of master 69e0a885ddf9 + 69525c055f0b (GH #543): creating a page by
//! name refuses, naming the file, when a page file Tine cannot read could be
//! that page. Threat scenario `DIRECT-REF-CREATE-UNREADABLE-OWNER`
//! (docs/storage-contract.md): sync delivery, an interrupted external write or
//! malformed imported Markdown/Org leaves a file whose effective name is
//! unknown; a second file for that name would give one name two owners once
//! the bad file is repaired.

use std::fs;
use std::path::PathBuf;
use tine_engine::transaction::WriteEngine;

use tine_base::format::Format;
use tine_index::model::{BlockDto, PageDto};
use tine_names::{PageId, PageKind};
use tine_store::{OpenOptions, SaveBase, Store, WatchMode};

fn graph(files: &[(&str, &[u8])]) -> (PathBuf, std::sync::Arc<Store>) {
    let root = crate::test_support::fresh_dir("tine-og-create-unreadable-");
    for dir in ["pages", "journals", "logseq"] {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
    for (rel, bytes) in files {
        fs::write(root.join(rel), bytes).unwrap();
    }
    let store = std::sync::Arc::new(
        Store::open(
            &root,
            OpenOptions {
                watch: WatchMode::Poll,
                ..Default::default()
            },
        )
        .unwrap()
        .0,
    );
    store.whole_graph().unwrap();
    (root, store)
}

fn doc(name: &str) -> PageDto {
    PageDto {
        stamp: None,
        name: name.into(),
        kind: PageKind::Page,
        title: name.into(),
        pre_block: None,
        blocks: vec![BlockDto {
            id: "b".into(),
            raw: "new page".into(),
            ..Default::default()
        }],
        rev: None,
        format: Format::Md,
        read_only: false,
        guide: false,
    }
}

/// The user's path: resolve the name, then save the proposed id as CreateNew.
fn create_by_name(
    store: &std::sync::Arc<Store>,
    name: &str,
) -> (
    PageId,
    Result<tine_store::FileRev, crate::test_host_writer::SaveRefused>,
) {
    let id = store
        .whole_graph()
        .unwrap()
        .resolve(&tine_names::persisted(name, tine_names::PageKind::Page))
        .proposal()
        .unwrap_or_else(|| panic!("{name} should resolve as absent"))
        .path()
        .clone();
    let outcome = crate::test_host_writer::HostWriter::start(store).save(
        tine_store::EditKind::CreatePage,
        &id,
        SaveBase::CreateNew,
        &doc(name),
    );
    (id, outcome)
}

// A Latin-1 property line inside the preamble makes the file undecodable
// before its name is settled, so its effective name is unknown; its bytes still
// say `title:: Target`.
const UNREADABLE_TARGET: &[u8] = b"title:: Target\ntags:: caf\xe9\n\n- body\n";

#[test]
fn create_refuses_a_name_an_unreadable_file_could_own_and_names_the_file() {
    let _integration_guard = crate::test_transactions::integration_lock();
    let (root, store) = graph(&[("pages/Other.md", UNREADABLE_TARGET)]);
    assert!(
        store
            .whole_graph()
            .unwrap()
            .unreadable_files()
            .iter()
            .any(|(id, _)| id.as_str() == "pages/Other.md"),
        "precondition: Other.md is unreadable"
    );
    let (id, outcome) = create_by_name(&store, "Target");
    match &outcome {
        Err(crate::test_host_writer::SaveRefused::Planned(tine_store::Why::Refused(
            tine_store::Refusal::UnreadableOwner { file },
        ))) => assert_eq!(
            file.as_str(),
            "pages/Other.md",
            "the refusal names the unreadable file"
        ),
        other => panic!("creating Target must be refused, got {other:?}"),
    }
    assert!(
        !root.join(id.file().as_str()).exists(),
        "no second file claims Target"
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn an_unreadable_file_blocks_only_names_it_could_be() {
    let _integration_guard = crate::test_transactions::integration_lock();
    let (root, store) = graph(&[("pages/Other.md", UNREADABLE_TARGET)]);
    let (id, outcome) = create_by_name(&store, "Unrelated");
    assert!(
        outcome.is_ok(),
        "a name the unreadable file cannot be is created: {outcome:?}"
    );
    assert!(root.join(id.file().as_str()).exists());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_repaired_file_no_longer_blocks_its_name() {
    let _integration_guard = crate::test_transactions::integration_lock();
    let (root, store) = graph(&[("pages/Other.md", UNREADABLE_TARGET)]);
    fs::write(
        root.join("pages/Other.md"),
        b"title:: Target\ntags:: cafe\n\n- body\n",
    )
    .unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    // Now readable: Target exists and resolves to Other.md.
    assert!(store
        .whole_graph()
        .unwrap()
        .resolve(&tine_names::persisted("Target", tine_names::PageKind::Page))
        .is_existing());
    let (_, outcome) = create_by_name(&store, "Fresh");
    assert!(outcome.is_ok(), "{outcome:?}");
    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_parser_rejected_file_with_a_readable_title_blocks_only_that_title() {
    let _integration_guard = crate::test_transactions::integration_lock();
    // Too deep for the parser, but the preamble still names the page, so a
    // mere mention of another name in its body blocks nothing.
    let mut bytes = b"title:: Known\n\n".to_vec();
    for depth in 0..600 {
        bytes.extend(" ".repeat(depth * 2).as_bytes());
        bytes.extend(b"- mentions [[Target]]\n");
    }
    let (root, store) = graph(&[("pages/Deep.md", &bytes)]);
    assert!(
        store
            .whole_graph()
            .unwrap()
            .unreadable_files()
            .iter()
            .any(|(id, _)| id.as_str() == "pages/Deep.md"),
        "precondition: the parser rejects Deep.md"
    );
    let (_, outcome) = create_by_name(&store, "Target");
    assert!(outcome.is_ok(), "{outcome:?}");
    let _ = fs::remove_dir_all(root);
}

#[test]
fn create_unique_of_a_page_is_refused_too() {
    let _integration_guard = crate::test_transactions::integration_lock();
    let (root, store) = graph(&[("pages/Other.md", UNREADABLE_TARGET)]);
    let mut tx = store.page_plan(Some(tine_store::EditKind::CreatePage));
    tine_engine::test_host_probes::plan_create_unique(
        &mut tx,
        tine_store::Area::Pages,
        "Target",
        ".md",
        tine_engine::Content::Bytes(b"- new\n".to_vec()),
    );
    match tx.plan() {
        Err(tine_store::Why::Refused(tine_store::Refusal::UnreadableOwner { file })) => {
            assert_eq!(file.as_str(), "pages/Other.md")
        }
        other => panic!("expected the unreadable-owner refusal, got {other:?}"),
    }
    assert!(!root.join("pages/Target.md").exists());
    let _ = fs::remove_dir_all(root);
}

// The listing skips a FIFO today; `unreadable_page_could_own` also answers
// "no page" for one (unit test in model/page_identity.rs), so neither layer can
// turn a stray pipe into a blanket creation refusal (master audit R15-05).
#[cfg(unix)]
#[test]
fn a_fifo_in_pages_blocks_no_creation() {
    let _integration_guard = crate::test_transactions::integration_lock();
    let (root, store) = graph(&[]);
    let fifo = root.join("pages/Target-pipe.md");
    let status = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap();
    assert!(status.success());
    store.refresh(tine_store::Depth::Stamps).unwrap();
    let (_, outcome) = create_by_name(&store, "Target");
    assert!(outcome.is_ok(), "{outcome:?}");
    let _ = fs::remove_dir_all(root);
}
