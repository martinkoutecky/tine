//! REG-BARE-TASK-HIDDEN-ROWS (I-4): an empty task (a bare `TODO`/`DONE` title,
//! no text after the marker) keeps its task state through every structural edit
//! that adds or removes a parser-owned row after the title: an id (block
//! reference, copy), a fold, a SCHEDULED line, an id stripped on copy. A
//! Logseq-written file of that shape (`* TODO` + `:PROPERTIES:`) opens as a task.
//!
//! Each case goes through the real path: the parser-owned edit door every writer
//! uses (`block_regions::edit`), the page plan and host, the bytes on disk, a fresh
//! `Store::open`, and the `(task ...)` query the user sees.
use std::collections::BTreeSet;
use std::fs;

use tine_core::query::registry::Registry;
use tine_core::query::QueryRows;
use tine_names::PageId;
use tine_outline::block_regions::{edit, Edit};
use tine_query::ir::ExecutionContext;
use tine_query::{parse_query_input, QueryInput};
use tine_store::{EditKind, IrAnswer, IrRequest, SaveBase, Store};

const TASKS: &str = "(task TODO DONE)";

/// PC-3/PC-7: the literal read/edit/guarded-save path and the complete
/// disposable checkpoint it serializes. Medians tolerate isolated host stalls;
/// bytes are measured from the actual serialized files, never inferred from RAM.
#[test]
fn bare_task_read_edit_save_budget_and_checkpoint_bytes() {
    let _guard = crate::exclusive_integration_lock();
    use std::time::Instant;
    for blocks in [1, 60] {
        let graph = Graph::new(
            "pages/m.md",
            &"- TODO\n  owner:: synthetic\n".repeat(blocks),
        );
        let checkpoint = graph.dir.path().join("checkpoint.bin");
        let store = std::sync::Arc::new(
            Store::open(
                graph.dir.path(),
                tine_store::OpenOptions {
                    launch_checkpoint: Some(checkpoint.clone()),
                    ..Default::default()
                },
            )
            .unwrap()
            .0,
        );
        let writer = crate::test_host_writer::HostWriter::start(&store);
        let page = PageId::from(graph.path);
        // Finish lazy graph construction before measuring a page operation.
        store.whole_graph().unwrap();
        let before = store.write_checkpoint_now().unwrap();
        assert!(
            matches!(before, tine_store::CheckpointWrite::Written { .. }),
            "{before:?}"
        );
        let before_checkpoint = fs::metadata(&checkpoint).unwrap().len();
        let mut reads = Vec::new();
        let mut edits = Vec::new();
        let mut saves = Vec::new();
        let mut checkpoint_bytes = Vec::new();
        let mut checkpoint_raw_bytes = Vec::new();
        let mut write_costs = Vec::new();
        for i in 0..9 {
            let at = Instant::now();
            let read = store.page(&page).unwrap();
            let read_ms = at.elapsed().as_secs_f64() * 1000.0;
            let mut doc = read.doc;
            let at = Instant::now();
            doc.blocks[0].raw = edit(
                &doc.blocks[0].raw,
                false,
                Edit::Property {
                    key: "collapsed".into(),
                    value: (i % 2 == 0).then(|| "true".into()),
                    exact: false,
                },
            )
            .unwrap();
            let edit_ms = at.elapsed().as_secs_f64() * 1000.0;
            let before = tine_base::cost_counters::snapshot();
            let at = Instant::now();
            writer
                .save(
                    EditKind::ReplacePage,
                    &page,
                    SaveBase::Existing(read.rev),
                    &doc,
                )
                .unwrap();
            let save_ms = at.elapsed().as_secs_f64() * 1000.0;
            writer.settle();
            let after = tine_base::cost_counters::snapshot();
            let cost = (
                after.bytes_written - before.bytes_written,
                after.files_written - before.files_written,
                after.fsyncs - before.fsyncs,
                after.save_path_resolutions - before.save_path_resolutions,
            );
            assert_eq!(cost.1, 2, "page and guarded draft: {cost:?}");
            assert!(cost.2 <= 5, "a save flushes at most five times: {cost:?}");
            let checkpoint_write = store.write_checkpoint_now().unwrap();
            let tine_store::CheckpointWrite::Written {
                raw_bytes,
                file_bytes,
            } = checkpoint_write
            else {
                panic!("checkpoint did not serialize: {checkpoint_write:?}");
            };
            assert_eq!(fs::metadata(&checkpoint).unwrap().len(), file_bytes);
            if i > 0 {
                reads.push(read_ms);
                edits.push(edit_ms);
                saves.push(save_ms);
                checkpoint_bytes.push(file_bytes);
                checkpoint_raw_bytes.push(raw_bytes);
                write_costs.push(cost);
            }
        }
        // Initial loaded-host debug medians: read 0.44/0.74 ms, edit
        // 0.14/0.12 ms, save 3.89/15.36 ms (1/60 blocks). About 5x margin,
        // as in sorted_search_budget; an isolated stall cannot decide a median.
        for (label, mut samples, budget_ms) in [
            ("read", reads, if blocks == 1 { 3.0 } else { 5.0 }),
            ("edit", edits, 1.0),
            (
                "save",
                saves,
                (if blocks == 1 { 20.0 } else { 80.0 }) + PLATFORM_FLUSH_MS * 5.0,
            ),
        ] {
            samples.sort_by(f64::total_cmp);
            eprintln!(
                "bare task {blocks} blocks: {label} median_ms={} samples_ms={samples:?}",
                samples[4]
            );
            assert!(
                samples[4] < budget_ms,
                "{blocks} blocks: {label} exceeded {budget_ms} ms: {samples:?}"
            );
        }
        eprintln!("Unit cost: {blocks} blocks; page_bytes={}; checkpoint_before_bytes={before_checkpoint}; serialized_checkpoint_bytes={checkpoint_bytes:?}; raw_checkpoint_bytes={checkpoint_raw_bytes:?}; checkpoint_files_per_request=1; transport_bytes_added=0", graph.bytes().len());
        eprintln!("HostIo cost {blocks} blocks: (bytes_written, files_written, fsyncs, path_resolutions)={write_costs:?}; checkpoint bytes/files measured separately above");
        assert_eq!(tasks(&store).len(), if blocks == 1 { 1 } else { 2 });
        drop(writer);
        store.close();
    }
}

