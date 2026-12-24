//! Tests of `watch::reconcile::tests` that need a page host or the write engine: they run over the
//! library build of the store, in the integration target, under the module path they had.
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tine_names::{FileId, PageId};
use tine_store::test_host_probes as probes;

fn open() -> (tempfile::TempDir, Arc<tine_store::Store>) {
    // The store keys watcher state by its canonical root, as the watcher's
    // own events are. On a Windows runner the temp dir is an 8.3 spelling
    // (`C:\Users\RUNNER~1\...`) and the canonical root a `\\?\` long
    // name, so path lookups (snapshot, refusals, hints, injected faults)
    // must start from the canonical temp dir.
    let dir = tempfile::tempdir_in(fs::canonicalize(std::env::temp_dir()).unwrap()).unwrap();
    fs::create_dir(dir.path().join("pages")).unwrap();
    fs::create_dir(dir.path().join("logseq")).unwrap();
    fs::write(dir.path().join("logseq/config.edn"), "{}\n").unwrap();
    for n in 0..20 {
        let path = dir.path().join(format!("pages/P{n}.md"));
        fs::write(&path, "- original\n").unwrap();
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(tine_base::clock::system_now() - Duration::from_secs(3600))
            .unwrap();
    }
    let store = Arc::new(
        tine_store::Store::open(dir.path(), Default::default())
            .unwrap()
            .0,
    );
    store.whole_graph().unwrap();
    (dir, store)
}

fn age(path: &Path) {
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(tine_base::clock::system_now() - Duration::from_secs(3600))
        .unwrap();
}

#[test]
fn restore_retires_read_uncertainty_and_terminal_refusals() {
    let _integration = crate::integration_lock();
    for terminal in [false, true] {
        let (dir, store) = open();
        fs::create_dir(dir.path().join("assets")).unwrap();
        store.stop_watcher_for_tests();
        let path = dir.path().join("pages/P0.md");
        fs::write(&path, b"\xff").unwrap();
        if terminal {
            age(&path);
        }
        probes::reconcile_all(&store, false).unwrap();
        assert!(store.referenced_assets().is_err());
        if terminal {
            assert!(probes::read_refusal_paths(&store).contains(&path));
        } else {
            assert!(probes::unsettled_read_paths(&store).contains(&path));
        }
        tine_pagehost::PageHost::restore(
            tine_store::EditKind::SaveBlock,
            &store,
            vec![tine_pagehost::RestoreFile {
                area: tine_store::Area::Pages,
                rel: "Restored.md".into(),
                bytes: b"- restored\n".to_vec(),
            }],
            None,
        )
        .unwrap();
        assert!(
            store.referenced_assets().is_ok(),
            "restore left the inventory refused"
        );
        assert!(probes::unsettled_read_paths(&store).is_empty());
        assert!(probes::read_refusal_paths(&store).is_empty());
        probes::reconcile_all(&store, true).unwrap();
        assert!(store.whole_graph().unwrap().unreadable_files().is_empty());
        store.close();
    }
}

