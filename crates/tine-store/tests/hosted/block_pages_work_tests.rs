//! Tests of `block_pages_work_tests` that need a page host or the write engine: they run over the
//! library build of the store, in the integration target, under the module path they had.
//! Cost audit 2026-11-02 row 9b (D-10): a CLI block handle (`tine edit <uuid>`,
//! `tine ref`) resolves its page through the block-id index, walking only the
//! pages that can hold the id, never every page; and it answers exactly what
//! the former whole-graph walk answered: persisted `id::` only (a runtime id is
//! not a handle), ASCII case and surrounding whitespace ignored, page order,
//! stopping at the second page (a duplicate id is ambiguous).
use tine_names::PageId;

/// Enough pages that a per-call whole-graph walk dwarfs the allowed work.
const BALLAST: usize = 1_500;

const TARGET: &str = "aaaaaaaa-0000-4000-8000-000000000001";
const DUPLICATE: &str = "aaaaaaaa-0000-4000-8000-000000000002";
const MIXED: &str = "aaaaaaaa-0000-4000-8000-00000000abcd";

fn ballast_id(i: usize) -> String {
    format!("bbbbbbbb-0000-4000-8000-{i:012}")
}

fn graph(tag: &str) -> tempfile::TempDir {
    let root = tempfile::Builder::new()
        .prefix(&format!("tine-block-pages-{tag}-"))
        .tempdir()
        .unwrap();
    let pages = root.path().join("pages");
    std::fs::create_dir_all(&pages).unwrap();
    std::fs::create_dir_all(root.path().join("journals")).unwrap();
    for i in 0..BALLAST {
        std::fs::write(
            pages.join(format!("P{i}.md")),
            format!("- body {i}\n  id:: {}\n- plain {i}\n", ballast_id(i)),
        )
        .unwrap();
    }
    let write = |name: &str, text: String| std::fs::write(pages.join(name), text).unwrap();
    write("Target.md", format!("- target\n  id:: {TARGET}\n- other\n"));
    write("DupA.md", format!("- dup on A\n  id:: {DUPLICATE}\n"));
    write("DupB.md", format!("- dup on B\n  id:: {DUPLICATE}\n"));
    // Hand-typed spellings of one id: uppercase on one page, mixed case on
    // another. Case-insensitively they are the same handle, so it is ambiguous.
    write(
        "Upper.md",
        format!("- upper\n  id:: {}\n", MIXED.to_ascii_uppercase()),
    );
    write(
        "Mixed.md",
        "- mixed\n  ID:: AaaaaaaA-0000-4000-8000-00000000AbCd\n".into(),
    );
    write("Other.md", "- unrelated\n".into());
    root
}

#[test]
fn edits_and_external_changes_move_the_answer() {
    let _integration = crate::integration_lock();
    use tine_store::test_host_probes as probes;
    let root = graph("edits");
    let store = std::sync::Arc::new(
        tine_store::Store::open(root.path(), tine_store::OpenOptions::default())
            .unwrap()
            .0,
    );
    probes::view_authored_id_pages_check(&store.whole_graph().unwrap(), TARGET);
    // Tine's own save copies the id onto a second page: now ambiguous.
    {
        let host_writer = crate::test_host_writer::HostWriter::start(&store);
        let id = PageId::from("pages/Other.md".to_owned());
        let mut read = store.page(&id).unwrap();
        let mut copy = read.doc.blocks[0].clone();
        copy.id = "runtime-copy".into();
        copy.raw = format!("copy\nid:: {TARGET}");
        read.doc.blocks.push(copy);
        host_writer
            .save(
                tine_store::EditKind::ReplacePage,
                &id,
                tine_store::SaveBase::Existing(read.rev),
                &read.doc,
            )
            .unwrap();
    }
    let (got, walked) = probes::view_authored_id_pages_check(&store.whole_graph().unwrap(), TARGET);
    assert_eq!(got.len(), 2, "{got:?}");
    assert_eq!(walked, 2);

    // An external editor removes the original.
    std::fs::write(root.path().join("pages/Target.md"), "- gone\n").unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    let (got, walked) = probes::view_authored_id_pages_check(&store.whole_graph().unwrap(), TARGET);
    assert_eq!(got, vec!["Other".to_string()]);
    assert_eq!(walked, 1);
    store.close();
}
