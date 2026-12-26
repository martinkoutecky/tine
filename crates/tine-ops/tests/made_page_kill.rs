//! A page Tine makes by itself, with the process killed at each write of the
//! operation and of the starts after it: the page is there in the end, and
//! nothing is asked about it.
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tine_pagehost::host_faults::{abort_before, Phase};
use tine_pagehost::PageHost;
use tine_store::Store;

const WORKER: &str = "made_page_kill::a_made_page_worker";
const MAKERS: [&str; 4] = ["page", "journal", "guide", "highlights"];
/// Every write of an operation that makes a page, of its save and of the
/// removal of its record, and the same of a start.
const CUTS: [(Phase, usize); 12] = [
    (Phase::DraftTemp, 0),
    (Phase::DraftRename, 0),
    (Phase::DraftSync, 0),
    (Phase::DraftSync, 1),
    (Phase::PageTemp, 0),
    (Phase::PageRename, 0),
    (Phase::PageSync, 0),
    (Phase::DraftUnlink, 0),
    (Phase::DraftSync, 2),
    (Phase::DraftUnlink, 1),
    (Phase::DraftSync, 3),
    (Phase::DraftSync, 4),
];

fn open(root: &Path, app: &Path) -> (Arc<Store>, PageHost) {
    let store = Arc::new(Store::open(root, Default::default()).unwrap().0);
    let host = PageHost::start_for_tests(&store, app).unwrap();
    (store, host)
}

fn settled(host: &PageHost) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !host.quiescent_for_tests() {
        assert!(Instant::now() < deadline, "host did not settle");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn make(maker: &str, store: &Store, host: &PageHost) {
    match maker {
        "start" => {}
        "page" => drop(tine_ops::pages::create_written(store, host, "Made").unwrap()),
        "journal" => drop(tine_ops::pages::create_written(store, host, "Dec 24th, 2026").unwrap()),
        "guide" => {
            tine_ops::guide::copy_guide_into_graph(store, host, "Tine Guide").unwrap();
        }
        "highlights" => {
            let highlight = serde_json::json!([{"id":"64b7f0c2-0000-4000-8000-000000000001",
                "page":1,"position":{"page":1,"rects":[],
                "bounding":{"top":0.0,"left":0.0,"width":1.0,"height":1.0}},"color":"yellow","text":"marked"}]);
            let next: Vec<_> = serde_json::from_value(highlight).unwrap();
            let done = tine_ops::pdf_graph::write_highlights(
                store,
                host,
                "paper.pdf",
                "Paper",
                &next,
                &[],
            );
            done.unwrap();
        }
        _ => unreachable!("{maker}"),
    }
}

/// The child: one host on this graph, killed before one of its writes.
#[test]
fn a_made_page_worker() {
    let _guard = crate::integration_lock();
    let Some(root) = std::env::var_os("TINE_MADE_ROOT") else {
        return;
    };
    let root = Path::new(&root);
    let cut: usize = std::env::var("TINE_MADE_CUT").unwrap().parse().unwrap();
    if let Some(&(phase, n)) = CUTS.get(cut) {
        abort_before(phase, n);
    }
    let (store, host) = open(&root.join("graph"), &root.join("app"));
    make(&std::env::var("TINE_MADE_BY").unwrap(), &store, &host);
    settled(&host);
    drop(host);
}

/// Whether the child was killed at its cut.
fn killed(root: &Path, maker: &str, cut: usize) -> bool {
    let output = Command::new(crate::test_binary::own_test_binary())
        .args(["--exact", WORKER, "--nocapture"])
        .env("TINE_MADE_ROOT", root)
        .env("TINE_MADE_BY", maker)
        .env("TINE_MADE_CUT", cut.to_string())
        .output()
        .unwrap();
    // A panic exits with 101: it is no kill.
    let log = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.code() != Some(101),
        "{maker}, cut {cut}: {log}"
    );
    !output.status.success()
}

fn graph() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for at in ["graph/pages", "graph/journals", "graph/logseq", "app"] {
        fs::create_dir_all(dir.path().join(at)).unwrap();
    }
    dir
}

/// The graph's pages and journals.
fn pages(root: &Path) -> BTreeMap<String, String> {
    let mut pages = BTreeMap::new();
    for area in ["pages", "journals"] {
        for entry in fs::read_dir(root.join("graph").join(area)).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap().to_owned();
            if !name.ends_with(".tmp") {
                pages.insert(format!("{area}/{name}"), fs::read_to_string(&path).unwrap());
            }
        }
    }
    pages
}

fn records(root: &Path) -> usize {
    let mut found = 0;
    let mut dirs = vec![root.join("app/drafts-v2")];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir).into_iter().flatten() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                found += usize::from(path.extension().is_some_and(|ext| ext == "draft"));
            }
        }
    }
    found
}

/// The operation killed at `cut`, then a start killed at every cut in turn;
/// then one nobody kills. The pages it left.
fn after_kills(maker: &str, cut: usize) -> (bool, usize, BTreeMap<String, String>) {
    let dir = graph();
    let root = dir.path();
    let died = killed(root, maker, cut);
    let recorded = records(root) > 0;
    let mut deaths = 0;
    if recorded {
        deaths = (0..CUTS.len())
            .filter(|&n| killed(root, "start", n))
            .count();
    }
    let (store, host) = open(&root.join("graph"), &root.join("app"));
    settled(&host);
    let status = serde_json::to_value(host.draft_status()).unwrap();
    let unsaved = &status["unsaved"];
    assert_eq!(unsaved, &serde_json::json!([]), "{maker}, cut {cut}");
    drop(host);
    store.close();
    assert_eq!(records(root), 0, "{maker}, cut {cut}: something waits");
    (died && recorded, deaths, pages(root))
}

fn kills_of(maker: &str) {
    let done = graph();
    assert!(
        !killed(done.path(), maker, CUTS.len()),
        "{maker} on its own"
    );
    let whole = pages(done.path());
    assert!(!whole.is_empty(), "{maker} made a page");
    let (mut waiting, mut deaths) = (0, 0);
    for cut in 0..CUTS.len() {
        let (recorded, again, left) = after_kills(maker, cut);
        // The Guide is an operation for each page: those it had begun.
        for (page, text) in &left {
            assert_eq!(whole.get(page), Some(text), "{maker}, cut {cut}: {page}");
        }
        assert!(!recorded || !left.is_empty(), "{maker}, cut {cut}: no page");
        if recorded && maker != "guide" {
            assert_eq!(left, whole, "{maker}, cut {cut}");
        }
        waiting += usize::from(recorded);
        deaths += again;
    }
    eprintln!("{maker}: {waiting} kills left a record, {deaths} starts killed after them");
    assert!(waiting >= 5 && deaths >= 10, "{maker}: {waiting}, {deaths}");
}

#[test]
fn a_killed_page_is_there_after_the_start() {
    let _guard = crate::integration_lock();
    kills_of(MAKERS[0]);
}

#[test]
fn a_killed_journal_is_there_after_the_start() {
    let _guard = crate::integration_lock();
    kills_of(MAKERS[1]);
}

#[test]
fn a_killed_guide_page_is_there_after_the_start() {
    let _guard = crate::integration_lock();
    kills_of(MAKERS[2]);
}

#[test]
fn a_killed_highlights_page_is_there_after_the_start() {
    let _guard = crate::integration_lock();
    kills_of(MAKERS[3]);
}