#[test]
fn an_identical_restore_revalidates_content_before_retiring_uncertainty() {
    let _integration = crate::integration_lock();
    for valid in [false, true] {
        let (dir, store) = open();
        fs::create_dir(dir.path().join("assets")).unwrap();
        store.stop_watcher_for_tests();
        let path = dir.path().join("pages/P0.md");
        if valid {
            fs::write(&path, "title:: Before\nicon:: 📚\n\n- original\n").unwrap();
            store.refresh(tine_store::Depth::Bytes).unwrap();
            // Populate the previous generation's lazy icon index, too.
            store.whole_graph().unwrap().page_icons(&["Before".into()]);
            fs::write(
                &path,
                "title:: Delivered\nicon:: 🚀\n\n- delivered before restore\n",
            )
            .unwrap();
            probes::fail_next_sync_read(&store);
        } else {
            fs::write(&path, b"\xff").unwrap();
        }
        probes::reconcile_all(&store, false).unwrap();
        assert!(store.referenced_assets().is_err());
        let files = (0..20)
            .map(|n| tine_pagehost::RestoreFile {
                area: tine_store::Area::Pages,
                rel: format!("P{n}.md"),
                bytes: fs::read(dir.path().join(format!("pages/P{n}.md"))).unwrap(),
            })
            .collect();
        // Restore writes the exact same complete file set. The file-feed
        // byte diff is empty, but its old read uncertainty still must be
        // replaced by an authoritative parse, including a real refusal.
        tine_pagehost::PageHost::restore(tine_store::EditKind::SaveBlock, &store, files, None)
            .unwrap();
        assert!(probes::unsettled_read_paths(&store).is_empty());
        assert_eq!(store.referenced_assets().is_ok(), valid);
        assert_eq!(
            store.whole_graph().unwrap().unreadable_files().is_empty(),
            valid
        );
        if valid {
            let copy = tempfile::tempdir().unwrap();
            for area in ["pages", "logseq"] {
                fs::create_dir(copy.path().join(area)).unwrap();
                for entry in fs::read_dir(dir.path().join(area)).unwrap() {
                    let entry = entry.unwrap();
                    if !entry.file_type().unwrap().is_file() {
                        continue;
                    }
                    fs::copy(entry.path(), copy.path().join(area).join(entry.file_name())).unwrap();
                }
            }
            let fresh = tine_store::Store::open(copy.path(), Default::default())
                .unwrap()
                .0;
            let live = store.whole_graph().unwrap();
            let cold = fresh.view(tine_store::Purpose::Lookup).unwrap();
            let claim = |view: &tine_store::WholeGraph, name: &str| {
                let target = view.resolve(&tine_names::persisted(name, tine_names::PageKind::Page));
                if let Some(id) = target.claimant() {
                    (true, id.clone(), target.alternates().to_vec())
                } else if let Some(proposal) = target.proposal() {
                    (false, proposal.path().clone(), Vec::new())
                } else {
                    panic!("unexpected alias")
                }
            };
            for name in ["Before", "Delivered", "P0"] {
                assert_eq!(claim(&live, name), claim(&cold, name), "resolve {name}");
            }
            let inventory = |view: &tine_store::WholeGraph| {
                view.inventory(tine_names::inventory::InventoryScope::All)
                    .0
                    .iter()
                    .map(|entry| (entry.name.clone(), claim(view, &entry.name)))
                    .collect::<Vec<_>>()
            };
            assert_eq!(inventory(&live), inventory(&cold));
            let names = ["Before".into(), "Delivered".into(), "P0".into()];
            assert_eq!(live.page_icons(&names), cold.page_icons(&names));
            assert_eq!(live.page_icons(&names).get("Delivered").unwrap(), "🚀");
            fresh.close();
            assert_eq!(
                store.page(&PageId::from("pages/P0.md")).unwrap().doc.blocks[0].raw,
                "delivered before restore"
            );
        }
        store.close();
    }
}

#[test]
fn gh543_r1_save_racing_append_or_truncation_remains_a_conflict() {
    let _integration = crate::integration_lock();
    use tine_store::test_host_probes as probes;
    for external in ["- original\n- external append\n", "- cut\n"] {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("pages")).unwrap();
        fs::create_dir_all(dir.path().join("journals")).unwrap();
        fs::create_dir_all(dir.path().join("logseq")).unwrap();
        for i in 0..4 {
            fs::write(dir.path().join(format!("pages/P{i}.md")), "- original\n").unwrap();
        }
        let store = Arc::new(
            tine_store::Store::open(
                dir.path(),
                tine_store::OpenOptions {
                    watch: tine_store::WatchMode::Poll,
                    ..Default::default()
                },
            )
            .unwrap()
            .0,
        );
        store.whole_graph().unwrap();
        let host_writer = crate::test_host_writer::HostWriter::start(&store);
        store.stop_watcher_for_tests();
        let path = dir.path().join("pages/P0.md");
        let id = PageId::from("pages/P0.md");
        let mut read = store.page(&id).unwrap();
        read.doc.blocks[0].raw = "unsaved typing".into();
        let delivering = path.clone();
        probes::set_read_parse_bytes_hook(Some(Box::new(move || {
            fs::write(delivering, external).unwrap()
        })));
        let outcome = host_writer.save(
            tine_store::EditKind::SaveBlock,
            &id,
            tine_store::SaveBase::Existing(read.rev),
            &read.doc,
        );
        assert!(
            matches!(
                outcome,
                Err(crate::test_host_writer::SaveRefused::Planned(
                    tine_store::Why::Conflict { disk: Some(_), .. }
                ))
            ),
            "external delivery during save staging must use the conflict flow: {outcome:?}"
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), external);
        assert_eq!(read.doc.blocks[0].raw, "unsaved typing");
        store.close();
    }
}

