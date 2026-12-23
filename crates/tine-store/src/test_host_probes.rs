//! Opaque test-only probes and fault hooks for `tine-pagehost` and `tine-store`
//! tests running against the `test-faults` library build of `tine-store`.
//!
//! Compiled only under `#[cfg(any(test, feature = "test-faults"))]`: contributes
//! zero production lines (`prod-lines.py` skips `*test*`), zero `public-api.txt`
//! entries, and zero `SURFACE.txt` items, and exposes none of `Graph`,
//! `WatchHandle`, `ReadSnapshot`, or `Pages`.
#![allow(missing_docs, dead_code)]

pub use crate::reference_occurrences::occurrence_constructions;
pub use crate::reference_occurrences::reset_occurrence_constructions;
pub use crate::reference_occurrences::visit_reference_targets;
use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tine_index::model::BlockDto;
use tine_names::{FileId, PageId, PageKind};

use crate::host_seam::{Stamp, WriteTarget};
use crate::root_binding::BoundDirectory;
use crate::{FileRev, GraphRev, PageReadSource, Store, WholeGraph};

type DestinationHook = Option<Box<dyn FnMut()>>;
thread_local! {
    static DESTINATION_HOOK: std::cell::RefCell<DestinationHook> = const { std::cell::RefCell::new(None) };
}

/// Run `hook` before each destination this thread resolves on disk at its
/// requested spelling.
pub fn before_destination_resolutions(hook: DestinationHook) {
    DESTINATION_HOOK.with(|slot| *slot.borrow_mut() = hook);
}

pub(crate) fn resolving_destination() {
    DESTINATION_HOOK.with(|slot| {
        if let Some(hook) = slot.borrow_mut().as_mut() {
            hook();
        }
    });
}

/// Answer this thread's file stamps as Windows does, on a WSL folder or on a
/// local disk (GH #1033).
#[cfg(unix)]
pub fn answer_windows_stamps(wsl: bool) {
    use crate::watch::{WindowsFolder, WINDOWS_STAMPS};
    WINDOWS_STAMPS.set(Some(if wsl {
        WindowsFolder::Wsl(HashSet::new())
    } else {
        WindowsFolder::Local
    }));
}

pub type TestPause = crate::store::TestPause;

pub fn pause_at_hook(hook: &Mutex<Option<TestPause>>) {
    crate::store::pause_at_hook(hook);
}

pub mod retirement {
    use std::cell::Cell;
    use std::sync::mpsc::{Receiver, Sender};

    #[derive(Debug, Copy, Clone, PartialEq, Eq)]
    pub enum Phase {
        BeforeDrain,
        Drained,
        Installed,
    }
    pub use Phase::*;

    thread_local! {
        pub static PANIC: Cell<Option<Phase>> = const { Cell::new(None) };
        pub static PAUSE: Cell<Option<(Sender<()>, Receiver<()>)>> = const { Cell::new(None) };
    }

    pub fn hit(phase: Phase) {
        if PANIC.get() == Some(phase) {
            PANIC.set(None);
            std::panic::panic_any(phase);
        }
    }

    pub fn after_catch() {
        if let Some((caught, resume)) = PAUSE.take() {
            caught.send(()).unwrap();
            resume.recv().unwrap();
        }
    }
}

pub fn bound_graph(root: &Path) -> BoundDirectory {
    BoundDirectory::graph(
        root.to_path_buf(),
        Arc::new(tine_files::root_binding::RootBinding::new(root)),
    )
}

pub fn checked_write_target(
    root: &Path,
    target: &Path,
    label: &str,
    binding: Option<&tine_files::root_binding::RootBinding>,
) -> io::Result<WriteTarget> {
    crate::model::checked_write_target(root, target, label, binding)
}

pub fn trash_root(root: &Path) -> PathBuf {
    crate::model::trash_root(root)
}

pub fn root(store: &Store) -> PathBuf {
    store.graph.root.clone()
}

pub fn rev_u64(rev: GraphRev) -> u64 {
    rev.0
}

pub fn empty_host_view() -> crate::host_seam::HostView {
    crate::host_seam::HostView(None)
}

pub fn current_rev(store: &Store) -> GraphRev {
    store.changes.rev()
}

pub fn is_closed(store: &Store) -> bool {
    store.is_closed()
}

pub fn writing_by(store: &Store, deadline: tine_base::clock::Instant) -> bool {
    store.writing_by(deadline).is_some()
}

pub fn snapshot_knows(store: &Store, path: &Path) -> bool {
    store.snapshot_knows(path)
}

pub fn has_retired(store: &Store) -> bool {
    store.graph.has_retired()
}

pub fn watch_holds(store: &Store, path: &Path) -> bool {
    store.watch.holds(path)
}

pub fn set_watch_deaf(store: &Store, deaf: bool) {
    store
        .watch
        .core_for_load()
        .deaf
        .store(deaf, Ordering::Release);
}

pub fn gate_notifications(store: &Store, permits: Option<u64>) {
    #[cfg(feature = "test-faults")]
    store.watch.gate_notifications(permits);
    #[cfg(not(feature = "test-faults"))]
    let _ = (store, permits);
}

pub fn observe_forward(store: &Store, observed: impl Fn(bool) + Send + Sync + 'static) {
    store.watch.observe_forward_for_tests(observed);
}

pub fn forge_unchanged_observation(store: &Store, path: &Path, racy: bool) {
    store
        .watch
        .forge_unchanged_observation_for_tests(path, racy);
}

pub fn reconcile_raced(store: &Store, paths: &HashSet<PathBuf>) {
    store.watch.reconcile_raced(paths);
}

pub fn set_held_read_wait(store: &Store, wait: Option<Duration>) {
    *store.held_read_wait.lock().unwrap() = wait;
}

pub fn set_marker_copy_pause(store: &Store, pause: Option<TestPause>) {
    *store.marker_copy_pause.lock().unwrap() = pause;
}

pub fn set_certify_pause(store: &Store, pause: Option<TestPause>) {
    *store.graph.certify_pause.lock().unwrap() = pause;
}

pub fn set_warm_after_first_page_pause(store: &Store, pause: Option<TestPause>) {
    *store.graph.warm_after_first_page_pause.lock().unwrap() = pause;
}

pub fn set_warm_after_install_pause(store: &Store, pause: Option<TestPause>) {
    *store.graph.warm_after_install_pause.lock().unwrap() = pause;
}

pub fn cached_rev(store: &Store, path: &Path) -> Option<String> {
    store.graph.cached_rev(path)
}

pub fn held_source(store: &Store, path: &Path) -> PageReadSource {
    match store.graph.source(path) {
        crate::model::Source::Disk => PageReadSource::Disk,
        crate::model::Source::Held(_) => PageReadSource::HeldBytes,
        crate::model::Source::HeldAbsent => PageReadSource::HeldAbsent,
        crate::model::Source::HeldUnindexed => PageReadSource::HeldUnindexed,
    }
}

pub fn disk_sourced(store: &Store, path: &Path) -> bool {
    store.graph.disk_sourced(path)
}

pub fn hold_unhosted(store: &Store, key: &str) {
    store.graph.hold_unhosted(key);
}

pub fn deferred_rev(store: &Store, file: &FileId) -> Option<Option<FileRev>> {
    store.deferred_rev(file)
}

pub fn checkpoint_dirty(store: &Store) -> bool {
    store.changes.checkpoint.get().unwrap().dirty()
}

pub fn cache_generation(store: &Store) -> u64 {
    store.graph.cache_generation()
}

pub fn held_epoch(store: &Store) -> u64 {
    store.graph.held.epoch()
}

