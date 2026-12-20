//! Tests of `model::derived::tests` that need a page host or the write engine: they run over the
//! library build of the store, in the integration target, under the module path they had.
use std::fs;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use tine_engine::transaction::WriteEngine;
use tine_names::{PageId, PageKind};
use tine_store::test_host_probes as probes;
use tine_store::Store;

fn graph(files: &[(&str, &[u8])]) -> (tempfile::TempDir, Arc<Store>) {
    let temp = tempfile::tempdir().unwrap();
    for area in ["pages", "journals"] {
        fs::create_dir_all(temp.path().join(area)).unwrap();
    }
    for (rel, bytes) in files {
        fs::write(temp.path().join(rel), bytes).unwrap();
    }
    let store = Arc::new(Store::open(temp.path(), Default::default()).unwrap().0);
    store.whole_graph().unwrap();
    (temp, store)
}

/// Hold `key` as a page open does (`Graph::hold_current` at its own
/// spelling, under the writer), after `edit` ran (no watcher reconcile in
/// between). The store's writer is private to the library build, so `edit`
/// runs just before the hold; the only caller's edit is empty.
fn hold_open(store: &Store, key: &str, edit: impl FnOnce()) {
    edit();
    probes::spell_hold_current(store, key);
}

/// The page list's rows (`Graph::list_pages_shared`): each entry's path and name.
fn listed(store: &Store) -> Vec<(std::path::PathBuf, String)> {
    let root = probes::root(store);
    probes::list_page_entries(store)
        .into_iter()
        .filter_map(|(rel, _, _, name)| Some((root.join(rel?.as_str()), name)))
        .collect()
}

type Pause = Arc<(Mutex<(bool, bool)>, Condvar)>;

fn wait_paused(pause: &Pause) {
    let (state, ready) = &**pause;
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut state = state.lock().unwrap();
    while !state.0 {
        assert!(Instant::now() < deadline, "the build never paused");
        state = ready
            .wait_timeout(state, Duration::from_millis(50))
            .unwrap()
            .0;
    }
}

/// REG-NAME-LOOKUP-DURING-RELEASE-KEEPS-PAGE: a host's release (and an
/// open's hold) moves the held map and no generation. A listing walk whose
/// certify read the map on both sides of a release dropped the page (its
/// disk row was the owner's when checked, and no owner was left to list
/// it), and the memo it installed stood for the whole generation: the name
/// found nothing, the page list lost the page, and a new file claiming the
/// name passed the twin guard. Forced at both memo installers.
#[test]
fn a_name_walk_during_a_release_keeps_the_released_page() {
    let _integration = crate::integration_lock();
    use tine_store::{EditKind, Refusal, SaveBase, Why};
    let (temp, store) = graph(&[
        ("pages/a.md", b"title:: Renamed\n- a\n"),
        ("pages/b.md", b"- b\n"),
    ]);
    let path = probes::root(&store).join("pages/a.md");
    let mut wrong = Vec::new();
    for reader in ["claimants", "list"] {
        // An open's hold of the unchanged file: no generation moves.
        hold_open(&store, "pages/a.md", || {});
        // Both memos walk at this generation (dropping a memo is safe).
        probes::forget_name_memos(&store);
        let pause: Pause = Arc::new((Mutex::new((false, false)), Condvar::new()));
        probes::set_certify_pause(&store, Some(Arc::clone(&pause)));
        let walk = {
            let store = Arc::clone(&store);
            std::thread::spawn(move || match reader {
                "claimants" => probes::find_claimants_paths(&store, "Renamed", PageKind::Page),
                _ => (listed(&store).into_iter())
                    .filter(|(_, name)| name == "Renamed")
                    .map(|(path, _)| path)
                    .collect(),
            })
        };
        // The walk has checked its disk rows' authority; the release lands
        // before it lists the owners' rows.
        wait_paused(&pause);
        probes::set_certify_pause(&store, None);
        probes::release_graph_hold_under_writer(&store, "pages/a.md");
        pause.0.lock().unwrap().1 = true;
        pause.1.notify_all();
        if walk.join().unwrap() != [path.clone()] {
            wrong.push(format!("{reader}: the walk lost the released page"));
        }
        // The memos at this same generation.
        if probes::find_entry_path(&store, "Renamed", PageKind::Page) != Some(path.clone()) {
            wrong.push(format!("{reader}: the name finds nothing"));
        }
        if !(listed(&store).iter()).any(|(listed, _)| *listed == path) {
            wrong.push(format!("{reader}: the page list lost the page"));
        }
        // A new file claiming the name is the page's twin.
        let twin = probes::root(&store).join("pages/renamed.md");
        let dto = probes::page_dto_for_bytes(&store, &twin, b"- twin\n")
            .unwrap()
            .unwrap();
        let mut tx = store.page_plan(Some(EditKind::SaveBlock));
        tx.save_page(
            &[EditKind::SaveBlock],
            &PageId::from("pages/renamed.md"),
            SaveBase::CreateNew,
            &dto,
        );
        if !matches!(tx.plan(), Err(Why::Refused(Refusal::Twin { .. }))) {
            wrong.push(format!("{reader}: a twin of the page was planned"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    store.close();
}
