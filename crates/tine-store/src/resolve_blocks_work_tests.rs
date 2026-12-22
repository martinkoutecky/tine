//! I-13 (D-20261022-GX, related to GH #746): resolving `((uuid))` references
//! touches only the pages that hold the requested blocks, never every page,
//! and answers exactly what a scan of every page in page order would.
use tine_store::test_host_probes as probes;
use tine_store::{Depth, OpenOptions, Store};

/// Enough pages that any per-call whole-graph pass dwarfs the allowed work.
const BALLAST: usize = 1_500;
const TARGET: &str = "aaaaaaaa-0000-4000-8000-000000000001";
const DUPLICATE: &str = "aaaaaaaa-0000-4000-8000-000000000002";
const EXTERNAL: &str = "aaaaaaaa-0000-4000-8000-000000000003";
const DANGLING: &str = "aaaaaaaa-0000-4000-8000-0000000000ff";

fn ballast_id(i: usize) -> String {
    format!("bbbbbbbb-0000-4000-8000-{i:012}")
}

fn graph(tag: &str) -> tempfile::TempDir {
    let root = tempfile::Builder::new()
        .prefix(&format!("tine-resolve-work-{tag}-"))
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
    write("Other.md", "- unrelated\n".into());
    write(
        "Refs.md",
        format!("- see (({TARGET})) (({DUPLICATE})) (({DANGLING}))\n"),
    );
    root
}

fn open(root: &std::path::Path) -> Store {
    Store::open(root, OpenOptions::default()).unwrap().0
}

fn first_line(raw: &str) -> String {
    raw.lines().next().unwrap_or("").to_owned()
}

fn resolve(store: &Store, ids: &[&str]) -> (Vec<Option<(String, String)>>, usize) {
    probes::view_resolve_blocks_check(&store.whole_graph().unwrap(), ids)
}

#[test]
fn dangling_and_hinted_refs_walk_only_the_owning_pages() {
    let root = graph("dangling");
    let store = open(root.path());
    let (got, touched) = resolve(&store, &[DANGLING]);
    assert_eq!(got, vec![None]);
    assert_eq!(
        touched, 0,
        "a dangling ref is answered without walking pages"
    );

    let (got, touched) = resolve(&store, &[TARGET, TARGET, DANGLING]);
    assert_eq!(got[0].as_ref().unwrap().0, "Target");
    assert_eq!(touched, 1, "hinted refs walk only their page");

    let many: Vec<String> = (0..40).map(ballast_id).collect();
    let mut ids: Vec<&str> = many.iter().map(String::as_str).collect();
    ids.push(DANGLING);
    let (_, touched) = resolve(&store, &ids);
    assert_eq!(touched, 40, "one walk per owning page");
    store.close();
}

#[test]
fn duplicate_ids_answer_the_first_page_in_page_order() {
    let root = graph("duplicate");
    let store = open(root.path());
    let (got, touched) = resolve(&store, &[DUPLICATE]);
    assert!(got[0].is_some());
    assert_eq!(touched, 1, "the first owner holds the answer");
    store.close();
}

#[test]
fn an_external_edit_and_a_rename_keep_answers() {
    let root = graph("external");
    let store = open(root.path());
    resolve(&store, &[TARGET]);
    std::fs::write(
        root.path().join("pages/Ext.md"),
        format!("- added outside\n  id:: {EXTERNAL}\n"),
    )
    .unwrap();
    store.refresh(Depth::Stamps).unwrap();
    let (got, touched) = resolve(&store, &[EXTERNAL]);
    assert_eq!(got, vec![Some(("Ext".into(), "added outside".into()))]);
    assert_eq!(touched, 1);

    std::fs::rename(
        root.path().join("pages/Target.md"),
        root.path().join("pages/Renamed.md"),
    )
    .unwrap();
    store.refresh(Depth::Stamps).unwrap();
    let (got, touched) = resolve(&store, &[TARGET]);
    assert_eq!(got, vec![Some(("Renamed".into(), "target".into()))]);
    assert_eq!(touched, 1);

    // A title:: rename keeps the file and changes the page name.
    std::fs::write(
        root.path().join("pages/Renamed.md"),
        format!("title:: Titled\n\n- target\n  id:: {TARGET}\n"),
    )
    .unwrap();
    store.refresh(Depth::Stamps).unwrap();
    let (got, touched) = resolve(&store, &[TARGET]);
    assert_eq!(got, vec![Some(("Titled".into(), "target".into()))]);
    assert_eq!(touched, 1);
    store.close();
}

