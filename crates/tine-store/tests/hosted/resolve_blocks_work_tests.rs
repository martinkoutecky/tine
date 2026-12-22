//! Tests of `resolve_blocks_work_tests` that need a page host or the write engine: they run over the
//! library build of the store, in the integration target, under the module path they had.
//! I-13 (D-20261022-GX, related to GH #746): resolving `((uuid))` references
//! touches only the pages that hold the requested blocks, never every page,
//! and answers exactly what a scan of every page in page order would.
use tine_names::PageId;
use tine_store::test_host_probes as probes;
use tine_store::{Depth, EditKind, OpenOptions, SaveBase, Store};

/// Enough pages that any per-call whole-graph pass dwarfs the allowed work.
const BALLAST: usize = 1_500;

const TARGET: &str = "aaaaaaaa-0000-4000-8000-000000000001";
const DUPLICATE: &str = "aaaaaaaa-0000-4000-8000-000000000002";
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

fn resolve(store: &Store, ids: &[&str]) -> (Vec<Option<(String, String)>>, usize) {
    probes::view_resolve_blocks_check(&store.whole_graph().unwrap(), ids)
}

fn save(store: &std::sync::Arc<Store>, rel: &str, edit: impl FnOnce(&mut tine_index::PageDto)) {
    let host_writer = crate::test_host_writer::HostWriter::start(store);
    let id = PageId::from(rel.to_owned());
    let mut read = store.page(&id).unwrap();
    edit(&mut read.doc);
    host_writer
        .save(
            EditKind::ReplacePage,
            &id,
            SaveBase::Existing(read.rev),
            &read.doc,
        )
        .unwrap();
}

#[test]
fn a_moved_block_resolves_on_its_new_page() {
    let _integration = crate::integration_lock();
    let root = graph("moved");
    let store = open(root.path());
    let store = std::sync::Arc::new(store);
    resolve(&store, &[TARGET]);
    // Tine's own move: the copy lands first, then the original goes.
    save(&store, "pages/Other.md", |page| {
        let mut moved = page.blocks[0].clone();
        moved.id = TARGET.into();
        moved.raw = format!("moved here\nid:: {TARGET}");
        page.blocks.push(moved);
    });
    let (got, _) = resolve(&store, &[TARGET]);
    assert_eq!(got[0].as_ref().unwrap().0.as_str(), {
        // Both pages hold it now; the answer is the first in page order.
        let view = store.whole_graph().unwrap();
        probes::view_scan_block_owner_page(&view, TARGET).unwrap()
    });
    save(&store, "pages/Target.md", |page| {
        page.blocks.remove(0);
    });
    let (got, touched) = resolve(&store, &[TARGET]);
    assert_eq!(
        got,
        vec![Some(("Other".into(), "moved here".into()))],
        "the block resolves on its new page"
    );
    assert_eq!(touched, 1, "a moved block walks only its new page");

    // An external editor moves it back.
    std::fs::write(
        root.path().join("pages/Other.md"),
        "- unrelated\n".to_string(),
    )
    .unwrap();
    std::fs::write(
        root.path().join("pages/Target.md"),
        format!("- back\n  id:: {TARGET}\n"),
    )
    .unwrap();
    store.refresh(Depth::Stamps).unwrap();
    let (got, touched) = resolve(&store, &[TARGET]);
    assert_eq!(got, vec![Some(("Target".into(), "back".into()))]);
    assert_eq!(touched, 1);
    store.close();
}

#[test]
fn a_deleted_block_is_dangling_without_a_scan() {
    let _integration = crate::integration_lock();
    let root = graph("deleted");
    let store = open(root.path());
    let store = std::sync::Arc::new(store);
    resolve(&store, &[TARGET]);
    save(&store, "pages/Target.md", |page| {
        page.blocks.remove(0);
    });
    let (got, touched) = resolve(&store, &[TARGET]);
    assert_eq!(got, vec![None]);
    assert!(
        touched <= 1,
        "a removed block is not searched for: {touched}"
    );
    store.close();
}