pub fn rebuild_cache(store: &Store) -> bool {
    store.graph.rebuild_cache_cancellable(|| false)
}

pub fn ensure_write_target(store: &Store, path: &Path) -> io::Result<WriteTarget> {
    store.graph.ensure_write_target(path)
}

pub fn peek_doc_ptr(store: &Store, rel: &str) -> Option<usize> {
    let pages = store.graph.peek_pages()?;
    let ptr = pages
        .iter()
        .find(|(entry, _)| entry.rel_path_str() == rel)
        .map(|(_, doc)| Arc::as_ptr(doc) as usize);
    ptr
}

pub fn peek_doc_roots(store: &Store, rel: &str) -> Option<Vec<tine_text::doc::DocBlock>> {
    let pages = store.graph.peek_pages()?;
    let roots = pages
        .iter()
        .find(|(entry, _)| entry.rel_path_str() == rel)
        .map(|(_, doc)| doc.roots.clone());
    roots
}

pub fn with_page_block_dtos(store: &Store, path: &Path) -> Vec<BlockDto> {
    store.graph.with_pages(|pages| {
        let row = pages.iter().find(|(entry, _)| entry.path == path);
        row.into_iter()
            .flat_map(|(_, doc)| doc.roots.iter().map(tine_index::projection::block_to_dto))
            .collect()
    })
}

pub fn count_cached_rows(store: &Store, paths: &[&Path]) -> usize {
    store.graph.with_pages(|pages| {
        pages
            .iter()
            .filter(|(entry, _)| paths.iter().any(|p| entry.path == **p))
            .count()
    })
}

pub fn transaction_withdraw_exact(
    store: &Store,
    file: &FileId,
    source: &Path,
    expected: &[u8],
    tag: &str,
) -> io::Result<Option<PathBuf>> {
    match store
        .graph
        .transaction_withdraw_exact(file, source, expected, tag)?
    {
        crate::model::Withdrawal::Exact(payload) => {
            Ok(Some(store.graph.root.join(payload.as_str())))
        }
        _ => Ok(None),
    }
}

pub fn entry_for_path(store: &Store, path: &Path) -> Option<(String, Option<i64>)> {
    store
        .graph
        .entry_for_path(path)
        .map(|e| (e.name, e.date_key))
}

pub fn find_entry_path(store: &Store, name: &str, kind: PageKind) -> Option<PathBuf> {
    store.graph.find_entry(name, kind).map(|e| e.path)
}

pub fn list_page_entries(store: &Store) -> Vec<(Option<PageId>, PageKind, Option<i64>, String)> {
    store
        .graph
        .list_pages_shared()
        .iter()
        .map(|e| (e.rel_path.clone(), e.kind, e.date_key, e.name.clone()))
        .collect()
}

pub fn journals_desc(store: &Store) -> Vec<Option<PageId>> {
    let raw: Vec<_> = match store.graph.peek_pages().as_deref() {
        Some(pages) => pages
            .iter()
            .filter(|(e, _)| e.kind == PageKind::Journal && e.date_key.is_some())
            .map(|(e, _)| e.clone())
            .collect(),
        None => store
            .graph
            .list_pages_shared()
            .iter()
            .filter(|e| e.kind == PageKind::Journal && e.date_key.is_some())
            .cloned()
            .collect(),
    };
    let mut js = tine_names::DayIndex::dedup_entries(&store.config().config.journals_dir, raw);
    js.sort_by_key(|e| std::cmp::Reverse(e.date_key.unwrap_or(0)));
    js.into_iter().map(|e| e.rel_path).collect()
}

pub fn view_list_entries(view: &WholeGraph) -> Vec<(PathBuf, Option<PageId>, PageKind, String)> {
    view.list
        .iter()
        .map(|e| (e.path.clone(), e.rel_path.clone(), e.kind, e.name.clone()))
        .collect()
}

pub fn view_slot_rel_paths(view: &WholeGraph) -> Vec<Option<PageId>> {
    view.graph
        .pages
        .slots()
        .map(|(_, (e, _))| e.rel_path.clone())
        .collect()
}

pub fn view_snapshot_image(view: &WholeGraph, probes: &[&str]) -> String {
    crate::model::index_oracle::snapshot_image(&view.graph, probes)
}

pub fn view_referenced_assets(view: &WholeGraph) -> Arc<HashSet<String>> {
    view.referenced_assets()
}

pub fn unwalked_plan_view(view: WholeGraph) -> crate::PlanView {
    crate::PlanView(view)
}

pub fn view_run_query_bounded(view: &WholeGraph, query: &str) -> (usize, bool, String) {
    let result = view.graph.run_query_bounded(
        query,
        crate::store::RESULT_BRIDGE_MAX_ROWS,
        crate::store::RESULT_BRIDGE_MAX_BYTES,
    );
    (
        result.total,
        result.exceeded,
        serde_json::to_string(result.groups.as_ref()).unwrap(),
    )
}

pub fn first_difference(live: &str, other: &str) -> Option<String> {
    if live == other {
        return None;
    }
    let (a, b): (Vec<_>, Vec<_>) = (live.lines().collect(), other.lines().collect());
    let at = a
        .iter()
        .zip(&b)
        .position(|(a, b)| a != b)
        .unwrap_or(a.len().min(b.len()));
    let line = |lines: &[&str]| {
        lines
            .get(at)
            .map(|l| l.chars().take(400).collect::<String>())
    };
    Some(format!(
        "line {at}\n  live : {:?}\n  other: {:?}",
        line(&a),
        line(&b)
    ))
}

pub fn stamp_rev(stamp: &Stamp) -> Option<&FileRev> {
    stamp.rev()
}

pub fn deny_target_after<T>(path: &Path, skip: usize, run: impl FnOnce() -> T) -> T {
    crate::model::write_target::deny_target_after(path, skip, run)
}

pub fn reset_target_probes() {
    crate::model::write_target::TARGET_PROBES.with(|c| c.set((0, 0, 0)));
}

pub fn target_probes() -> (u64, u64, u64) {
    crate::model::write_target::TARGET_PROBES.with(|c| c.get())
}

pub fn reset_stamps_by_path() {
    crate::watch::STAMPS_BY_PATH.with(|c| c.set(0));
}

pub fn stamps_by_path() -> usize {
    crate::watch::STAMPS_BY_PATH.with(|c| c.get())
}

pub fn reset_directory_identities() {
    crate::watch::DIRECTORY_IDENTITIES.with(|c| c.set(0));
}

pub fn directory_identities() -> u64 {
    crate::watch::DIRECTORY_IDENTITIES.with(|c| c.get())
}

pub fn add_identity_fault(path: PathBuf) {
    crate::watch::IDENTITY_FAULTS.with(|f| {
        f.borrow_mut().insert(path);
    });
}

pub fn clear_identity_faults() {
    crate::watch::IDENTITY_FAULTS.with(|f| f.borrow_mut().clear());
}

pub fn set_read_parse_bytes_hook(hook: Option<Box<dyn FnOnce()>>) {
    crate::model::READ_PARSE_BYTES_HOOK.with(|slot| *slot.borrow_mut() = hook);
}

pub fn read_parse_bytes_hook_is_none() -> bool {
    crate::model::READ_PARSE_BYTES_HOOK.with(|slot| slot.borrow().is_none())
}

pub fn reset_graph_list_and_preamble() {
    crate::model::GRAPH_LIST_CALLS.with(|c| c.set(0));
    crate::model::GRAPH_PREAMBLE_READS.with(|c| c.set(0));
}

pub fn graph_list_calls() -> usize {
    crate::model::GRAPH_LIST_CALLS.with(|c| c.get())
}