/// What one flush adds to a save's time on top of the Linux budget, per flush
/// the save is counted to make (at most five, asserted above). The budget was set
/// on Linux; the first hosted Windows run (2026-11-17) measured a 1-block save
/// median of 24.7 ms against Linux's 3.8 ms, all of it in its five flushes.
const PLATFORM_FLUSH_MS: f64 = if cfg!(windows) { 5.0 } else { 0.0 };

/// Raw text of every block `(task TODO DONE)` returns, as a `{{query}}` runs it.
fn tasks(store: &Store) -> BTreeSet<String> {
    let graph = store.whole_graph().unwrap();
    let (query, view) = parse_query_input(
        TASKS,
        QueryInput::MacroQuery,
        tine_config::date::JournalDate::today(),
        Registry::none(),
    );
    let IrAnswer::Result(result) = graph
        .query_ir(
            IrRequest::Run {
                query: &query,
                view: &view,
                context: &ExecutionContext::default(),
            },
            &tine_store::Cancel::default(),
        )
        .map(|answer| answer.expect("never cancelled"))
        .unwrap()
    else {
        panic!("query_ir(Run) returns a result");
    };
    let QueryRows::Block { groups } = result.rows else {
        panic!("the task query is block-anchored");
    };
    groups
        .into_iter()
        .flat_map(|g| g.blocks.into_iter().map(|b| b.raw))
        .collect()
}

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| s.to_string()).collect()
}

struct Graph {
    dir: tempfile::TempDir,
    path: &'static str,
}

impl Graph {
    fn new(path: &'static str, source: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("pages")).unwrap();
        fs::create_dir(dir.path().join("journals")).unwrap();
        fs::write(dir.path().join(path), source).unwrap();
        Graph { dir, path }
    }

    fn open(&self) -> Store {
        Store::open(self.dir.path(), Default::default()).unwrap().0
    }

    fn bytes(&self) -> String {
        fs::read_to_string(self.dir.path().join(self.path)).unwrap()
    }

    /// Apply `request` to the block at `index` (depth-first) through the shared
    /// edit door, save the page through the page host, and return the file bytes.
    fn apply(&self, index: &[usize], request: Edit) -> String {
        let store = std::sync::Arc::new(self.open());
        let writer = crate::test_host_writer::HostWriter::start(&store);
        let id = PageId::from(self.path);
        let read = store.page(&id).expect("the page opens");
        let mut doc = read.doc;
        let org = self.path.ends_with(".org");
        let mut block = &mut doc.blocks[index[0]];
        for &i in &index[1..] {
            block = &mut block.children[i];
        }
        block.raw = edit(&block.raw, org, request).unwrap();
        let outcome = writer.save(
            EditKind::ReplacePage,
            &id,
            SaveBase::Existing(read.rev),
            &doc,
        );
        assert!(outcome.is_ok(), "save failed: {outcome:?}");
        drop(writer);
        store.close();
        self.bytes()
    }
}

