//! Recovery's disk write precedes its owner's index delivery. A refresh
//! must settle that delivery before a name-based operation reads the view.
use super::*;
use crate::PageHost;
use std::fs;
use std::sync::Condvar;
use tine_names::PageKind;
use tine_store::Store;

static PUBLICATION_PAUSES: std::sync::LazyLock<
    Mutex<std::collections::HashMap<usize, tine_store::test_host_probes::TestPause>>,
> = std::sync::LazyLock::new(Default::default);

pub(super) fn pause_publication(store: &Store) {
    let hook = PUBLICATION_PAUSES
        .lock()
        .unwrap()
        .get(&(std::ptr::from_ref(store) as usize))
        .cloned();
    if let Some(hook) = hook {
        tine_store::test_host_probes::pause_at_hook(&Mutex::new(Some(hook)));
    }
}

struct Pause(tine_store::test_host_probes::TestPause);

impl Pause {
    fn new() -> Self {
        Self(Arc::new((Mutex::new((false, false)), Condvar::new())))
    }

    fn wait(&self, message: &str) {
        let (state, ready) = &*self.0;
        let (state, _) = ready
            .wait_timeout_while(
                state.lock().unwrap(),
                std::time::Duration::from_secs(20),
                |state| !state.0,
            )
            .unwrap();
        assert!(state.0, "{message}");
    }

    fn resume(&self) {
        self.0 .0.lock().unwrap().1 = true;
        self.0 .1.notify_all();
    }
}

impl Drop for Pause {
    fn drop(&mut self) {
        self.resume();
    }
}

#[test]
fn refresh_then_rename_sees_recovered_pages_before_owner_delivery() {
    // `None`: the walk of `Store::plan_view`.
    for depth in [
        None,
        Some(tine_store::Depth::Stamps),
        Some(tine_store::Depth::Bytes),
        Some(tine_store::Depth::Rebuild),
    ] {
        recovered_page_at_depth(depth, false);
        recovered_page_at_depth(depth, true);
    }
}

fn recovered_page_at_depth(depth: Option<tine_store::Depth>, cold: bool) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("graph");
    let app = dir.path().join("app");
    let drafts_dir = app.join("drafts-v2/test-graph");
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::create_dir_all(&drafts_dir).unwrap();
    let old = b"title:: old\n- [[old]]\n";
    let new = b"title:: Old\n- [[Old]]\n";
    // The crash can leave the destination bytes durable while the draft
    // still awaits retirement. Recovery must publish its first observation.
    fs::write(root.join("pages/Old.md"), new).unwrap();
    let hold_load = root.join(".tine-test-pause-load");
    if cold {
        fs::write(&hold_load, "").unwrap();
    }
    let store = Arc::new(Store::open(&root, Default::default()).unwrap().0);
    if !cold {
        store.view(tine_store::Purpose::Lookup).unwrap();
    }
    store.stop_watcher_for_tests();
    fs::write(
        drafts_dir.join(drafts::page_name("pages/Old.md")),
        drafts::encode(&[Record {
            over: drafts::Over::Unmarked,
            page: "pages/Old.md".into(),
            wseq: 1,
            version: 1,
            base: Base::Known(Some(Arc::from(old.as_slice()))),
            bytes: Some(Arc::from(new.as_slice())),
        }]),
    )
    .unwrap();
    let pause = Pause::new();
    PUBLICATION_PAUSES
        .lock()
        .unwrap()
        .insert(std::ptr::from_ref(store.as_ref()) as usize, pause.0.clone());
    let launched = store.clone();
    let launch = std::thread::spawn(move || {
        PageHost::launch(binding::Launch {
            store: launched,
            app_data: app,
            graph_id: "test-graph".into(),
            drafts: DraftOwnership::Owned,
            mail: Arc::new(Mutex::new(Box::new(|_| {}))),
            kinds: Arc::new(Mutex::new(Box::new(|_, _| {}))),
        })
        .unwrap()
    });
    pause.wait("recovery did not reach index delivery");
    assert_eq!(fs::read(root.join("pages/Old.md")).unwrap(), new);
    if cold {
        fs::remove_file(hold_load).unwrap();
        store.view(tine_store::Purpose::Lookup).unwrap();
    }
    let before = store.diagnostics();
    enum Event {
        Forwarded(bool),
        Refreshed(tine_store::WholeGraph),
    }
    let (sent, events) = std::sync::mpsc::channel();
    let forwarded = sent.clone();
    tine_store::test_host_probes::observe_forward(&store, move |waits| {
        let _ = forwarded.send(Event::Forwarded(waits));
    });
    let reading = store.clone();
    let read = std::thread::spawn(move || {
        match depth {
            Some(depth) => drop(reading.refresh(depth).unwrap()),
            None => drop(reading.plan_view().unwrap()),
        }
        sent.send(Event::Refreshed(reading.whole_graph().unwrap()))
            .unwrap();
    });
    // A refresh either returns a view or waits for an acknowledged owner
    // read. Its preliminary config check can also forward without waiting.
    let next = || {
        events
            .recv_timeout(std::time::Duration::from_secs(20))
            .expect("refresh did not settle")
    };
    let stale = loop {
        match next() {
            Event::Forwarded(true) => break None,
            Event::Forwarded(false) => {}
            Event::Refreshed(view) => break Some(view),
        }
    };
    pause.resume();
    let host = launch.join().unwrap();
    let view = match stale {
        Some(view) => view,
        None => loop {
            if let Event::Refreshed(view) = next() {
                break view;
            }
        },
    };
    read.join().unwrap();
    let resolved = view.resolve(&tine_names::persisted("Old", PageKind::Page));
    let after = store.diagnostics();
    // Clean up before asserting, including the fail-before path.
    PUBLICATION_PAUSES
        .lock()
        .unwrap()
        .remove(&(std::ptr::from_ref(store.as_ref()) as usize));
    host.stop();
    store.close();
    assert!(
        (resolved).is_existing(),
        "{depth:?} cold={cold}: recovered page missing: {resolved:?}"
    );
    assert_eq!(
        after["fullDiffs"]["total"].as_u64().unwrap(),
        before["fullDiffs"]["total"].as_u64().unwrap() + 1,
        "one existing refresh walk, no second scan for the wait"
    );
    if !matches!(depth, Some(tine_store::Depth::Rebuild)) {
        assert_eq!(
            after["launch"]["loadPassesTotal"], before["launch"]["loadPassesTotal"],
            "no extra parse pass"
        );
    }
}

