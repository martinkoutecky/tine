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
use tine_engine::WriteEngine;

use crate::test_host_writer::HostWriter;
use tine_names::PageId;
use tine_store::{EditKind, OpenOptions, Store};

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

/// Launch takes every displaced-named file in each folder the store's graph
/// walk lists (the pages and journals trees, the top of `logseq/` and the
/// graph's other folders) and makes it a conflict copy beside the page its
/// name carries, and so is a page save's unpublished file (not a settings
/// file's, and no other kind of temp). A hidden folder and a symlinked folder
/// are not walked.
#[test]
fn launch_moves_only_displaced_names_in_the_folders_the_graph_walk_lists() {
    use tine_files::atomic_file::{temp_path, TempTag};
    let _integration_guard = crate::integration_lock();
    let root = graph("walk");
    let leftover = |folder: &str| {
        let folder = root.join(folder);
        fs::create_dir_all(&folder).unwrap();
        let page = folder.join("p.md");
        let name = temp_path(&page, 3, TempTag::Displaced);
        fs::write(&name, MINE).unwrap();
        fs::write(temp_path(&page, 4, TempTag::New), BASE).unwrap();
        // One a dead process left: no pid is this large.
        fs::write(folder.join(".q.md.4294967295.4.tmp"), BASE).unwrap();
        fs::write(folder.join(".q.edn.4294967295.5.tmp"), BASE).unwrap();
        name
    };
    let taken = ["pages", "pages/x/y", "journals", "logseq", "notes"].map(leftover);
    let kept = ["pages/.hidden", "logseq/bak"].map(leftover);
    std::os::unix::fs::symlink(root.join("pages/x"), root.join("pages/link")).unwrap();
    let store = open(&root);
    let host = HostWriter::start(&store);
    for name in taken {
        let folder = name.parent().unwrap();
        let mut copies: Vec<_> = fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| name.starts_with("p (Tine conflicted copy "))
            .collect();
        assert!(!name.exists(), "{name:?}");
        assert_eq!(copies.len(), 1, "{folder:?}: {copies:?}");
        let copy = folder.join(copies.pop().unwrap());
        assert_eq!(fs::read(copy).unwrap(), MINE);
        let other = temp_path(&folder.join("p.md"), 4, TempTag::New);
        assert_eq!(fs::read(other).unwrap(), BASE);
        assert!(folder.join(".q.edn.4294967295.5.tmp").exists());
        assert!(
            !folder.join(".q.md.4294967295.4.tmp").exists(),
            "{folder:?}"
        );
        let copies = fs::read_dir(folder).unwrap().filter(|entry| {
            let name = entry.as_ref().unwrap().file_name();
            name.to_str()
                .unwrap()
                .starts_with("q (Tine conflicted copy ")
        });
        assert_eq!(copies.count(), 1, "{folder:?}");
    }
    for name in kept {
        assert_eq!(fs::read(&name).unwrap(), MINE, "{name:?}");
        assert!(name.with_file_name(".q.md.4294967295.4.tmp").exists());
    }
    drop(host);
    store.close();
    fs::remove_dir_all(root).unwrap();
}

/// Launch lists no folder beyond the store's open listing: the host's attach
/// takes the displaced names that listing saw, so starting the host adds no
/// directory listing, on a graph of 1 or of 40 nested page folders. The
/// background load pass is held, so only the open and the attach count.
#[test]
fn the_host_launch_adds_no_directory_listing_to_the_open() {
    let _integration_guard = crate::exclusive_integration_lock();
    for folders in [1, 40] {
        let root = graph(&format!("listings-{folders}"));
        for n in 0..folders {
            fs::create_dir_all(root.join(format!("pages/f{n}/g"))).unwrap();
        }
        let pause = root.join(".tine-test-pause-load");
        fs::write(&pause, b"").unwrap();
        tine_base::cost_counters::reset();
        let store = Arc::new(Store::open(&root, OpenOptions::default()).unwrap().0);
        let opened = tine_base::cost_counters::snapshot().readdir;
        let host = HostWriter::start(&store);
        let launched = tine_base::cost_counters::snapshot().readdir;
        fs::remove_file(&pause).unwrap();
        assert_eq!(
            launched - opened,
            0,
            "{folders} folders: the open listed {opened}, the host's launch {}",
            launched - opened
        );
        drop(host);
        store.close();
        fs::remove_dir_all(root).unwrap();
    }
}
