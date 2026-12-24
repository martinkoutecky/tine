//! Integration tests against the on-disk demo graph (standard layout).

use crate::model::Graph;
use crate::test_config_client::ConfigClient;
use std::path::PathBuf;
use std::sync::Arc;
use tine_names::PageId;
use tine_names::PageKind;
use tine_pagehost::conflicts;
use tine_store::{Cancel, SearchRequest, Store};

fn demo_graph() -> Graph {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../samples/demo-graph");
    Graph::open(root)
}

fn store_at(root: &std::path::Path) -> Store {
    Store::open(root, tine_store::OpenOptions::default())
        .unwrap()
        .0
}

fn query_simple(store: &Store, source: &str) -> Arc<Vec<tine_index::model::RefGroup>> {
    match store
        .whole_graph()
        .unwrap()
        .query(source, tine_store::QueryDialect::Simple)
        .unwrap()
    {
        tine_store::QueryResult::Simple(groups) => groups,
        _ => unreachable!(),
    }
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
fn lists_journals_and_pages() {
    let g = demo_graph();
    let pages = g.list_pages();
    assert!(pages.iter().any(|p| p.name == "logseq-claude"));
    let journals = g.journals_desc();
    // Newest first.
    assert_eq!(
        journals.first().map(|j| j.name.as_str()),
        Some("Jun 14th, 2026")
    );
    assert!(journals.len() >= 2);
}

#[test]
fn loads_a_page_with_nesting_and_properties() {
    let g = demo_graph();
    let entry = g.find_entry("logseq-claude", PageKind::Page).unwrap();
    let dto = g.load_page(&entry).unwrap();
    assert_eq!(
        dto.pre_block.as_deref(),
        Some("title:: logseq-claude\ntags:: project, tooling")
    );
    // Has a nested child under the first block.
    assert!(dto.blocks[0].children.len() >= 1);
}

#[test]
fn backlinks_to_parameterized_complexity() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../samples/demo-graph");
    let store = store_at(&root);
    let groups = store
        .whole_graph()
        .unwrap()
        .backlinks("parameterized complexity")
        .unwrap();
    let pages: Vec<&str> = groups.iter().map(|gr| gr.page.as_str()).collect();
    // Referenced from the journal, logseq-claude, and n-fold IP.
    assert!(pages.contains(&"logseq-claude"), "pages: {pages:?}");
    assert!(pages.contains(&"n-fold IP"), "pages: {pages:?}");
}