#[test]
fn rebuild_keeps_the_name_of_a_page_released_before_publication() {
    rebuild_release(0, true, false);
    rebuild_release(0, true, true);
}

#[test]
#[ignore = "synthetic Rescan timing probe"]
fn measure_recovery_rescan() {
    for _ in 0..11 {
        rebuild_release(1000, false, false);
    }
}

fn rebuild_release(nested: usize, check: bool, during_certification: bool) {
    use tine_names::PageId;
    use tine_store::test_host_probes as probes;
    use tine_store::Depth;

    let dir = tempfile::tempdir().unwrap();
    let page = PageId::from("pages/straße.md");
    fs::create_dir(dir.path().join("pages")).unwrap();
    let path = dir.path().join(page.as_str());
    let write_settled = |path: &std::path::Path, text: &str| {
        fs::write(path, text).unwrap();
        fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(
                std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000),
            )
            .unwrap();
    };
    write_settled(&path, "title:: Recovered\n- text\n");
    let collision = path.with_file_name("STRASSE.md");
    if !collision.exists() {
        write_settled(&collision, "- other\n");
    }
    if check {
        let journals = dir.path().join("journals");
        fs::create_dir(&journals).unwrap();
        write_settled(&journals.join("2026_06_26.md"), "- canonical\n");
        write_settled(&journals.join("2026_06_26.org"), "* duplicate\n");
    }
    for i in 0..nested {
        let parent = dir.path().join(format!("pages/nested-{i}"));
        fs::create_dir(&parent).unwrap();
        write_settled(&parent.join(format!("Page-{i}.md")), "- text\n");
    }
    let store = Arc::new(Store::open(dir.path(), Default::default()).unwrap().0);
    store.view(tine_store::Purpose::Lookup).unwrap();
    store.stop_watcher_for_tests();
    store.hold_page(&page).unwrap();
    fn passes(store: &Store) -> u64 {
        store.diagnostics()["launch"]["loadPassesTotal"]
            .as_u64()
            .unwrap()
    }
    let rescan = move |store: &Store| {
        let before = passes(store);
        probes::reset_graph_list_and_preamble();
        let start = std::time::Instant::now();
        store.refresh(Depth::Rebuild).unwrap();
        let wall = start.elapsed();
        let lock_probes = probes::build_lock_probes();
        if check {
            assert_eq!(
                lock_probes, [0; 4],
                "filesystem calls under cache write lock"
            );
        } else {
            let cache = probes::build_lock_time();
            let writer = probes::rebuild_writer_time();
            let folds = probes::build_fold_index_bytes();
            println!(
                "rescan_us={} cache_us={} writer_us={} probes={lock_probes:?} folded_index_bytes={folds}",
                wall.as_micros(),
                cache.as_micros(),
                writer.as_micros()
            );
        }
        (
            probes::graph_list_calls(),
            probes::graph_preamble_reads(),
            passes(store) - before,
        )
    };
    let ordinary = rescan(&store);

    let pause = Pause::new();
    if during_certification {
        probes::set_certify_pause(&store, Some(pause.0.clone()));
    } else {
        probes::set_warm_after_install_pause(&store, Some(pause.0.clone()));
    }
    let reading = store.clone();
    let read = std::thread::spawn(move || {
        let counts = rescan(&reading);
        (reading.whole_graph().unwrap(), counts)
    });
    // Exercise both sides of the cache install before Rescan publishes.
    pause.wait("rebuild did not reach the controlled release");
    if during_certification {
        probes::set_certify_pause(&store, None);
    } else {
        probes::set_warm_after_install_pause(&store, None);
    }
    {
        let writer = store.host_seam().writing(false);
        let generation = probes::cache_generation(&store);
        let epoch = probes::held_epoch(&store);
        writer.release(Some(page.as_str()));
        assert_eq!(probes::cache_generation(&store), generation);
        assert_ne!(probes::held_epoch(&store), epoch);
    }
    pause.resume();
    let (view, released) = read.join().unwrap();
    let resolved = view.resolve(&tine_names::persisted("Recovered", PageKind::Page));
    if check {
        let format = store.config().config.journal_format();
        let title = format.title(format.parse_stem("2026_06_26").unwrap());
        {
            let target = view.resolve(&tine_names::persisted(&title, PageKind::Journal));
            assert_eq!(
                target.claimant().map(PageId::as_str),
                Some("journals/2026_06_26.md")
            );
            assert!(target
                .alternates()
                .iter()
                .any(|id| id.as_str() == "journals/2026_06_26.org"));
        }
    }
    store.close();
    assert_eq!(
        resolved.claimant(),
        Some(&page),
        "recovered page missing: {resolved:?}"
    );
    // Rescan lists once to build and once to recheck stamps before swapping.
    assert_eq!(ordinary, (2, 0, 1), "ordinary Rescan work");
    assert_eq!(released, ordinary, "a release adds no listing work");
}

