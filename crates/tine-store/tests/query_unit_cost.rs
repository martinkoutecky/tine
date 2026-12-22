//! I-25 unit-cost probe for the query index and answer memo (og 14 Q2 G3):
//! work and allocated bytes per 1-block and 60-block page edit, on a small and
//! a 10k-page graph, with a warmed property registry and a populated memo.
//! Save allocations and the query side of an edit (index patch, registry carry,
//! memo carry, re-answering warmed queries) must not grow with the graph.
use std::alloc::{GlobalAlloc, Layout, System};
use std::fs;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

use tine_base::cost_counters::{self, Counts};
use tine_config::date::JournalDate;
use tine_names::PageId;
use tine_query::ir::{ExecutionContext, ViewSettings};
use tine_query::{parse_query_text, QueryDialect as IrDialect};
use tine_store::{IrAnswer, IrRequest, QueryDialect, SaveBase, Store, WholeGraph};

/// Counts bytes allocated while `COUNTING` is set, process-wide except the
/// watcher thread: its settlement of an earlier write lands in a measured
/// window whenever that window opens about 200 ms after the write (its
/// debounce), as on a loaded host. That is the watcher's cost, billed apart
/// from the edit (K5, as `watcher_reads`), and it made the bounds below
/// flaky (GH #715 lane: 82-101 kB in one measured save on a 10k graph).
/// notify's event thread counts as the watcher too: on Windows it allocates a
/// 16 KiB buffer per ReadDirectoryChangesW completion, and how a save's
/// notifications batch into completions is the host's scheduling (hosted CI
/// 2026-11-10: the same save measured 944 kB on 20 pages, 1037 kB on 10k).
struct Counting;
static COUNTING: AtomicBool = AtomicBool::new(false);
static ALLOCATED: AtomicU64 = AtomicU64::new(0);
static WATCHER_ALLOCATED: AtomicU64 = AtomicU64::new(0);