pub fn graph_preamble_reads() -> usize {
    crate::model::GRAPH_PREAMBLE_READS.with(|c| c.get())
}

pub fn build_lock_probes() -> [u64; 4] {
    crate::model::BUILD_LOCK_PROBES.with(|c| c.get())
}

pub fn build_lock_time() -> Duration {
    crate::model::BUILD_LOCK_TIME.with(|c| c.get())
}

pub fn build_fold_index_bytes() -> usize {
    crate::model::BUILD_FOLD_INDEX_BYTES.with(|c| c.get())
}

pub fn rebuild_writer_time() -> Duration {
    crate::watch::REBUILD_WRITER_TIME.with(|c| c.get())
}

pub mod memory_owner_cases {
    use std::collections::{BTreeMap, BTreeSet};
    use tine_index::model::{BlockDto, PageDto};

    const AUTHORED: &str = "6566c5a4-0000-4000-8000-000000000003";

    fn label(block: &BlockDto) -> &str {
        block.raw.split_whitespace().next().unwrap_or("")
    }

    fn ids(blocks: &[BlockDto], out: &mut Vec<(String, String)>) {
        for block in blocks {
            out.push((label(block).to_owned(), block.id.clone()));
            ids(&block.children, out);
        }
    }

    fn new_block(like: &BlockDto) -> BlockDto {
        let mut block = like.clone();
        (block.id, block.raw, block.children) = (String::new(), "omega".into(), Vec::new());
        block.has_id = None;
        block
    }

    fn find<'a>(blocks: &'a mut [BlockDto], name: &str) -> &'a mut BlockDto {
        let at = blocks.iter().position(|b| label(b) == name).unwrap();
        &mut blocks[at]
    }

    pub type Edit = fn(&mut PageDto);

    pub fn edits() -> [(&'static str, Edit); 3] {
        [
            ("prepend a root", |dto| {
                let new = new_block(&dto.blocks[0]);
                dto.blocks.insert(0, new);
            }),
            ("insert a child", |dto| {
                let new = new_block(&dto.blocks[0]);
                find(&mut dto.blocks, "beta").children.insert(0, new);
            }),
            ("append after reparenting", |dto| {
                let new = new_block(&dto.blocks[0]);
                let gamma = find(&mut dto.blocks, "beta").children.remove(0);
                dto.blocks.push(gamma);
                find(&mut dto.blocks, "beta").children.push(new);
            }),
        ]
    }

    pub fn pages() -> Vec<(&'static str, bool, String)> {
        let md = format!("- alpha\n  id:: {AUTHORED}\n- beta\n  - gamma\n- zeta\n");
        let org =
            format!("* alpha\n:PROPERTIES:\n:id: {AUTHORED}\n:END:\n* beta\n** gamma\n* zeta\n");
        let mut out = Vec::new();
        for (rel, text) in [("pages/Note.md", md), ("pages/Note.org", org)] {
            out.push((rel, false, text.clone()));
            out.push((rel, true, text.replace('\n', "\r\n")));
        }
        out
    }

    pub fn assert_distinct(case: &str, before: &PageDto, after: &PageDto) {
        let (mut kept, mut now) = (Vec::new(), Vec::new());
        ids(&before.blocks, &mut kept);
        ids(&after.blocks, &mut now);
        let distinct: BTreeSet<_> = now.iter().map(|(_, id)| id).collect();
        assert_eq!(distinct.len(), now.len(), "{case}: an id repeats: {now:?}");
        let now: BTreeMap<_, _> = now.into_iter().collect();
        for (label, id) in kept {
            assert_eq!(now.get(&label), Some(&id), "{case}: {label} kept its id");
        }
        assert!(now.contains_key("omega"), "{case}: the new block is there");
        let alpha = after.blocks.iter().find(|b| label(b) == "alpha").unwrap();
        assert!(
            alpha.raw.contains(AUTHORED),
            "{case}: the authored id stays"
        );
    }

    pub fn equivalents(text: &str) -> Vec<(String, String)> {
        let lf = text.replace("\r\n", "\n").replace('\r', "\n");
        let body = lf.strip_suffix('\n').unwrap_or(&lf);
        let mut out = vec![("identical".to_owned(), text.to_owned())];
        for (name, end) in [("LF", "\n"), ("CRLF", "\r\n"), ("lone CR", "\r")] {
            let lines = body.replace('\n', end);
            out.push((format!("{name}, final terminator"), format!("{lines}{end}")));
            out.push((format!("{name}, no final terminator"), lines));
        }
        out
    }
}

pub const TEST_PAGE_PARSE_PANIC_SENTINEL: &str = crate::model::TEST_PAGE_PARSE_PANIC_SENTINEL;
pub const TEST_INDEX_PANIC_SENTINEL: &str = crate::model::TEST_INDEX_PANIC_SENTINEL;
pub const TEST_TITLE_READ_PANIC_SENTINEL: &str = crate::model::TEST_TITLE_READ_PANIC_SENTINEL;
pub const PROBE_BUILDS: usize = crate::model::index_probe::PROBE_BUILDS;

pub fn probe_cost(root: &Path) -> (usize, Duration) {
    crate::model::index_probe::probe_cost(root)
}

pub fn push_full_index_panic_root(root: PathBuf) {
    crate::model::TEST_FULL_INDEX_PANIC_ROOTS
        .lock()
        .unwrap()
        .push(root);
}

pub fn remove_full_index_panic_root(root: &Path) {
    crate::model::TEST_FULL_INDEX_PANIC_ROOTS
        .lock()
        .unwrap()
        .retain(|r| r != root);
}

pub fn push_patch_panic_root(root: PathBuf) {
    crate::store::snapshot::TEST_PATCH_PANIC_ROOTS
        .lock()
        .unwrap()
        .push(root);
}

pub fn remove_patch_panic_root(root: &Path) {
    crate::store::snapshot::TEST_PATCH_PANIC_ROOTS
        .lock()
        .unwrap()
        .retain(|r| r != root);
}

pub fn push_row_panic_path(path: PathBuf) {
    crate::model::index_probe::TEST_ROW_PANIC_PATHS
        .lock()
        .unwrap()
        .push(path);
}

pub fn remove_row_panic_path(path: &Path) {
    crate::model::index_probe::TEST_ROW_PANIC_PATHS
        .lock()
        .unwrap()
        .retain(|p| p != path);
}

pub fn set_note_own_pause(store: &Store, pause: Option<TestPause>) {
    *store.watch.core_for_load().note_own_pause.lock().unwrap() = pause;
}

pub fn set_discovery_walk_pause(store: &Store, pause: Option<TestPause>) {
    *store.graph.discovery_walk_pause.lock().unwrap() = pause;
}

pub fn set_install_lock_pause(store: &Store, pause: Option<TestPause>) {
    *store.graph.install_lock_pause.lock().unwrap() = pause;
}

pub fn set_publish_pause(store: &Store, pause: Option<TestPause>) {
    *store.changes.publish_hooks.pause.lock().unwrap() = pause;
}

pub fn with_deferred_locked<R>(store: &Store, f: impl FnOnce() -> R) -> R {
    let _guard = store.changes.deferred.lock().unwrap();
    f()
}

pub fn has_deferred_changes(store: &Store) -> bool {
    store.changes.has_deferred_changes()
}

pub fn first_view_pending(store: &Store) -> bool {
    store.first_view_pending()
}

pub fn is_loading(store: &Store) -> bool {
    matches!(
        *store.load.status.lock().unwrap(),
        crate::store::LoadStatus::Loading
    )
}

pub fn load_serving(store: &Store) -> bool {
    store.load.serving.load(Ordering::Acquire)
}