fn id(value: Option<&str>) -> Edit {
    Edit::Property {
        key: "id".into(),
        value: value.map(Into::into),
        exact: false,
    }
}

fn fold() -> Edit {
    Edit::Property {
        key: "collapsed".into(),
        value: Some("true".into()),
        exact: false,
    }
}

fn scheduled() -> Edit {
    Edit::Planning {
        which: "Scheduled".into(),
        value: Some("<2026-11-12 Thu>".into()),
    }
}

#[test]
fn a_bare_task_stays_a_task_through_every_structural_edit() {
    let _guard = crate::integration_lock();
    // (file, source, block index, edit, bytes after, task raw after)
    type Case = (
        &'static str,
        &'static str,
        &'static [usize],
        fn() -> Edit,
        &'static str,
        &'static str,
    );
    let cases: &[Case] = &[
        (
            "pages/o.org",
            "* TODO\n* other\n",
            &[0],
            || id(Some("6679-abc")),
            "* TODO\n:PROPERTIES:\n:id: 6679-abc\n:END:\n* other\n",
            "TODO\n:PROPERTIES:\n:id: 6679-abc\n:END:",
        ),
        (
            "pages/o.org",
            "* parent\n** DONE\n*** child\n",
            &[0, 0],
            fold,
            "* parent\n** DONE\n:PROPERTIES:\n:collapsed: true\n:END:\n*** child\n",
            "DONE\n:PROPERTIES:\n:collapsed: true\n:END:",
        ),
        (
            "pages/o.org",
            "* TODO\n",
            &[0],
            scheduled,
            "* TODO\nSCHEDULED: <2026-11-12 Thu>\n",
            "TODO\nSCHEDULED: <2026-11-12 Thu>",
        ),
        (
            "pages/o.org",
            "* TODO\nSCHEDULED: <2026-11-12 Thu>\n",
            &[0],
            || id(Some("6679-abc")),
            "* TODO\nSCHEDULED: <2026-11-12 Thu>\n:PROPERTIES:\n:id: 6679-abc\n:END:\n",
            "TODO\nSCHEDULED: <2026-11-12 Thu>\n:PROPERTIES:\n:id: 6679-abc\n:END:",
        ),
        (
            "pages/m.md",
            "- TODO\n- other\n",
            &[0],
            || id(Some("6679-abc")),
            "- TODO\n  id:: 6679-abc\n- other\n",
            "TODO\nid:: 6679-abc",
        ),
        (
            "pages/m.md",
            "- parent\n\t- DONE\n\t\t- child\n",
            &[0, 0],
            fold,
            "- parent\n\t- DONE\n\t  collapsed:: true\n\t\t- child\n",
            "DONE\ncollapsed:: true",
        ),
    ];
    for (path, source, index, request, after, raw) in cases {
        let graph = Graph::new(path, source);
        // The task block's raw before the edit: the bare title, plus the
        // SCHEDULED line one case starts with.
        let before = if source.contains("SCHEDULED") {
            "TODO\nSCHEDULED: <2026-11-12 Thu>"
        } else {
            raw.split('\n').next().unwrap()
        };
        assert_eq!(tasks(&graph.open()), set(&[before]), "before: {source:?}");
        assert_eq!(&graph.apply(index, request()), after, "bytes: {source:?}");
        let reopened = graph.open();
        assert!(
            reopened.page(&PageId::from(*path)).is_ok(),
            "reopens: {after:?}"
        );
        assert_eq!(tasks(&reopened), set(&[raw]), "after: {after:?}");
    }
}

#[test]
fn a_logseq_bare_task_with_an_id_drawer_opens_edits_and_loses_its_id_as_a_task() {
    let _guard = crate::integration_lock();
    for (source, stripped) in [
        (
            "* TODO\n:PROPERTIES:\n:id: 6679-abc\n:END:\n* other\n",
            "* TODO\n* other\n",
        ),
        (
            "* a\n** DONE\n:PROPERTIES:\n:id: 6679-abc\n:END:\n",
            "* a\n** DONE\n",
        ),
        ("- TODO\n  id:: 6679-abc\n- other\n", "- TODO\n- other\n"),
    ] {
        let path = if source.starts_with('*') {
            "pages/o.org"
        } else {
            "pages/m.md"
        };
        let graph = Graph::new(path, source);
        let store = graph.open();
        let page = store.page(&PageId::from(path));
        assert!(page.is_ok(), "opens: {source:?}: {:?}", page.err());
        let bare = if source.contains("DONE") {
            "DONE"
        } else {
            "TODO"
        };
        assert_eq!(tasks(&store).len(), 1, "a task: {source:?}");
        store.close();
        let index: &[usize] = if source.starts_with("* a") {
            &[0, 0]
        } else {
            &[0]
        };
        // Copy strips the id; the empty task it leaves is still the task.
        assert_eq!(graph.apply(index, id(None)), stripped);
        assert_eq!(tasks(&graph.open()), set(&[bare]), "{stripped:?}");
    }
}

