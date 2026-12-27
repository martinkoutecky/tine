//! I-25 unit cost of an ordinary edit on the page host (STEP3 §3, step 3b
//! P2b): bytes, files and syncs per `page_submit` on 1- and 60-block pages,
//! counted at the host's `HostIo` seam (`cost_counters`, Q-P2b-2), and its
//! independence of unrelated graph size (REVIEW-3b-P2b R4(a)). Its own test
//! binary: the counters are process-global.
use std::fs;
use std::sync::Arc;
use std::sync::{mpsc, Mutex};
use std::time::{Duration, SystemTime};

use tine_base::cost_counters::{self, Counts};
use tine_names::PageId;
use tine_pagehost::PageHost;
use tine_store::{EditKind, Store};

/// The counters are process-global: one case at a time.
static CASE_LOCK: Mutex<()> = Mutex::new(());

/// Mail as the window receives it (its JSON wire shape).
type Mail = mpsc::Receiver<serde_json::Value>;

fn answer_version(mail: &Mail, id: u64) -> u64 {
    loop {
        let value = mail
            .recv_timeout(Duration::from_secs(10))
            .expect("the host answers every admitted request");
        if value["answer"]["id"] == id {
            assert_eq!(value["answer"]["outcome"]["kind"], "applied", "{value}");
            return value["answer"]["version"].as_u64().unwrap();
        }
    }
}

/// The graph beside the edited page: `unrelated` other pages, and whether
/// every file is aged past the watcher's 2 s racy window (§5.4) or fresh,
/// as just delivered by a sync tool.
#[derive(Clone, Copy)]
struct Graph {
    unrelated: usize,
    aged: bool,
    /// How many of the unrelated pages the window holds open beside it.
    held: usize,
    /// Whether the store's background watcher is stopped for the measurement.
    /// Its echo of the save reaches the host as one more observation round
    /// (reconcile and worker-key visits) when its cycle falls between the
    /// save's rename and its publication, which the machine's load decides;
    /// a count of visits that must be exact cannot include it.
    no_watcher: bool,
}

const ALONE: Graph = Graph {
    unrelated: 0,
    aged: true,
    held: 0,
    no_watcher: false,
};

#[test]
fn authored_id_spellings_survive_guarded_saves_byte_exactly() {
    let _guard = crate::integration_lock();
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("pages")).unwrap();
    let mut fixtures = Vec::new();
    for (n, id) in [
        "aaaaaaaa-0000-4000-8000-000000000001",
        "AAAAAAAA-0000-4000-8000-000000000001",
        "aaaaaaaa000040008000000000000001",
        "urn:uuid:aaaaaaaa-0000-4000-8000-000000000001",
        "authored-key-é",
    ]
    .into_iter()
    .enumerate()
    {
        for org in [false, true] {
            for crlf in [false, true] {
                let format = if org { "org" } else { "md" };
                let path = format!("pages/Id{n}-{org}-{crlf}.{format}");
                let source = if org {
                    format!("* body\n:PROPERTIES:\n:ID: {id}\n:END:\n")
                } else {
                    format!("- body\n  id:: {id}\n")
                };
                let source = if crlf {
                    source.replace('\n', "\r\n")
                } else {
                    source
                };
                fs::write(dir.path().join(&path), &source).unwrap();
                fixtures.push((path, source));
            }
        }
    }
    let store = Arc::new(Store::open(dir.path(), Default::default()).unwrap().0);
    store.view(tine_store::Purpose::Lookup).unwrap();
    let host = crate::test_host_writer::HostWriter::start(&store);
    for (path, source) in fixtures {
        let page = PageId::from(path.as_str());
        let mut read = store.page(&page).unwrap();
        read.doc.blocks[0].raw = read.doc.blocks[0].raw.replacen("body", "edited", 1);
        host.save(
            EditKind::SaveBlock,
            &page,
            tine_store::SaveBase::Existing(read.rev),
            &read.doc,
        )
        .unwrap();
        assert_eq!(
            fs::read(dir.path().join(&path)).unwrap(),
            source.replacen("body", "edited", 1).as_bytes(),
            "{path}"
        );
    }
    drop(host);
    store.close();
}

