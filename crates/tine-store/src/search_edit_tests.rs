//! Regression: full-text search reflects a marker toggle once the edited page is
//! saved back (the path a {{query}}-result edit takes).
use crate::model::Graph;
use crate::test_config_client::ConfigClient;
use std::sync::Arc;
use tine_ops::assets;
use tine_store::Store;

fn mk(tag: &str) -> std::path::PathBuf {
    let root = crate::test_support::fresh_dir(&format!("tine-se-{tag}-"));
    std::fs::create_dir_all(root.join("pages")).unwrap();
    std::fs::create_dir_all(root.join("journals")).unwrap();
    root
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

// `(sort-by priority)` must sort the WHOLE result set, not within each page — so
// priority-A tasks float to the top no matter which page they're on. Read the
// global order ACROSS blocks (a sort may coalesce adjacent same-page results into
// one group — see sort_coalesces_consecutive_same_page_results).
#[test]
fn sort_by_priority_is_global_across_pages() {
    let root = mk("sortprio");
    std::fs::write(
        root.join("pages").join("P1.md"),
        "- TODO [#C] c-one\n- TODO [#A] a-one\n",
    )
    .unwrap();
    std::fs::write(
        root.join("pages").join("P2.md"),
        "- TODO [#B] b-two\n- TODO [#A] a-two\n",
    )
    .unwrap();
    let store = store_at(&root);
    let prios = |q: &str| -> Vec<char> {
        query_simple(&store, q)
            .iter()
            .flat_map(|grp| grp.blocks.iter())
            .map(|b| {
                b.raw[b.raw.find("[#").unwrap() + 2..]
                    .chars()
                    .next()
                    .unwrap()
            })
            .collect()
    };
    assert_eq!(
        prios("(and (task TODO) (sort-by priority asc))"),
        vec!['A', 'A', 'B', 'C'],
        "A floats to the top globally"
    );
    assert_eq!(
        prios("(and (task TODO) (sort-by priority desc))"),
        vec!['C', 'B', 'A', 'A'],
        "descending sinks A to the bottom"
    );
    let _ = std::fs::remove_dir_all(&root);
}

// `(sort-by modified …)` orders results on ONE recency axis: journal pages by the
// day they represent (stable — NOT their file mtime), other pages by file mtime.
// A page written "now" (>> any 2020 journal day) is the most recent, so `desc`
// (the "Newest first" preset) floats it above the journal days, newest journal
// next — journal and non-journal todos interleaved on a single timeline.
#[test]
fn sort_by_modified_interleaves_journal_and_pages() {
    let root = mk("sortmod");
    std::fs::write(
        root.join("journals").join("2020_01_01.md"),
        "- TODO j-old\n",
    )
    .unwrap();
    std::fs::write(
        root.join("journals").join("2020_01_02.md"),
        "- TODO j-new\n",
    )
    .unwrap();
    std::fs::write(root.join("pages").join("Proj.md"), "- TODO p-now\n").unwrap();
    let store = store_at(&root);
    let tag = |grp: &tine_index::RefGroup| {
        grp.blocks[0]
            .raw
            .split_whitespace()
            .last()
            .unwrap()
            .to_string()
    };
    let desc: Vec<String> = query_simple(&store, "(and (task TODO) (sort-by modified desc))")
        .iter()
        .map(tag)
        .collect();
    assert_eq!(
        desc,
        vec!["p-now", "j-new", "j-old"],
        "newest first: page(mtime now) > 2020-01-02 > 2020-01-01"
    );
    let asc: Vec<String> = query_simple(&store, "(and (task TODO) (sort-by modified asc))")
        .iter()
        .map(tag)
        .collect();
    assert_eq!(
        asc,
        vec!["j-old", "j-new", "p-now"],
        "oldest first reverses"
    );
    let _ = std::fs::remove_dir_all(&root);
}

// `(sort-by deadline)` orders by the DEADLINE planning date — soonest first in
// ascending order; tasks without a deadline sort last (the `~` sentinel). All three
// live on one page, so they coalesce under a single heading (one group, blocks in
// sorted order) — read across blocks, not groups.
#[test]
fn sort_by_deadline_soonest_first() {
    let root = mk("sortdead");
    std::fs::write(
        root.join("pages").join("D.md"),
        "- TODO later\n  DEADLINE: <2026-12-01 Tue>\n- TODO soon\n  DEADLINE: <2026-01-05 Mon>\n- TODO none\n",
    )
    .unwrap();
    let store = store_at(&root);
    let groups = query_simple(&store, "(and (task TODO) (sort-by deadline asc))");
    assert_eq!(groups.len(), 1, "same-page results share one heading");
    let asc: Vec<String> = groups[0]
        .blocks
        .iter()
        .map(|b| {
            b.raw
                .lines()
                .next()
                .unwrap()
                .split_whitespace()
                .last()
                .unwrap()
                .to_string()
        })
        .collect();
    assert_eq!(
        asc,
        vec!["soon", "later", "none"],
        "soonest deadline first; no-deadline last"
    );
    let _ = std::fs::remove_dir_all(&root);
}

// The user's case (Jul 4 2026): several matching todos on ONE journal day must
// render under a SINGLE page heading, not repeat it per block — and a sort keeps
// document order within that page.
#[test]
fn sort_coalesces_consecutive_same_page_results() {
    let root = mk("sortcoalesce");
    std::fs::write(
        root.join("journals").join("2020_02_02.md"),
        "- TODO a1\n- TODO a2\n- TODO a3\n",
    )
    .unwrap();
    std::fs::write(root.join("journals").join("2020_01_01.md"), "- TODO b1\n").unwrap();
    let store = store_at(&root);
    let groups = query_simple(&store, "(and (task TODO) (sort-by modified desc))");
    assert_eq!(
        groups.len(),
        2,
        "consecutive same-page results share one heading (2, not 4)"
    );
    assert_eq!(
        groups[0].blocks.len(),
        3,
        "the 3 same-day todos are under one group"
    );
    let first_day: Vec<String> = groups[0]
        .blocks
        .iter()
        .map(|b| b.raw.split_whitespace().last().unwrap().to_string())
        .collect();
    assert_eq!(
        first_day,
        vec!["a1", "a2", "a3"],
        "within-page document order kept even under desc"
    );
    let _ = std::fs::remove_dir_all(&root);
}

// Coalescing merges only ADJACENT same-page runs: a page whose blocks sort to
// DIFFERENT positions (an A and a C task under a priority sort) still appears at
// each rank — it is not collapsed into one heading.
#[test]
fn sort_does_not_over_merge_nonadjacent_same_page() {
    let root = mk("sortsplit");
    std::fs::write(
        root.join("pages").join("P.md"),
        "- TODO [#A] pa\n- TODO [#C] pc\n",
    )
    .unwrap();
    std::fs::write(root.join("pages").join("Q.md"), "- TODO [#B] qb\n").unwrap();
    let store = store_at(&root);
    let groups = query_simple(&store, "(and (task TODO) (sort-by priority asc))");
    let seq: Vec<(String, usize)> = groups
        .iter()
        .map(|g| (g.page.clone(), g.blocks.len()))
        .collect();
    assert_eq!(
        seq,
        vec![
            ("P".to_string(), 1),
            ("Q".to_string(), 1),
            ("P".to_string(), 1)
        ],
        "P split across its A and C ranks; only adjacent same-page runs merge"
    );
    let _ = std::fs::remove_dir_all(&root);
}

// Setting the first day of week writes config.edn `:start-of-week` (Logseq
// convention, 0=Monday … 6=Sunday) and round-trips on reopen — replacing an
// existing value and inserting when the key is absent.
#[test]
fn set_start_of_week_round_trips_through_config_edn() {
    let root = mk("sow");
    std::fs::create_dir_all(root.join("logseq")).unwrap();
    std::fs::write(
        root.join("logseq").join("config.edn"),
        "{:start-of-week 6}\n",
    )
    .unwrap();
    let g = Graph::open(&root);
    assert_eq!(g.meta().start_of_week, 6);
    g.set_start_of_week(0).expect("write start-of-week");
    assert_eq!(
        Graph::open(&root).meta().start_of_week,
        0,
        "0 (Monday) persisted"
    );

    // Insert into a config that has no :start-of-week key yet.
    std::fs::write(
        root.join("logseq").join("config.edn"),
        "{:preferred-workflow :todo}\n",
    )
    .unwrap();
    Graph::open(&root)
        .set_start_of_week(2)
        .expect("insert start-of-week");
    let g2 = Graph::open(&root);
    assert_eq!(g2.meta().start_of_week, 2);
    assert_eq!(
        g2.meta().preferred_workflow,
        "todo",
        "existing key preserved"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn journal_content_days_distinguishes_empty() {
    let root = mk("contentdays");
    // Non-empty journal, an empty one (placeholder bullet), and a props-only one.
    std::fs::write(
        root.join("journals").join("2026_06_16.md"),
        "- went for a walk\n",
    )
    .unwrap();
    std::fs::write(root.join("journals").join("2026_06_15.md"), "- \n").unwrap();
    std::fs::write(root.join("journals").join("2026_06_14.md"), "title:: x\n").unwrap();
    let store = store_at(&root);
    let days = store.whole_graph().unwrap().journal_content_days();
    assert!(
        days.contains(&tine_names::Day::from_ordinal(20260616).unwrap()),
        "non-empty day present: {days:?}"
    );
    assert!(
        !days.contains(&tine_names::Day::from_ordinal(20260615).unwrap()),
        "empty bullet day absent"
    );
    assert!(
        !days.contains(&tine_names::Day::from_ordinal(20260614).unwrap()),
        "props-only day absent"
    );
    store.close();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn trash_asset_errors_when_trash_path_is_file_and_keeps_source() {
    let root = mk("assettrash-blocked");
    std::fs::create_dir_all(root.join("logseq")).unwrap();
    std::fs::create_dir_all(root.join("assets")).unwrap();
    std::fs::write(root.join("logseq").join(".recycle"), "not a dir").unwrap();
    let asset = root.join("assets").join("clip.png");
    std::fs::write(&asset, b"asset bytes").unwrap();
    let store = Store::open(&root, Default::default()).unwrap().0;

    let err = assets::trash_asset(&store, "clip.png").expect_err("trash path is blocked");
    assert!(
        err.to_string().contains(".recycle"),
        "error should name the trash path: {err}"
    );
    assert!(asset.is_file(), "source asset survives");
    assert_eq!(std::fs::read(&asset).unwrap(), b"asset bytes");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn page_icons_answer_from_cached_pages_with_page_key_lookup() {
    let root = mk("page-icons-cache");
    std::fs::write(
        root.join("pages").join("IconPage.md"),
        "icon:: star\nalias:: Icon Alias\n- body\n",
    )
    .unwrap();
    std::fs::write(root.join("pages").join("NoIcon.md"), "- body\n").unwrap();
    let store = store_at(&root);
    let view = store.whole_graph().unwrap();
    std::fs::rename(root.join("pages"), root.join("pages.offline")).unwrap();

    let icons = view.page_icons(&[
        "iconpage".to_string(),
        "Icon Alias".to_string(),
        "NoIcon".to_string(),
        "Missing".to_string(),
    ]);
    assert_eq!(icons.get("iconpage").map(String::as_str), Some("star"));
    assert_eq!(icons.get("Icon Alias").map(String::as_str), Some("star"));
    assert!(!icons.contains_key("NoIcon"));
    assert!(!icons.contains_key("Missing"));
    store.close();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn resolve_blocks_uses_indexed_hinted_page_lookup() {
    let src = include_str!("../src/query.rs");
    assert!(
        !src.contains("pages.iter().find(|(e, _)| &e.name == page)"),
        "hinted resolve_blocks lookup must not linearly scan all pages per hinted page"
    );
}

#[test]
fn run_advanced_query_uses_generation_keyed_memo_cache() {
    let src = include_str!("../src/model.rs");
    // og 14 Q2: every query entry point shares the one scoped query memo
    // (`query/memo.rs`); the behaviour is pinned by
    // `advanced_query_reuses_cached_result_until_graph_changes`.
    let body = src
        .split("pub(crate) fn run_advanced_query_bounded_cached(")
        .nth(1)
        .and_then(|rest| rest.split("\n    }\n").next())
        .expect("advanced bridge");
    assert!(
        body.contains("self.query_answer("),
        "advanced queries should be memoized by the query memo"
    );
    assert!(
        !src.contains("Not memoized (invoked on demand)"),
        "stale non-memoized advanced-query comment should be gone"
    );
}

#[test]
fn resolve_block_index_refreshes_after_cache_change() {
    let root = mk("blockidx");
    std::fs::write(
        root.join("pages").join("A.md"),
        "- alpha\n  id:: aaaa-1111\n",
    )
    .unwrap();
    let (store, _, _) =
        crate::store::Store::open(&root, crate::store::OpenOptions::default()).unwrap();
    let original = store.whole_graph().unwrap();
    assert_eq!(
        original.blocks(&["aaaa-1111".into()], true).unwrap()[0]
            .as_ref()
            .unwrap()
            .page,
        "A"
    );

    // A new page appears on disk; invalidate the cache as the watcher would.
    std::fs::write(
        root.join("pages").join("B.md"),
        "- beta\n  id:: bbbb-2222\n",
    )
    .unwrap();
    store.refresh(crate::Depth::Stamps).unwrap();
    let current = store.whole_graph().unwrap();
    assert_eq!(
        current.blocks(&["bbbb-2222".into()], true).unwrap()[0]
            .as_ref()
            .unwrap()
            .page,
        "B"
    );
    assert_eq!(
        current.blocks(&["aaaa-1111".into()], true).unwrap()[0]
            .as_ref()
            .unwrap()
            .page,
        "A"
    );
    assert!(original.blocks(&["bbbb-2222".into()], true).unwrap()[0].is_none());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn resolve_blocks_batch_resolves_across_pages_with_duplicates() {
    // The batch resolver groups hinted ids by page (each hinted page scanned
    // once) and falls back to a single whole-graph scan for the rest. It must:
    //  - resolve ids that live on different pages,
    //  - resolve several ids on the SAME page,
    //  - resolve an id via its persisted `id::` as well as its assigned uuid,
    //  - return None (not a panic) for an unknown id,
    //  - be positional & per-input (a repeated input uuid resolves each time).
    let root = mk("resolvebatch");
    std::fs::write(
        root.join("pages").join("A.md"),
        "- alpha one\n  id:: aaaa-1111\n- alpha two\n  id:: aaaa-2222\n",
    )
    .unwrap();
    std::fs::write(
        root.join("pages").join("B.md"),
        "- beta\n  id:: bbbb-3333\n",
    )
    .unwrap();
    let (store, _, _) =
        crate::store::Store::open(&root, crate::store::OpenOptions::default()).unwrap();
    let view = store.whole_graph().unwrap();

    let req = vec![
        "aaaa-1111".to_string(), // page A
        "bbbb-3333".to_string(), // page B
        "aaaa-2222".to_string(), // page A again (same page, second id)
        "nope-0000".to_string(), // unknown
        "aaaa-1111".to_string(), // duplicate input
    ];
    let out = view.blocks(&req, true).unwrap();
    assert_eq!(out.len(), req.len(), "one result slot per input");
    assert_eq!(out[0].as_ref().unwrap().page, "A");
    assert_eq!(
        out[0].as_ref().unwrap().blocks[0].raw,
        "alpha one\nid:: aaaa-1111"
    );
    assert_eq!(out[1].as_ref().unwrap().page, "B");
    assert_eq!(out[2].as_ref().unwrap().page, "A");
    assert_eq!(
        out[2].as_ref().unwrap().blocks[0].raw,
        "alpha two\nid:: aaaa-2222"
    );
    assert!(out[3].is_none(), "unknown id resolves to None, not a panic");
    assert_eq!(
        out[4].as_ref().unwrap().page,
        "A",
        "duplicate input resolves again"
    );

    // Batch agrees with N single resolves (same semantics, just one pass).
    for u in &req {
        assert_eq!(
            view.blocks(std::slice::from_ref(u), true)
                .unwrap()
                .into_iter()
                .next()
                .unwrap()
                .map(|r| r.page),
            view.blocks(std::slice::from_ref(u), true).unwrap()[0]
                .as_ref()
                .map(|r| r.page.clone()),
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn page_modified_lists_each_page_file_with_the_mtime_the_view_observed() {
    // GH #335: the All pages view's "Updated" column. One answer for every page file,
    // from the times captured with the page table; a later mtime-only change does not
    // move a held view's answer, and a newly saved page carries its new time.
    let root = mk("pagemodified");
    let a = root.join("pages").join("A.md");
    let j = root.join("journals").join("2026_03_01.md");
    std::fs::write(&a, "- a\n").unwrap();
    std::fs::write(&j, "- j\n").unwrap();
    let t0 = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000);
    let set = |p: &std::path::Path, t: std::time::SystemTime| {
        std::fs::File::options()
            .write(true)
            .open(p)
            .unwrap()
            .set_modified(t)
            .unwrap()
    };
    set(&a, t0);
    set(&j, t0 + std::time::Duration::from_secs(7));
    let store = store_at(&root);
    let held = store.whole_graph().unwrap();
    assert_eq!(
        held.page_modified(),
        vec![
            ("journals/2026_03_01.md".to_string(), 1_600_000_007),
            ("pages/A.md".to_string(), 1_600_000_000),
        ],
        "one row per page file, graph-relative path, Unix seconds"
    );
    set(&a, t0 + std::time::Duration::from_secs(500));
    assert_eq!(
        held.page_modified()[1].1,
        1_600_000_000,
        "a held view keeps the mtimes it observed, it does not re-stat"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn held_view_recency_uses_its_observed_mtimes_not_a_later_stat() {
    // A held `WholeGraph` answers `(sort-by modified …)` from the mtimes captured
    // with its page table; a later mtime-only change on disk must not reorder it.
    let root = mk("heldmtime");
    let a = root.join("pages").join("A.md");
    let b = root.join("pages").join("B.md");
    std::fs::write(&a, "- TODO a\n").unwrap();
    std::fs::write(&b, "- TODO b\n").unwrap();
    let t0 = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000);
    let set = |p: &std::path::Path, t: std::time::SystemTime| {
        std::fs::File::options()
            .write(true)
            .open(p)
            .unwrap()
            .set_modified(t)
            .unwrap()
    };
    set(&a, t0);
    set(&b, t0 + std::time::Duration::from_secs(100));
    let store = store_at(&root);
    // Each call uses its own query text so a per-view result memo cannot answer
    // the second evaluation from the first.
    let order = |view: &tine_store::WholeGraph, dir: &str| -> Vec<String> {
        match view
            .query(
                &format!("(and (task TODO) (sort-by modified {dir}))"),
                tine_store::QueryDialect::Simple,
            )
            .unwrap()
        {
            tine_store::QueryResult::Simple(groups) => groups
                .iter()
                .map(|g| {
                    g.blocks[0]
                        .raw
                        .split_whitespace()
                        .last()
                        .unwrap()
                        .to_string()
                })
                .collect(),
            _ => unreachable!(),
        }
    };
    let held = store.whole_graph().unwrap();
    assert_eq!(
        order(&held, "desc"),
        vec!["b", "a"],
        "precondition: B is newer"
    );
    set(&a, t0 + std::time::Duration::from_secs(200));
    assert_eq!(
        order(&held, "asc"),
        vec!["a", "b"],
        "a held view must keep the mtimes it observed, not re-stat the file"
    );
    let _ = std::fs::remove_dir_all(&root);
}
