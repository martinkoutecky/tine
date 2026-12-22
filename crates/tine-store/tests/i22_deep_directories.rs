//! I-22: a deep directory tree delivered into the graph (sync service, external
//! copy) must not exhaust the stack of trash stats, trash purge or area scans.
//! Linux caps a path at 4096 bytes (~2000 one-letter levels); Windows long
//! paths reach 32,767 characters (~16,000 levels), so these walks run the
//! Linux-maximal tree on a stack one ninth of a 2 MiB command worker.
//! Apple targets cap paths at 1024 bytes, so scale their tree to that limit,
//! retaining headroom for restore's longer recovery prefix on every target.
use std::fs;
use std::path::{Path, PathBuf};

use tine_store::{Area, Store};

const SCALED_WORKER_STACK: usize = 2 * 1024 * 1024 / 9;

fn deep_tree(base: &Path) -> PathBuf {
    let path_budget: usize = match std::env::consts::OS {
        "macos" | "ios" => 900,
        "linux" | "android" | "windows" => 4000,
        other => panic!("deep-tree path budget is unspecified for {other}"),
    };
    let budget = path_budget.saturating_sub(base.as_os_str().len() + 16);
    assert!(
        budget >= 400,
        "fixture root leaves too little nesting depth"
    );
    let mut dir = base.to_path_buf();
    for _ in 0..budget / 2 {
        dir.push("d");
    }
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("leaf.png"), b"leaf").unwrap();
    dir
}

/// Self-deleting fixture graph: bind it before the store (`let dir = graph(..)`)
/// so it drops last, and a panicking test leaves nothing behind.
fn graph(name: &str) -> tempfile::TempDir {
    let dir = tempfile::Builder::new()
        .prefix(&format!("i22-deep-{name}-"))
        .tempdir()
        .unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::create_dir_all(root.join("journals")).unwrap();
    fs::create_dir_all(root.join("assets")).unwrap();
    dir
}

fn on_small_stack(work: impl FnOnce() + Send) {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(SCALED_WORKER_STACK)
            .spawn_scoped(scope, work)
            .unwrap()
            .join()
            .unwrap();
    });
}

/// A folder in old asset trash may hold text, so purge keeps it (BEHAVIOUR row "pagehost unit 2 old trash",
/// review 29f8aaa92 F5); counting it still walks the deep tree without recursion.
#[test]
fn deep_trash_directory_is_counted_iteratively_and_kept_by_purge() {
    let _integration_guard = crate::integration_lock();
    let dir = graph("trash");
    let root = dir.path().to_path_buf();
    let entry = root.join("logseq/.tine-trash/assets/entry");
    deep_tree(&entry);
    let store = Store::open(&root, Default::default()).unwrap().0;
    on_small_stack(|| {
        let stats = store.trash_stats().unwrap();
        assert!(stats
            .iter()
            .any(|(_, count, bytes)| *count == 1 && *bytes == 4));
        assert_eq!(store.purge_asset_trash().unwrap(), (0, 0));
    });
    assert!(
        entry.exists(),
        "a folder in old asset trash is never purged"
    );
    store.close();
}

#[test]
fn deep_asset_directory_is_scanned_iteratively() {
    let _integration_guard = crate::integration_lock();
    let dir = graph("scan");
    let root = dir.path().to_path_buf();
    deep_tree(&root.join("assets"));
    let store = Store::open(&root, Default::default()).unwrap().0;
    on_small_stack(|| {
        let listing = store.scan_area(Area::Assets, None).unwrap();
        assert!(listing
            .files
            .iter()
            .any(|file| file.rel.ends_with("/d/leaf.png")));
    });
    store.close();
}

#[test]
fn restore_retires_extras_from_a_deep_page_directory_iteratively() {
    let _integration_guard = crate::integration_lock();
    let dir = graph("restore");
    let root = dir.path().to_path_buf();
    fs::create_dir_all(root.join("logseq")).unwrap();
    let leaf = deep_tree(&root.join("pages"));
    fs::write(leaf.join("stray.md"), b"- stray\n").unwrap();
    let store = Store::open(&root, Default::default()).unwrap().0;
    on_small_stack(|| {
        let report = tine_pagehost::PageHost::restore(
            tine_store::EditKind::ReplacePage,
            &store,
            Vec::new(),
            None,
        )
        .unwrap();
        assert!(!report.recovery.is_empty());
    });
    assert!(!leaf.join("stray.md").exists(), "the stray page is retired");
    store.close();
}
