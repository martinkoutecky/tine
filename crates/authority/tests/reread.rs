//! Only public calls over the real drive. Change an unwatched name of the same file.
#![allow(clippy::disallowed_methods, clippy::disallowed_types)] // the test plays the other program
use authority::{Closed, News, Running, Told, Touched};
use conformance::system::{set_modified, symlink};
use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime};

const WAIT: Duration = Duration::from_secs(10);

/// Its own for each test, also if two begin in the same moment.
fn folder() -> PathBuf {
    static EVER: AtomicUsize = AtomicUsize::new(0);
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos();
    let name = format!("again-{now}-{}", EVER.fetch_add(1, Ordering::Relaxed));
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::create_dir_all(root.join("graph/pages")).unwrap();
    root
}

#[test]
fn unchanged_old_stamp_on_a_page_not_on_screen() {
    let root = folder();
    let alias = root.join("alias");
    let path = root.join("graph/pages/a.md");
    fs::write(&path, "- before\n").unwrap();
    fs::hard_link(&path, &alias).unwrap();
    let old = SystemTime::now() - Duration::from_secs(3600);
    set_modified(&alias, old).unwrap();
    let graph = Running::open(&root.join("graph"), &root.join("own"), false).unwrap();
    let changes = graph.changes();
    while graph.snapshot().reading {
        changes.recv_timeout(WAIT).unwrap();
    }
    let id = graph.snapshot().pages.iter().find(|p| p.name == "a").unwrap().id;
    assert_eq!(graph.text_of(id).as_deref(), Some("- before\n"));
    fs::write(&alias, "- beyond\n").unwrap();
    set_modified(&alias, old).unwrap();
    let window = graph.connect();
    graph.reread(window.hello.sender);
    let is_told = |news: News| matches!(news, News::Accepted(a) if a.told == [Told::ReadAgain { unread: vec![] }]);
    while !is_told(window.news.recv_timeout(WAIT).unwrap()) {}
    assert_eq!(graph.text_of(id).as_deref(), Some("- beyond\n"));
    // one that has become shorter may be half written, so the store waits a while before it believes it
    fs::write(&path, "- b\n").unwrap();
    fs::create_dir_all(root.join("graph/logseq")).unwrap();
    fs::write(root.join("graph/logseq/config.edn"), "{:hidden [").unwrap();
    graph.reread(window.hello.sender);
    while !is_told(window.news.recv_timeout(WAIT).unwrap()) {}
    assert_eq!(graph.text_of(id).as_deref(), Some("- b\n"));
    assert!(graph.snapshot().settings_broken);
    assert_eq!(graph.close(WAIT), Closed::Saved);
}

/// Nobody knows what the pages in it say. What lies beside the notes is no page.
#[test]
#[cfg_attr(windows, ignore = "no folder can be closed there by a mode")]
fn a_closed_folder_is_told_when_all_is_read_again() {
    use conformance::system::set_mode;
    let root = folder();
    let may = |folder: &str, mode| set_mode(root.join(folder), mode).unwrap();
    for folder in ["graph/pages/locked", "graph/assets/locked"] {
        fs::create_dir_all(root.join(folder)).unwrap();
        may(folder, 0);
    }
    let graph = Running::open(&root.join("graph"), &root.join("own"), false).unwrap();
    let window = graph.connect();
    graph.reread(window.hello.sender);
    let unread = loop {
        if let News::Accepted(a) = window.news.recv_timeout(WAIT).unwrap()
            && let Some(Told::ReadAgain { unread }) = a.told.into_iter().next()
        {
            break unread;
        }
    };
    assert_eq!(graph.close(WAIT), Closed::Saved);
    for folder in ["graph/pages/locked", "graph/assets/locked"] {
        may(folder, 0o755);
    }
    assert_eq!(unread, ["pages/locked"]);
}

#[test]
fn inventory_observes_changes_even_when_reversed_and_checks_the_held_folder() {
    let root = folder();
    let dir = root.join("graph");
    let path = dir.join("movie");
    fs::write(&path, vec![0x80; 4 << 20]).unwrap();
    fs::write(dir.join("before"), "read first, so that the change below falls between the two").unwrap();
    let graph = Running::open(&dir, &root.join("own"), false).unwrap();
    let scan = || graph.inventory(&|| false).unwrap();
    // what was done before may be told by the system only while it reads; then it rightly says that it can't know
    let calm = || {
        let begun = Instant::now();
        let mut scans = std::iter::repeat_with(scan).take_while(|_| begun.elapsed() < WAIT);
        scans.find(|found| found.stable).expect("nobody writes, so some time it is sure")
    };
    let first = calm();
    let touches = graph.touched();
    let reversed = Cell::new(false);
    let during = graph
        .inventory(&|| {
            if !reversed.replace(true) {
                let transient = dir.join("temporary");
                fs::write(&transient, "test").unwrap();
                fs::rename(&transient, root.join("outside")).unwrap();
                set_modified(&path, SystemTime::now()).unwrap();
                while !matches!(touches.recv_timeout(WAIT).unwrap(), Touched::File(name) if name == "movie") {}
            }
            false
        })
        .unwrap();
    assert_eq!(first.files, during.files);
    assert!(!during.stable);
    let calls = Cell::new(0);
    assert!(
        graph
            .inventory(&|| {
                calls.set(calls.get() + 1);
                calls.get() >= 3
            })
            .is_none()
    );
    calm();
    // what a sync service or Git writes beside the notes is no change of them
    let beside = graph
        .inventory(&|| {
            fs::write(dir.join(".syncthing.a.md.tmp"), "half").unwrap();
            fs::write(dir.join("pages/.syncthing.a.md.tmp"), "half").unwrap();
            std::thread::sleep(Duration::from_millis(50)); // until the system has told
            false
        })
        .unwrap();
    assert!(beside.stable);
    symlink(root.join("outside"), dir.join("link")).unwrap();
    let linked = scan();
    assert!(!linked.stable);
    assert_eq!(first.files, linked.files);
    fs::rename(dir.join("link"), root.join("moved-link")).unwrap();
    let no_text = dir.join(conformance::system::no_text());
    // macOS itself refuses such a name
    if cfg!(not(target_vendor = "apple")) {
        fs::write(&no_text, "x").unwrap();
        assert!(!scan().stable, "a name that is no text can't stand in it");
        fs::rename(no_text, root.join("moved-name")).unwrap();
    }
    assert_eq!(first.files, calm().files);
    if cfg!(windows) {
        return; // it moves no folder that is open
    }
    fs::rename(&dir, root.join("old")).unwrap();
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("replacement"), "never").unwrap();
    let moved = scan();
    assert!(!moved.stable);
    assert_eq!(first.files, moved.files);
    assert_eq!(graph.close(WAIT), Closed::Saved);
}