/// `edits` submits of the page's first block, each answered before the next,
/// then publication of the last. Returns the counts from the first submit to
/// publication, and the page file's final length.
fn edit(blocks: usize, edits: usize, graph: Graph) -> (Counts, u64, u64) {
    let dir = tempfile::Builder::new()
        .prefix("host-edit-cost-")
        .tempdir()
        .unwrap();
    let root = dir.path().join("graph");
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::write(root.join("pages/Page.md"), "- before\n".repeat(blocks)).unwrap();
    for index in 0..graph.unrelated {
        let rel = format!("pages/Other{index:04}.md");
        fs::write(root.join(&rel), format!("- unrelated [[Other{index}]]\n")).unwrap();
    }
    if graph.aged {
        let old = SystemTime::now() - Duration::from_secs(3600);
        for entry in fs::read_dir(root.join("pages")).unwrap() {
            let file = fs::File::options().write(true).open(entry.unwrap().path());
            file.unwrap().set_modified(old).unwrap();
        }
    }
    let store = Arc::new(Store::open(&root, Default::default()).unwrap().0);
    store.whole_graph().unwrap();
    if graph.no_watcher {
        store.stop_watcher_for_tests();
    }
    let (sink, mail) = mpsc::channel();
    let host = PageHost::start(
        &store,
        &dir.path().join("app"),
        "cost",
        tine_pagehost::DraftOwnership::Owned,
        |_, _| {},
        move |m| {
            let _ = sink.send(serde_json::to_value(m).unwrap());
        },
    )
    .unwrap();
    let reloaded = serde_json::to_value(host.window_reloaded()).unwrap();
    let session = reloaded["session"].as_u64().unwrap();
    let mut id = reloaded["nextId"].as_u64().unwrap();
    let page = PageId::from("pages/Page.md");
    let key = host.open(session, id, &page).unwrap();
    let key = serde_json::to_value(key).unwrap()["key"]
        .as_str()
        .unwrap()
        .to_string();
    let mut version = answer_version(&mail, id);
    for index in 0..graph.held {
        id += 1;
        let other = PageId::from(format!("pages/Other{index:04}.md").as_str());
        host.open(session, id, &other).unwrap();
        answer_version(&mail, id);
    }
    let mut doc = store.page(&page).unwrap().doc;
    cost_counters::reset();
    cost_counters::take_byte_hashes();
    for n in 0..edits {
        id += 1;
        doc.blocks[0].raw = format!("after {n}");
        host.submit(
            session,
            id,
            &key,
            &doc,
            version,
            None,
            &[EditKind::SaveBlock],
        )
        .unwrap();
        version = answer_version(&mail, id);
    }
    let published = host
        .wait_published(
            session,
            &[(key.clone(), version, None)],
            Duration::from_secs(10),
        )
        .0;
    let counts = cost_counters::snapshot();
    let hashes = cost_counters::take_byte_hashes();
    assert_eq!(
        format!("{published:?}"),
        "Applied",
        "the edit publishes on the host"
    );
    let len = fs::metadata(root.join("pages/Page.md")).unwrap().len();
    assert!(fs::read_to_string(root.join("pages/Page.md"))
        .unwrap()
        .starts_with(&format!("- after {}\n", edits - 1)));
    drop(host);
    store.close();
    (counts, len, hashes)
}