pub fn writer_is_poisoned(store: &Store) -> bool {
    store.writer.is_poisoned()
}

pub fn invalidate_cache(store: &Store) {
    store.graph.invalidate_cache();
}

pub fn cache_built(store: &Store) -> bool {
    store.graph.cache_built()
}

pub fn warm_passes(store: &Store) -> usize {
    store.graph.warm_passes.load(Ordering::Relaxed)
}

pub fn unreadable_pages(store: &Store) -> Vec<(FileId, String)> {
    store.graph.unreadable_pages().to_vec()
}

pub fn storage_diag_snapshot(store: &Store) -> serde_json::Value {
    store.graph.storage_diag.snapshot()
}

pub fn file_rev_from_file(path: &Path) -> io::Result<FileRev> {
    FileRev::from_file(path)
}

pub fn contained_retries_left(store: &Store, path: &Path) -> Option<u8> {
    store.graph.contained_retries_left(path)
}

pub fn contained_retry_due(store: &Store) -> bool {
    store.graph.contained_retry_due()
}

pub fn find_claimants_paths(store: &Store, name: &str, kind: PageKind) -> Vec<PathBuf> {
    store
        .graph
        .find_claimants(name, kind)
        .into_iter()
        .map(|entry| entry.path)
        .collect()
}

pub fn page_dto_for_bytes(
    store: &Store,
    path: &Path,
    bytes: &[u8],
) -> io::Result<Option<tine_index::model::PageDto>> {
    store
        .graph
        .page_dto_and_day(path, bytes, None)
        .map(|read| read.map(|(doc, _)| doc))
}

pub fn run_graph_search_nonempty(store: &Store, needle: &str) -> bool {
    !store
        .whole_graph()
        .unwrap()
        .search(
            &crate::SearchRequest {
                text: needle.to_owned(),
                transliteration: false,
                within: None,
                page_limit: 0,
                block_limit: 8,
                explain: false,
                page_match_scope: None,
                page_view: None,
                block_view: None,
            },
            &crate::Cancel::default(),
        )
        .unwrap()
        .hits
        .is_empty()
}

pub fn publish_held(store: &Store, key: &str, bytes: &[u8]) {
    let _writer = store.writer.lock().unwrap();
    assert!(store
        .graph
        .publish_owned(key, Some(Arc::from(bytes)), None)
        .is_ok());
    let file = FileId::from(key.to_owned());
    store.changes.publish(
        crate::Origin::Own,
        vec![(file, crate::ChangeKind::Modified, None)],
        false,
    );
}

pub fn publish_own(
    store: &Store,
    files: Vec<(FileId, crate::ChangeKind, Option<FileRev>)>,
    with_writer_lock: bool,
) -> (GraphRev, Option<crate::Change>) {
    if with_writer_lock {
        let _writer = store.writer.lock().unwrap();
        store.publish_own(files, Default::default())
    } else {
        store.publish_own(files, Default::default())
    }
}

pub fn note_own_and_reconcile_raced(
    store: &Store,
    files: &[(FileId, Option<FileRev>)],
) -> HashSet<PathBuf> {
    let raced = store
        .watch
        .note_own_observed(files, &std::collections::HashMap::new());
    store.watch.reconcile_raced(&raced);
    raced
}

pub fn accounted_for_held_save(store: &Store, key: &str, path: &Path) -> bool {
    let _writer = store.writer.lock().unwrap();
    let listed = store.graph.unreadable_pages();
    let listed = listed.iter().any(|(id, _)| id.as_str() == key);
    if store.watch.holds(path) {
        listed
    } else {
        !listed && store.graph.cached_rev(path).is_some()
    }
}

pub fn reload_journals_dir(store: &Store, dir: &str) -> io::Result<bool> {
    let mut config = (*store.graph.current_config()).clone();
    config.journals_dir = dir.into();
    store.graph.reload_config(config)
}

pub fn spell_hold_current(store: &Store, rel: &str) {
    store.graph.held.spellings().spell(rel, rel);
    let writer = store.writing();
    writer.hold_current(rel.into());
}

/// Drop the graph's generation-keyed name memos (page list, claimants): the
/// next walk at the same generation recaptures them.
pub fn forget_name_memos(store: &Store) {
    store.graph.forget_name_memos();
}

/// The graph's release of a held key under the writer, without the
/// watcher's reread of the released paths that the host's release adds.
pub fn release_graph_hold_under_writer(store: &Store, rel: &str) {
    let _writer = store.writing();
    store.graph.release(rel);
}

pub fn hold_unhosted_under_writer(store: &Store, rel: &str) {
    let _writer = store.writing();
    store.graph.hold_unhosted(rel);
}

pub fn release_hold_under_writer(store: &Store, rel: &str) {
    let writer = store.writing();
    writer.release(Some(rel));
}

pub fn respelled_under_writer(writing: &crate::host_seam::Writing<'_>, key: &str, from: &PageId) {
    writing
        .graph()
        .respelled(key, &writing.store.graph.root.join(from.as_str()));
}

pub fn no_section_is_poisoned(err: &crate::host_seam::NoSection<'_>) -> bool {
    err.0.is_some()
}

pub fn view_query_memo_len(view: &WholeGraph) -> usize {
    view.graph.query_memo_len()
}

pub fn view_alias_list_built(view: &WholeGraph) -> bool {
    view.graph.alias_list_built()
}

pub fn view_assert_day_support_fresh(view: &WholeGraph) {
    view.graph.assert_day_support_fresh();
}

pub fn view_reference_only_page_names(view: &WholeGraph) -> Vec<String> {
    view.graph.reference_only_page_names()
}

pub fn view_referenced_name_rows_built(
    view: &WholeGraph,
) -> Option<Vec<(String, String, Vec<usize>)>> {
    view.graph
        .referenced_name_table_built()
        .map(crate::model::ReadSnapshot::referenced_name_rows)
}

pub fn view_referenced_name_rows_fresh(view: &WholeGraph) -> Vec<(String, String, Vec<usize>)> {
    crate::model::ReadSnapshot::referenced_name_rows(&view.graph.referenced_name_table_fresh())
}

pub fn view_referenced_page_names_for_editor_walk(
    view: &WholeGraph,
    baseline: Option<(&str, &str, &str)>,
) -> Vec<String> {
    view.graph.referenced_page_names_for_editor_walk(baseline)
}

pub fn view_referenced_name_table_stats(view: &WholeGraph) -> (usize, usize, usize, usize) {
    let table = view.graph.referenced_name_table();
    let round = |bytes: usize| bytes.div_ceil(16) * 16;
    let (mut keys, mut slots, mut bytes) = (0usize, 0usize, 0usize);
    for (key, referrers) in table.iter() {
        keys += 1;
        let members = referrers.slots().count();
        slots += members;
        bytes += round(16 + 40)
            + round(
                16 + std::mem::size_of::<(String, crate::model::referenced_names::KeyReferrers)>(),
            )
            + round(key.len())
            + round(referrers.spelling.len())
            + members * (round(16 + 40) + round(16 + 8));
    }
    (view.graph.pages.len(), keys, slots, bytes)
}

pub fn take_seed_visits(key: &str) -> usize {
    crate::model::namespace_parents::take_seed_visits(key)
}

pub fn parent_prefixes(name: &str) -> Vec<(String, String)> {
    crate::model::namespace_parents::parent_prefixes(name)
        .map(|(prefix, key)| (prefix.to_owned(), key))
        .collect()
}

pub fn take_page_probes() -> usize {
    crate::model::referenced_names::take_page_probes()
}

pub fn take_property_facet_page_walks() -> usize {
    crate::query::PROPERTY_FACET_PAGE_WALKS.with(|walks| walks.replace(0))
}