#[test]
fn focus_observation_retries_an_intervening_save_and_keeps_external_changes() {
    let _integration = crate::integration_lock();
    use tine_engine::transaction::WriteEngine as _;
    use tine_store::test_host_probes as probes;
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("pages")).unwrap();
    fs::create_dir_all(dir.path().join("journals")).unwrap();
    fs::create_dir_all(dir.path().join("logseq")).unwrap();
    fs::write(dir.path().join("logseq/config.edn"), "{}\n").unwrap();
    for i in 0..4 {
        fs::write(dir.path().join(format!("pages/P{i}.md")), "- original\n").unwrap();
    }
    let store = Arc::new(
        tine_store::Store::open(
            dir.path(),
            tine_store::OpenOptions {
                watch: tine_store::WatchMode::Poll,
                ..Default::default()
            },
        )
        .unwrap()
        .0,
    );
    store.whole_graph().unwrap();
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    store.stop_watcher_for_tests();
    let pause: probes::TestPause =
        Arc::new((Mutex::new((false, false)), std::sync::Condvar::new()));
    probes::set_full_walk_pause(&store, Some(Arc::clone(&pause)));
    let reader = Arc::clone(&store);
    let scan = std::thread::spawn(move || reader.refresh(tine_store::Depth::Stamps).unwrap());
    let (state, ready) = &*pause;
    let mut waiting = state.lock().unwrap();
    while !waiting.0 {
        let (next, timed) = ready
            .wait_timeout(waiting, Duration::from_secs(10))
            .unwrap();
        assert!(!timed.timed_out(), "full observation was not reached");
        waiting = next;
    }
    drop(waiting);
    // This is a lock/work assertion, not a wall-clock response threshold.
    let available = probes::writer_try_lock_ok(&store);
    if !available {
        state.lock().unwrap().1 = true;
        ready.notify_all();
        scan.join().unwrap();
        store.close();
        panic!("the full observation held the page/save writer");
    }
    let id = PageId::from("pages/P0.md");
    let mut read = store.page(&id).unwrap();
    read.doc.blocks[0].raw = "saved during observation".into();
    assert!(matches!(
        host_writer.save(
            tine_store::EditKind::SaveBlock,
            &id,
            tine_store::SaveBase::Existing(read.rev),
            &read.doc
        ),
        Ok(_)
    ));
    // A concurrent config publication changes eligibility as well as the
    // generation. Its writer must not wait for a directory-read guard.
    let config = dir.path().join("logseq/config.edn");
    let tx = store
        .transaction(Some(tine_store::EditKind::ReplacePage))
        .replace(
            &FileId::from("logseq/config.edn".to_owned()),
            probes::file_rev_from_file(&config).unwrap(),
            b"{:hidden [\"pages/P2.md\"]}\n".to_vec(),
        );
    assert!(matches!(
        tx.commit(),
        tine_engine::TxOutcome::Committed { .. }
    ));
    // Include changes delivered after the stale directory observation.
    fs::write(dir.path().join("pages/New.md"), "- late external\n").unwrap();
    fs::remove_file(dir.path().join("pages/P1.md")).unwrap();
    probes::set_full_walk_pause(&store, None);
    state.lock().unwrap().1 = true;
    ready.notify_all();
    scan.join().unwrap();
    assert_eq!(
        store.page(&id).unwrap().doc.blocks[0].raw,
        "saved during observation"
    );
    let graph = store.whole_graph().unwrap();
    assert!(
        (graph.resolve(&tine_names::persisted("New", tine_names::PageKind::Page))).is_existing()
    );
    assert!((graph.resolve(&tine_names::persisted("P1", tine_names::PageKind::Page))).is_absent());
    assert!((graph.resolve(&tine_names::persisted("P2", tine_names::PageKind::Page))).is_absent());
    store.close();
}