#[test]
fn prose_after_a_bare_marker_stays_prose_when_an_id_is_added() {
    let _guard = crate::integration_lock();
    // Logseq reads `TODO` followed by a body line as text, not a task; adding a
    // hidden row must not turn it into one.
    let graph = Graph::new("pages/o.org", "* TODO\nbody\n");
    assert!(tasks(&graph.open()).is_empty());
    assert_eq!(
        graph.apply(&[0], id(Some("6679-abc"))),
        "* TODO\n:PROPERTIES:\n:id: 6679-abc\n:END:\nbody\n"
    );
    assert!(tasks(&graph.open()).is_empty());
}

/// Review r1: a CRLF Org page, and blank lines beside the rows, keep the task
/// through open, an id edit and a reopen.
#[test]
fn crlf_and_blank_lines_beside_the_rows_keep_the_task() {
    let _guard = crate::integration_lock();
    for (path, source) in [
        (
            "pages/o.org",
            "* TODO\r\n:PROPERTIES:\r\n:id: 6679-abc\r\n:END:\r\n* other\r\n",
        ),
        (
            "pages/o.org",
            "* TODO\n:PROPERTIES:\n:id: 6679-abc\n:END:\n\n\n* other\n",
        ),
        ("pages/m.md", "- TODO\n\n  id:: 6679-abc\n- other\n"),
    ] {
        let graph = Graph::new(path, source);
        let store = graph.open();
        let page = store.page(&PageId::from(path));
        assert!(page.is_ok(), "opens: {source:?}: {:?}", page.err());
        assert_eq!(tasks(&store).len(), 1, "a task: {source:?}");
        store.close();
        // A fold is the edit that keeps the existing rows and adds one more.
        let after = graph.apply(&[0], fold());
        assert!(after.contains("collapsed"), "{after:?}");
        assert_eq!(tasks(&graph.open()).len(), 1, "after: {after:?}");
    }
    // CRLF: a bare `* TODO` line is a task as its LF twin is, before and after
    // Tine adds an id. (The drawer's own line endings are a separate matter of
    // the edit door: a one-line block carries no CRLF evidence.)
    let graph = Graph::new("pages/o.org", "* TODO\r\n* other\r\n");
    // The task's raw may or may not keep the line's CR (the CRLF Org fix strips
    // it); the user outcome is one task whose text is the bare marker.
    let bare = |store: &Store| -> BTreeSet<String> {
        tasks(store)
            .into_iter()
            .map(|raw| raw.trim_end_matches('\r').to_string())
            .collect()
    };
    assert_eq!(bare(&graph.open()), set(&["TODO"]));
    let after = graph.apply(&[0], id(Some("6679-abc")));
    assert!(after.starts_with("* TODO\r\n:PROPERTIES:"), "{after:?}");
    assert_eq!(tasks(&graph.open()).len(), 1, "{after:?}");
}

/// Review r2: removing the last row from a bare task with blank lines beside it
/// (an id stripped on copy, an Org task expanded) leaves it a task.
#[test]
fn removing_the_last_row_beside_blank_lines_keeps_the_task() {
    let _guard = crate::integration_lock();
    let unfold = || Edit::Property {
        key: "collapsed".into(),
        value: None,
        exact: false,
    };
    for (path, source, request) in [
        (
            "pages/m.md",
            "- TODO\n\n  id:: 6679-abc\n- other\n",
            id(None),
        ),
        (
            "pages/o.org",
            "* TODO\n:PROPERTIES:\n:collapsed: true\n:END:\n\n* other\n",
            unfold(),
        ),
    ] {
        let graph = Graph::new(path, source);
        assert_eq!(tasks(&graph.open()).len(), 1, "before: {source:?}");
        let after = graph.apply(&[0], request);
        assert!(
            !after.contains("id::") && !after.contains("collapsed"),
            "{after:?}"
        );
        let store = graph.open();
        assert!(store.page(&PageId::from(path)).is_ok(), "opens: {after:?}");
        assert_eq!(tasks(&store).len(), 1, "after: {after:?}");
    }
}