pub fn view_first_block_uuid(view: &WholeGraph, page_name: &str) -> String {
    view.graph
        .pages
        .iter()
        .find(|(entry, _)| entry.name == page_name)
        .unwrap()
        .1
        .roots[0]
        .uuid
        .to_string()
}

pub fn view_referenced_names_for_completion(
    view: &WholeGraph,
    baseline: Option<(&str, &str, &str)>,
) -> Vec<String> {
    view.graph
        .referenced_names_for_completion(baseline)
        .into_iter()
        .map(|name| name.into_owned())
        .collect()
}

pub fn view_assert_resident_namespace_seeds(view: &WholeGraph, parents: &[&str], context: &str) {
    let graph = &view.graph;
    let table = graph.referenced_name_table();
    let mut keys: std::collections::BTreeSet<String> =
        graph.namespace_seeds(table).into_keys().collect();
    for parent in parents {
        for (_, key) in crate::model::namespace_parents::parent_prefixes(&format!("{parent}/a")) {
            keys.insert(key);
        }
    }
    keys.insert("missing".into());
    for key in &keys {
        assert_eq!(
            graph.resident_namespace_seed(key),
            Some(graph.namespace_seed(table, key)),
            "{context} key {key:?}"
        );
    }
}

pub fn fresh_capture_image(store: &Store, view: &WholeGraph, probes: &[&str]) -> String {
    let fresh = crate::model::ReadSnapshot::capture(
        &store.graph,
        (*view.config.config).clone(),
        Arc::clone(&view.list),
        None,
        &[],
    );
    crate::model::index_oracle::snapshot_image(&fresh, probes)
}

pub fn pick_pages(view: &WholeGraph) -> (String, String) {
    let snapshot = &view.graph;
    let mut plain: Vec<(usize, String, String)> = snapshot
        .pages
        .iter()
        .filter_map(|(entry, doc)| {
            let rel = entry.rel_path.as_ref()?.as_str().to_owned();
            let simple = entry
                .name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == ' ' || c == '-');
            (simple && rel == format!("pages/{}.md", entry.name) && !doc.roots.is_empty()).then(
                || {
                    let key = tine_names::page_key(&entry.name);
                    let referrers = snapshot.explicit_index.shards
                        [crate::model::SnapshotExplicitIndex::shard(key.as_str())]
                    .get(key.as_str())
                    .map_or(0, |paths| paths.len());
                    (referrers, rel, entry.name.clone())
                },
            )
        })
        .collect();
    plain.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let target = plain.first().expect("a plain Markdown page").2.clone();
    let mut rest: Vec<_> = plain
        .iter()
        .skip(1)
        .map(|(_, rel, _)| rel.clone())
        .collect();
    rest.sort();
    (target, rest.first().expect("a second plain page").clone())
}

pub const REWALK_NAME_OWNERS_PAGE: &str = crate::model::REWALK_NAME_OWNERS_PAGE;

pub fn set_full_walk_pause(store: &Store, pause: Option<TestPause>) {
    *store.watch.core_for_load().full_walk_pause.lock().unwrap() = pause;
}

pub fn set_recovery_reconcile_pause(store: &Store, pause: Option<TestPause>) {
    *store
        .watch
        .core_for_load()
        .recovery_reconcile_pause
        .lock()
        .unwrap() = pause;
}

pub fn set_cold_cache_reconcile_pause(store: &Store, pause: Option<TestPause>) {
    *store.graph.cold_cache_reconcile_pause.lock().unwrap() = pause;
}

pub fn set_cache_publish_pause(store: &Store, pause: Option<TestPause>) {
    *store.graph.cache_publish_pause.lock().unwrap() = pause;
}

pub fn set_load_failed(store: &Store, reason: &str, notify: bool) {
    *store.load.status.lock().unwrap() = crate::store::LoadStatus::Failed(reason.to_owned());
    if notify {
        store.load.ready.notify_all();
    }
}

pub fn writer_try_lock_ok(store: &Store) -> bool {
    store.writer.try_lock().is_ok()
}

pub fn published_answers_fire(store: &Store, text: &str, query: &str) -> (bool, bool) {
    store.published_answers_fire(text, query)
}

pub fn event_full_diffs(store: &Store) -> usize {
    store
        .watch
        .core_for_load()
        .event_full_diffs
        .load(Ordering::Relaxed)
}

pub fn result_dto_constructions() -> usize {
    crate::query::result_dto_constructions()
}

pub fn reset_completion_scores() {
    crate::query_plan::COMPLETION_SCORES.with(|n| n.set(0));
}

pub fn completion_scores() -> usize {
    crate::query_plan::COMPLETION_SCORES.with(|n| n.get())
}

pub fn view_retained_completion_candidates(view: &WholeGraph) -> usize {
    view.graph.completion_rank.retained_candidates()
}

pub fn transliteration_builds() -> usize {
    crate::transliteration::BUILDS.with(|n| n.get())
}

pub fn view_transliteration_ptr_eq(a: &WholeGraph, b: &WholeGraph) -> bool {
    Arc::ptr_eq(
        &a.graph.transliteration_names,
        &b.graph.transliteration_names,
    )
}

pub fn view_transliteration_contains(view: &WholeGraph, key: &str) -> bool {
    view.graph.transliteration_names.contains_key(key)
}

pub fn view_transliteration_len(view: &WholeGraph) -> usize {
    view.graph.transliteration_names.len()
}

pub fn view_transliteration_key_ptr(view: &WholeGraph, key: &str) -> Option<usize> {
    view.graph
        .transliteration_names
        .get(key)
        .map(|arc| Arc::as_ptr(arc) as usize)
}

pub fn view_name_cache_work(view: &WholeGraph) -> usize {
    view.graph.name_cache_work
}

pub fn view_completion_name_keys_len(view: &WholeGraph) -> usize {
    view.graph.completion_name_keys.lock().unwrap().len()
}

pub fn view_page_aliases_nonempty(view: &WholeGraph) -> bool {
    !view.graph.page_aliases().is_empty()
}

pub fn view_warm_parts(view: &WholeGraph) -> (bool, bool, bool, usize, usize) {
    view.graph.warm_parts()
}

pub fn view_pages_len(view: &WholeGraph) -> usize {
    view.graph.pages.len()
}

pub fn view_backlink_membership_work(view: &WholeGraph) -> Option<(usize, usize, usize)> {
    view.graph.resident_backlink_memberships().map(|m| {
        (
            m.full_builds,
            m.source_visits,
            m.snapshot_reads.load(Ordering::Relaxed),
        )
    })
}

pub fn view_day_support_built(view: &WholeGraph) -> bool {
    view.graph.day_support_built()
}

pub fn view_referenced_name_index_built(view: &WholeGraph) -> bool {
    view.graph.referenced_name_index_built()
}

pub fn view_scan_all_equals_fresh_backlink_counts(view: &WholeGraph) -> bool {
    view.graph.scan_all_backlink_memberships().scan_all_counts()
        == view.graph.fresh_backlink_counts()
}

pub fn reset_one_panel_source_visits() {
    crate::model::ONE_PANEL_SOURCE_VISITS.with(|c| c.set(0));
}

pub fn one_panel_source_visits() -> usize {
    crate::model::ONE_PANEL_SOURCE_VISITS.with(|c| c.get())
}

