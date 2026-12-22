//! CM step 2, batch 8 (`REG-CM-PREAMBLE-PROSE-REFERENCES`): text before a
//! page's first block is that page's first block for every reference
//! question, as in OG (graph-parser `block.cljs with-pre-block-if-exists`: the
//! pre-block's `:block/refs` are its properties' and its body's). A link
//! written there is a Linked Reference of its target (a preamble row, not a
//! page-property row), counts in All pages, makes a reference-only page, and
//! a `((uuid))` there counts as a block referrer. Page properties in the same
//! pre-block stay page-property rows.

use tine_index::model::BlockDto;
use tine_store::Store;

/// The row flag, read off the wire shape (the window reads the same).
fn preamble(b: &BlockDto) -> bool {
    serde_json::to_value(b).unwrap().get("page_preamble") == Some(&serde_json::Value::Bool(true))
}

const ID: &str = "6571a2b3-0000-4000-8000-00000000c8b8";

fn graph() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("pages")).unwrap();
    let w = |rel: &str, text: &str| std::fs::write(dir.path().join(rel), text).unwrap();
    w("pages/Target.md", &format!("- target\n  id:: {ID}\n"));
    w("pages/Prose.md", "[[Target]] in prose\n");
    w(
        "pages/Mixed.md",
        "tags:: Other\n\nSee [[Target]] and #Ghost here\n\n- [[Target]] in a block\n",
    );
    w(
        "pages/OrgProse.org",
        "#+title: OrgProse\n\nSee [[Target]] before the first heading\n* heading\n",
    );
    w("pages/Fenced.md", "```\n[[Target]]\n```\n\n- body\n");
    w("pages/BlockRef.md", &format!("(({ID})) quoted\n\n- body\n"));
    dir
}

fn check(store: &Store, when: &str) {
    let graph = store.whole_graph().unwrap();
    let linked = graph.backlinks("Target").unwrap();
    let rows = |page: &str| -> Vec<(String, bool, bool)> {
        linked
            .iter()
            .filter(|group| group.page == page)
            .flat_map(|group| group.blocks.iter())
            .map(|b| (b.raw.clone(), b.page_property, preamble(b)))
            .collect()
    };
    assert_eq!(
        rows("Prose"),
        [("[[Target]] in prose".to_owned(), false, true)],
        "{when}: {linked:?}"
    );
    assert_eq!(
        rows("Mixed"),
        [
            ("See [[Target]] and #Ghost here".to_owned(), false, true),
            ("[[Target]] in a block".to_owned(), false, false),
        ],
        "{when}: {linked:?}"
    );
    assert_eq!(
        rows("OrgProse"),
        [(
            "See [[Target]] before the first heading".to_owned(),
            false,
            true
        )],
        "{when}: {linked:?}"
    );
    assert!(rows("Fenced").is_empty(), "{when}: code is not a reference");
    // Every group's evidence names a row it holds.
    for group in linked.iter() {
        assert_eq!(
            group.evidence.len(),
            group.blocks.len(),
            "{when}: {group:?}"
        );
    }

    // The page property in the same pre-block stays a page-property row.
    let other = graph.backlinks("Other").unwrap();
    assert_eq!(other.len(), 1, "{when}: {other:?}");
    assert!(other[0].blocks[0].page_property && !preamble(&other[0].blocks[0]));

    // All pages: the count is the panel's row count; a name only the prose
    // mentions is a reference-only page.
    let (files, references) = graph.page_backlink_counts();
    let count = |rel: &str| files.iter().find(|(path, _)| path == rel).map(|(_, n)| *n);
    assert_eq!(count("pages/Target.md"), Some(4), "{when}: {files:?}");
    assert!(
        references
            .iter()
            .any(|(name, n)| name.eq_ignore_ascii_case("ghost") && *n == 1),
        "{when}: {references:?}"
    );

    // A block reference in the prose is a referrer of that block.
    assert_eq!(graph.block_ref_counts().get(ID).copied(), Some(1), "{when}");
    let referrers = graph.block_referrers(ID).unwrap();
    assert_eq!(referrers.len(), 1, "{when}: {referrers:?}");
    assert!(preamble(&referrers[0].blocks[0]));
}

#[test]
fn prose_before_the_first_block_is_a_referencing_block() {
    let _integration_guard = crate::test_transactions::integration_lock();
    let dir = graph();
    let store = Store::open(dir.path(), Default::default()).unwrap().0;
    check(&store, "cold");
    store.close();
    // A warm launch answers the same from the checkpoint.
    let store = Store::open(dir.path(), Default::default()).unwrap().0;
    check(&store, "warm");
    store.close();
}