#[test]
fn block_ref_counts_and_referrers() {
    // Isolated temp graph: a target block (id:: aaaaaaaa-0000-0000-0000-000000000001) referenced by a same-page
    // block and three blocks on another page (labeled, embed, and a double ref that
    // must dedupe to one). Exercises all three OG block-ref forms + same-page
    // inclusion.
    let root = crate::test_support::fresh_dir("tine-blockref-test-");
    std::fs::create_dir_all(root.join("journals")).unwrap();
    std::fs::create_dir_all(root.join("pages")).unwrap();
    std::fs::write(
        root.join("pages").join("Target.md"),
        "- the target block\n  id:: aaaaaaaa-0000-0000-0000-000000000001\n- see ((aaaaaaaa-0000-0000-0000-000000000001)) on this page\n",
    )
    .unwrap();
    std::fs::write(
        root.join("pages").join("Other.md"),
        "- ref via [label](((aaaaaaaa-0000-0000-0000-000000000001)))\n- embedded {{embed ((aaaaaaaa-0000-0000-0000-000000000001))}}\n- two ((aaaaaaaa-0000-0000-0000-000000000001)) and ((aaaaaaaa-0000-0000-0000-000000000001)) here\n",
    )
    .unwrap();

    let store = store_at(&root);

    // Count = distinct referrer blocks: 1 (same page) + 3 (Other) = 4. The double
    // ref on the last Other block counts once.
    let counts = store.whole_graph().unwrap().block_ref_counts();
    assert_eq!(
        counts.get("aaaaaaaa-0000-0000-0000-000000000001").copied(),
        Some(4),
        "counts: {counts:?}"
    );

    // Referrers grouped by page, and the same-page referrer IS included (unlike
    // page backlinks).
    let groups = store
        .whole_graph()
        .unwrap()
        .block_referrers("aaaaaaaa-0000-0000-0000-000000000001")
        .unwrap();
    let mut by_page: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for gr in groups.iter() {
        by_page.insert(gr.page.as_str(), gr.blocks.len());
    }
    assert_eq!(
        by_page.get("Target").copied(),
        Some(1),
        "same-page referrer included"
    );
    assert_eq!(
        by_page.get("Other").copied(),
        Some(3),
        "all 3 Other referrers"
    );

    // The target block itself is not a referrer of itself.
    let target_refs: Vec<&str> = groups
        .iter()
        .find(|gr| gr.page == "Target")
        .map(|gr| gr.blocks.iter().map(|b| b.raw.as_str()).collect())
        .unwrap_or_default();
    assert!(
        target_refs
            .iter()
            .all(|r| r.contains("see ((aaaaaaaa-0000-0000-0000-000000000001))")),
        "{target_refs:?}"
    );

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn publishes_only_public_pages() {
    let root = crate::test_support::fresh_dir("tine-publish-test-");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    std::fs::create_dir_all(root.join("journals")).unwrap();
    std::fs::write(
        root.join("pages").join("Shared.md"),
        "public:: true\n\n- hello, see [[Secret]]\n",
    )
    .unwrap();
    std::fs::write(root.join("pages").join("Secret.md"), "- private notes\n").unwrap();

    let store = Store::open(&root, Default::default()).unwrap().0;
    let out = root.with_extension("site");
    std::fs::create_dir_all(&out).unwrap();
    let receipt =
        tine_render::publish_query::publish_static(&store, &out, "site", false, true, None)
            .unwrap();
    let (dir, n) = (receipt.path, receipt.pages);
    assert_eq!(n, 1, "only the public page is published");
    let p = std::fs::read_to_string(std::path::Path::new(&dir).join("shared.html"))
        .unwrap_or_else(|error| panic!("published page under {dir:?}: {error}"));
    assert!(p.contains("<h1 class=\"page\">Shared</h1>"));
    assert!(
        p.contains("<span class=\"ref ref-outside\" data-ref=\"secret\">Secret</span>"),
        "private reference must stay inert"
    );
    assert!(
        !p.contains("href=\"secret.html\""),
        "private page must not be linked"
    );
    // The private page must not be exported.
    assert!(!std::path::Path::new(&dir).join("secret.html").exists());

    std::fs::remove_dir_all(&root).ok();
    std::fs::remove_dir_all(&out).ok();
}

#[test]
fn sync_file_detects_external_change_and_suppresses_self() {
    let root = crate::test_support::fresh_dir("tine-sync-test-");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    let path = root.join("pages").join("S.md");
    std::fs::write(&path, "- before").unwrap();

    let store = store_at(&root);
    let id = PageId::from("pages/S.md");
    let initial = store.whole_graph().unwrap().rev();

    // No external change yet → sync reports nothing.
    store.refresh(tine_store::Depth::Stamps).unwrap();
    assert_eq!(store.whole_graph().unwrap().rev(), initial);

    // External edit → sync reports the entry and refreshes the cache.
    std::fs::write(&path, "- after the change").unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    let changed = store.whole_graph().unwrap();
    assert!(changed.rev() > initial, "external change detected");
    assert_eq!(store.page(&id).unwrap().doc.name, "S");
    assert_eq!(store.page(&id).unwrap().doc.kind, PageKind::Page);
    assert_eq!(
        search_count(&store, "after"),
        1,
        "cache updated to new content"
    );
    assert_eq!(search_count(&store, "before"), 0);

    // Re-syncing the same content is a no-op (self-write suppression).
    store.refresh(tine_store::Depth::Stamps).unwrap();
    assert_eq!(store.whole_graph().unwrap().rev(), changed.rev());

    // Deletion is reported and drops it from the cache.
    std::fs::remove_file(&path).unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    assert!(store.whole_graph().unwrap().rev() > changed.rev());
    assert!(matches!(
        store.page(&id),
        Err(tine_store::StoreError::NotFound(_))
    ));
    assert_eq!(search_count(&store, "after"), 0);

    store.close();
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn query_between_filters_by_journal_date() {
    let root = crate::test_support::fresh_dir("tine-between-test-");
    std::fs::create_dir_all(root.join("journals")).unwrap();
    std::fs::write(
        root.join("journals").join("2022_06_15.md"),
        "- TODO [[scs]] recent\n",
    )
    .unwrap();
    std::fs::write(
        root.join("journals").join("2019_01_01.md"),
        "- TODO [[scs]] old\n",
    )
    .unwrap();

    let store = store_at(&root);
    let groups = query_simple(
        &store,
        "(and (task TODO) (and [[scs]] (between [[Jan 1st, 2021]] [[Jan 1st, 2100]])))",
    );
    let raws: Vec<String> = groups
        .iter()
        .flat_map(|gr| gr.blocks.iter().map(|b| b.raw.clone()))
        .collect();
    assert!(
        raws.iter().any(|r| r.contains("recent")),
        "in-range journal matches: {raws:?}"
    );
    assert!(
        !raws.iter().any(|r| r.contains("old")),
        "out-of-range journal excluded: {raws:?}"
    );

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn query_and_not_includes_everything_except_excluded() {
    // (and (task TODO) (not [[X]])) must return ALL TODO blocks that don't
    // reference [[X]] — regression for "NOT excludes right but drops others".
    let root = crate::test_support::fresh_dir("tine-not-test-");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    std::fs::write(
        root.join("pages").join("P.md"),
        "- TODO alpha\n- TODO beta [[X]]\n- TODO gamma\n- DONE delta\n",
    )
    .unwrap();
    let store = store_at(&root);
    let raws: Vec<String> = query_simple(&store, "(and (task TODO) (not [[X]]))")
        .iter()
        .flat_map(|gr| gr.blocks.iter().map(|b| b.raw.clone()))
        .collect();
    assert!(raws.iter().any(|r| r.contains("alpha")), "{raws:?}");
    assert!(raws.iter().any(|r| r.contains("gamma")), "{raws:?}");
    assert!(
        !raws.iter().any(|r| r.contains("beta")),
        "X-referencing excluded: {raws:?}"
    );
    assert!(
        !raws.iter().any(|r| r.contains("delta")),
        "non-TODO excluded: {raws:?}"
    );
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn page_aliases_resolve_and_collect_backlinks() {
    use tine_names::PageKind;
    let root = crate::test_support::fresh_dir("tine-alias-test-");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    // Canonical page "Parameterized Complexity" with an alias "PC".
    std::fs::write(
        root.join("pages").join("Parameterized Complexity.md"),
        "alias:: PC\n\n- the canonical page\n",
    )
    .unwrap();
    // One page links the canonical name, another links the alias.
    std::fs::write(
        root.join("pages").join("A.md"),
        "- see [[Parameterized Complexity]]\n",
    )
    .unwrap();
    std::fs::write(root.join("pages").join("B.md"), "- via [[PC]]\n").unwrap();

    let g = Graph::open(&root);
    // Loading the alias resolves to the canonical page.
    let dto = g
        .load_named("PC", PageKind::Page)
        .unwrap()
        .expect("alias resolves");
    assert!(dto.blocks.iter().any(|b| b.raw.contains("canonical page")));
    // Backlinks of the canonical page include the alias-referencing page.
    let store = store_at(&root);
    let pages: Vec<String> = store
        .whole_graph()
        .unwrap()
        .backlinks("Parameterized Complexity")
        .unwrap()
        .iter()
        .map(|gr| gr.page.clone())
        .collect();
    assert!(pages.contains(&"A".to_string()), "{pages:?}");
    assert!(
        pages.contains(&"B".to_string()),
        "alias ref counted: {pages:?}"
    );
    // Backlinks queried via the alias name also resolve to the canonical set.
    let via_alias: Vec<String> = store
        .whole_graph()
        .unwrap()
        .backlinks("PC")
        .unwrap()
        .iter()
        .map(|gr| gr.page.clone())
        .collect();
    assert!(
        via_alias.contains(&"A".to_string()) && via_alias.contains(&"B".to_string()),
        "{via_alias:?}"
    );

    std::fs::remove_dir_all(&root).ok();
}

/// The index reads property members as OG does (og-0.10.9 `text.cljs`
/// `parse-property-refs`): comma members come from the value's DOCUMENT parse,
/// so the heading `# x` has none while escaped Plain names stay members, and a
/// file, search, URL or asset link is no member (`mldoc.cljc` `ast-link?`).
/// Aliases come from the same reader. OG's page-level scalar fallback
/// (`extract.cljc` `extract-page-alias-and-tags`: a value with no members is
/// one page alias/tag) is not Tine's: such a header declares nothing here.
#[test]
fn property_members_and_aliases_follow_ogs_value_grammar() {
    use tine_names::PageKind;
    let root = crate::test_support::fresh_dir("tine-property-members-");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    let w = |name: &str, text: &str| std::fs::write(root.join("pages").join(name), text).unwrap();
    w("D.md", "- body\n  tags:: # x\n");
    w(
        "E.md",
        "- body\n  tags:: \\#x, a\\[b\n- b\n  tags:: [[a\n- c\n  tags:: a]] b\n",
    );
    w("H.md", "tags:: # y\n\n- body\n");
    w("M1.md", "alias:: [x1](A.md)\n\n- body\n");
    w("M2.md", "alias:: [x2](A.org)\n\n- body\n");
    w("M3.md", "alias:: [[../assets/x3.png]]\n\n- body\n");
    w("M4.md", "alias:: [[x4 [[y4]]]]\n\n- body\n");
    w("M5.md", "alias:: {{embed [[x5]]}}\n\n- body\n");
    w("M6.md", "alias:: # x6\n\n- body\n");
    w("M7.md", "alias:: \\# x7, [[x8]]\n\n- body\n");
    w("Org1.org", "#+alias: [[file:A.org][o1]]\n* body\n");
    w("Org2.org", "#+alias: [[O2target][o2]]\n* body\n");
    w("Org3.org", "#+alias: o3, [[o4]]\n* body\n");

    let graph = store_at(&root).view(tine_store::Purpose::Lookup).unwrap();
    let backlinks = |name: &str| graph.backlinks(name).unwrap().len();
    assert_eq!(backlinks("# x"), 0);
    for name in ["#x", "a[b", "[[a", "a]] b"] {
        assert_eq!(backlinks(name), 1, "{name}");
    }
    assert_eq!(backlinks("# y"), 0);

    let g = Graph::open(&root);
    let owner = |alias: &str| {
        g.load_named(alias, PageKind::Page)
            .unwrap()
            .map(|page| page.name)
    };
    for (alias, page) in [
        ("x4 [[y4]]", "M4"),
        ("x5", "M5"),
        ("# x7", "M7"),
        ("x8", "M7"),
        ("o3", "Org3"),
        ("o4", "Org3"),
    ] {
        assert_eq!(owner(alias).as_deref(), Some(page), "{alias}");
    }
    for alias in [
        "x1",
        "x2",
        "A.org",
        "../assets/x3.png",
        "[[x4 [[y4]]]]",
        "# x6",
        "[x1](A.md)",
        "o1",
        "O2target",
        "o2",
    ] {
        assert_eq!(owner(alias), None, "{alias}");
    }
    std::fs::remove_dir_all(&root).ok();
}

/// OG's property members are the value's top-level references, macros
/// skipped (og-0.10.9 `text.cljs` `parse-property-refs` over mldoc
/// `Property.property_references`): a link inside emphasis is no member, a
/// macro's link is one, a nested link names only its outermost page.
#[test]
fn property_members_are_top_level_with_macros_skipped() {
    use tine_names::PageKind;
    let root = crate::test_support::fresh_dir("tine-property-top-level-");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    let w = |name: &str, text: &str| std::fs::write(root.join("pages").join(name), text).unwrap();
    w("Q1.md", "alias:: **[[p1]]**\n\n- body\n");
    w("Q2.md", "alias:: {{renderer [[p2]]}}\n\n- body\n");
    w("Q3.org", "#+alias: /[[p3]]/\n* body\n");
    w(
        "B.md",
        "- body\n  tags:: **[[b1]]**, [[b2 [[b3]]]]\n- x\n  foo:: {{embed [[b4]]}}, _[[b5]]_\n",
    );

    let graph = store_at(&root).view(tine_store::Purpose::Lookup).unwrap();
    let backlinks = |name: &str| graph.backlinks(name).unwrap().len();
    for (name, want) in [("b1", 0), ("b2 [[b3]]", 1), ("b3", 0), ("b4", 1), ("b5", 0)] {
        assert_eq!(backlinks(name), want, "{name}");
    }
    let g = Graph::open(&root);
    let owner = |alias: &str| {
        g.load_named(alias, PageKind::Page)
            .unwrap()
            .map(|page| page.name)
    };
    assert_eq!(owner("p1"), None);
    assert_eq!(owner("p2").as_deref(), Some("Q2"));
    assert_eq!(owner("p3"), None);
    std::fs::remove_dir_all(&root).ok();
}

/// REG-CM-HEADER-TEXT-HIDDEN (review F1): Markdown text before a page's
/// property line, or after a folded non-property line, is the page's opening
/// text: its links are backlinks, and no alias is declared from after it.
#[test]
fn opening_text_around_page_properties_is_indexed() {
    use tine_names::PageKind;
    let root = crate::test_support::fresh_dir("tine-header-text-");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    let w = |name: &str, text: &str| std::fs::write(root.join("pages").join(name), text).unwrap();
    w("Lead.md", "Intro [[X]]\nalias:: y\n- b\n");
    w("Folded.md", "k:: x\n#+b: y\nm:: [[X]]\nalias:: z\n- b\n");
    w("X.md", "- x\n");
    let graph = store_at(&root).view(tine_store::Purpose::Lookup).unwrap();
    let mut pages: Vec<_> = graph
        .backlinks("X")
        .unwrap()
        .iter()
        .map(|b| b.page.clone())
        .collect();
    pages.sort();
    assert_eq!(pages, ["Folded", "Lead"]);
    let g = Graph::open(&root);
    for alias in ["y", "z"] {
        let owner = g.load_named(alias, PageKind::Page).unwrap();
        assert_eq!(owner.map(|p| p.name), None, "{alias}");
    }
    std::fs::remove_dir_all(&root).ok();
}

/// REG-CM-ORG-TEXT-BETWEEN-DIRECTIVES, REG-CM-MD-DIRECTIVE-LINK,
/// REG-CM-MD-PAGE-READ-AS-ORG: every link Logseq counts in opening text is a
/// backlink (mldoc oracle, target/cm-leftovers/oracle/refs-rows.jsonl), and
/// the Org title and alias around the text stay the page's.
#[test]
fn opening_text_between_directives_and_directive_lines_is_indexed() {
    let root = crate::test_support::fresh_dir("tine-opening-directives-");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    let w = |name: &str, text: &str| std::fs::write(root.join("pages").join(name), text).unwrap();
    w("Org.org", "#+TITLE: Direct\n[[X]]\n#+ALIAS: Ali\n* Head\n");
    w("Folded.md", "k:: x\n#+b: [[X]]\n- b\n");
    w("Alone.md", "#+b: [[X]]\n- b\n");
    w("Inner.md", "- a\n  #+b: [[X]]\n- c\n  > #+b: [[X]]\n");
    w("Rootless.md", "[[X]]\n#+b: y");
    // A Markdown page with no blocks keeps its Markdown page properties.
    w("RootAlias.md", "alias:: Ra\n#+b: y");
    w("X.md", "- x\n");
    let graph = store_at(&root).view(tine_store::Purpose::Lookup).unwrap();
    let mut pages: Vec<_> = graph
        .backlinks("X")
        .unwrap()
        .iter()
        .map(|b| b.page.clone())
        .collect();
    pages.sort();
    let alias =
        |name| (graph.resolve(&tine_names::persisted(name, tine_names::PageKind::Page))).is_alias();
    assert_eq!(
        (pages, [alias("Ali"), alias("Ra")]),
        (
            ["Alone", "Direct", "Folded", "Inner", "Rootless"]
                .map(String::from)
                .to_vec(),
            [true, true]
        )
    );
    std::fs::remove_dir_all(&root).ok();
}

fn page_row_names(answer: tine_store::IrAnswer) -> Vec<String> {
    let tine_store::IrAnswer::Result(answer) = answer else {
        panic!("query result");
    };
    let tine_index::query::QueryRows::Page { pages } = answer.rows else {
        panic!("page result");
    };
    let mut names: Vec<String> = pages.into_iter().map(|page| page.name).collect();
    names.sort();
    names
}

#[test]
fn gh715_tagged_pages_count_tags_through_any_alias_while_page_tags_stays_literal() {
    let root = crate::test_support::fresh_dir("tine-gh715-");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    let pages = [
        ("Page A", "alias:: My Important Page\n\n- canonical\n"),
        // The reporter's case: tagged with the alias, in another case.
        ("X", "tags:: my important page\n\n- x\n"),
        ("Y", "tags:: [[Page A]]\n\n- y\n"),
        (
            "W",
            "tags:: Page A, My Important Page\n\n- both, listed once\n",
        ),
        ("Z", "tags:: Other\n\n- unrelated\n"),
        // A page tagging itself is listed on itself, as in OG, whether its
        // tag is its own name or one of its aliases.
        ("Lit", "tags:: Lit\n\n- literal self\n"),
        ("Self", "alias:: Me\ntags:: Me\n\n- self via alias\n"),
    ];
    for (name, text) in pages {
        std::fs::write(root.join("pages").join(format!("{name}.md")), text).unwrap();
    }
    let store = store_at(&root);
    let graph = store.whole_graph().unwrap();
    let tagged = |name: &str| {
        page_row_names(
            graph
                .query_ir(
                    tine_store::IrRequest::TaggedPages { name },
                    &tine_store::Cancel::default(),
                )
                .map(|answer| answer.expect("never cancelled"))
                .unwrap(),
        )
    };
    // Viewing the canonical page or its alias lists the same pages.
    assert_eq!(tagged("Page A"), ["W", "X", "Y"]);
    assert_eq!(tagged("My Important Page"), ["W", "X", "Y"]);
    assert_eq!(tagged("page a"), ["W", "X", "Y"]);
    assert_eq!(tagged("Lit"), ["Lit"]);
    assert_eq!(tagged("Self"), ["Self"]);
    assert_eq!(tagged("Me"), ["Self"]);
    // The section agrees with Linked References, which already merge aliases.
    let linked: Vec<String> = graph
        .backlinks("Page A")
        .unwrap()
        .iter()
        .map(|group| group.page.clone())
        .collect();
    for page in tagged("Page A") {
        assert!(linked.contains(&page), "{page} missing from {linked:?}");
    }
    // `(page-tags …)` query macros keep OG's literal match.
    let page_tags = |source: &str| {
        let (query, view) = tine_query::parse_query_text(
            source,
            tine_query::QueryDialect::Og,
            tine_config::date::JournalDate::today(),
        );
        page_row_names(
            graph
                .query_ir(
                    tine_store::IrRequest::Run {
                        query: &query,
                        view: &view,
                        context: &tine_query::ir::ExecutionContext::none(),
                    },
                    &tine_store::Cancel::default(),
                )
                .map(|answer| answer.expect("never cancelled"))
                .unwrap(),
        )
    };
    assert_eq!(page_tags("(page-tags \"Page A\")"), ["W", "Y"]);
    assert_eq!(page_tags("(page-tags \"My Important Page\")"), ["W", "X"]);
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn set_favorites_round_trips_in_config_edn() {
    let root = crate::test_support::fresh_dir("tine-fav-test-");
    std::fs::create_dir_all(root.join("logseq")).unwrap();
    std::fs::create_dir_all(root.join("pages")).unwrap();
    // Existing config with another key that must be preserved + a COMMENTED
    // :favorites decoy that must NOT be edited (the write must target the real key).
    std::fs::write(root.join("logseq").join("config.edn"),
        "{;; :favorites [\"example\"]\n :preferred-workflow :now\n :journals-directory \"journals\"}\n").unwrap();

    let g = Graph::open(&root);
    g.set_favorites(&["Inbox".into(), "Reading List".into()])
        .unwrap();
    // Re-open and confirm favorites parsed back + the other key survived.
    let g2 = Graph::open(&root);
    assert_eq!(
        g2.meta().favorites,
        vec!["Inbox".to_string(), "Reading List".to_string()]
    );
    let cfg = std::fs::read_to_string(root.join("logseq").join("config.edn")).unwrap();
    assert!(
        cfg.contains(":journals-directory"),
        "other keys preserved: {cfg}"
    );
    assert!(
        cfg.contains(";; :favorites [\"example\"]"),
        "commented decoy untouched: {cfg}"
    );

    // Updating again replaces (not appends) the vector.
    g2.set_favorites(&["Only One".into()]).unwrap();
    assert_eq!(
        Graph::open(&root).meta().favorites,
        vec!["Only One".to_string()]
    );

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn set_favorites_edn_aware_vector_end() {
    // Round-6 audit: the end of `:favorites [...]` was found with the first raw
    // `]`, so a favorite NAME containing `]` truncated the replacement and left a
    // corrupt fragment. The end scan is now EDN-aware (skips strings/escapes).
    let root = crate::test_support::fresh_dir("tine-fav-edn-");
    std::fs::create_dir_all(root.join("logseq")).unwrap();
    std::fs::create_dir_all(root.join("pages")).unwrap();
    let cfg_path = root.join("logseq").join("config.edn");
    // Existing vector whose FIRST entry contains a `]`, plus a sibling key.
    std::fs::write(
        &cfg_path,
        "{:favorites [\"A]B\" \"C\"]\n :journals-directory \"journals\"}\n",
    )
    .unwrap();

    Graph::open(&root).set_favorites(&["Only".into()]).unwrap();
    let cfg = std::fs::read_to_string(&cfg_path).unwrap();
    assert_eq!(
        Graph::open(&root).meta().favorites,
        vec!["Only".to_string()]
    );
    assert!(
        cfg.contains(":journals-directory"),
        "sibling preserved: {cfg}"
    );
    // The whole old vector is gone — no truncation fragment left behind.
    assert!(
        !cfg.contains("A]B"),
        "old first entry fully replaced: {cfg}"
    );
    assert!(
        !cfg.contains("\"C\""),
        "old second entry gone (no leftover): {cfg}"
    );
    assert_eq!(
        cfg.matches(":favorites").count(),
        1,
        "exactly one :favorites: {cfg}"
    );

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn set_preferred_workflow_ignores_key_inside_string_literal() {
    // Round-7 audit: the key was located with a non-string-aware scan, so a
    // `:preferred-workflow` inside a string value could be edited instead of the
    // real key. `find_keyword_at_map_level` now skips strings.
    let root = crate::test_support::fresh_dir("tine-wf-str-");
    std::fs::create_dir_all(root.join("logseq")).unwrap();
    std::fs::create_dir_all(root.join("pages")).unwrap();
    let cfg_path = root.join("logseq").join("config.edn");
    // A string value mentions the key; the REAL key is separate and says :now.
    std::fs::write(
        &cfg_path,
        "{:note \":preferred-workflow :now\"\n :preferred-workflow :now}\n",
    )
    .unwrap();

    Graph::open(&root).set_preferred_workflow("todo").unwrap();
    let c = std::fs::read_to_string(&cfg_path).unwrap();
    // The string decoy is untouched; the REAL (non-string) key flipped to :todo.
    // (Asserted on file content: the matching READER `keyword_value` isn't
    // string-aware for key LOCATION — a separate, far more pathological case
    // codex did not flag — so we verify the writer targeted the right key here.)
    assert!(
        c.contains("\":preferred-workflow :now\""),
        "string decoy untouched: {c}"
    );
    assert!(
        c.contains(":preferred-workflow :todo"),
        "real key flipped in file: {c}"
    );
    assert_eq!(
        c.matches(":todo").count(),
        1,
        "exactly the real value changed: {c}"
    );

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn config_readers_are_edn_aware_for_bracket_brace_in_values() {
    // Round-7 audit: the hardened writers can now emit a `]`/`}` inside a string
    // value (a favorited/templated page titled `f[x]` / `Plan {B}`); the readers
    // used delimiter scans that truncated at the first raw `]`/`}` and silently
    // lost the value on reload. Writer→file→reader must now round-trip.
    let root = crate::test_support::fresh_dir("tine-cfg-read-");
    std::fs::create_dir_all(root.join("logseq")).unwrap();
    std::fs::create_dir_all(root.join("pages")).unwrap();

    // Favorites with a `]` in a name (and a plain sibling) survive a reload.
    Graph::open(&root)
        .set_favorites(&["arr[0]".into(), "plain".into()])
        .unwrap();
    assert_eq!(
        Graph::open(&root).meta().favorites,
        vec!["arr[0]".to_string(), "plain".to_string()]
    );

    // Default journal template name containing `}` survives a reload.
    Graph::open(&root)
        .set_default_journal_template(Some("Plan {B}"))
        .unwrap();
    assert_eq!(
        Graph::open(&root)
            .meta()
            .default_journal_template
            .as_deref(),
        Some("Plan {B}")
    );

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn config_reader_preserves_semicolon_in_string_values() {
    // Round-8 audit: comment stripping cut every line at the first `;`, even
    // inside a string, so a favorited/templated page named `A;B` reloaded as `A`.
    // Comment stripping is now string-aware.
    let root = crate::test_support::fresh_dir("tine-cfg-semi-");
    std::fs::create_dir_all(root.join("logseq")).unwrap();
    std::fs::create_dir_all(root.join("pages")).unwrap();

    Graph::open(&root)
        .set_favorites(&["A;B".into(), "C".into()])
        .unwrap();
    assert_eq!(
        Graph::open(&root).meta().favorites,
        vec!["A;B".to_string(), "C".to_string()]
    );

    Graph::open(&root)
        .set_default_journal_template(Some("Plan;B"))
        .unwrap();
    assert_eq!(
        Graph::open(&root)
            .meta()
            .default_journal_template
            .as_deref(),
        Some("Plan;B")
    );

    // A real (line-start) comment is still stripped — the decoy must not be read.
    let cfg_path = root.join("logseq").join("config.edn");
    let cur = std::fs::read_to_string(&cfg_path).unwrap();
    std::fs::write(
        &cfg_path,
        format!(";; :journals-directory \"DECOY\"\n{cur}"),
    )
    .unwrap();
    assert_ne!(
        Graph::open(&root).current_config().journals_dir,
        "DECOY",
        "line comment still stripped"
    );

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn editor_structure_preferences_round_trip_through_config_edn() {
    let root = crate::test_support::fresh_dir("tine-editor-structure-config-");
    std::fs::create_dir_all(root.join("logseq")).unwrap();
    std::fs::create_dir_all(root.join("pages")).unwrap();
    let config = root.join("logseq").join("config.edn");
    std::fs::write(&config, "{:unrelated true}\n").unwrap();

    let graph = Graph::open(&root);
    assert!(!graph.meta().doc_mode_enter_for_new_block);
    assert!(!graph.meta().logical_outdenting);
    graph.set_doc_mode_enter_for_new_block(true).unwrap();
    graph.set_logical_outdenting(true).unwrap();

    let reopened = Graph::open(&root);
    assert!(reopened.meta().doc_mode_enter_for_new_block);
    assert!(reopened.meta().logical_outdenting);
    let persisted = std::fs::read_to_string(&config).unwrap();
    assert!(persisted.contains(":shortcut/doc-mode-enter-for-new-block? true"));
    assert!(persisted.contains(":editor/logical-outdenting? true"));
    assert!(persisted.contains(":unrelated true"));

    reopened.set_doc_mode_enter_for_new_block(false).unwrap();
    reopened.set_logical_outdenting(false).unwrap();
    let reopened_again = Graph::open(&root);
    assert!(!reopened_again.meta().doc_mode_enter_for_new_block);
    assert!(!reopened_again.meta().logical_outdenting);

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn set_preferred_workflow_round_trips_in_config_edn() {
    let root = crate::test_support::fresh_dir("tine-wf-test-");
    std::fs::create_dir_all(root.join("logseq")).unwrap();
    std::fs::create_dir_all(root.join("pages")).unwrap();
    // Existing config: another key + a *commented* decoy that must NOT be edited.
    std::fs::write(
        root.join("logseq").join("config.edn"),
        "{;; :preferred-workflow :todo (example)\n :preferred-workflow :now\n :start-of-week 1}\n",
    )
    .unwrap();

    let g = Graph::open(&root);
    assert_eq!(g.meta().preferred_workflow, "now");
    g.set_preferred_workflow("todo").unwrap();

    let g2 = Graph::open(&root);
    assert_eq!(g2.meta().preferred_workflow, "todo");
    let cfg = std::fs::read_to_string(root.join("logseq").join("config.edn")).unwrap();
    assert!(
        cfg.contains(":start-of-week 1"),
        "other keys preserved: {cfg}"
    );
    // The commented decoy line is untouched (still says :todo (example)).
    assert!(
        cfg.contains(";; :preferred-workflow :todo (example)"),
        "comment preserved: {cfg}"
    );

    // Flipping back replaces (not appends) the keyword.
    g2.set_preferred_workflow("now").unwrap();
    assert_eq!(Graph::open(&root).meta().preferred_workflow, "now");
    let cfg = std::fs::read_to_string(root.join("logseq").join("config.edn")).unwrap();
    assert_eq!(
        cfg.matches(":preferred-workflow :now").count(),
        1,
        "no duplicate key: {cfg}"
    );

    // Inserting into a config that lacks the key entirely.
    std::fs::write(
        root.join("logseq").join("config.edn"),
        "{:start-of-week 0}\n",
    )
    .unwrap();
    let g3 = Graph::open(&root);
    g3.set_preferred_workflow("todo").unwrap();
    assert_eq!(Graph::open(&root).meta().preferred_workflow, "todo");

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn set_default_journal_template_round_trips_in_config_edn() {
    let root = crate::test_support::fresh_dir("tine-jtmpl-");
    std::fs::create_dir_all(root.join("logseq")).unwrap();
    std::fs::create_dir_all(root.join("pages")).unwrap();
    let cfg_path = root.join("logseq").join("config.edn");
    // Existing config: a sibling key + a *commented* decoy that must NOT be edited.
    std::fs::write(
        &cfg_path,
        "{;; :default-templates {:journals \"Commented\"}\n :start-of-week 1}\n",
    )
    .unwrap();
    let cfg = || std::fs::read_to_string(&cfg_path).unwrap();
    let jtmpl = || Graph::open(&root).meta().default_journal_template;

    let g = Graph::open(&root);
    assert_eq!(jtmpl(), None, "unset to begin with");

    // Set (key absent → inserted, NOT touching the commented decoy).
    g.set_default_journal_template(Some("Daily")).unwrap();
    assert_eq!(jtmpl().as_deref(), Some("Daily"));
    assert!(
        cfg().contains(":start-of-week 1"),
        "sibling key preserved: {}",
        cfg()
    );
    assert!(
        cfg().contains(";; :default-templates {:journals \"Commented\"}"),
        "comment preserved: {}",
        cfg()
    );

    // Replace (no duplicate key).
    Graph::open(&root)
        .set_default_journal_template(Some("Weekly"))
        .unwrap();
    assert_eq!(jtmpl().as_deref(), Some("Weekly"));
    assert_eq!(
        cfg().matches(":journals").count(),
        2,
        "one real + one commented :journals: {}",
        cfg()
    );

    // A multi-word name round-trips.
    Graph::open(&root)
        .set_default_journal_template(Some("My Daily Log"))
        .unwrap();
    assert_eq!(jtmpl().as_deref(), Some("My Daily Log"));

    // Clear → back to factory default (blank journals).
    Graph::open(&root)
        .set_default_journal_template(None)
        .unwrap();
    assert_eq!(jtmpl(), None);
    assert!(
        cfg().contains(":start-of-week 1"),
        "sibling still preserved after clear: {}",
        cfg()
    );

    // Preserve a SIBLING key inside :default-templates when clearing :journals.
    std::fs::write(
        &cfg_path,
        "{:default-templates {:journals \"D\" :pages \"P\"}}\n",
    )
    .unwrap();
    Graph::open(&root)
        .set_default_journal_template(None)
        .unwrap();
    assert_eq!(jtmpl(), None);
    assert!(
        cfg().contains(":pages \"P\""),
        "sibling inner key preserved: {}",
        cfg()
    );

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn set_default_journal_template_ignores_commented_journals_inside_map() {
    // `:journals` appears only inside a comment within the :default-templates map;
    // the writer must NOT edit the comment — it must insert a real key and leave
    // the comment + sibling untouched.
    let root = crate::test_support::fresh_dir("tine-jtmpl-c-");
    std::fs::create_dir_all(root.join("logseq")).unwrap();
    std::fs::create_dir_all(root.join("pages")).unwrap();
    let cfg_path = root.join("logseq").join("config.edn");
    std::fs::write(
        &cfg_path,
        "{:default-templates { ;; :journals \"Commented\"\n  :pages \"P\"}}\n",
    )
    .unwrap();
    Graph::open(&root)
        .set_default_journal_template(Some("Real"))
        .unwrap();
    let c = std::fs::read_to_string(&cfg_path).unwrap();
    assert!(
        c.contains(":journals \"Real\""),
        "real journals inserted: {}",
        c
    );
    assert!(
        c.contains(";; :journals \"Commented\""),
        "comment untouched: {}",
        c
    );
    assert!(c.contains(":pages \"P\""), "sibling preserved: {}", c);
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn set_default_journal_template_quoted_name_does_not_corrupt_config() {
    // A template name with an embedded quote is escaped on write; the escape-aware
    // value-end scan must then replace/clear only the value on the next edit,
    // never mis-scanning the `\"` and corrupting config.edn.
    let root = crate::test_support::fresh_dir("tine-jtmpl-q-");
    std::fs::create_dir_all(root.join("logseq")).unwrap();
    std::fs::create_dir_all(root.join("pages")).unwrap();
    let cfg_path = root.join("logseq").join("config.edn");
    std::fs::write(
        &cfg_path,
        "{:start-of-week 1\n :default-templates {:journals \"Old\"}}\n",
    )
    .unwrap();
    let cfg = || std::fs::read_to_string(&cfg_path).unwrap();

    Graph::open(&root)
        .set_default_journal_template(Some("My \"Daily\""))
        .unwrap();
    assert!(
        cfg().contains("\\\""),
        "embedded quote should be escaped: {}",
        cfg()
    );

    // Replace with a plain name: clean single :journals, sibling intact, old value gone.
    Graph::open(&root)
        .set_default_journal_template(Some("Plain"))
        .unwrap();
    let c = cfg();
    assert!(
        c.contains(":journals \"Plain\""),
        "value replaced cleanly: {}",
        c
    );
    assert_eq!(
        c.matches(":journals").count(),
        1,
        "exactly one :journals: {}",
        c
    );
    assert!(c.contains(":start-of-week 1"), "sibling preserved: {}", c);
    assert!(
        !c.contains("Daily"),
        "old quoted value fully removed: {}",
        c
    );

    // Clearing a value that contains an escaped quote removes the whole pair.
    std::fs::write(&cfg_path, "{:default-templates {:journals \"a\\\"b\"}}\n").unwrap();
    Graph::open(&root)
        .set_default_journal_template(None)
        .unwrap();
    assert!(
        !cfg().contains(":journals"),
        "journals cleared, no garbage: {}",
        cfg()
    );

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn set_default_journal_template_edn_aware_value_location() {
    // Round-4 audit: the value after `:journals` must be located/replaced as the
    // IMMEDIATE token, never "the next quote anywhere in the map" (which could land
    // on a later key's string value), and the outer `:default-templates` must not be
    // matched inside a string literal.
    let root = crate::test_support::fresh_dir("tine-jtmpl-edn-");
    std::fs::create_dir_all(root.join("logseq")).unwrap();
    std::fs::create_dir_all(root.join("pages")).unwrap();
    let cfg_path = root.join("logseq").join("config.edn");
    let cfg = || std::fs::read_to_string(&cfg_path).unwrap();

    // (a) `:journals` has a NON-string value (nil) and a later sibling has a string.
    // Setting must replace `nil`, not the `:pages` value.
    std::fs::write(
        &cfg_path,
        "{:default-templates {:journals nil :pages \"P\"}}\n",
    )
    .unwrap();
    Graph::open(&root)
        .set_default_journal_template(Some("X"))
        .unwrap();
    let c = cfg();
    assert!(
        c.contains(":journals \"X\""),
        "nil value replaced with X: {}",
        c
    );
    assert!(
        c.contains(":pages \"P\""),
        "later sibling string untouched: {}",
        c
    );
    assert!(!c.contains("nil"), "old nil value gone: {}", c);
    assert_eq!(
        Graph::open(&root)
            .meta()
            .default_journal_template
            .as_deref(),
        Some("X")
    );

    // Clearing the same shape removes only `:journals nil`, keeps `:pages "P"`.
    std::fs::write(
        &cfg_path,
        "{:default-templates {:journals nil :pages \"P\"}}\n",
    )
    .unwrap();
    Graph::open(&root)
        .set_default_journal_template(None)
        .unwrap();
    let c = cfg();
    assert!(!c.contains(":journals"), "journals pair removed: {}", c);
    assert!(
        c.contains(":pages \"P\""),
        "sibling string preserved on clear: {}",
        c
    );

    // (b) `:default-templates {…}` appears only INSIDE a string literal — it is not
    // the real key, so the writer must not edit it; it inserts a real key instead.
    std::fs::write(
        &cfg_path,
        "{:note \":default-templates {:journals \\\"fake\\\"}\"}\n",
    )
    .unwrap();
    Graph::open(&root)
        .set_default_journal_template(Some("Real"))
        .unwrap();
    let c = cfg();
    assert!(
        c.contains(":journals \"Real\""),
        "real journals inserted: {}",
        c
    );
    assert!(
        c.contains("fake"),
        "string-literal decoy preserved verbatim: {}",
        c
    );
    assert_eq!(
        Graph::open(&root)
            .meta()
            .default_journal_template
            .as_deref(),
        Some("Real")
    );

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn config_writers_skip_comment_between_key_and_value() {
    // A `;` comment between a key and its value must not mislead a writer (the
    // readers already skip it). Verify the writers do too — no duplicate key, the
    // real value is replaced.
    let root = crate::test_support::fresh_dir("tine-wr-cmt-");
    std::fs::create_dir_all(root.join("logseq")).unwrap();
    std::fs::create_dir_all(root.join("pages")).unwrap();
    let cfg_path = root.join("logseq").join("config.edn");

    std::fs::write(&cfg_path, "{:favorites ; note\n [\"Old\"]}\n").unwrap();
    Graph::open(&root).set_favorites(&["New".into()]).unwrap();
    let c = std::fs::read_to_string(&cfg_path).unwrap();
    assert_eq!(
        c.matches(":favorites").count(),
        1,
        "replaced, not duplicated: {c}"
    );
    assert!(!c.contains("\"Old\""), "old value gone: {c}");
    assert_eq!(Graph::open(&root).meta().favorites, vec!["New".to_string()]);

    std::fs::write(
        &cfg_path,
        "{:default-templates {:journals ; note\n \"Old\"}}\n",
    )
    .unwrap();
    Graph::open(&root)
        .set_default_journal_template(Some("New"))
        .unwrap();
    assert_eq!(
        Graph::open(&root)
            .meta()
            .default_journal_template
            .as_deref(),
        Some("New")
    );

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn deleted_journal_is_not_served_from_stale_cache() {
    use tine_names::PageKind;
    let root = crate::test_support::fresh_dir("tine-del-cache-");
    std::fs::create_dir_all(root.join("journals")).unwrap();
    std::fs::create_dir_all(root.join("pages")).unwrap();
    let jpath = root.join("journals").join("2026_06_18.md");
    std::fs::write(&jpath, "- hello\n").unwrap();

    let g = Graph::open(&root);
    // Warm the whole-graph cache so the journal is held in memory.
    let entries = g.journals_desc();
    assert_eq!(entries.len(), 1);
    let entry = entries[0].clone();
    assert!(g.load_page(&entry).is_ok());

    // External delete (OG Logseq / Syncthing) before the watcher reconciles.
    std::fs::remove_file(&jpath).unwrap();

    // load_page must report NotFound, NOT serve the cached copy — serving it with
    // a null rev would let a subsequent save recreate the deleted file.
    let err = g.load_page(&entry).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
    // load_named treats the vanished page as absent (Ok(None)), not an error.
    assert!(g
        .load_named(&entry.name, PageKind::Journal)
        .unwrap()
        .is_none());
    // The stale entry was evicted, so the feed no longer lists it.
    assert!(
        g.journals_desc().is_empty(),
        "deleted journal must drop out of the feed"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn query_open_tasks() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../samples/demo-graph");
    let store = store_at(&root);
    let groups = query_simple(&store, "(task TODO DOING)");
    let raws: Vec<String> = groups
        .iter()
        .flat_map(|gr| gr.blocks.iter().map(|b| b.raw.clone()))
        .collect();
    assert!(
        raws.iter().any(|r| r.starts_with("TODO Ship the M0")),
        "got: {raws:?}"
    );
    assert!(
        raws.iter().any(|r| r.starts_with("DOING Wire up")),
        "got: {raws:?}"
    );
    // A DONE task must not match.
    assert!(
        !raws.iter().any(|r| r.contains("DONE Validate")),
        "got: {raws:?}"
    );
}

#[test]
fn agenda_query_excludes_finished_tasks() {
    // The journal "Scheduled & Deadline" agenda (ui.ts::agendaQuery) must hide
    // DONE/CANCELED/CANCELLED items — matching OG's get-date-scheduled-or-deadlines
    // — while keeping open tasks AND marker-less scheduled blocks. A ±100y window
    // keeps the test robust against the real-clock `today` the engine resolves.
    let root = crate::test_support::fresh_dir("tine-agenda-");
    std::fs::create_dir_all(root.join("journals")).unwrap();
    std::fs::write(
        root.join("journals").join("2026_06_26.md"),
        "- TODO open task\n  SCHEDULED: <2026-06-27 Sat>\n\
         - DONE finished task\n  SCHEDULED: <2026-06-27 Sat>\n\
         - CANCELED dropped task\n  DEADLINE: <2026-06-27 Sat>\n\
         - CANCELLED british drop\n  DEADLINE: <2026-06-27 Sat>\n\
         - plain meeting\n  SCHEDULED: <2026-06-27 Sat>\n",
    )
    .unwrap();
    let store = store_at(&root);
    let q = "@block and (scheduled between '-36500d' and '+36500d' or deadline between '-36500d' and '+36500d') \
             and not (task in ('DONE', 'CANCELED', 'CANCELLED'))";
    let (query, view) = tine_query::parse_query_text(
        q,
        tine_query::QueryDialect::Tql,
        tine_config::date::JournalDate::today(),
    );
    let tine_store::IrAnswer::Result(answer) = store
        .whole_graph()
        .unwrap()
        .query_ir(
            tine_store::IrRequest::Run {
                query: &query,
                view: &view,
                context: &tine_query::ir::ExecutionContext::none(),
            },
            &tine_store::Cancel::default(),
        )
        .map(|answer| answer.expect("never cancelled"))
        .unwrap()
    else {
        panic!("query result");
    };
    let tine_index::query::QueryRows::Block { groups } = answer.rows else {
        panic!("block result");
    };
    let raws: Vec<String> = groups
        .iter()
        .flat_map(|gr| gr.blocks.iter().map(|b| b.raw.clone()))
        .collect();
    assert!(
        raws.iter().any(|r| r.starts_with("TODO open task")),
        "open task missing: {raws:?}"
    );
    assert!(
        raws.iter().any(|r| r.starts_with("plain meeting")),
        "marker-less missing: {raws:?}"
    );
    assert!(
        !raws.iter().any(|r| r.contains("DONE finished")),
        "DONE leaked: {raws:?}"
    );
    assert!(
        !raws.iter().any(|r| r.contains("CANCELED dropped")),
        "CANCELED leaked: {raws:?}"
    );
    assert!(
        !raws.iter().any(|r| r.contains("CANCELLED british")),
        "CANCELLED leaked: {raws:?}"
    );
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn trash_sync_conflict_refuses_real_pages() {
    let root = crate::test_support::fresh_dir("tine-trashconflict-");
    let pages = root.join("pages");
    std::fs::create_dir_all(&pages).unwrap();
    std::fs::create_dir_all(root.join("journals")).unwrap();
    std::fs::write(pages.join("Real.md"), "- keep me\n").unwrap();
    let conflict = "Real.sync-conflict-20260705-120000-ABCDEFG.md";
    std::fs::write(pages.join(conflict), "- other device\n").unwrap();

    let store = Store::open(&root, Default::default()).unwrap().0;
    // Refuses a genuine page — never trashes real data.
    assert!(conflicts::trash_sync_conflict(&store, None, "pages/Real.md").is_err());
    assert!(pages.join("Real.md").exists(), "real page must survive");
    // Trashes an actual conflict copy.
    conflicts::trash_sync_conflict(&store, None, &format!("pages/{conflict}")).unwrap();
    assert!(
        !pages.join(conflict).exists(),
        "conflict copy should be gone"
    );
    assert!(conflicts::list_sync_conflicts(&store).unwrap().is_empty());

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn sync_conflict_base_recognises_syncthing_and_dropbox() {
    use tine_names::file_kind::sync_conflict_base;
    // Syncthing.
    assert_eq!(
        sync_conflict_base("Foo.sync-conflict-20260705-120000-ABCDEFG"),
        Some("Foo")
    );
    // Dropbox variants.
    assert_eq!(
        sync_conflict_base("Foo (conflicted copy 2026-07-05)"),
        Some("Foo")
    );
    assert_eq!(
        sync_conflict_base("Foo (martin's conflicted copy 2026-07-05)"),
        Some("Foo")
    );
    // Not a conflict copy.
    assert_eq!(sync_conflict_base("Foo"), None);
    assert_eq!(sync_conflict_base("2026_06_26"), None);
    assert_eq!(sync_conflict_base("My (draft) page"), None);
}

#[test]
fn sync_conflict_copies_excluded_from_pages_and_surfaced_separately() {
    let root = crate::test_support::fresh_dir("tine-syncconflict-test-");
    std::fs::create_dir_all(root.join("journals")).unwrap();
    std::fs::create_dir_all(root.join("pages")).unwrap();
    // A real page + its Syncthing conflict copy (shares the id::, so exercises the
    // "must not churn the id space" reason to keep it out of the cache).
    std::fs::write(
        root.join("pages").join("Foo.md"),
        "- hello\n  id:: aaaaaaaa-0000-0000-0000-0000000000ff\n",
    )
    .unwrap();
    std::fs::write(
        root.join("pages")
            .join("Foo.sync-conflict-20260705-120000-ABCDEFG.md"),
        "- hello from the other device\n  id:: aaaaaaaa-0000-0000-0000-0000000000ff\n",
    )
    .unwrap();
    // A journal + its conflict copy.
    std::fs::write(root.join("journals").join("2026_06_26.md"), "- day one\n").unwrap();
    std::fs::write(
        root.join("journals")
            .join("2026_06_26.sync-conflict-20260705-130000-ABCDEFG.md"),
        "- day one, edited elsewhere\n",
    )
    .unwrap();

    let g = Graph::open(&root);
    let store = Store::open(&root, Default::default()).unwrap().0;

    // The conflict copies must NOT appear as pages/journals.
    let names: Vec<String> = g.list_pages().into_iter().map(|p| p.name).collect();
    assert!(
        names.iter().any(|n| n == "Foo"),
        "real page missing: {names:?}"
    );
    assert!(
        !names.iter().any(|n| n.contains("sync-conflict")),
        "conflict copy leaked into page list: {names:?}"
    );

    // They ARE surfaced by list_sync_conflicts, each pointing at its winner.
    let mut conflicts = conflicts::list_sync_conflicts(&store).unwrap();
    conflicts.sort_by(|a, b| a.base_name.cmp(&b.base_name));
    assert_eq!(conflicts.len(), 2, "conflicts: {conflicts:?}");
    let foo = conflicts
        .iter()
        .find(|c| c.base_name == "Foo")
        .expect("Foo conflict");
    assert_eq!(foo.base_path.as_deref(), Some("pages/Foo.md"));
    assert!(foo.tag.starts_with("sync-conflict-"), "tag: {}", foo.tag);
    assert!(
        foo.preview.contains("other device"),
        "preview: {}",
        foo.preview
    );
    let jrnl = conflicts
        .iter()
        .find(|c| c.base_name != "Foo")
        .expect("journal conflict");
    assert_eq!(jrnl.base_path.as_deref(), Some("journals/2026_06_26.md"));

    std::fs::remove_dir_all(&root).ok();
}

#[cfg(unix)]
#[test]
fn page_symlinks_are_not_indexed_or_reconciled() {
    use std::os::unix::fs::symlink;

    let root = crate::test_support::fresh_dir("tine-page-symlink-");
    let outside_dir = tempfile::tempdir().unwrap();
    let outside = outside_dir.path().join("outside.md");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    std::fs::create_dir_all(root.join("journals")).unwrap();
    std::fs::write(&outside, "- outside secret\n").unwrap();
    let link = root.join("pages/Secret.md");
    symlink(&outside, &link).unwrap();

    let (store, _, _) = Store::open(&root, Default::default()).unwrap();
    let before = store.whole_graph().unwrap();
    assert!(before
        .inventory(tine_names::inventory::InventoryScope::All)
        .0
        .iter()
        .all(|entry| entry.name != "Secret"));
    let id = store.file_id(tine_store::Area::Pages, "Secret.md").unwrap();
    assert!(store.path_for_os_handoff(&id, false).is_err());
    store.refresh(tine_store::Depth::Stamps).unwrap();
    assert_eq!(store.whole_graph().unwrap().rev(), before.rev());
    assert!(link.exists());

    store.close();
    std::fs::remove_dir_all(&root).ok();
    std::fs::remove_file(&outside).ok();
}

#[test]
fn graph_meta_carries_the_configured_default_home_page() {
    let root = crate::test_support::fresh_dir("tine-default-home-");
    std::fs::create_dir_all(root.join("logseq")).unwrap();
    std::fs::create_dir_all(root.join("pages")).unwrap();
    let cfg_path = root.join("logseq").join("config.edn");
    std::fs::write(&cfg_path, "{:start-of-week 1}\n").unwrap();
    assert_eq!(Graph::open(&root).meta().default_home, None);

    std::fs::write(
        &cfg_path,
        "{;; :default-home {:page \"Commented\"}\n :default-home {:sidebar [\"Contents\"] :page \"Directory\"}}\n",
    )
    .unwrap();
    assert_eq!(
        Graph::open(&root).meta().default_home.as_deref(),
        Some("Directory")
    );
    let _ = std::fs::remove_dir_all(&root);
}