#[test]
fn page_open_completes_while_rebuild_certification_is_paused() {
    let dir = tempfile::tempdir().unwrap();
    let page = tine_names::PageId::from("pages/A.md");
    fs::create_dir(dir.path().join("pages")).unwrap();
    fs::write(dir.path().join(page.as_str()), "- contents\n").unwrap();
    fs::write(dir.path().join("pages/B.md"), "- open this\n").unwrap();
    let store = Arc::new(Store::open(dir.path(), Default::default()).unwrap().0);
    store.view(tine_store::Purpose::Lookup).unwrap();
    store.stop_watcher_for_tests();
    store.hold_page(&page).unwrap();

    let pause = Pause::new();
    tine_store::test_host_probes::set_certify_pause(&store, Some(pause.0.clone()));
    let rebuilding = store.clone();
    let rebuild = std::thread::spawn(move || rebuilding.refresh(tine_store::Depth::Rebuild));
    pause.wait("rebuild did not reach name certification");
    let opening = store.clone();
    let (sent, opened) = std::sync::mpsc::channel();
    let open = std::thread::spawn(move || {
        sent.send(opening.page(&tine_names::PageId::from("pages/B.md")))
            .unwrap();
    });
    let read = opened.recv_timeout(std::time::Duration::from_secs(2));
    pause.resume();
    rebuild.join().unwrap().unwrap();
    open.join().unwrap();
    store.close();
    assert_eq!(
        read.expect("page open waited on certification")
            .unwrap()
            .doc
            .name,
        "B"
    );
}