/// Acceptance on a real graph (run by hand on a COPY):
/// `TINE_RESOLVE_GRAPH=<copy> TINE_RESOLVE_OUT=<file> cargo test --release -p tine-store
/// --lib acceptance_resolve_every_reference -- --ignored --nocapture`. Resolves every
/// `((uuid))` the graph references and every block id it holds, checks each
/// answer against one full scan in page order, and writes the referenced
/// ids' `id<TAB>page<TAB>first line` rows.
#[test]
#[ignore]
fn acceptance_resolve_every_reference_in_a_graph() {
    let Ok(root) = std::env::var("TINE_RESOLVE_GRAPH") else {
        return;
    };
    let store = crate::store::Store::open(
        std::path::Path::new(&root),
        crate::store::OpenOptions::default(),
    )
    .unwrap()
    .0;
    let view = store.whole_graph().unwrap();
    // The full-scan answer for every held id: first page in page order, then
    // walk order (one pass).
    let started = std::time::Instant::now();
    let (refs, oracle) = view.graph.with_pages(|pages| {
        fn visit(
            blocks: &[tine_text::doc::DocBlock],
            page: &str,
            oracle: &mut std::collections::HashMap<String, (String, String)>,
        ) {
            for block in blocks {
                let answer = || (page.to_owned(), first_line(block.raw()));
                oracle.entry(block.uuid.to_string()).or_insert_with(answer);
                if let Some(id) = block.property("id") {
                    oracle.entry(id).or_insert_with(answer);
                }
                visit(&block.children, page, oracle);
            }
        }
        let mut refs = std::collections::BTreeSet::new();
        let mut oracle = std::collections::HashMap::new();
        for (entry, doc) in pages.iter() {
            refs.extend(tine_text::page_properties::document_block_ref_counts(doc).into_keys());
            visit(&doc.roots, &entry.name, &mut oracle);
        }
        (refs, oracle)
    });
    let scan_time = started.elapsed();
    let started = std::time::Instant::now();
    view.graph.block_owner_page("", true);
    let lookup_time = started.elapsed();
    let dangling: Vec<String> = refs
        .iter()
        .filter(|id| !oracle.contains_key(*id))
        .cloned()
        .collect();
    let time = |ids: &[String]| {
        let before = crate::query::resolve_pages_touched();
        let started = std::time::Instant::now();
        let out: Vec<_> = ids
            .chunks(crate::store::RESULT_BRIDGE_MAX_ROWS)
            .flat_map(|chunk| view.blocks(chunk, true).unwrap())
            .collect();
        (
            out,
            started.elapsed(),
            crate::query::resolve_pages_touched() - before,
        )
    };
    let (_, dangling_time, dangling_walks) = time(&dangling);
    let refs: Vec<String> = refs.into_iter().collect();
    let (ref_out, ref_time, ref_walks) = time(&refs);
    let held: Vec<String> = oracle.keys().cloned().collect();
    let (held_out, held_time, held_walks) = time(&held);
    let answer = |group: Option<tine_index::RefGroup>| {
        group.map(|group| (group.page, first_line(&group.blocks[0].raw)))
    };
    let ref_answers: Vec<_> = ref_out.into_iter().map(answer).collect();
    let mismatches = refs
        .iter()
        .zip(&ref_answers)
        .filter(|(id, got)| oracle.get(*id) != got.as_ref())
        .count()
        + held
            .iter()
            .zip(held_out.into_iter().map(answer))
            .filter(|(id, got)| oracle.get(*id) != got.as_ref())
            .count();
    let pages = view.graph.with_pages(|pages| pages.len());
    eprintln!(
        "pages {pages}; held ids {} (index lookup {lookup_time:?}; full scan {scan_time:?}); \
         refs {} in {ref_time:?} ({ref_walks} page walks); dangling {} in {dangling_time:?} \
         ({dangling_walks} walks); all held ids in {held_time:?} ({held_walks} walks); \
         mismatches {mismatches}",
        held.len(),
        refs.len(),
        dangling.len(),
    );
    if let Ok(path) = std::env::var("TINE_RESOLVE_OUT") {
        let rows: String = refs
            .iter()
            .zip(&ref_answers)
            .map(|(id, answer)| match answer {
                Some((page, line)) => format!("{id}\t{page}\t{line}\n"),
                None => format!("{id}\t-\t-\n"),
            })
            .collect();
        std::fs::write(path, rows).unwrap();
    }
    assert_eq!(mismatches, 0);
    store.close();
}