#[test]
fn runtime_ids_resolve_after_edits() {
    let _integration = crate::integration_lock();
    let root = graph("runtime");
    let store = open(root.path());
    let store = std::sync::Arc::new(store);
    save(&store, "pages/Other.md", |page| {
        let mut added = page.blocks[0].clone();
        added.id = "cccccccc-0000-4000-8000-000000000001".into();
        added.raw = "typed in the editor".into();
        page.blocks.insert(0, added);
    });
    let view = store.whole_graph().unwrap();
    let ids = probes::view_block_uuids_for_pages(&view, &["Other", "Target"]);
    drop(view);
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    let (got, touched) = resolve(&store, &ids);
    assert!(got.iter().all(Option::is_some));
    assert_eq!(touched, 2);
    store.close();
}

/// Differential: after every publication (Tine saves and external edits that
/// copy, move, duplicate and delete `id::` blocks, rename and delete pages),
/// the carried block index lists exactly the slots a fresh full build lists,
/// for every id any generation held.
#[test]
fn the_carried_block_index_equals_a_fresh_build_under_random_edits() {
    let _integration = crate::integration_lock();
    struct Rng(u64);
    impl Rng {
        fn below(&mut self, n: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % n as u64) as usize
        }
    }
    const NAMES: &[&str] = &["F0", "F1", "F2", "F3", "F4"];
    let shared = |n: usize| format!("dddddddd-0000-4000-8000-{n:012}");
    for seed in [1u64, 7, 0xC0FFEE] {
        let mut r = Rng(seed);
        let root = tempfile::tempdir().unwrap();
        let pages = root.path().join("pages");
        std::fs::create_dir_all(&pages).unwrap();
        for name in NAMES {
            std::fs::write(pages.join(format!("{name}.md")), "- start\n").unwrap();
        }
        let store = open(root.path());
        let store = std::sync::Arc::new(store);
        let host_writer = crate::test_host_writer::HostWriter::start(&store);
        let mut seen: std::collections::BTreeSet<String> = Default::default();
        for step in 0..120 {
            let name = NAMES[r.below(NAMES.len())];
            let block = |r: &mut Rng| match r.below(3) {
                0 => format!("- shared\n  id:: {}\n", shared(r.below(4))),
                1 => "- plain\n".to_owned(),
                _ => format!("- nested\n  - child\n    id:: {}\n", shared(r.below(4))),
            };
            match r.below(5) {
                0 | 1 => {
                    let rel = format!("pages/{name}.md");
                    if store.page(&PageId::from(rel.clone())).is_ok() {
                        let raw = block(&mut r);
                        let id = (r.below(2) == 0).then(|| shared(r.below(4)));
                        let id_ = PageId::from(rel.clone());
                        let mut read = store.page(&id_).unwrap();
                        {
                            let page = &mut read.doc;
                            if !page.blocks.is_empty() && r.below(2) == 0 {
                                let at = r.below(page.blocks.len());
                                page.blocks.remove(at);
                            }
                            let mut added = tine_index::BlockDto {
                                raw: raw.trim_start_matches("- ").lines().next().unwrap().into(),
                                ..Default::default()
                            };
                            if let Some(id) = id {
                                added.raw = format!("{}\nid:: {id}", added.raw);
                            }
                            page.blocks.push(added);
                        }
                        let outcome = host_writer.save(
                            EditKind::ReplacePage,
                            &id_,
                            SaveBase::Existing(read.rev),
                            &read.doc,
                        );
                        assert!(
                            matches!(outcome, Ok(_)),
                            "seed {seed} step {step}: {outcome:?}"
                        );
                    }
                }
                2 => {
                    let text: String = (0..1 + r.below(3)).map(|_| block(&mut r)).collect();
                    std::fs::write(pages.join(format!("{name}.md")), text).unwrap();
                }
                3 => {
                    let _ = std::fs::remove_file(pages.join(format!("{name}.md")));
                }
                _ => {
                    let to = NAMES[r.below(NAMES.len())];
                    let _ = std::fs::rename(
                        pages.join(format!("{name}.md")),
                        pages.join(format!("{to}.md")),
                    );
                }
            }
            store.refresh(Depth::Stamps).unwrap();
            // A held page's external change reaches the index through its host.
            assert!(host_writer.quiesce_for_tests(std::time::Duration::from_secs(30)));
            let view = store.whole_graph().unwrap();
            probes::view_assert_block_index_matches_fresh(
                &store,
                &view,
                &mut seen,
                &format!("seed {seed} step {step}"),
            );
            drop(view);
            let ids: Vec<&str> = seen.iter().map(String::as_str).collect();
            resolve(&store, &ids);
        }
        store.close();
    }
}