/// Production query execution, including memo/index carry and checkpoint reload.
#[test]
fn preamble_query_rows_survive_reload_and_follow_edits_and_promotion() {
    use tine_store::{Depth, OpenOptions, QueryDialect, QueryResult, WatchMode};
    let _integration_guard = crate::test_transactions::integration_lock();
    for (ext, header, outline, promoted) in [
        (
            "md",
            "related:: [[Target]]\n",
            "- ordinary\n",
            "- Promoted [[Target]]\n- ordinary\n",
        ),
        (
            "org",
            "#+RELATED: [[Target]]\n",
            "* ordinary\n",
            "* Promoted [[Target]]\n* ordinary\n",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("pages")).unwrap();
        let path = dir.path().join(format!("pages/Source.{ext}"));
        std::fs::write(&path, format!("{header}\nProse [[Target]]\n\n{outline}")).unwrap();
        let cp = dir.path().join("launch.bin");
        let open = || {
            Store::open(
                dir.path(),
                OpenOptions {
                    watch: WatchMode::Poll,
                    launch_checkpoint: Some(cp.clone()),
                    ..Default::default()
                },
            )
            .unwrap()
            .0
        };
        let rows = |store: &Store, source: &str, dialect| {
            let result = store.whole_graph().unwrap().query(source, dialect).unwrap();
            let groups = match result {
                QueryResult::Simple(groups) => (*groups).clone(),
                QueryResult::Advanced(result) => result.groups,
            };
            groups
                .into_iter()
                .flat_map(|g| g.blocks)
                .collect::<Vec<_>>()
        };
        let check = |store: &Store| {
            for (q, dialect) in [
                ("[[Target]]", QueryDialect::Simple),
                ("(page-ref Target)", QueryDialect::Simple),
                (
                    "[:find (pull ?b [*]) :where (page-ref ?b \"target\")]",
                    QueryDialect::Advanced,
                ),
                (
                    "[:find (pull ?b [*]) :where [?p :block/name \"target\"] [?b :block/refs ?p]]",
                    QueryDialect::Advanced,
                ),
            ] {
                let hits = rows(store, q, dialect);
                assert_eq!(hits.len(), 2, "{ext}: {q}: {hits:?}");
                assert!(hits[0].page_property);
                assert!(preamble(&hits[1]));
                assert_eq!(hits[1].raw, "Prose [[Target]]");
            }
            // The preamble and header are peers, never ancestors of the outline.
            assert!(rows(store, "[[Target]]", QueryDialect::Simple)
                .iter()
                .all(|b| b.raw != "ordinary"));
            assert_eq!(
                rows(store, "(not [[Unrelated]])", QueryDialect::Simple).len(),
                3
            );
        };
        let store = open();
        check(&store);
        store.write_checkpoint_now();
        store.close();
        let store = open();
        check(&store); // loaded facts and already memoized answers
        for (text, expected, is_preamble) in [
            (
                format!("Changed [[Target]]\n\n{outline}"),
                Some("Changed [[Target]]"),
                true,
            ),
            (outline.to_owned(), None, false),
            (
                format!("Added [[Target]]\n\n{outline}"),
                Some("Added [[Target]]"),
                true,
            ),
            (promoted.to_owned(), Some("Promoted [[Target]]"), false),
        ] {
            std::fs::write(&path, text).unwrap();
            store.refresh(Depth::Stamps).unwrap();
            let hits = rows(&store, "[[Target]]", QueryDialect::Simple);
            assert_eq!(
                hits.len(),
                usize::from(expected.is_some()),
                "{ext}: {hits:?}"
            );
            if let Some(hit) = hits.first() {
                assert_eq!(Some(hit.raw.as_str()), expected, "{ext}: {hit:?}");
                assert_eq!(preamble(hit), is_preamble, "{ext}: {hit:?}");
            }
        }
        store.close();
    }
}

/// The preamble's tag and a property-like line after its first prose line are
/// that block's references in block queries (K SPEC §6.2: the block anchor
/// universe includes the preamble), Markdown and Org alike; a child of an
/// outline block is still suppressed only by its own matching parent, never
/// by the preamble (header and preamble blocks are not body ancestors).
#[test]
fn preamble_tag_and_property_like_line_are_query_references() {
    use tine_store::{QueryDialect, QueryResult};
    let _integration_guard = crate::test_transactions::integration_lock();
    for (ext, text) in [
        (
            "md",
            "Prose [[Target]] #Topic\nstatus:: [[Linked]]\n\n- ordinary body\n  - child [[Target]]\n",
        ),
        (
            "org",
            "Prose [[Target]] #Topic\n:status: [[Linked]]\n* ordinary body\n** child [[Target]]\n:status: [[Linked]]\n",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("pages")).unwrap();
        std::fs::write(dir.path().join(format!("pages/Source.{ext}")), text).unwrap();
        let store = Store::open(dir.path(), Default::default()).unwrap().0;
        let graph = store.whole_graph().unwrap();
        let rows = |q: &str| -> Vec<(String, bool)> {
            let groups = match graph.query(q, QueryDialect::Simple).unwrap() {
                QueryResult::Simple(groups) => (*groups).clone(),
                QueryResult::Advanced(result) => result.groups,
            };
            groups
                .into_iter()
                .flat_map(|g| g.blocks)
                .map(|b| (b.raw.lines().next().unwrap_or("").to_owned(), preamble(&b)))
                .collect()
        };
        let prose = ("Prose [[Target]] #Topic".to_owned(), true);
        for q in ["[[Topic]]", "(page-ref Topic)"] {
            assert_eq!(rows(q), [prose.clone()], "{ext}: {q}");
        }
        // Markdown: the `status::` line is preamble text holding a link. Org:
        // a bare `:status:` line outside a drawer yields no reference in any
        // block (the parser's rule, the same in an outline block), so the
        // preamble answers as an outline block would.
        let linked: &[(String, bool)] = if ext == "md" {
            std::slice::from_ref(&prose)
        } else {
            &[]
        };
        assert_eq!(rows("[[Linked]]"), linked, "{ext}: [[Linked]]");
        assert_eq!(
            rows("[[Target]]"),
            [prose.clone(), ("child [[Target]]".to_owned(), false)],
            "{ext}: the preamble is no body ancestor of the child"
        );
        store.close();
    }
}
