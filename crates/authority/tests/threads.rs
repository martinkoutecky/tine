//! What a graph has started ends with it. The only test here, so that no other's threads are counted.
#![cfg(target_os = "linux")]
#![allow(clippy::disallowed_methods)] // it looks at its own threads, from outside
#[allow(dead_code)] // it needs no window
mod whole;

use authority::Closed;
use std::time::{Duration, Instant};
use whole::Place;

const LONG: Duration = Duration::from_secs(10);

fn threads() -> usize {
    std::fs::read_dir("/proc/self/task").unwrap().count()
}

/// Who changes graphs for days, or works by the command line, has no more of them than at first.
#[test]
fn a_closed_graph_leaves_no_thread_behind() {
    let place = Place::new(&[("pages/a.md", "- one\n")]);
    let before = threads();
    for _ in 0..50 {
        assert_eq!(place.open().close(LONG), Closed::Saved);
    }
    let after = threads();
    let begun = Instant::now();
    while threads() > before && begun.elapsed() < LONG {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(threads(), before, "{after} right after the last was closed");
}