pub fn view_authored_id_pages_check(view: &WholeGraph, uuid: &str) -> (Vec<String>, usize) {
    let before = crate::query::block_pages_walked();
    let got =
        crate::query::authored_id_pages(&view.graph, &tine_text::authored::IdOperand::handle(uuid));
    let walked = crate::query::block_pages_walked() - before;
    let scanned = view.graph.with_pages(|pages| {
        let mut found = Vec::new();
        for (entry, doc) in pages.iter() {
            let mut here = false;
            crate::query::walk(&doc.roots, &mut |block| {
                here |= block
                    .property("id")
                    .is_some_and(|id| id.trim().eq_ignore_ascii_case(uuid));
            });
            if here {
                found.push(entry.name.clone());
                if found.len() == 2 {
                    break;
                }
            }
        }
        found
    });
    assert_eq!(
        got, scanned,
        "authored_id_pages must answer as the whole-graph walk did ({uuid})"
    );
    (got, walked)
}

pub fn view_resolve_blocks_check(
    view: &WholeGraph,
    ids: &[&str],
) -> (Vec<Option<(String, String)>>, usize) {
    fn first_line(raw: &str) -> String {
        raw.lines().next().unwrap_or("").to_owned()
    }
    fn find<'a>(
        blocks: &'a [tine_text::doc::DocBlock],
        id: &str,
    ) -> Option<&'a tine_text::doc::DocBlock> {
        blocks.iter().find_map(|block| {
            (block.uuid == id || block.property("id").as_deref() == Some(id))
                .then_some(block)
                .or_else(|| find(&block.children, id))
        })
    }
    let scan = |id: &str| {
        view.graph.with_pages(|pages| {
            pages.iter().find_map(|(entry, doc)| {
                find(&doc.roots, id).map(|block| (entry.name.clone(), first_line(block.raw())))
            })
        })
    };
    let owned: Vec<String> = ids.iter().map(|id| (*id).to_owned()).collect();
    let before = crate::query::resolve_pages_touched();
    let got: Vec<_> = view
        .blocks(&owned, true)
        .unwrap()
        .into_iter()
        .map(|group| group.map(|group| (group.page, first_line(&group.blocks[0].raw))))
        .collect();
    let touched = crate::query::resolve_pages_touched() - before;
    let expected: Vec<_> = owned.iter().map(|id| scan(id)).collect();
    assert_eq!(got, expected, "resolve_blocks must answer as a full scan");
    for id in &owned {
        let preview = view
            .preview_block(&tine_text::authored::IdOperand::exact(id), 10)
            .unwrap();
        assert_eq!(
            preview.map(|preview| preview.group.page),
            scan(id).map(|(page, _)| page),
            "preview_block must answer as a full scan"
        );
    }
    (got, touched)
}

pub fn view_scan_block_owner_page(view: &WholeGraph, id: &str) -> Option<String> {
    fn find<'a>(
        blocks: &'a [tine_text::doc::DocBlock],
        id: &str,
    ) -> Option<&'a tine_text::doc::DocBlock> {
        blocks.iter().find_map(|block| {
            (block.uuid == id || block.property("id").as_deref() == Some(id))
                .then_some(block)
                .or_else(|| find(&block.children, id))
        })
    }
    view.graph.with_pages(|pages| {
        pages
            .iter()
            .find_map(|(entry, doc)| find(&doc.roots, id).map(|_| entry.name.clone()))
    })
}

pub fn view_block_uuids_for_pages(view: &WholeGraph, names: &[&str]) -> Vec<String> {
    view.graph.with_pages(|pages| {
        pages
            .iter()
            .filter(|(entry, _)| names.contains(&entry.name.as_str()))
            .flat_map(|(_, doc)| doc.roots.iter().map(|block| block.uuid.to_string()))
            .collect()
    })
}

pub fn view_assert_block_index_matches_fresh(
    store: &Store,
    view: &WholeGraph,
    seen: &mut std::collections::BTreeSet<String>,
    ctx: &str,
) {
    fn held_ids(blocks: &[tine_text::doc::DocBlock], out: &mut std::collections::BTreeSet<String>) {
        for block in blocks {
            out.insert(block.uuid.to_string());
            if let Some(id) = block.property("id") {
                out.insert(id);
            }
            held_ids(&block.children, out);
        }
    }
    view.graph.with_pages(|pages| {
        for (_, doc) in pages.iter() {
            held_ids(&doc.roots, seen);
        }
    });
    let fresh = crate::model::ReadSnapshot::capture(
        &store.graph,
        (*view.config.config).clone(),
        Arc::clone(&view.list),
        None,
        &[],
    );
    for id in seen.iter() {
        assert_eq!(
            view.graph.block_owner_slots(id),
            fresh.block_owner_slots(id),
            "{ctx}: block index diverged for {id}"
        );
    }
}

fn derived_fingerprint_of(
    g: &crate::model::ReadSnapshot,
    pages: &[&str],
    queries: &[&str],
) -> String {
    let fmt = |label: String, groups: Arc<Vec<tine_index::RefGroup>>| {
        let body = groups
            .iter()
            .map(|grp| {
                let blocks = grp
                    .blocks
                    .iter()
                    .map(|bl| bl.raw.lines().next().unwrap_or("").to_string())
                    .collect::<Vec<_>>()
                    .join("|");
                format!("{}/{:?}[{}]", grp.page, grp.kind, blocks)
            })
            .collect::<Vec<_>>()
            .join(" ");
        format!("{label}=> {body}")
    };
    let mut out = Vec::new();
    for p in pages {
        out.push(fmt(
            format!("bl:{p}"),
            g.backlinks_bounded(
                p,
                crate::store::RESULT_BRIDGE_MAX_ROWS,
                crate::store::RESULT_BRIDGE_MAX_BYTES,
            )
            .groups,
        ));
        out.push(fmt(
            format!("ul:{p}"),
            g.unlinked_refs_bounded(
                p,
                crate::store::RESULT_BRIDGE_MAX_ROWS,
                crate::store::RESULT_BRIDGE_MAX_BYTES,
            )
            .groups,
        ));
        out.push(fmt(
            format!("blAlt:{p}"),
            g.backlinks_bounded(
                &format!("Alt{}", &p[1..]),
                crate::store::RESULT_BRIDGE_MAX_ROWS,
                crate::store::RESULT_BRIDGE_MAX_BYTES,
            )
            .groups,
        ));
    }
    for q in queries {
        out.push(fmt(
            format!("q:{q}"),
            g.run_query_bounded(
                q,
                crate::store::RESULT_BRIDGE_MAX_ROWS,
                crate::store::RESULT_BRIDGE_MAX_BYTES,
            )
            .groups,
        ));
    }
    out.join("\n")
}

pub fn view_derived_fingerprint(view: &WholeGraph, pages: &[&str], queries: &[&str]) -> String {
    derived_fingerprint_of(&view.graph, pages, queries)
}

pub fn fresh_derived_fingerprint(
    store: &Store,
    view: &WholeGraph,
    pages: &[&str],
    queries: &[&str],
) -> String {
    let fresh = crate::model::ReadSnapshot::capture(
        &store.graph,
        (*view.config.config).clone(),
        Arc::clone(&view.list),
        None,
        &[],
    );
    derived_fingerprint_of(&fresh, pages, queries)
}

pub fn view_warm_referenced_names(view: &WholeGraph) {
    let _ = view.graph.referenced_page_names();
}

pub fn view_quick_switch_first(
    view: &WholeGraph,
    query: &str,
    limit: usize,
    editor: Option<(&str, &str, &str)>,
) -> String {
    let entries = match editor {
        Some((page, id, orig)) => {
            crate::query::quick_switch_for_editor(&view.graph, query, limit, page, id, orig)
        }
        None => crate::query::quick_switch(&view.graph, query, limit),
    };
    entries[0].name.clone()
}