#[test]
fn a_bare_task_after_a_leading_blank_line_keeps_its_task_through_an_id() {
    let _guard = crate::integration_lock();
    // Review r4: the block boundary skips leading blank lines (`\nTODO` is a
    // task); adding an id, reopening and removing the id keeps it one.
    let graph = Graph::new("pages/m.md", "- \n  TODO\n- other\n");
    let before = tasks(&graph.open());
    assert_eq!(before.len(), 1, "a task before: {before:?}");
    let with_id = graph.apply(&[0], id(Some("6679-abc")));
    assert!(with_id.contains("id:: 6679-abc"), "{with_id:?}");
    let reopened = graph.open();
    assert!(reopened.page(&PageId::from("pages/m.md")).is_ok());
    assert_eq!(tasks(&reopened).len(), 1, "a task with the id: {with_id:?}");
    reopened.close();
    let stripped = graph.apply(&[0], id(None));
    assert_eq!(tasks(&graph.open()), before, "{stripped:?}");
}

// Ledger witnesses (reviews r1–r6 of REG-BARE-TASK-HIDDEN-ROWS): each review
// found one shape where the block's title/metadata boundary was computed from
// the text instead of asked of the parser. Each case runs the real path (edit
// door, `Store::save`, bytes on disk, fresh open, the task query), in both
// formats and both line endings where the shape exists.

/// One witness: a page, the block to edit, the edit, the bytes after, and the
/// task raws before and after (bare titles; a CRLF raw's CR is not compared).
type Witness = (
    &'static str,
    &'static str,
    &'static [usize],
    fn() -> Edit,
    &'static str,
    &'static [&'static str],
    &'static [&'static str],
);

fn task_titles(store: &Store) -> BTreeSet<String> {
    tasks(store)
        .into_iter()
        .map(|raw| raw.replace('\r', ""))
        .collect()
}

fn run_witnesses(cases: &[Witness]) {
    for (path, source, index, request, after, before_tasks, after_tasks) in cases {
        let graph = Graph::new(path, source);
        let store = graph.open();
        let page = store.page(&PageId::from(*path));
        assert!(page.is_ok(), "opens: {source:?}: {:?}", page.err());
        assert_eq!(task_titles(&store), set(before_tasks), "before: {source:?}");
        store.close();
        assert_eq!(&graph.apply(index, request()), after, "bytes: {source:?}");
        let reopened = graph.open();
        let page = reopened.page(&PageId::from(*path));
        assert!(page.is_ok(), "reopens: {after:?}: {:?}", page.err());
        assert_eq!(task_titles(&reopened), set(after_tasks), "after: {after:?}");
    }
}

fn unfold() -> Edit {
    Edit::Property {
        key: "collapsed".into(),
        value: None,
        exact: false,
    }
}

fn owner() -> Edit {
    Edit::Property {
        key: "owner".into(),
        value: Some("me".into()),
        exact: false,
    }
}

/// R1a: a CRLF page keeps each line's CR in the block's raw (`TODO\r`); the
/// bare title is still the task its LF twin is, alone or before rows.
#[test]
fn r1a_a_crlf_bare_task_is_a_task_alone_and_before_rows() {
    let _guard = crate::integration_lock();
    run_witnesses(&[
        (
            "pages/o.org",
            "* TODO\r\n:PROPERTIES:\r\n:id: x\r\n:END:\r\n* other\r\n",
            &[0],
            fold,
            "* TODO\r\n:PROPERTIES:\r\n:id: x\r\n:collapsed: true\r\n:END:\r\n* other\r\n",
            &["TODO\n:PROPERTIES:\n:id: x\n:END:"],
            &["TODO\n:PROPERTIES:\n:id: x\n:collapsed: true\n:END:"],
        ),
        (
            "pages/o.org",
            "* TODO\r\n* other\r\n",
            &[0],
            scheduled,
            "* TODO\r\nSCHEDULED: <2026-11-12 Thu>\r\n* other\r\n",
            &["TODO"],
            &["TODO\nSCHEDULED: <2026-11-12 Thu>"],
        ),
        (
            "pages/m.md",
            "- TODO\r\n  id:: x\r\n- other\r\n",
            &[0],
            fold,
            "- TODO\r\n  id:: x\r\n  collapsed:: true\r\n- other\r\n",
            &["TODO\nid:: x"],
            &["TODO\nid:: x\ncollapsed:: true"],
        ),
    ]);
}

