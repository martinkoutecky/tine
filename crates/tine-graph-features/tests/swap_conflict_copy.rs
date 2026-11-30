//! Another program's save landing in the instant Tine replaces a page is kept
//! as a conflict copy beside it (where the exchange is honoured: Linux,
//! Android, macOS, iOS). The copy is the existing sync-copy surface: the
//! conflict queue pairs it with the page, and it reaches the window as an
//! external change naming a sync copy (the app's `conflicts-changed`), while
//! the saved page itself never comes back as an external change.
#![cfg(unix)]

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::test_host_writer::HostWriter;
use tine_graph_features::conflicts;
use tine_store::{ChangeKind, EditKind, Origin, PageId, Store};

const PAGE: &str = "pages/Foo.md";
const MINE: &[u8] = b"- typed in Tine\n";
const EXT: &[u8] = b"- another program\n";

#[test]
fn a_write_landing_in_the_replace_is_a_listed_sync_copy() {
    let _integration_guard = crate::integration_lock();
    let root = crate::test_support::fresh_dir("tine-swap-copy-");
    for dir in ["pages", "journals", "logseq"] {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
    fs::write(root.join(PAGE), b"- base\n").unwrap();
    let store = Arc::new(Store::open(&root, Default::default()).unwrap().0);
    store.whole_graph().unwrap();
    let subscription = store.subscribe();
    let host = HostWriter::start(&store);

    let page = root.join(PAGE);
    tine_files::atomic_file::on_step(&page, "exchange", {
        let page = page.clone();
        move || fs::write(&page, EXT)
    });
    let id = PageId::from(PAGE);
    let rev = store.read(&id.file(), None).unwrap().1;
    let mut plan = store.page_plan(Some(EditKind::ReplacePage));
    plan.replace_page_bytes(&id, rev, MINE.to_vec());
    host.apply(plan.plan().unwrap()).unwrap();
    assert_eq!(fs::read(&page).unwrap(), MINE);

    let copies: Vec<String> = fs::read_dir(root.join("pages"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name != "Foo.md")
        .collect();
    assert_eq!(copies.len(), 1, "{copies:?}");
    assert!(
        copies[0].starts_with("Foo (Tine conflicted copy "),
        "{copies:?}"
    );
    let copy = format!("pages/{}", copies[0]);
    assert_eq!(fs::read(root.join(&copy)).unwrap(), EXT);
    assert!(tine_core::model::path_is_sync_conflict(Path::new(&copy)));

    // The arrival: an external change creating the copy, none for the page.
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut arrived = false;
    while !arrived {
        assert!(Instant::now() < deadline, "the copy never arrived");
        store.refresh(tine_store::Depth::Stamps).unwrap();
        while let Some(change) = subscription.try_recv().unwrap() {
            if change.origin != Origin::External {
                continue;
            }
            for (file, kind, _) in &change.files {
                assert_ne!(file.as_str(), PAGE, "the saved page came back as external");
                arrived |= file.as_str() == copy && *kind == ChangeKind::Created;
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }

    let inventory = conflicts::conflict_inventory(&store).unwrap();
    let ids: Vec<_> = inventory.queue.iter().map(|object| &object.id).collect();
    assert!(ids.contains(&&format!("copy:{copy}")), "{ids:?}");
    let listed = inventory.sync_conflicts.iter().find(|c| c.path == copy);
    assert_eq!(
        listed.and_then(|c| c.base_path.as_deref()),
        Some(PAGE),
        "{:?}",
        inventory.sync_conflicts
    );
    drop(host);
    store.close();
    fs::remove_dir_all(root).unwrap();
}