pub fn view_assert_reference_candidates(
    view: &WholeGraph,
    target: &str,
    names: &[String],
    expect_source: bool,
    check_unicode: bool,
) {
    use tine_index::model::ReferenceKind;
    let g = &view.graph;
    let total = g.pages.len();
    let cand_paths = |c: &crate::model::ReferenceCandidatePages| -> Vec<String> {
        c.pages
            .iter()
            .map(|(e, _)| e.rel_path_str().to_owned())
            .collect()
    };
    let explicit = g.reference_candidate_pages(names, ReferenceKind::Explicit);
    assert!(explicit.indexed);
    assert_eq!(
        cand_paths(&explicit).contains(&"pages/Source.md".to_owned()),
        expect_source
    );
    if check_unicode {
        assert!(explicit.pages.len() < total);
    }
    let plain = g.reference_candidate_pages(names, ReferenceKind::Plain);
    assert!(plain.indexed);
    if check_unicode {
        assert!(cand_paths(&plain).contains(&"pages/Source.md".to_owned()));
        let unicode = g.reference_candidate_pages(
            &[tine_names::page_key("Café").into_string()],
            ReferenceKind::Plain,
        );
        assert!(unicode.indexed && unicode.pages.len() < total);
        let unfilterable =
            g.reference_candidate_pages(&["\u{301}".to_string()], ReferenceKind::Plain);
        assert!(unfilterable.indexed && unfilterable.pages.len() == total);
    } else if !expect_source {
        assert!(!cand_paths(&plain).contains(&"pages/Source.md".to_owned()));
    }
    let check_kind = |kind: ReferenceKind| {
        let aliases = g.alias_edges();
        let real_pages = g.real_page_owners();
        let journal = g.config().journal_format();
        let exact_paths = |pages: &[(tine_names::PageEntry, Arc<tine_text::doc::Document>)]| {
            let mut paths = pages
                .iter()
                .filter(|(entry, doc)| match kind {
                    ReferenceKind::Explicit => crate::query::page_affects_backlinks(
                        &real_pages,
                        &aliases,
                        &journal,
                        target,
                        entry,
                        doc,
                        g.config(),
                    ),
                    ReferenceKind::Plain => crate::query::page_affects_unlinked(
                        &real_pages,
                        &aliases,
                        &journal,
                        target,
                        entry,
                        doc,
                        g.config(),
                    ),
                })
                .map(|(entry, _)| entry.rel_path.clone())
                .collect::<Vec<_>>();
            paths.sort();
            paths
        };
        let full = g.with_pages(|pages| exact_paths(&pages.iter().cloned().collect::<Vec<_>>()));
        let candidates = g.reference_candidate_pages(names, kind);
        assert_eq!(exact_paths(&candidates.pages), full);
    };
    check_kind(ReferenceKind::Explicit);
    check_kind(ReferenceKind::Plain);
    {
        let mut guard = g.reference_candidate_index.write().unwrap();
        guard.complete = true;
        guard.generation = g.cache_generation;
    }
    let indexed_backlinks = crate::query::backlinks(g, target);
    let indexed_unlinked = crate::query::unlinked_refs(g, target);
    g.reference_candidate_index.write().unwrap().complete = false;
    let full_backlinks = crate::query::backlinks(g, target);
    let full_unlinked = crate::query::unlinked_refs(g, target);
    assert_eq!(
        serde_json::to_value(indexed_backlinks).unwrap(),
        serde_json::to_value(full_backlinks).unwrap()
    );
    assert_eq!(
        serde_json::to_value(indexed_unlinked).unwrap(),
        serde_json::to_value(full_unlinked).unwrap()
    );
    g.reference_candidate_index.write().unwrap().complete = true;
}

pub fn load_named_first_raw(store: &Store, name: &str, kind: PageKind) -> Option<String> {
    store
        .graph
        .load_named(name, kind)
        .unwrap()
        .map(|dto| dto.blocks[0].raw.clone())
}

pub fn warm_cache(store: &Store) -> bool {
    store.graph.warm_cache_cancellable(|| false)
}

pub fn load_page_first_raw_by_path(store: &Store, path: &Path) -> (String, String) {
    let entry = store.graph.entry_for_path(path).unwrap();
    let rel = entry.rel_path_str().to_owned();
    let dto = store.graph.load_page(&entry).unwrap();
    (rel, dto.blocks[0].raw.clone())
}

pub fn view_assert_reference_candidates_created_and_fallback(
    view: &WholeGraph,
    target: &str,
    names: &[String],
) {
    use tine_index::model::ReferenceKind;
    let g = &view.graph;
    let total = g.pages.len();
    let after_create = g.reference_candidate_pages(names, ReferenceKind::Explicit);
    assert!(after_create.indexed);
    assert!(after_create
        .pages
        .iter()
        .any(|(e, _)| e.rel_path_str() == "pages/Created.md"));
    view_assert_reference_candidates(view, target, names, true, false);

    g.reference_candidate_index.write().unwrap().complete = false;
    let fallback = g.reference_candidate_pages(names, ReferenceKind::Explicit);
    assert!(!fallback.indexed);
    assert_eq!(fallback.pages.len(), total);
    assert_eq!(total, 4);

    let current_generation = g.cache_generation;
    {
        let mut guard = g.reference_candidate_index.write().unwrap();
        guard.complete = true;
        guard.generation = current_generation.saturating_sub(1);
    }
    let stale_fallback = g.reference_candidate_pages(names, ReferenceKind::Explicit);
    assert!(!stale_fallback.indexed);
    assert_eq!(stale_fallback.pages.len(), total);
}

/// A graph built from files: its current bytes of the file `id`.
pub fn view_memory_page_bytes(view: &WholeGraph, id: &PageId) -> Option<Vec<u8>> {
    view.memory_page_bytes(id)
}

/// The watcher's full reconcile of the graph (no config), as its own cycle
/// runs it; `scan_semantics` as the watcher passes it.
pub fn reconcile_all(store: &Store, scan_semantics: bool) -> Result<(), crate::LoadError> {
    store.watch.core_for_load().reconcile(
        None,
        false,
        scan_semantics,
        crate::launch_diag::DiffTrigger::Test,
    )
}

/// The paths the watcher holds a read refusal for.
pub fn read_refusal_paths(store: &Store) -> Vec<PathBuf> {
    let core = store.watch.core_for_load();
    let paths = core.read_refusals.lock().unwrap().keys().cloned().collect();
    paths
}

/// The paths whose last read left the graph uncertain.
pub fn unsettled_read_paths(store: &Store) -> Vec<PathBuf> {
    store.graph.unsettled_read_paths()
}

/// Fail the graph's next watcher read of a page file.
pub fn fail_next_sync_read(store: &Store) {
    store
        .graph
        .fail_sync_read_once
        .store(true, Ordering::Release);
}

/// What the store's real unchanged save writes for page text `candidate`
/// parsed as `parsed` (`model::unchanged_save`).
pub fn unchanged_save(
    path: &Path,
    owner: Option<&str>,
    candidate: &str,
    parsed: (tine_text::doc::Document, tine_text::doc::SerializeOpts),
) -> io::Result<String> {
    crate::model::unchanged_save::unchanged_save(path, owner, candidate, parsed)
}

/// Whether a store I/O error carries the store's not-UTF-8 marker or its
/// parser-panic marker, as `(not_utf8, parser_panicked)`.
pub fn io_error_marks(error: &io::Error) -> (bool, bool) {
    let inner = error.get_ref();
    (
        inner.is_some_and(|e| e.is::<crate::model::NotUtf8>()),
        inner.is_some_and(|e| e.is::<crate::model::ParserPanicked>()),
    )
}