/// R1b: a blank line between the title and the rows, or after them, is not
/// body text.
#[test]
fn r1b_blank_lines_beside_the_rows_keep_the_task() {
    let _guard = crate::integration_lock();
    run_witnesses(&[
        (
            "pages/m.md",
            "- TODO\n\n  id:: x\n- other\n",
            &[0],
            fold,
            "- TODO\n\n  id:: x\n  collapsed:: true\n- other\n",
            &["TODO\n\nid:: x"],
            &["TODO\n\nid:: x\ncollapsed:: true"],
        ),
        (
            "pages/o.org",
            "* TODO\n:PROPERTIES:\n:id: x\n:END:\n\n\n* other\n",
            &[0],
            fold,
            "* TODO\n:PROPERTIES:\n:id: x\n:collapsed: true\n:END:\n\n\n* other\n",
            &["TODO\n:PROPERTIES:\n:id: x\n:END:\n\n"],
            &["TODO\n:PROPERTIES:\n:id: x\n:collapsed: true\n:END:\n\n"],
        ),
        (
            "pages/o.org",
            "* TODO\r\n:PROPERTIES:\r\n:id: x\r\n:END:\r\n\r\n* other\r\n",
            &[0],
            fold,
            "* TODO\r\n:PROPERTIES:\r\n:id: x\r\n:collapsed: true\r\n:END:\r\n\r\n* other\r\n",
            &["TODO\n:PROPERTIES:\n:id: x\n:END:\n"],
            &["TODO\n:PROPERTIES:\n:id: x\n:collapsed: true\n:END:\n"],
        ),
    ]);
}

/// R2: removing the last row leaves the title with only blank lines after it,
/// which is still the task.
#[test]
fn r2_removing_the_last_row_before_a_blank_tail_keeps_the_task() {
    let _guard = crate::integration_lock();
    run_witnesses(&[
        (
            "pages/m.md",
            "- TODO\n\n  id:: x\n- other\n",
            &[0],
            || id(None),
            "- TODO\n\n- other\n",
            &["TODO\n\nid:: x"],
            &["TODO\n"],
        ),
        (
            "pages/o.org",
            "* TODO\n:PROPERTIES:\n:collapsed: true\n:END:\n\n* other\n",
            &[0],
            unfold,
            "* TODO\n\n* other\n",
            &["TODO\n:PROPERTIES:\n:collapsed: true\n:END:\n"],
            &["TODO\n"],
        ),
        (
            "pages/o.org",
            "* TODO\r\n:PROPERTIES:\r\n:collapsed: true\r\n:END:\r\n\r\n* other\r\n",
            &[0],
            unfold,
            "* TODO\r\n\r\n* other\r\n",
            &["TODO\n:PROPERTIES:\n:collapsed: true\n:END:\n"],
            &["TODO\n"],
        ),
    ]);
}

/// R5: the block boundary skips leading blank lines (`*\nTODO` is titled
/// `TODO`), so rows go after that title, not after the first physical line.
#[test]
fn r5_rows_go_after_a_title_that_follows_leading_blank_lines() {
    let _guard = crate::integration_lock();
    run_witnesses(&[
        (
            "pages/o.org",
            "*\nTODO\n* other\n",
            &[0],
            || id(Some("x")),
            "*\nTODO\n:PROPERTIES:\n:id: x\n:END:\n* other\n",
            &["\nTODO"],
            &["\nTODO\n:PROPERTIES:\n:id: x\n:END:"],
        ),
        (
            "pages/o.org",
            "*\nTODO\n* other\n",
            &[0],
            scheduled,
            "*\nTODO\nSCHEDULED: <2026-11-12 Thu>\n* other\n",
            &["\nTODO"],
            &["\nTODO\nSCHEDULED: <2026-11-12 Thu>"],
        ),
        (
            "pages/o.org",
            "*\r\nTODO\r\n* other\r\n",
            &[0],
            || id(Some("x")),
            "*\r\nTODO\r\n:PROPERTIES:\r\n:id: x\r\n:END:\r\n* other\r\n",
            &["\nTODO"],
            &["\nTODO\n:PROPERTIES:\n:id: x\n:END:"],
        ),
        (
            "pages/m.md",
            "- \n  TODO\n- other\n",
            &[0],
            scheduled,
            "-\n  TODO\n  SCHEDULED: <2026-11-12 Thu>\n- other\n",
            &["\nTODO"],
            &["\nTODO\nSCHEDULED: <2026-11-12 Thu>"],
        ),
        (
            "pages/m.md",
            "- \n  TODO\n- other\n",
            &[0],
            owner,
            "-\n  TODO\n  owner:: me\n- other\n",
            &["\nTODO"],
            &["\nTODO\nowner:: me"],
        ),
    ]);
}