fn note(bytes: u64) {
    if cost_counters::on_watcher() {
        WATCHER_ALLOCATED.fetch_add(bytes, Ordering::Relaxed);
    } else {
        ALLOCATED.fetch_add(bytes, Ordering::Relaxed);
        note_own(bytes);
    }
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        super::og_p10_journal_scan_cost::count();
        if COUNTING.load(Ordering::Relaxed) {
            note(layout.size() as u64);
        }
        thread_alloc_note(layout.size() as u64);
        peak_note(layout.size() as i64);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        peak_note(-(layout.size() as i64));
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        super::og_p10_journal_scan_cost::count();
        if COUNTING.load(Ordering::Relaxed) {
            note(new_size.saturating_sub(layout.size()) as u64);
        }
        thread_alloc_note(new_size.saturating_sub(layout.size()) as u64);
        peak_note(new_size as i64 - layout.size() as i64);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

// Peak live heap of ONE thread over a closure (`peak_heap_of`): what the
// thread allocates minus what it frees, from the closure's start. Other
// threads (parallel tests, the watcher) are not counted, so the bound is
// stable under a loaded test binary.
thread_local! {
    static PEAK_METER: std::cell::Cell<Option<(i64, i64)>> = const { std::cell::Cell::new(None) };
    static THREAD_ALLOCS: std::cell::Cell<Option<(u64, u64)>> = const { std::cell::Cell::new(None) };
}

fn thread_alloc_note(bytes: u64) {
    let _ = THREAD_ALLOCS.try_with(|meter| {
        if let Some((count, total)) = meter.get() {
            meter.set(Some((count + 1, total + bytes)));
        }
    });
}

fn own_allocs_of<T>(f: impl FnOnce() -> T) -> (T, u64, u64) {
    THREAD_ALLOCS.with(|meter| meter.set(Some((0, 0))));
    let out = f();
    let (count, bytes) = THREAD_ALLOCS.with(|meter| meter.take().unwrap_or((0, 0)));
    (out, count, bytes)
}

fn peak_note(delta: i64) {
    let _ = PEAK_METER.try_with(|meter| {
        if let Some((live, peak)) = meter.get() {
            let live = live + delta;
            meter.set(Some((live, peak.max(live))));
        }
    });
}

/// `f`'s answer and the peak additional live heap, in bytes, that this thread
/// held while running it (the reviewer's probe, per thread).
pub(crate) fn peak_heap_of<T>(f: impl FnOnce() -> T) -> (T, i64) {
    PEAK_METER.with(|meter| meter.set(Some((0, 0))));
    let out = f();
    let peak = PEAK_METER.with(|meter| meter.take().map_or(0, |(_, peak)| peak));
    (out, peak)
}

#[global_allocator]
static GLOBAL: Counting = Counting;

// Bytes allocated by the measuring thread itself, to attribute the process-wide
// count: the rest comes from concurrent threads (the `tine-graph-load` warm
// cache, the watcher), which are not the measured operation's work.
thread_local! {
    static MEASURER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
static OWN: AtomicU64 = AtomicU64::new(0);

fn note_own(bytes: u64) {
    if MEASURER.try_with(|m| m.get()).unwrap_or(false) {
        OWN.fetch_add(bytes, Ordering::Relaxed);
    }
}

static CASE_LOCK: Mutex<()> = Mutex::new(());

fn measure<T>(f: impl FnOnce() -> T) -> (T, u64, Counts) {
    cost_counters::reset();
    ALLOCATED.store(0, Ordering::Relaxed);
    WATCHER_ALLOCATED.store(0, Ordering::Relaxed);
    COUNTING.store(true, Ordering::Relaxed);
    let out = f();
    COUNTING.store(false, Ordering::Relaxed);
    (
        out,
        ALLOCATED.load(Ordering::Relaxed),
        cost_counters::snapshot(),
    )
}

const QUERIES: &[&str] = &[
    "(task TODO)",
    "(property status s1)",
    "[[Page0003]]",
    "(and (task TODO) [[Page0003]])",
    "(and (task TODO) (property status s2))",
];

fn warm(graph: &WholeGraph, memo: bool) {
    match graph
        .query_ir(IrRequest::Registry, &tine_store::Cancel::default())
        .map(|answer| answer.expect("never cancelled"))
    {
        Ok(IrAnswer::Registry(_)) => {}
        _ => panic!("registry"),
    }
    if !memo {
        return;
    }
    for query in QUERIES {
        graph.query(query, QueryDialect::Simple).expect("query");
        let (ir, view) = parse_query_text(query, IrDialect::Og, JournalDate::today());
        run(graph, &ir, &view);
    }
}

/// After the edit: the registry (first use patches the index and carries the
/// registry) and warmed queries whose answers are page-sized, so the bytes
/// measured are the edit's, not a graph-sized answer's copy to the caller.
fn after_edit(graph: &WholeGraph) {
    match graph
        .query_ir(IrRequest::Registry, &tine_store::Cancel::default())
        .map(|answer| answer.expect("never cancelled"))
    {
        Ok(IrAnswer::Registry(_)) => {}
        _ => panic!("registry"),
    }
    for query in ["[[Page0003]]", "(and (task TODO) [[Page0003]])"] {
        graph.query(query, QueryDialect::Simple).expect("query");
        let (ir, view) = parse_query_text(query, IrDialect::Og, JournalDate::today());
        run(graph, &ir, &view);
    }
}

fn run(graph: &WholeGraph, query: &tine_query::ir::Query, view: &ViewSettings) {
    match graph
        .query_ir(
            IrRequest::Run {
                query,
                view,
                context: &ExecutionContext::none(),
            },
            &tine_store::Cancel::default(),
        )
        .map(|answer| answer.expect("never cancelled"))
    {
        Ok(IrAnswer::Result(_)) => {}
        other => panic!("{other:?}"),
    }
}

struct Probe {
    /// Whether the registry the edit left behind has a row for `rare`.
    rare_row: bool,
    save_bytes: u64,
    save: Counts,
    query_bytes: u64,
    query: Counts,
    /// Watcher-thread bytes in both windows (reported, not bounded).
    watcher_bytes: u64,
}

fn probe(pages: usize, blocks: usize, memo: bool) -> Probe {
    probe_edit(pages, blocks, memo, ["settle", "after"])
}

/// `edits` are the two texts written to the first block of `Page0000`: the
/// first settles one-time work, the second is measured.
fn probe_edit(pages: usize, blocks: usize, memo: bool, edits: [&str; 2]) -> Probe {
    let root = crate::test_support::fresh_dir("tine-query-unit-cost-");
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::create_dir_all(root.join("journals")).unwrap();
    for index in 0..pages {
        let body = if index == 0 {
            "- before\n".repeat(blocks)
        } else {
            format!(
                "- TODO unrelated {index}\n  status:: s{}\n- see [[Page{:04}]]\n",
                index % 5,
                (index * 7) % pages
            )
        };
        fs::write(root.join("pages").join(format!("Page{index:04}.md")), body).unwrap();
    }
    let store = Store::open(&root, Default::default()).unwrap().0;
    let store = std::sync::Arc::new(store);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    let id = PageId::from("pages/Page0000.md".to_string());
    warm(&store.whole_graph().unwrap(), memo);
    // A first edit settles one-time work (the seed's first patch), so the
    // measured edit is the steady state.
    for text in edits {
        // The window opens only once the watcher has settled every earlier
        // write (the previous edit's echo, the launch's racy follow-up) and
        // the host holds nothing, so only the edit's own work lands in it.
        // The drain's notification also reaches notify's event thread, which
        // bills itself as the watcher from then on (watch.rs install_watch).
        assert!(store.watcher_drained_for_tests(std::time::Duration::from_secs(60)));
        host_writer.settle();
        let read = store.page(&id).unwrap();
        let mut doc = read.doc;
        doc.blocks[0].raw = text.into();
        let (outcome, save_bytes, save) = measure(|| {
            host_writer.save(
                tine_store::EditKind::ReplacePage,
                &id,
                SaveBase::Existing(read.rev),
                &doc,
            )
        });
        let save_watcher_bytes = WATCHER_ALLOCATED.load(Ordering::Relaxed);
        assert!(matches!(outcome, Ok(_)), "{outcome:?}");
        let graph = store.whole_graph().unwrap();
        let ((), query_bytes, query) = measure(|| after_edit(&graph));
        let watcher_bytes = save_watcher_bytes + WATCHER_ALLOCATED.load(Ordering::Relaxed);
        if text == edits[1] {
            let rare_row = match graph
                .query_ir(IrRequest::Registry, &tine_store::Cancel::default())
                .map(|answer| answer.expect("never cancelled"))
            {
                Ok(IrAnswer::Registry(registry)) => registry.row("rare").is_some(),
                _ => panic!("registry"),
            };
            store.close();
            let _ = fs::remove_dir_all(&root);
            return Probe {
                rare_row,
                save_bytes,
                save,
                query_bytes,
                query,
                watcher_bytes,
            };
        }
    }
    unreachable!()
}

#[test]
fn a_query_side_edit_cost_does_not_grow_with_the_graph() {
    let _integration_guard = crate::exclusive_integration_lock();
    if crate::isolated_case("query_unit_cost::a_query_side_edit_cost_does_not_grow_with_the_graph")
    {
        return;
    }
    let _case = CASE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    for blocks in [1, 60] {
        let small = probe(20, blocks, true);
        let large = probe(10_000, blocks, true);
        let bare = probe(10_000, blocks, false);
        for (pages, memo, p) in [
            (20, true, &small),
            (10_000, true, &large),
            (10_000, false, &bare),
        ] {
            eprintln!(
                "I-25 query unit cost: blocks={blocks} pages={pages} memo={memo} save_bytes={} \
                 query_bytes={} watcher_bytes={} facts_copies={} facts_derived={} \
                 carry_block_probes={} memo_page_probes={}",
                p.save_bytes,
                p.query_bytes,
                p.watcher_bytes,
                p.save.query_facts_copies + p.query.query_facts_copies,
                p.save.query_facts_derived + p.query.query_facts_derived,
                p.save.query_carry_block_probes + p.query.query_carry_block_probes,
                p.save.memo_page_probes,
            );
        }
        let facts_copies = large.save.query_facts_copies + large.query.query_facts_copies;
        assert!(
            facts_copies <= 256,
            "I-25: an edit copied {facts_copies} query-index facts entries on a 10k graph; \
             exemplar query/index.rs QueryIndex::patched (shared base + bounded delta)"
        );
        let derived = large.save.query_facts_derived + large.query.query_facts_derived;
        assert!(
            derived <= 4,
            "I-25: an edit re-derived {derived} pages' query facts; only the edited page may be"
        );
        let probes = large.save.query_carry_block_probes + large.query.query_carry_block_probes;
        assert!(
            probes as usize <= 2 * blocks * 2 * QUERIES.len() * 2,
            "I-25: memo carry evaluated {probes} blocks; only the edited page's blocks may be"
        );
        // A populated memo is carried across the edit by changed-page work
        // only: on a 10k graph it may add at most a small constant to the
        // save's bytes over a registry-only warm. Keep this comparison too:
        // graph-independent memo overhead on both graph sizes would cancel
        // out of the growth check below.
        assert!(
            large.save_bytes <= bare.save_bytes + 64 * 1024,
            "I-25: carrying the query memo across one edit cost {} bytes on a 10k graph \
             (memo) vs {} (registry only); exemplar query/memo.rs Entry::pages",
            large.save_bytes,
            bare.save_bytes
        );
        // Shared save work also has to stay bounded: comparing two 10k
        // probes alone misses a graph-sized allocation common to both.
        // Measured 20 -> 10k growth is about 1.1 KiB for both page sizes;
        // 64 KiB allows fixed noise while rejecting even 16 bytes per page.
        // Count helper threads too; only watcher work (its thread and
        // notify's event thread) is billed separately.
        assert!(
            large.save_bytes <= small.save_bytes + 64 * 1024,
            "I-25: save-side bytes per edit grew with the graph: {} (20 pages) → {} (10k pages)",
            small.save_bytes,
            large.save_bytes
        );
        // Bytes on the query side follow the edited page, not the graph: the
        // 10k graph may cost at most a small constant more than 20 pages.
        assert!(
            large.query_bytes <= small.query_bytes * 2 + 64 * 1024,
            "I-25: query-side bytes per edit grew with the graph: {} (20 pages) → {} (10k pages)",
            small.query_bytes,
            large.query_bytes
        );
    }
}

/// A property edit moves the registry, and the registry patch is per key:
/// changing a key held by one page reads that page, not the graph (the same
/// probe on a text edit reads no page at all).
#[test]
fn a_property_edit_patches_the_registry_per_page_not_per_graph() {
    let _integration_guard = crate::exclusive_integration_lock();
    if crate::isolated_case(
        "query_unit_cost::a_property_edit_patches_the_registry_per_page_not_per_graph",
    ) {
        return;
    }
    let _case = CASE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    for blocks in [1, 60] {
        let edits = ["before\nrare:: v1", "before\nrare:: v2"];
        let small = probe_edit(20, blocks, true, edits);
        let large = probe_edit(10_000, blocks, true, edits);
        let text = probe(10_000, blocks, true);
        for (pages, p) in [(20, &small), (10_000, &large), (10_000, &text)] {
            eprintln!(
                "I-25 registry patch: blocks={blocks} pages={pages} registry_pages_read={} \
                 query_bytes={}",
                p.save.query_registry_pages_read + p.query.query_registry_pages_read,
                p.query_bytes,
            );
        }
        assert!(
            small.rare_row && large.rare_row,
            "the patched registry lost the edited key"
        );
        let read = |p: &Probe| p.save.query_registry_pages_read + p.query.query_registry_pages_read;
        assert!(
            read(&large) <= 2,
            "I-25: a rare-property edit read {} pages' rows for the registry on a 10k graph; \
             exemplar query/index.rs QueryIndex::patched_registry (per-key patch)",
            read(&large)
        );
        assert_eq!(read(&text), 0, "a text-only edit read registry rows");
        assert!(
            large.query_bytes <= small.query_bytes * 2 + 64 * 1024,
            "I-25: registry patch bytes grew with the graph: {} (20 pages) -> {} (10k pages)",
            small.query_bytes,
            large.query_bytes
        );
    }
}

/// An edit that makes the page a holder of a key every other page already
/// holds moves one posting of that key. The posting sets are shared
/// structure, so the edit copies O(log holders) tree nodes, never every
/// holder's path (checkpoint-5 L02 B3, I-25; exemplar model/persistent.rs).
/// `status::` is held by all 9,999 other pages of this fixture.
#[test]
fn a_popular_property_edit_does_not_copy_the_key_postings() {
    let _integration_guard = crate::exclusive_integration_lock();
    if crate::isolated_case(
        "query_unit_cost::a_popular_property_edit_does_not_copy_the_key_postings",
    ) {
        return;
    }
    let _case = CASE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    for blocks in [1, 60] {
        let edits = ["settle", "before\nstatus:: s1"];
        let small = probe_edit(20, blocks, true, edits);
        let large = probe_edit(10_000, blocks, true, edits);
        let copies = |p: &Probe| p.save.query_facts_copies + p.query.query_facts_copies;
        eprintln!(
            "I-25 popular key: blocks={blocks} facts_copies 20 pages={} 10k pages={}; tree nodes {} / {}",
            copies(&small),
            copies(&large),
            small.save.shared_tree_node_copies + small.query.shared_tree_node_copies,
            large.save.shared_tree_node_copies + large.query.shared_tree_node_copies
        );
        assert!(
            copies(&large) <= 256,
            "I-25: adding a page to a 10k-holder property key copied {} index entries; \
             exemplar model/persistent.rs (shared postings, no per-edit set copy)",
            copies(&large)
        );
        let nodes = large.save.shared_tree_node_copies + large.query.shared_tree_node_copies;
        assert!(
            nodes <= 512,
            "I-25: the same edit copied {nodes} shared-tree nodes on a 10k graph; \
             O(log holders) is a few dozen"
        );
    }
}

/// The graph-wide alias list is carried across a save that moved no alias by
/// reference count, not by deep copy (checkpoint-5 L02 B3, I-25): with the
/// list built, a text edit allocates the same on a 10k-page graph whether or
/// not 10,000 aliases exist to carry (the control spells the same text under
/// a key that declares none).
#[test]
fn a_save_that_moves_no_alias_does_not_copy_the_alias_list() {
    let _integration_guard = crate::exclusive_integration_lock();
    if crate::isolated_case(
        "query_unit_cost::a_save_that_moves_no_alias_does_not_copy_the_alias_list",
    ) {
        return;
    }
    let _case = CASE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    fn save_bytes(aliases: bool) -> (u64, u64) {
        let root = crate::test_support::fresh_dir("tine-query-alias-carry-");
        fs::create_dir_all(root.join("pages")).unwrap();
        fs::create_dir_all(root.join("journals")).unwrap();
        for index in 0..10_000 {
            // The control carries the same text under a key that declares no
            // alias, so page-reference work is equal and only the alias list
            // differs.
            let key = if aliases { "alias" } else { "other" };
            let body = format!("{key}:: Alias-number-{index}\n\n- block {index}\n");
            let path = root.join("pages").join(format!("Page{index:05}.md"));
            fs::write(&path, body).unwrap();
            // Outside the 2 s racy window (§5.4): otherwise the watcher's racy
            // follow-up re-hashes all 10k fresh files on another thread inside a
            // measured save (the 1-6.5 MB Windows noise). Exemplar:
            // launch_one_read.rs `backdate`.
            fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(3600))
                .unwrap();
        }
        let store = Store::open(&root, Default::default()).unwrap().0;
        let store = std::sync::Arc::new(store);
        let host_writer = crate::test_host_writer::HostWriter::start(&store);
        let id = PageId::from("pages/Page00000.md".to_string());
        // Build the alias list of the current generation.
        store.whole_graph().unwrap().backlinks("Page00003").unwrap();
        // Concurrent background threads allocate into the process-wide count
        // at random (Windows CI saw the same save measure 0.3 MB and 1.5 MB).
        // That noise only adds, while a real alias-list copy recurs in every
        // save, so the minimum over several saves is the save's own cost.
        let mut measured = u64::MAX;
        let mut own = u64::MAX;
        for (index, text) in ["settle", "a", "b", "c", "d", "e"].into_iter().enumerate() {
            let read = store.page(&id).unwrap();
            let mut doc = read.doc;
            doc.blocks[0].raw = text.into();
            OWN.store(0, Ordering::Relaxed);
            MEASURER.with(|m| m.set(true));
            let (outcome, bytes, _) = measure(|| {
                host_writer.save(
                    tine_store::EditKind::ReplacePage,
                    &id,
                    SaveBase::Existing(read.rev),
                    &doc,
                )
            });
            MEASURER.with(|m| m.set(false));
            let own_bytes = OWN.load(Ordering::Relaxed);
            assert!(matches!(outcome, Ok(_)), "{outcome:?}");
            eprintln!(
                "I-25 alias carry sample aliases={aliases} save={index}: process={bytes} \
                 measuring-thread={own_bytes} other-threads={}",
                bytes - own_bytes.min(bytes)
            );
            // Re-read so the next generation's list is built before the
            // measured save carries it.
            store.whole_graph().unwrap().backlinks("Page00003").unwrap();
            if index > 0 {
                measured = measured.min(bytes);
                own = own.min(own_bytes);
            }
        }
        store.close();
        let _ = fs::remove_dir_all(&root);
        (measured, own)
    }
    save_bytes(false); // one-time process work, not the edit's
    let (without, without_own) = save_bytes(false);
    let (with, with_own) = save_bytes(true);
    eprintln!(
        "I-25 alias carry: save bytes without aliases={without} with 10k aliases={with} \
         (measuring thread: {without_own} / {with_own})"
    );
    assert!(
        with <= without + 256 * 1024,
        "I-25: a save carrying a 10k-alias list allocated {with} bytes vs {without} without \
         aliases; exemplar model.rs alias_relation_after (Arc, not clone)"
    );
}

/// og-perf-names review item 4: the cost of the referenced-name table's first
/// (lazy) build, which decides whether it belongs in the launch checkpoint.
/// Not a gate. `TINE_NAMES_PROBE=<scratch copy of a generated graph> cargo
/// test --release -p tine-store --test integration names_table_first_build_probe
/// -- --ignored --nocapture`. The table is crate-private, so its build is read
/// two ways through public reads on fresh stores: the first inventory read
/// (build + listing) minus an inventory read after `[[` completion built it,
/// and the first `[[` completion (build + rank) minus the second. Bytes are
/// this thread's allocations; peak is its additional live heap.
#[test]
#[ignore = "og-perf-names measurement: TINE_NAMES_PROBE=<graph copy>"]
fn names_table_first_build_probe() {
    let Ok(dir) = std::env::var("TINE_NAMES_PROBE") else {
        return;
    };
    let _integration_guard = crate::exclusive_integration_lock();
    let root = std::path::Path::new(&dir);
    fn run<T>(f: impl FnOnce() -> T) -> (std::time::Duration, u64, i64) {
        OWN.store(0, Ordering::Relaxed);
        COUNTING.store(true, Ordering::Relaxed);
        MEASURER.with(|m| m.set(true));
        let start = std::time::Instant::now();
        let (out, peak) = peak_heap_of(f);
        let elapsed = start.elapsed();
        MEASURER.with(|m| m.set(false));
        COUNTING.store(false, Ordering::Relaxed);
        drop(out);
        (elapsed, OWN.load(Ordering::Relaxed), peak)
    }
    let complete = |view: &WholeGraph| view.complete_page_names("Area", 20, None, false, None);
    let inventory = |view: &WholeGraph| view.inventory(tine_names::inventory::InventoryScope::All);
    let checkpoint = root.with_extension("launch.bin");
    let options = |warm: bool| tine_store::OpenOptions {
        launch_checkpoint: warm.then(|| checkpoint.clone()),
        ..Default::default()
    };
    let open = |warm: bool| {
        let store = Store::open(root, options(warm)).unwrap().0;
        store.view(tine_store::Purpose::Lookup).unwrap();
        if warm {
            assert_eq!(
                store.diagnostics()["checkpoint"]["load"]["outcome"],
                "loaded"
            );
        }
        store
    };
    {
        let _ = fs::remove_file(&checkpoint);
        let store = open(false);
        let store = {
            store.close();
            drop(store);
            Store::open(root, options(true)).unwrap().0
        };
        // As in a session: the window's inventory read precedes the
        // checkpoint, so the per-page name index it reads is checkpointed.
        inventory(&store.view(tine_store::Purpose::Lookup).unwrap());
        assert!(matches!(
            store.write_checkpoint_now(),
            Some(tine_store::CheckpointWrite::Written { .. })
        ));
        store.close();
    }
    for (label, warm) in [("cold launch", false), ("warm launch (checkpoint)", true)] {
        let mut rows = Vec::new();
        for round in 0..5 {
            let a = open(warm);
            let first_inventory = run(|| inventory(&a.whole_graph().unwrap()));
            a.close();
            drop(a);
            let b = open(warm);
            let view = b.whole_graph().unwrap();
            let first_completion = run(|| complete(&view));
            let second_completion = run(|| complete(&view));
            let later_inventory = run(|| inventory(&view));
            drop(view);
            b.close();
            println!(
                "{label} round {round}: inventory first {:?} {} B peak {} B | inventory with \
                 table {:?} {} B | completion first {:?} {} B peak {} B | completion second \
                 {:?} {} B",
                first_inventory.0,
                first_inventory.1,
                first_inventory.2,
                later_inventory.0,
                later_inventory.1,
                first_completion.0,
                first_completion.1,
                first_completion.2,
                second_completion.0,
                second_completion.1,
            );
            rows.push((
                first_inventory.0.saturating_sub(later_inventory.0),
                first_inventory.1 as i64 - later_inventory.1 as i64,
                first_completion.0.saturating_sub(second_completion.0),
                first_completion.1 as i64 - second_completion.1 as i64,
                first_inventory.2 - later_inventory.2.max(0),
            ));
        }
        rows.sort_by_key(|row| row.0);
        let mid = rows[rows.len() / 2];
        println!(
            "{label}: names table first build (median of 5): via inventory {:?} and {} B \
             allocated; via completion {:?} and {} B allocated",
            mid.0, mid.1, mid.2, mid.3
        );
    }
    let _ = fs::remove_file(&checkpoint);
}

/// F6: query date/timestamp bounds are resolved once before the row loop, so
/// running a `between` query does not allocate per compared row.
#[test]
fn between_query_allocations_do_not_grow_with_row_count() {
    let _integration_guard = crate::exclusive_integration_lock();
    let make_graph = |rows: usize| {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("journals")).unwrap();
        fs::create_dir_all(dir.path().join("pages")).unwrap();
        let mut body = String::new();
        for i in 0..rows {
            body.push_str(&format!(
                "- Task {i}\n  SCHEDULED: <2026-06-01 Mon>\n  created-at:: 1780272000000\n"
            ));
        }
        fs::write(dir.path().join("journals/2026_06_01.md"), body).unwrap();
        let store = Store::open(dir.path(), Default::default()).unwrap().0;
        let view = store.view(tine_store::Purpose::Lookup).unwrap();
        // Warm query index and PageFacts once before measuring the fresh range queries.
        let (warm_q, warm_v) = parse_query_text("(task TODO)", IrDialect::Og, JournalDate::today());
        let _ = view.query_ir(
            IrRequest::Run {
                query: &warm_q,
                view: &warm_v,
                context: &ExecutionContext::none(),
            },
            &Default::default(),
        );
        (dir, store, view)
    };

    let (_small_dir, small_store, small_view) = make_graph(20);
    let (_large_dir, large_store, large_view) = make_graph(2_000);
    let today = JournalDate::from_ordinal(20260601);
    let context = ExecutionContext {
        current_page: None,
        day: Some(today.ordinal_key()),
    };

    for (label, source, dialect) in [
        (
            "og between",
            "(between 2026-01-01 2026-02-01)",
            IrDialect::Og,
        ),
        (
            "tql scheduled between",
            "scheduled between '2026-01-01' and '2026-02-01'",
            IrDialect::Tql,
        ),
        (
            "og created-at between",
            "(between created-at 2026-01-01 2026-02-01)",
            IrDialect::Og,
        ),
    ] {
        let (q, v) = parse_query_text(source, dialect, today);
        assert!(!q.is_invalid(), "{label}: {:?}", q.diagnostics);
        let run = |view: &WholeGraph| {
            own_allocs_of(|| {
                view.query_ir(
                    IrRequest::Run {
                        query: &q,
                        view: &v,
                        context: &context,
                    },
                    &Default::default(),
                )
                .unwrap()
                .expect("never cancelled")
            })
        };
        let (small_ans, small_allocs, small_bytes) = run(&small_view);
        let (large_ans, large_allocs, large_bytes) = run(&large_view);
        let matches = |ans: IrAnswer| match ans {
            IrAnswer::Result(r) => r.matched_total.unwrap_or(0),
            _ => panic!("expected result"),
        };
        assert_eq!(matches(small_ans), 0, "{label}");
        assert_eq!(matches(large_ans), 0, "{label}");
        assert_eq!(
            large_allocs, small_allocs,
            "{label}: allocations grew with rows (20 rows: {small_allocs} allocs / {small_bytes} B; 2000 rows: {large_allocs} allocs / {large_bytes} B)"
        );
        assert_eq!(
            large_bytes, small_bytes,
            "{label}: allocated bytes grew with rows (20 rows: {small_bytes} B; 2000 rows: {large_bytes} B)"
        );
    }

    small_store.close();
    large_store.close();
}