/// The view's block owner of `uuid` through its block index, active
/// claimants only: the owning page's name.
pub fn view_block_owner_page(view: &WholeGraph, uuid: &str) -> Option<String> {
    view.graph
        .block_owner_page(uuid, true)
        .map(|(_, (entry, _))| entry.name.clone())
}

/// The view's referenced page names (spellings), built on first use.
pub fn view_referenced_page_names(view: &WholeGraph) -> Vec<String> {
    view.graph.referenced_page_names()
}

/// How often this view's generation built its block index and its
/// referenced-name index from scratch: `(block, referenced_name)`.
pub fn view_index_full_builds(view: &WholeGraph) -> (usize, usize) {
    (
        view.graph.block_index_full_builds(),
        view.graph
            .referenced_name_full_builds
            .load(Ordering::Relaxed),
    )
}

/// The view's carried `id::` reference counts (the map itself, for identity).
pub fn view_block_ref_counts(view: &WholeGraph) -> Arc<tine_base::persistent::Map<String, usize>> {
    view.graph.block_ref_counts()
}

/// One of the view's memoized bounded reference answers: `family` is
/// `"simple_query"`, `"backlinks"`, `"unlinked"` or `"referrers"`
/// (block referrers of a uuid), `key` its query, page name or uuid.
pub fn view_bounded(
    view: &WholeGraph,
    family: &str,
    key: &str,
    max_rows: usize,
    max_bytes: usize,
) -> tine_index::model::BoundedRefGroups {
    let graph = &view.graph;
    match family {
        "simple_query" => graph.run_query_bounded(key, max_rows, max_bytes),
        "backlinks" => graph.backlinks_bounded(key, max_rows, max_bytes),
        "unlinked" => graph.unlinked_refs_bounded(key, max_rows, max_bytes),
        "referrers" => graph.block_referrers_bounded(key, max_rows, max_bytes),
        other => panic!("no bounded family {other:?}"),
    }
}

/// Run an advanced query on the view through its memo and return the
/// memoized answer (`None` when nothing was memoized).
pub fn view_advanced_query_memo(
    view: &WholeGraph,
    source: &str,
    max_rows: usize,
    max_bytes: usize,
) -> Option<Arc<tine_index::query::AdvancedResult>> {
    let _ = view
        .graph
        .run_advanced_query_bounded_cached(source, max_rows, max_bytes);
    let key = format!("A\0{max_rows}\0{max_bytes}\0{source}");
    match view.graph.memos.query.cached(&key) {
        Some(crate::query::memo::Answer::Advanced { result, .. }) => Some(result),
        _ => None,
    }
}

/// Every page row of the live graph's cache: path, name and the raw text of
/// its first root (`None` for a page without blocks).
pub fn cached_first_roots(store: &Store) -> Vec<(PathBuf, String, Option<String>)> {
    store.graph.with_pages(|pages| {
        pages
            .iter()
            .map(|(entry, doc)| {
                let first = doc.roots.first().map(|root| root.raw().to_owned());
                (entry.path.clone(), entry.name.clone(), first)
            })
            .collect()
    })
}

/// The graph's watcher read of the page file `path`: `Some(entry path)` when
/// it reconciled the file (the entry it installed, if any), `None` when it
/// excluded, failed or raced the read.
pub fn sync_file_reconciled(store: &Store, path: &Path) -> Option<Option<PathBuf>> {
    match store.graph.sync_file_internal(path, None) {
        crate::model::SyncFileResult::Reconciled(_, entry) => Some(entry.map(|entry| entry.path)),
        _ => None,
    }
}

/// Every id a block of the view's pages answers to, in page order: each
/// block's runtime uuid and its persisted `id::` property, with the name of
/// the page that holds it, depth first.
pub fn view_block_ids_with_pages(view: &WholeGraph) -> Vec<(String, String)> {
    fn visit(blocks: &[tine_text::doc::DocBlock], page: &str, out: &mut Vec<(String, String)>) {
        for block in blocks {
            out.push((block.uuid.to_string(), page.to_owned()));
            if let Some(id) = block.property("id") {
                out.push((id, page.to_owned()));
            }
            visit(&block.children, page, out);
        }
    }
    view.graph.with_pages(|pages| {
        let mut held = Vec::new();
        for (entry, doc) in pages.iter() {
            visit(&doc.roots, &entry.name, &mut held);
        }
        held
    })
}

/// The page entry the file at `path` names when read as `text`
/// (`Graph::entry_for_path_in`, which also records the name): its name and kind.
pub fn entry_for_path_in(
    store: &Store,
    path: &Path,
    text: Option<&str>,
) -> Option<(String, PageKind)> {
    store
        .graph
        .entry_for_path_in(path, text)
        .map(|entry| (entry.name, entry.kind))
}

/// Spell `rel` as itself in the held index. The caller holds the writer.
pub fn spell_held(store: &Store, rel: &str) {
    store.graph.held.spellings().spell(rel, rel);
}

/// This thread's directory listings and same-file checks of entry identity
/// since the last call, which resets both.
pub fn take_entry_identity_counts() -> (usize, usize) {
    (
        crate::model::entry_identity::LISTINGS.with(|n| n.replace(0)),
        crate::model::entry_identity::SAME_FILE_CALLS.with(|n| n.replace(0)),
    )
}

/// Defer a publication of `files` from `origin` before the first view, with
/// no raced paths and no observations. The caller holds the writer.
pub fn defer_publication(
    store: &Store,
    origin: crate::Origin,
    files: Vec<(FileId, crate::ChangeKind, Option<FileRev>)>,
) {
    store
        .changes
        .defer_publication(origin, files, Default::default(), None);
}

/// Run `run` while the target probes answer `asked` as `source`, as a
/// folding volume would. The seam is removed on unwind too.
pub fn with_folding_alias<T>(asked: &Path, source: &Path, run: impl FnOnce() -> T) -> T {
    crate::model::write_target::with_folding_alias(asked, source, run)
}

/// The deepest existing ancestor of `target` under `root`, and its canonical path.
pub fn canonical_existing_ancestor(root: &Path, target: &Path) -> io::Result<(PathBuf, PathBuf)> {
    crate::model::canonical_existing_ancestor(root, target)
        .map(|(existing, canonical)| (existing.to_path_buf(), canonical))
}

pub fn ensure_asset_write_target(store: &Store, path: &Path) -> io::Result<WriteTarget> {
    store.graph.ensure_asset_write_target(path)
}

/// The graph root's bound directory, as the store took it at open.
pub fn bound_directory(store: &Store) -> crate::root_binding::BoundDirectory {
    store.graph.bound_directory()
}

/// Where the graph's assets are.
pub fn assets_path(store: &Store) -> PathBuf {
    store.graph.assets_path()
}

use crate::{Cancel, QueryError, SearchRequest};
use tine_index::{model::RefGroup, query_plan::QueryExecution};

impl WholeGraph {
    /// Exercise the evaluator independently of transport cancellation.
    pub fn search(
        &self,
        req: &SearchRequest,
        cancel: &Cancel,
    ) -> Result<QueryExecution, QueryError> {
        self.run_search(req, cancel)
    }

    /// Drive literal search with a caller-provided cancellation flag.
    pub fn find_blocks(
        &self,
        text: &str,
        limit: usize,
        cancel: &Cancel,
    ) -> Result<Vec<RefGroup>, QueryError> {
        self.literal_blocks(text, limit, cancel)
    }
}

impl QueryError {
    /// Probe the bridge limits without allocating an oversized response.
    pub fn bridge_search_hits(hits: usize, bytes: usize) -> Option<Self> {
        Self::search_budget_error(hits, bytes)
    }
}