#[test]
fn refresh_publishes_an_external_edit_to_a_held_page_before_returning() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("graph");
    fs::create_dir_all(root.join("pages")).unwrap();
    let path = root.join("pages/Old.md");
    fs::write(&path, "title:: Old\n- original\n").unwrap();
    let store = Arc::new(Store::open(&root, Default::default()).unwrap().0);
    store.view(tine_store::Purpose::Lookup).unwrap();
    store.stop_watcher_for_tests();
    let (sent, mail) = std::sync::mpsc::channel();
    let host = PageHost::start(
        &store,
        &dir.path().join("app"),
        "test-graph",
        crate::DraftOwnership::Owned,
        |_, _| {},
        move |m| {
            let _ = sent.send(m);
        },
    )
    .unwrap();
    host.open(
        host.session(),
        1,
        &tine_names::PageId::from("pages/Old.md"),
        "Old",
    )
    .unwrap();
    while !mail
        .recv()
        .unwrap()
        .answer
        .is_some_and(|answer| answer.id == 1)
    {}
    for (index, depth) in [
        None,
        Some(tine_store::Depth::Stamps),
        Some(tine_store::Depth::Bytes),
        Some(tine_store::Depth::Rebuild),
    ]
    .into_iter()
    .enumerate()
    {
        let title = format!("External {index}");
        fs::write(&path, format!("title:: {title}\n- external text\n")).unwrap();
        match depth {
            Some(depth) => drop(store.refresh(depth).unwrap()),
            None => drop(store.plan_view().unwrap()),
        }
        assert!(
            (store
                .whole_graph()
                .unwrap()
                .resolve(&tine_names::persisted(&title, PageKind::Page)))
            .is_existing(),
            "{depth:?}: external title is published before return"
        );
    }
    host.stop();
    store.close();
}

/// A crash inside a page replace leaves the replace's displaced file beside
/// the page, holding the save's base or its new bytes, while the save's draft
/// record holds both. The next launch removes such a file, as the save would
/// have (no conflict copy appears), and recovers the draft. A displaced file
/// holding any other bytes, or one beside a page no recovered record names,
/// is kept as a conflict copy.
#[test]
fn launch_removes_a_displaced_file_only_when_its_draft_record_holds_its_bytes() {
    use tine_files::atomic_file::{temp_path, TempTag};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("graph");
    let app = dir.path().join("app");
    let drafts_dir = app.join("drafts-v2/test-graph");
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::create_dir_all(&drafts_dir).unwrap();
    let base = b"- base\n";
    let mine = b"- typed in Tine\n";
    let other = b"- another program\n";
    let page = root.join("pages/Foo.md");
    let bare = root.join("pages/Bar.md");
    fs::write(&page, base).unwrap();
    fs::write(&bare, base).unwrap();
    fs::write(
        drafts_dir.join(drafts::page_name("pages/Foo.md")),
        drafts::encode(&[Record {
            over: super::production::over(&page),
            page: "pages/Foo.md".into(),
            wseq: 1,
            version: 1,
            base: Base::Known(Some(Arc::from(base.as_slice()))),
            bytes: Some(Arc::from(mine.as_slice())),
        }]),
    )
    .unwrap();
    let own = [
        temp_path(&page, 3, TempTag::Displaced),
        temp_path(&page, 4, TempTag::Displaced),
    ];
    fs::write(&own[0], mine).unwrap();
    fs::write(&own[1], base).unwrap();
    let foreign = temp_path(&page, 5, TempTag::Displaced);
    fs::write(&foreign, other).unwrap();
    let unrecorded = temp_path(&bare, 6, TempTag::Displaced);
    fs::write(&unrecorded, mine).unwrap();

    let store = Arc::new(Store::open(&root, Default::default()).unwrap().0);
    store.view(tine_store::Purpose::Lookup).unwrap();
    let host = PageHost::start_for_tests(&store, &app).unwrap();
    let copies = |stem: &str| -> Vec<Vec<u8>> {
        let mut found: Vec<_> = fs::read_dir(root.join("pages"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| {
                let name = path.file_name().unwrap().to_str().unwrap();
                name.starts_with(&format!("{stem} (Tine conflicted copy "))
            })
            .map(|path| fs::read(path).unwrap())
            .collect();
        found.sort();
        found
    };
    for entry in own.iter().chain([&foreign, &unrecorded]) {
        assert!(!entry.exists(), "{entry:?} left under its displaced name");
    }
    assert_eq!(
        copies("Foo"),
        vec![other.to_vec()],
        "only the foreign bytes"
    );
    assert_eq!(copies("Bar"), vec![mine.to_vec()], "no record names Bar");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while fs::read(&page).unwrap() != mine {
        assert!(std::time::Instant::now() < deadline, "draft not recovered");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    host.stop();
    store.close();
}