#[test]
fn an_ordinary_edit_is_one_guarded_save_with_no_draft() {
    let _integration_guard = crate::exclusive_integration_lock();
    let _case = CASE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    for blocks in [1, 60] {
        let (one, len, _) = edit(blocks, 1, ALONE);
        eprintln!("I-25 host edit unit cost: blocks={blocks} page bytes={len} one edit={one:?}");
        // One guarded save: the page's temporary file, renamed over the page,
        // then the temp file's and the directory's syncs. No draft record: an
        // ordinary submit is not at risk (STEP3 §3), so no app-data write.
        assert_eq!(
            one.files_written, 1,
            "I-25: an ordinary edit writes one file, the page's temp (no draft); exemplar page_host/save.rs SavePhase::Temp"
        );
        assert_eq!(
            one.bytes_written, len,
            "I-25: an ordinary edit writes exactly the page's bytes; exemplar page_host/save.rs SavePhase::Temp"
        );
        assert!(
            one.fsyncs <= 2,
            "I-25: an ordinary edit syncs the temp file and the directory only: {one:?}"
        );
        assert_eq!(one.readdir, 0, "I-13: a host save walks no directory");
    }
}

#[test]
fn a_burst_of_submits_is_bounded_by_its_submits() {
    let _integration_guard = crate::exclusive_integration_lock();
    let _case = CASE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // Five submits answered back to back (the window sends at most one per
    // debounce, 400 ms with a 1 s max wait): the host saves at most once per
    // submit and writes no draft.
    let (burst, len, _) = edit(60, 5, ALONE);
    eprintln!("I-25 host edit unit cost: 60 blocks, 5 submits={burst:?}");
    assert!(
        burst.files_written <= 5,
        "I-25: at most one save per submit: {burst:?}"
    );
    assert!(
        burst.bytes_written <= 5 * len,
        "I-25: page bytes per save only: {burst:?}"
    );
    assert!(
        burst.fsyncs <= 2 * burst.files_written,
        "I-25: two syncs per save: {burst:?}"
    );
}

#[test]
fn an_edits_publication_does_not_scale_with_the_unrelated_graph() {
    let _integration_guard = crate::exclusive_integration_lock();
    let _case = CASE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // REVIEW-3b-P2b R4(a): the path from submit to publication (save, index
    // publication, the waiter) reads and stamps the edited page only, on an
    // aged graph and on one a sync tool just delivered. Stop the watcher:
    // these exact process-global counts must exclude its racy rehashes and
    // forwarded save echoes, whichever cycle host load puts them in (§5.4).
    // racy_delivery_cost measures the live watcher's work separately.
    for aged in [true, false] {
        let [small, large] = [60, 600].map(|unrelated| {
            let graph = Graph {
                unrelated,
                aged,
                held: 0,
                no_watcher: true,
            };
            let (counts, _, hashes) = edit(1, 1, graph);
            eprintln!("R4(a) aged={aged} unrelated={unrelated}: {counts:?} byte hashes={hashes}");
            (counts, hashes)
        });
        let ((small, hashes), (large, _)) = (small, large);
        let path = |c: &Counts| {
            [
                ("full_reads", c.full_reads),
                ("preamble_reads", c.preamble_reads),
                ("hash_reads", c.hash_reads),
                ("stamps_by_path", c.stamps_by_path),
                ("readdir", c.readdir),
                ("parses", c.parses),
            ]
        };
        assert_eq!(
            path(&large),
            path(&small),
            "I-13/R4(a): an edit's publication must not read or stamp unrelated pages \
             (aged={aged}); exemplar page_host/binding_bridge.rs index()"
        );
        // A page another program wrote a moment ago waits until it is done; the
        // text is in a recovery record meanwhile, one file and its two syncs.
        let record = u64::from(!aged);
        assert_eq!(large.files_written, 1 + record, "the edit's one save");
        // PC-3 (s3b O6): the delivery's and dispatch's writer sections run
        // under `Writing::contain`, whose unwind containment adds no
        // read, write, stat, sync or parse. The exact path, from submit to
        // publication: the save compares its base inside the publication (a
        // read bounded by the base's length, not a full read) and reads the
        // published page (1 full read, 2 stamps), parses old and new text
        // plus the index's parse (3),
        // writes one temp file and syncs it and the directory (2).
        let io = |c: &Counts| {
            [
                ("full_reads", c.full_reads),
                ("preamble_reads", c.preamble_reads),
                ("hash_reads", c.hash_reads),
                ("stamps_by_path", c.stamps_by_path),
                ("readdir", c.readdir),
                ("parses", c.parses),
                ("store_reads", c.store_reads),
                ("watcher_reads", c.watcher_reads),
                ("observation_reads", c.observation_reads),
                ("fsyncs", c.fsyncs),
                ("files_written", c.files_written),
            ]
        };
        // The record goes after the save: its folder's sync is counted when it
        // ends before the save is heard of.
        let removed = small.fsyncs.saturating_sub(2 + 2 * record).min(record);
        let pinned = [
            ("full_reads", 1),
            ("preamble_reads", 0),
            ("hash_reads", 0),
            ("stamps_by_path", 2),
            ("readdir", 0),
            ("parses", 3),
            ("store_reads", 0),
            ("watcher_reads", 0),
            ("observation_reads", 0),
            ("fsyncs", 2 + 2 * record + removed),
            ("files_written", 1 + record),
        ];
        assert_eq!(
            io(&small),
            pinned,
            "PC-3: a save's delivery costs exactly this (aged={aged})"
        );
        // Every in-memory revision (`FileRev::from_bytes`, O(page bytes)) on
        // the same path. The publication's bookkeeping adds none: it keeps
        // the revision its indexing hashed (#964 review F1; was 11). The base
        // comparison inside the publication hashes nothing (was 10). The first
        // submit on an opened page hashes the text it was typed on, to know
        // that the index has the blocks of that text and not of a later one.
        assert_eq!(
            hashes, 10,
            "PC-4: a successful own publication hashes its bytes once, in indexing \
             (aged={aged}); exemplar page_host/binding_bridge.rs index()"
        );
    }
}

