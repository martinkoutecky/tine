//! A page save exchanges its temp with the page and keeps what it displaced
//! (Linux, Android, macOS, iOS). A process abort between the temp's move to
//! its displaced name and the exchange, or between the exchange and the
//! displaced file's comparison, leaves that file; the next launch makes it a
//! conflict copy beside the page.
#![cfg(unix)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use crate::test_host_writer::HostWriter;
use tine_store::{EditKind, OpenOptions, PageId, Store};

const PAGE: &str = "pages/sub/Foo.md";
const BASE: &[u8] = b"- base\n";
const MINE: &[u8] = b"- typed in Tine\n";
const WORKER: &str = "pagehost_swap::swap_crash_worker";

fn graph(label: &str) -> PathBuf {
    let root = crate::test_support::fresh_dir(&format!("tine-swap-{label}-"));
    for dir in ["pages/sub", "journals", "logseq"] {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
    fs::write(root.join(PAGE), BASE).unwrap();
    // The step hooks match the exact path the write uses, which is the
    // store's canonical root (`/private/var/...` on macOS for `/var/...`).
    fs::canonicalize(root).unwrap()
}

fn open(root: &Path) -> Arc<Store> {
    let store = Arc::new(Store::open(root, OpenOptions::default()).unwrap().0);
    store.whole_graph().unwrap();
    store
}

/// The page's save of `MINE` over its bytes on disk, through the host.
fn save(store: &Store, host: &HostWriter) {
    let id = PageId::from(PAGE);
    let rev = store.read(&id.file(), None).unwrap().1;
    let mut plan = store.page_plan(Some(EditKind::ReplacePage));
    plan.replace_page_bytes(&id, rev, MINE.to_vec());
    host.apply(plan.plan().unwrap()).unwrap();
}

/// The names in the page's folder, sorted.
fn folder(root: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(root.join("pages/sub"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn is_copy(name: &str) -> bool {
    name.starts_with("Foo (Tine conflicted copy ") && name.ends_with(").md")
}

#[test]
fn swap_crash_worker() {
    let _integration_guard = crate::integration_lock();
    let Ok(step) = std::env::var("TINE_SWAP_CRASH") else {
        return;
    };
    let root = PathBuf::from(std::env::var("TINE_SWAP_ROOT").unwrap());
    let store = open(&root);
    let host = HostWriter::start(&store);
    let step: &'static str = if step == "exchange" {
        "exchange"
    } else {
        "inspect"
    };
    tine_files::atomic_file::on_step(&root.join(PAGE), step, || std::process::abort());
    save(&store, &host);
    panic!("the save did not reach its {step} step");
}

/// The crash pair: after the abort the displaced-named file holds `MINE`
/// (before the exchange) or `BASE` (after it); the relaunch makes it a
/// conflict copy beside the page, removes nothing and leaves no hidden name.
#[test]
fn a_crash_inside_the_exchange_leaves_a_conflict_copy_after_relaunch() {
    let _integration_guard = crate::integration_lock();
    for (step, page_after, copy_holds) in [("exchange", BASE, MINE), ("inspect", MINE, BASE)] {
        let root = graph(step);
        let output = Command::new(tine_store::test_binary::own_test_binary())
            .args(["--exact", WORKER, "--nocapture"])
            .env("TINE_SWAP_CRASH", step)
            .env("TINE_SWAP_ROOT", &root)
            .output()
            .unwrap();
        // A panic exits 101, so it cannot impersonate the abort.
        assert!(
            !output.status.success() && output.status.code() != Some(101),
            "{step}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let left = folder(&root);
        assert_eq!(left.len(), 2, "{step}: {left:?}");
        assert!(left[0].starts_with(".Foo.md.") && left[0].ends_with(".displaced.tmp"));
        assert_eq!(fs::read(root.join(PAGE)).unwrap(), page_after);

        let store = open(&root);
        let host = HostWriter::start(&store);
        let left = folder(&root);
        assert_eq!(left.len(), 2, "{step}: {left:?}");
        assert!(is_copy(&left[0]), "{step}: {left:?}");
        assert_eq!(left[1], "Foo.md");
        let copy = root.join("pages/sub").join(&left[0]);
        assert_eq!(fs::read(copy).unwrap(), copy_holds, "{step}");
        assert_eq!(fs::read(root.join(PAGE)).unwrap(), page_after, "{step}");
        drop(host);
        store.close();
        fs::remove_dir_all(root).unwrap();
    }
}