/// R6: an empty Org headline whose first row is the id drawer. The parser
/// reads an empty title and the drawer as the block's own; rows join that
/// drawer and the id survives every edit.
#[test]
fn r6_an_empty_headline_keeps_its_id_drawer_through_a_fold_and_a_schedule() {
    let _guard = crate::integration_lock();
    let id_of = |graph: &Graph| -> Option<String> {
        let store = graph.open();
        let read = store.page(&PageId::from(graph.path)).expect("opens");
        let raw = &read.doc.blocks[0].raw;
        tine_outline::block_regions::parse(raw, graph.path.ends_with(".org"))
            .id
            .map(|p| p.value)
    };
    for (source, request, after) in [
        (
            "*\n:PROPERTIES:\n:id: x\n:END:\n* other\n",
            fold as fn() -> Edit,
            "*\n:PROPERTIES:\n:id: x\n:collapsed: true\n:END:\n* other\n",
        ),
        (
            "*\r\n:PROPERTIES:\r\n:id: x\r\n:END:\r\n* other\r\n",
            fold,
            "*\r\n:PROPERTIES:\r\n:id: x\r\n:collapsed: true\r\n:END:\r\n* other\r\n",
        ),
        (
            "*\n:PROPERTIES:\n:id: x\n:END:\n* other\n",
            owner,
            "*\n:PROPERTIES:\n:id: x\n:owner: me\n:END:\n* other\n",
        ),
    ] {
        let graph = Graph::new("pages/o.org", source);
        assert_eq!(
            id_of(&graph).as_deref(),
            Some("x"),
            "opens with its id: {source:?}"
        );
        assert_eq!(graph.apply(&[0], request()), after, "bytes: {source:?}");
        assert_eq!(
            id_of(&graph).as_deref(),
            Some("x"),
            "keeps its id: {after:?}"
        );
        assert!(tasks(&graph.open()).is_empty());
    }
    // A schedule goes after the (empty) title, never inside the drawer.
    let graph = Graph::new("pages/o.org", "*\n:PROPERTIES:\n:id: x\n:END:\n* other\n");
    let after = graph.apply(&[0], scheduled());
    assert_eq!(after.matches(":PROPERTIES:").count(), 1, "{after:?}");
    assert!(
        after.find("SCHEDULED").unwrap() < after.find(":PROPERTIES:").unwrap(),
        "{after:?}"
    );
    assert_eq!(id_of(&graph).as_deref(), Some("x"), "{after:?}");
}

// R8 (review of c68ad5e4f): a title's trailing blanks and line terminator
// belong to the headline, so a row added after it never splits the title line
// and the task survives: Org, Markdown, a Markdown heading task, a trailing
// space or tab, LF and CRLF.
#[test]
fn r8_org_bare_task_with_a_trailing_space_keeps_its_marker_through_a_schedule() {
    let _guard = crate::integration_lock();
    run_witnesses(&[(
        "pages/o.org",
        "* TODO \nbody\n",
        &[0],
        scheduled,
        "* TODO \nSCHEDULED: <2026-11-12 Thu>\nbody\n",
        &["TODO \nbody"],
        &["TODO \nSCHEDULED: <2026-11-12 Thu>\nbody"],
    )]);
}

#[test]
fn r8_org_bare_task_with_a_trailing_tab_keeps_its_marker_through_a_schedule() {
    let _guard = crate::integration_lock();
    run_witnesses(&[(
        "pages/o.org",
        "* TODO \t\nbody\n",
        &[0],
        scheduled,
        "* TODO \t\nSCHEDULED: <2026-11-12 Thu>\nbody\n",
        &["TODO \t\nbody"],
        &["TODO \t\nSCHEDULED: <2026-11-12 Thu>\nbody"],
    )]);
}

#[test]
fn r8_org_crlf_bare_task_with_a_trailing_space_keeps_its_marker_through_an_id() {
    let _guard = crate::integration_lock();
    run_witnesses(&[(
        "pages/o.org",
        "* TODO \r\nbody\r\n",
        &[0],
        || id(Some("x")),
        "* TODO \r\n:PROPERTIES:\r\n:id: x\r\n:END:\r\nbody\r\n",
        &["TODO \nbody"],
        &["TODO \n:PROPERTIES:\n:id: x\n:END:\nbody"],
    )]);
}

#[test]
fn r8_markdown_bare_task_with_a_trailing_space_keeps_its_marker_through_a_schedule() {
    let _guard = crate::integration_lock();
    run_witnesses(&[(
        "pages/m.md",
        "- TODO \n  body\n",
        &[0],
        scheduled,
        "- TODO \n  SCHEDULED: <2026-11-12 Thu>\n  body\n",
        &["TODO \nbody"],
        &["TODO \nSCHEDULED: <2026-11-12 Thu>\nbody"],
    )]);
}

#[test]
fn r8_markdown_crlf_bare_task_with_a_trailing_tab_keeps_its_marker_through_a_schedule() {
    let _guard = crate::integration_lock();
    run_witnesses(&[(
        "pages/m.md",
        "- TODO \t\r\n  body\r\n",
        &[0],
        scheduled,
        "- TODO \t\r\n  SCHEDULED: <2026-11-12 Thu>\r\n  body\r\n",
        &["TODO \t\nbody"],
        &["TODO \t\nSCHEDULED: <2026-11-12 Thu>\nbody"],
    )]);
}