#[test]
fn an_edit_among_many_held_pages_visits_what_changed() {
    let _integration_guard = crate::exclusive_integration_lock();
    let _case = CASE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // M4 (REVIEW-progress-plan R5): one edit while the window holds many
    // other pages open. Reconcile, draft-index and worker-key work follows
    // what changed; the subscribed pages are walked only by the retirement
    // candidates and the quiet notices, once per poll and per collection.
    let measured = [20u64, 100, 400].map(|held| {
        let graph = Graph {
            unrelated: held as usize,
            aged: true,
            held: held as usize,
            no_watcher: true,
        };
        let (counts, ..) = edit(1, 1, graph);
        eprintln!("M4 held={held}: {counts:?}");
        (held, counts)
    });
    let changed = |c: &Counts| {
        [
            ("host_reconcile_visits", c.host_reconcile_visits),
            ("host_draft_record_visits", c.host_draft_record_visits),
            ("host_worker_key_visits", c.host_worker_key_visits),
        ]
    };
    let (_, fewest) = &measured[0];
    for (held, c) in &measured {
        assert!(
            c.host_reconcile_visits > 0,
            "reconcile is instrumented: {c:?}"
        );
        assert_eq!(
            changed(c),
            changed(fewest),
            "M4/I-14/D-10: an edit's reconcile, draft-index and worker work must not grow with \
             the {held} pages the window holds; a reconcile visits what changed (exemplar \
             page_host/progress.rs reconcile)"
        );
        // The named remaining dimension S (contract §9): per poll, the clean
        // subscribed pages as retirement candidates; per collection, the
        // subscribed pages' quiet notices. Fixed from the reviewed
        // measurement (6 and 19 per held page), about 2x headroom.
        for (name, count, per_held) in [
            ("host_candidate_visits", c.host_candidate_visits, 12),
            ("host_book_visits", c.host_book_visits, 40),
        ] {
            assert!(
                count <= per_held * held + 100,
                "M4: an edit's {name} is at most {per_held} per held page plus 100; got {count} \
                 with {held} held: {c:?}"
            );
        }
    }
}