#[test]
fn r8_markdown_bare_heading_task_with_a_trailing_space_keeps_its_marker_through_a_schedule() {
    let _guard = crate::integration_lock();
    run_witnesses(&[(
        "pages/m.md",
        "- ## TODO \n  body\n",
        &[0],
        scheduled,
        "- ## TODO \n  SCHEDULED: <2026-11-12 Thu>\n  body\n",
        &["## TODO \nbody"],
        &["## TODO \nSCHEDULED: <2026-11-12 Thu>\nbody"],
    )]);
}

/// R10: a Markdown whitespace-only continuation of two or more spaces parses
/// as a hard break once another row follows; it is a blank beside the rows,
/// so the bare task stays a task (an id added, a page that already has one).
#[test]
fn r10_markdown_hard_break_blank_beside_the_rows_keeps_the_task() {
    let _guard = crate::integration_lock();
    run_witnesses(&[
        (
            "pages/m.md",
            "- TODO\n    \n- other\n",
            &[0],
            || id(Some("x")),
            "- TODO\n    \n  id:: x\n- other\n",
            &["TODO\n  "],
            &["TODO\n  \nid:: x"],
        ),
        (
            "pages/m.md",
            "- TODO\n    \n  id:: x\n- other\n",
            &[0],
            fold,
            "- TODO\n    \n  id:: x\n  collapsed:: true\n- other\n",
            &["TODO\n  \nid:: x"],
            &["TODO\n  \nid:: x\ncollapsed:: true"],
        ),
        (
            "pages/m.md",
            "- TODO\n  SCHEDULED: <2026-11-12 Thu>  \n- other\n",
            &[0],
            || id(Some("x")),
            "- TODO\n  SCHEDULED: <2026-11-12 Thu>  \n  id:: x\n- other\n",
            &["TODO\nSCHEDULED: <2026-11-12 Thu>  "],
            &["TODO\nSCHEDULED: <2026-11-12 Thu>  \nid:: x"],
        ),
    ]);
}

/// R11: an Org directive beside the title is a row, as `block_regions` reads
/// it and as the drawer that folds it in once an id is added, so the task
/// reading does not flip on that edit (I-4). In Markdown a `#+` line is body
/// text before and after, as `block_regions` reads it there.
#[test]
fn r11_an_org_directive_beside_a_bare_task_is_a_row_through_id_edits() {
    let _guard = crate::integration_lock();
    run_witnesses(&[
        (
            "pages/o.org",
            "* TODO\n#+comment: x\n* other\n",
            &[0],
            || id(Some("x")),
            "* TODO\n:PROPERTIES:\n:id: x\n:END:\n#+comment: x\n* other\n",
            &["TODO\n#+comment: x"],
            &["TODO\n:PROPERTIES:\n:id: x\n:END:\n#+comment: x"],
        ),
        (
            "pages/o.org",
            "* TODO\r\n#+comment: x\r\n* other\r\n",
            &[0],
            || id(Some("x")),
            "* TODO\r\n:PROPERTIES:\r\n:id: x\r\n:END:\r\n#+comment: x\r\n* other\r\n",
            &["TODO\n#+comment: x"],
            &["TODO\n:PROPERTIES:\n:id: x\n:END:\n#+comment: x"],
        ),
        (
            "pages/o.org",
            "* TODO\n:PROPERTIES:\n:id: x\n:END:\n#+comment: x\n* other\n",
            &[0],
            || id(None),
            // Removing the last entry removes its drawer, even when the parser
            // folds the following directive into the same property node.
            "* TODO\n#+comment: x\n* other\n",
            &["TODO\n:PROPERTIES:\n:id: x\n:END:\n#+comment: x"],
            &["TODO\n#+comment: x"],
        ),
        (
            "pages/o.org",
            "* TODO\r\n:PROPERTIES:\r\n:id: x\r\n:END:\r\n#+comment: x\r\n* other\r\n",
            &[0],
            || id(None),
            "* TODO\r\n#+comment: x\r\n* other\r\n",
            &["TODO\n:PROPERTIES:\n:id: x\n:END:\n#+comment: x"],
            &["TODO\n#+comment: x"],
        ),
        (
            "pages/m.md",
            "- TODO\n  #+comment: x\n- other\n",
            &[0],
            || id(Some("x")),
            "- TODO\n  #+comment: x\n  id:: x\n- other\n",
            &[],
            &[],
        ),
    ]);
}
