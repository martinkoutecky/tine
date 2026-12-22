//! BqbeQ (D-20261019-B6): an own save while the graph loads, and the
//! first complete view after it. The save finishes without the O(P + B)
//! whole-graph build; the view holds the page exactly once with the saved
//! bytes whether the launch parse saw the file, missed it, or read an
//! earlier version; a page hold or an edit during the parse keeps the
//! launch's own install.
use crate::test_host_writer::HostWriter;
use std::fs::{self, File};
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime};
use tine_engine::transaction::WriteEngine;
use tine_engine::{TrashIf, TxOutcome};
use tine_index::model::{BlockDto, PageDto};
use tine_names::inventory::InventoryScope;
use tine_names::{Day, FileId, PageId, PageKind};
use tine_store::test_host_probes as probes;
use tine_store::test_host_probes::TestPause;
use tine_store::{
    ChangeKind, CheckpointWrite, Depth, EditKind, FileRev, LoadError, OpenOptions, Origin,
    SaveBase, Store, Subscription, WatchMode,
};

fn old() -> SystemTime {
    SystemTime::now() - Duration::from_secs(3600)
}

/// `pages/A.md` .. `pages/E.md`, outside the racy window.
fn graph() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    for dir in ["pages", "journals", "logseq"] {
        fs::create_dir_all(root.path().join(dir)).unwrap();
    }
    fs::write(
        root.path().join("logseq/config.edn"),
        "{:preferred-format :markdown}\n",
    )
    .unwrap();
    for name in ["A", "B", "C", "D", "E"] {
        let path = root.path().join(format!("pages/{name}.md"));
        fs::write(&path, format!("- old {name}\n")).unwrap();
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(old())
            .unwrap();
    }
    root
}

/// A store whose load worker waits until [`go`] (the test pause file).
fn held_open(root: &Path) -> Arc<Store> {
    held_open_with(
        root,
        OpenOptions {
            watch: WatchMode::Poll,
            ..Default::default()
        },
    )
}

fn held_open_with(root: &Path, options: OpenOptions) -> Arc<Store> {
    fs::write(root.join(".tine-test-pause-load"), "").unwrap();
    Arc::new(Store::open(root, options).unwrap().0)
}

fn go(root: &Path) {
    fs::remove_file(root.join(".tine-test-pause-load")).unwrap();
}

#[test]
fn failed_capture_rebuilds_days_on_creation_but_retitle_waits_for_recovery() {
    let _integration = crate::integration_lock();
    let a = Day::from_ordinal(20261213).unwrap();
    let b = Day::from_ordinal(20261214).unwrap();
    for create in [false, true] {
        let root = graph();
        let name = "pages/Outside.md";
        let path = root.path().join(name);
        if !create {
            fs::write(&path, "title:: 2026-12-13\n\n- old\n").unwrap();
            File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(old())
                .unwrap();
        }
        let store = Store::open(root.path(), Default::default()).unwrap().0;
        let before = store.whole_graph().unwrap().rev();
        store.stop_watcher_for_tests();
        let original: Vec<_> = (!create).then_some(a).into_iter().collect();
        assert_eq!(store.journal_days(), original);
        // The fault requires two rows so neither row fails its solo probe.
        fs::write(&path, "title:: 2026-12-14\n\n- changed\n").unwrap();
        fs::write(root.path().join("pages/A.md"), "- second row\n").unwrap();
        let store_root = probes::root(&store);
        probes::push_patch_panic_root(store_root.clone());
        let failed = store.refresh(Depth::Bytes);
        probes::remove_patch_panic_root(&store_root);
        assert_eq!(failed.unwrap(), before);
        assert!(matches!(
            store.is_graph_ready(),
            Err(LoadError::Failed { .. })
        ));
        assert_eq!(
            store.journal_days(),
            if create { vec![b] } else { original }
        );
        assert_eq!(
            store
                .day_file_or_proposal(if create { b } else { a })
                .as_str(),
            name
        );
        assert_ne!(store.refresh(Depth::Bytes).unwrap(), before);
        assert_eq!(store.journal_days(), [b]);
        assert_eq!(store.day_file_or_proposal(b).as_str(), name);
        assert_ne!(store.day_file_or_proposal(a).as_str(), name);
        store.close();
    }
}

fn pause() -> TestPause {
    Arc::new((Mutex::new((false, false)), Condvar::new()))
}

fn wait_hook(pause: &TestPause) {
    let (state, ready) = &**pause;
    let mut state = state.lock().unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !state.0 {
        let remaining = deadline.saturating_duration_since(Instant::now());
        assert!(!remaining.is_zero(), "test pause hook was not reached");
        state = ready.wait_timeout(state, remaining).unwrap().0;
    }
}

fn release_hook(pause: &TestPause) {
    let (state, ready) = &**pause;
    state.lock().unwrap().1 = true;
    ready.notify_all();
}

#[test]
fn a_cold_day_lookup_uses_the_journals_directory_that_discovered_its_claimants() {
    let _integration = crate::integration_lock();
    for (name, kind, has_old_claimant) in [
        ("2026-03-05", PageKind::Page, false),
        ("2026_03_05", PageKind::Journal, false),
        ("Mar 5th, 2026", PageKind::Page, true),
        ("2026-03-05", PageKind::Journal, true),
    ] {
        let root = graph();
        for dir in ["zold", "znew"] {
            fs::create_dir(root.path().join(dir)).unwrap();
        }
        fs::write(
            root.path().join("logseq/config.edn"),
            r#"{:journals-directory "zold" :journal/page-title-format "yy-MM-dd"}"#,
        )
        .unwrap();
        for path in [
            "pages/2026_03_05.md",
            "znew/1926_03_05.md",
            "znew/2026_03_05.md",
        ] {
            fs::write(root.path().join(path), format!("- {path}\n")).unwrap();
        }
        if has_old_claimant {
            fs::write(root.path().join("zold/2026_03_05.md"), "- old claimant\n").unwrap();
        }

        let store = held_open(root.path());
        store.stop_watcher_for_tests();
        let hook = pause();
        probes::set_discovery_walk_pause(&store, Some(Arc::clone(&hook)));
        let lookup = Arc::clone(&store);
        let lookup = std::thread::spawn(move || {
            let address = match kind {
                PageKind::Page => tine_names::persisted_page(name),
                PageKind::Journal => tine_names::persisted_journal(name),
            };
            lookup.page_named(&address)
        });
        wait_hook(&hook);
        probes::set_discovery_walk_pause(&store, None);
        let reloaded = probes::reload_journals_dir(&store, "znew");
        release_hook(&hook);
        let read = lookup.join().unwrap().unwrap().unwrap();
        store.close();
        reloaded.unwrap();
        assert_eq!(read.id.as_str(), "znew/2026_03_05.md", "{kind:?} {name}");
    }
}

#[test]
fn ready_diagnostics_include_timings_before_deferred_publication() {
    let _integration = crate::integration_lock();
    let root = graph();
    let store = held_open(root.path());
    let hook = pause();
    probes::set_publish_pause(&store, Some(Arc::clone(&hook)));
    let subscription = store.subscribe();
    go(root.path());
    wait_hook(&hook);
    // Park the worker after its Ready publication, before end_deferral can
    // finish. On the old ordering the timings were recorded only after that.
    let (change, launch, receiver) = probes::with_deferred_locked(&store, || {
        release_hook(&hook);
        let (sent, received) = std::sync::mpsc::channel();
        let receiver = std::thread::spawn(move || sent.send(subscription.recv()).unwrap());
        let change = received.recv_timeout(Duration::from_secs(10));
        let launch = store.diagnostics()["launch"].clone();
        (change, launch, receiver)
    });
    store.close();
    receiver.join().unwrap();
    change.expect("Ready publication arrived").unwrap();
    assert_eq!(launch["status"], "ready");
    assert!(
        launch["readyMs"].is_number(),
        "ready time recorded: {launch}"
    );
    assert!(launch["publishMs"].is_number(), "publish time recorded");
}

fn doc(name: &str, text: &str) -> PageDto {
    PageDto {
        stamp: None,
        name: name.into(),
        kind: PageKind::Page,
        title: name.into(),
        pre_block: None,
        blocks: vec![BlockDto {
            raw: text.into(),
            ..Default::default()
        }],
        rev: None,
        format: Default::default(),
        read_only: false,
        guide: false,
    }
}

fn create(writer: &HostWriter, name: &str, text: &str) -> FileRev {
    let id = PageId::from(format!("pages/{name}.md").as_str());
    writer
        .save(
            EditKind::ReplacePage,
            &id,
            SaveBase::CreateNew,
            &doc(name, text),
        )
        .unwrap_or_else(|refused| panic!("create refused: {refused:?}"))
}

fn edit(writer: &HostWriter, name: &str, base: FileRev, text: &str) -> FileRev {
    let id = PageId::from(format!("pages/{name}.md").as_str());
    writer
        .save(
            EditKind::ReplacePage,
            &id,
            SaveBase::Existing(base),
            &doc(name, text),
        )
        .unwrap_or_else(|refused| panic!("edit refused: {refused:?}"))
}

/// No whole-graph build ran outside the launch pass.
fn on_demand_builds(store: &Store) -> u64 {
    store.diagnostics()["onDemandBuilds"]["count"]
        .as_u64()
        .unwrap()
}

/// The launch passes that did not install (empty: the first one did).
fn declined_passes(store: &Store) -> Vec<String> {
    let outcomes = &store.diagnostics()["launch"]["loadPassOutcomes"];
    serde_json::from_value(outcomes.clone()).unwrap()
}

/// The first complete view holds `name` once, with `text`.
fn assert_once(store: &Store, name: &str, text: &str) {
    let view = store.whole_graph().unwrap();
    let corpus = view.corpus(None, false);
    let found: Vec<_> = (corpus.pages.iter())
        .filter(|page| page.name == name)
        .collect();
    assert_eq!(found.len(), 1, "{name} is in the view exactly once");
    assert!(
        found[0].document.roots[0].raw().contains(text),
        "{name} holds the saved bytes"
    );
    assert!((view.resolve(&tine_names::persisted_page(name))).is_existing());
    assert_eq!(
        view.inventory(InventoryScope::All)
            .0
            .iter()
            .filter(|entry| entry.name == name)
            .count(),
        1,
        "{name} is listed once"
    );
}

#[test]
fn a_page_created_while_loading_saves_without_building_the_graph() {
    let _integration = crate::integration_lock();
    let root = graph();
    let store = held_open(root.path());
    let writer = HostWriter::start(&store);
    let feed = store.subscribe();
    let rev = create(&writer, "New", "fresh text");
    assert!(
        !probes::cache_built(&store) && on_demand_builds(&store) == 0,
        "BqbeQ: a create during loading built the whole graph cache on the saving thread \
         (9.2 s on the realistic 10k graph); its publication waits for the first view instead"
    );
    // The page reads at once, before the graph is ready.
    let read = store.page(&PageId::from("pages/New.md")).unwrap();
    assert_eq!(read.rev, rev);
    // The host's release moves the held epoch: settled before the install.
    writer.settle();
    go(root.path());
    assert_once(&store, "New", "fresh text");
    assert_eq!(declined_passes(&store), Vec::<String>::new());
    assert_eq!(on_demand_builds(&store), 0);
    assert_eq!(probes::warm_passes(&store), 1);
    // The first complete view comes first; the save's own change follows.
    let ready = feed.recv().unwrap();
    assert_eq!(ready.origin, Origin::External);
    assert!(
        !(ready.files.iter()).any(|(id, _, _)| id.as_str() == "pages/New.md"),
        "the own save is not announced as an outside write"
    );
    let own = feed.recv().unwrap();
    assert_eq!(own.origin, Origin::Own);
    assert!(own.graph_rev > ready.graph_rev);
    assert!(own
        .files
        .iter()
        .any(|(id, kind, _)| id.as_str() == "pages/New.md" && *kind == ChangeKind::Created));
    store.close();
}

#[test]
fn a_page_created_after_the_parse_listed_the_files_is_in_the_first_view() {
    let _integration = crate::integration_lock();
    let root = graph();
    let store = held_open(root.path());
    let writer = HostWriter::start(&store);
    let listed = pause();
    probes::set_warm_after_first_page_pause(&store, Some(Arc::clone(&listed)));
    go(root.path());
    wait_hook(&listed);
    create(&writer, "New", "made mid-parse");
    assert_eq!(on_demand_builds(&store), 0, "the save built the graph");
    // The host's release moves the held epoch: settled before the install.
    writer.settle();
    release_hook(&listed);
    assert_once(&store, "New", "made mid-parse");
    assert_eq!(
        declined_passes(&store),
        Vec::<String>::new(),
        "the launch pass takes the save in instead of a second whole-graph build"
    );
    assert_eq!(on_demand_builds(&store), 0);
    store.close();
}

#[test]
fn a_page_saved_after_the_parse_read_it_holds_the_last_save() {
    let _integration = crate::integration_lock();
    let root = graph();
    let store = held_open(root.path());
    let writer = HostWriter::start(&store);
    let listed = pause();
    probes::set_warm_after_first_page_pause(&store, Some(Arc::clone(&listed)));
    go(root.path());
    wait_hook(&listed);
    // Every page, including the one the pass already read.
    for name in ["A", "B", "C", "D", "E"] {
        let read = store
            .page(&PageId::from(format!("pages/{name}.md").as_str()))
            .unwrap();
        edit(&writer, name, read.rev, &format!("new {name}"));
    }
    assert_eq!(on_demand_builds(&store), 0, "the save built the graph");
    // The host's release moves the held epoch: settled before the install.
    writer.settle();
    release_hook(&listed);
    for name in ["A", "B", "C", "D", "E"] {
        assert_once(&store, name, &format!("new {name}"));
    }
    assert_eq!(declined_passes(&store), Vec::<String>::new());
    assert_eq!(on_demand_builds(&store), 0);
    store.close();
}

#[test]
fn a_page_created_then_edited_before_loading_ends_holds_the_edit() {
    let _integration = crate::integration_lock();
    let root = graph();
    let store = held_open(root.path());
    let writer = HostWriter::start(&store);
    let feed = store.subscribe();
    let first = create(&writer, "New", "first");
    let second = edit(&writer, "New", first, "second");
    assert_eq!(on_demand_builds(&store), 0, "the saves built the graph");
    // The host's release moves the held epoch: settled before the install.
    writer.settle();
    go(root.path());
    assert_once(&store, "New", "second");
    assert_eq!(on_demand_builds(&store), 0);
    let kinds: Vec<_> = std::iter::from_fn(|| feed.try_recv().unwrap())
        .map(|change| {
            let kind = (change.files.iter())
                .find(|(id, _, _)| id.as_str() == "pages/New.md")
                .map(|(_, kind, _)| *kind);
            (change.origin, kind)
        })
        .collect();
    assert_eq!(kinds[0].0, Origin::External, "the first view comes first");
    assert_eq!(
        kinds[1..],
        [
            (Origin::Own, Some(ChangeKind::Created)),
            (Origin::Own, Some(ChangeKind::Modified))
        ],
        "each deferred save is its own change, in save order"
    );
    // After loading, an edit publishes as for any page.
    edit(&writer, "New", second, "third");
    assert_once(&store, "New", "third");
    store.close();
}

#[test]
fn a_page_hold_during_the_parse_keeps_the_launch_install() {
    let _integration = crate::integration_lock();
    let root = graph();
    let store = held_open(root.path());
    let listed = pause();
    probes::set_warm_after_first_page_pause(&store, Some(Arc::clone(&listed)));
    go(root.path());
    wait_hook(&listed);
    probes::hold_unhosted_under_writer(&store, "pages/Later.md");
    release_hook(&listed);
    store.whole_graph().unwrap();
    assert_eq!(
        declined_passes(&store),
        Vec::<String>::new(),
        "a page open during the launch parse discarded it: the app then built the graph \
         a second time before Ready (16.9 s instead of 9.6 s on the realistic 10k graph)"
    );
    assert_eq!(on_demand_builds(&store), 0);
    store.close();
}

/// Run `during` while the launch pass's install is between its unlocked work
/// and its race checks: `pages/A.md` is held from mid-parse until then.
fn race_the_launch_install(during: impl FnOnce(&Arc<Store>)) -> (tempfile::TempDir, Arc<Store>) {
    let root = graph();
    let store = held_open(root.path());
    let listed = pause();
    let installing = pause();
    probes::set_warm_after_first_page_pause(&store, Some(Arc::clone(&listed)));
    probes::set_install_lock_pause(&store, Some(Arc::clone(&installing)));
    go(root.path());
    wait_hook(&listed);
    probes::spell_hold_current(&store, "pages/A.md");
    release_hook(&listed);
    wait_hook(&installing);
    during(&store);
    release_hook(&installing);
    (root, store)
}

#[test]
fn a_hold_released_while_the_launch_pass_installs_keeps_the_install() {
    let _integration = crate::integration_lock();
    // A page host's close (card hB0p3s), landing in the install's window.
    let (_root, store) = race_the_launch_install(|store| {
        probes::release_hold_under_writer(store, "pages/A.md");
    });
    assert_once(&store, "A", "old A");
    assert_eq!(
        declined_passes(&store),
        Vec::<String>::new(),
        "a hold released while the launch pass installed discarded the pass: the app then \
         built the graph a second time before Ready (16.9 s instead of 9.6 s on the \
         realistic 10k graph); the pass patches the released page in instead"
    );
    assert_eq!(on_demand_builds(&store), 0);
    store.close();
}

#[test]
fn an_own_save_while_the_launch_pass_installs_keeps_the_install() {
    let _integration = crate::integration_lock();
    let (_root, store) = race_the_launch_install(|store| {
        create(&HostWriter::start(store), "New", "made mid-install");
    });
    assert_once(&store, "New", "made mid-install");
    assert_once(&store, "A", "old A");
    assert_eq!(declined_passes(&store), Vec::<String>::new());
    assert_eq!(on_demand_builds(&store), 0);
    store.close();
}

/// The day answers B1 is about, for the launch-patch case below.
fn day_answers(store: &Store) -> Vec<String> {
    let view = store.whole_graph().unwrap();
    let mut days = store.journal_days();
    days.sort();
    let mut out = vec![format!("indexed days {days:?}")];
    for day in [
        Day::from_ordinal(20261102).unwrap(),
        Day::from_ordinal(20261103).unwrap(),
    ] {
        out.push(format!(
            "{day:?}: active {}, index {}",
            store.journal_feed_file(day).unwrap().as_str(),
            store.day_file_or_proposal(day).as_str()
        ));
    }
    for name in ["Nov 2nd, 2026", "Nov 3rd, 2026"] {
        for is_journal in [false, true] {
            let target = view.resolve(&if is_journal {
                tine_names::persisted_journal(name)
            } else {
                tine_names::persisted_page(name)
            });
            let image = if let Some(id) = target.claimant() {
                format!(
                    "Existing {{ id: {id:?}, alternates: {:?} }}",
                    target.alternates()
                )
            } else if target.is_alias() {
                format!("Alias {{ owners: {:?} }}", target.alias_owners())
            } else if let Some(proposal) = target.proposal() {
                format!("Absent {{ id: {:?} }}", proposal.path())
            } else {
                "Absent".to_owned()
            };
            out.push(format!("{name} ({is_journal}): {image}"));
        }
    }
    out
}

/// CM SPEC §2.1 on the launch patch (BqbeQ): a pages file named by one date
/// and titled by another, held from mid-parse through the install, so the
/// pass re-derives it from its path without reading it ("listed, never
/// read"). Pinned: what the day answers say while it is held, and that they
/// equal a cold open once the hold is released and the file is read. Nothing
/// is written to the file at any point.
#[test]
fn a_date_titled_pages_file_held_through_the_launch_install_reads_its_title_day() {
    let _integration = crate::integration_lock();
    let root = tempfile::tempdir().unwrap();
    for dir in ["pages", "journals", "logseq"] {
        fs::create_dir_all(root.path().join(dir)).unwrap();
    }
    fs::write(
        root.path().join("logseq/config.edn"),
        "{:preferred-format :markdown}\n",
    )
    .unwrap();
    let rel = "pages/2026-11-02.md";
    let file = root.path().join(rel);
    fs::write(&file, "title:: 2026-11-03\n\n- notes\n").unwrap();
    File::options()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(old())
        .unwrap();
    let before = fs::read(&file).unwrap();
    let cold = {
        let store = Store::open(root.path(), Default::default()).unwrap().0;
        let answers = day_answers(&store);
        store.close();
        answers
    };
    let store = held_open(root.path());
    let listed = pause();
    let installing = pause();
    probes::set_warm_after_first_page_pause(&store, Some(Arc::clone(&listed)));
    probes::set_install_lock_pause(&store, Some(Arc::clone(&installing)));
    go(root.path());
    wait_hook(&listed);
    probes::spell_hold_current(&store, rel);
    release_hook(&listed);
    wait_hook(&installing);
    release_hook(&installing);
    let held = day_answers(&store);
    assert_eq!(fs::read(&file).unwrap(), before, "held: nothing written");
    probes::release_hold_under_writer(&store, rel);
    let deadline = Instant::now() + Duration::from_secs(20);
    while day_answers(&store) != cold && Instant::now() < deadline {
        store.refresh(Depth::Stamps).unwrap();
        std::thread::sleep(Duration::from_millis(50));
    }
    let released = day_answers(&store);
    assert_eq!(
        fs::read(&file).unwrap(),
        before,
        "released: nothing written"
    );
    store.close();
    assert_eq!(released, cold, "once read, the file holds its title's day");
    // OPEN (pinned as observed, receipt round 2): a bare hold has no owner to
    // supply the page's row, so while held the file holds no day (as any
    // held page here is absent, `pages/A.md` in the helper above included),
    // Nov 3 names the journals path a new file would take, and the name
    // resolves to nothing. Creating that file in this window is refused as a
    // twin (`a_page_held_unindexed_through_the_launch_install_still_refuses_a_twin`);
    // the held file itself is never written.
    let absent = |day: &str| format!("Absent {{ id: PageId(\"journals/{day}.md\") }}");
    let expected_held = vec![
        "indexed days []".to_owned(),
        "Day(20261102): active journals/2026_11_02.md, index journals/2026_11_02.md".to_owned(),
        "Day(20261103): active journals/2026_11_03.md, index journals/2026_11_03.md".to_owned(),
        format!("Nov 2nd, 2026 (false): {}", absent("2026_11_02")),
        format!("Nov 2nd, 2026 (true): {}", absent("2026_11_02")),
        format!("Nov 3rd, 2026 (false): {}", absent("2026_11_03")),
        format!("Nov 3rd, 2026 (true): {}", absent("2026_11_03")),
    ];
    assert_eq!(held, expected_held, "while held through the install");
}

/// R-CREATE-TWIN while a held page has no owner publication yet (the
/// launch install): the held file is in no name index, but its file still
/// claims its name, so a new file of that name or day is a twin.
#[test]
fn a_page_held_unindexed_through_the_launch_install_still_refuses_a_twin() {
    let _integration = crate::integration_lock();
    let mut unexpected = Vec::new();
    for (rel, text, id, name, kind) in [
        (
            "pages/2026-11-02.md",
            "title:: 2026-11-03\n\n- notes\n",
            "journals/2026_11_03.md",
            "Nov 3rd, 2026",
            PageKind::Journal,
        ),
        (
            "pages/X.md",
            "title:: Foo\n\n- notes\n",
            "pages/Foo.md",
            "Foo",
            PageKind::Page,
        ),
    ] {
        let root = tempfile::tempdir().unwrap();
        for dir in ["pages", "journals", "logseq"] {
            fs::create_dir_all(root.path().join(dir)).unwrap();
        }
        fs::write(
            root.path().join("logseq/config.edn"),
            "{:preferred-format :markdown}\n",
        )
        .unwrap();
        let store = held_open(root.path());
        let writer = HostWriter::start(&store);
        let (send, mail) = std::sync::mpsc::channel::<tine_pagehost::PageMail>();
        writer.retarget(move |message| {
            let _ = send.send(message);
        });
        let session = serde_json::to_value(writer.window_reloaded()).unwrap()["session"]
            .as_u64()
            .unwrap();
        let id = PageId::from(id);
        let opened_res = writer.open(session, 1, &id, name).unwrap();
        let key = serde_json::to_value(&opened_res).unwrap()["key"]
            .as_str()
            .unwrap()
            .to_owned();
        let wait = |matches: &dyn Fn(&serde_json::Value) -> bool| loop {
            let message = mail.recv_timeout(Duration::from_secs(10)).unwrap();
            let v = serde_json::to_value(&message).unwrap();
            if v["key"].as_str() == Some(key.as_str()) && matches(&v) {
                break v;
            }
        };
        let opened = wait(&|mail| mail["answer"]["id"].as_u64() == Some(1));
        let opened_page = &opened["page"];
        assert_eq!(opened_page["disk"], serde_json::json!({"kind": "no-file"}));
        let opened_version = opened_page["version"].as_u64().unwrap();

        let file = root.path().join(rel);
        fs::write(&file, text).unwrap();
        File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(old())
            .unwrap();
        let listed = pause();
        let installing = pause();
        probes::set_warm_after_first_page_pause(&store, Some(Arc::clone(&listed)));
        probes::set_install_lock_pause(&store, Some(Arc::clone(&installing)));
        go(root.path());
        wait_hook(&listed);
        probes::spell_hold_current(&store, rel);
        release_hook(&listed);
        wait_hook(&installing);
        release_hook(&installing);
        let mut page = doc(name, "second");
        page.kind = kind;
        let refused = writer
            .save(EditKind::ReplacePage, &id, SaveBase::CreateNew, &page)
            .expect_err("a twin of a held page was created");
        let why = format!("{refused:?}");
        assert!(why.contains("Twin") && why.contains(rel), "{rel}: {why}");
        let destination = root.path().join(id.as_str());
        assert!(
            !destination.exists(),
            "{rel}: no second file after CreateNew"
        );

        writer
            .submit(
                session,
                2,
                &key,
                &page,
                opened_version,
                None,
                &[EditKind::SaveBlock],
            )
            .unwrap();
        let answer = wait(&|mail| mail["answer"]["id"].as_u64() == Some(2));
        assert_eq!(
            answer["answer"]["took"],
            serde_json::json!(true),
            "{rel}: typing accepted by host"
        );
        let answer_version = answer["answer"]["version"].as_u64().unwrap();
        writer.save_now(session, std::slice::from_ref(&key));
        let (outcome, ..) = writer.wait_published(
            session,
            &[(key.clone(), answer_version, None)],
            Duration::from_secs(10),
        );
        let twin = if outcome == tine_pagehost::PageOperation::Refused {
            wait(&|mail| mail["notice"]["saveError"] == serde_json::json!(true))["notice"]["twin"]
                .as_str()
                .map(str::to_owned)
        } else {
            None
        };
        let created = destination.exists();
        if (outcome, twin.as_deref(), created)
            != (tine_pagehost::PageOperation::Refused, Some(rel), false)
        {
            unexpected.push((rel, outcome, twin, created));
        }
        assert_eq!(fs::read_to_string(&file).unwrap(), text, "{rel}: untouched");
        drop(writer);
        store.close();
    }
    assert!(unexpected.is_empty(), "typing saves: {unexpected:?}");
}

#[test]
fn an_unexplained_cache_move_during_the_parse_still_rebuilds_correctly() {
    let _integration = crate::integration_lock();
    let root = graph();
    let store = held_open(root.path());
    let writer = HostWriter::start(&store);
    let listed = pause();
    probes::set_warm_after_first_page_pause(&store, Some(Arc::clone(&listed)));
    go(root.path());
    wait_hook(&listed);
    create(&writer, "New", "kept");
    // A move the pass cannot account for path by path (a discarded cache).
    probes::invalidate_cache(&store);
    release_hook(&listed);
    assert_once(&store, "New", "kept");
    assert_eq!(declined_passes(&store), vec!["install_declined".to_owned()]);
    store.close();
}

#[test]
fn a_save_deferred_before_a_launch_checkpoint_loads_declines_the_checkpoint() {
    let _integration = crate::integration_lock();
    let root = graph();
    let dir = tempfile::tempdir().unwrap();
    let checkpoint = dir.path().join("graph.bin");
    let options = || OpenOptions {
        watch: WatchMode::Poll,
        launch_checkpoint: Some(checkpoint.clone()),
        ..Default::default()
    };
    let store = Store::open(root.path(), options()).unwrap().0;
    store.view(tine_store::Purpose::Lookup).unwrap();
    assert!(matches!(
        store.write_checkpoint_now(),
        Some(CheckpointWrite::Written { .. })
    ));
    store.close();
    drop(store);
    fs::write(root.path().join(".tine-test-pause-load"), "").unwrap();
    let store = Arc::new(Store::open(root.path(), options()).unwrap().0);
    let writer = HostWriter::start(&store);
    create(&writer, "New", "before the checkpoint");
    go(root.path());
    // The checkpoint lacks the page and the watcher's baseline carries the
    // save's own stamp, so serving it would hide the page until restart.
    assert_once(&store, "New", "before the checkpoint");
    assert_eq!(
        store.diagnostics()["checkpoint"]["load"]["outcome"],
        "deferred",
        "the diagnostics name why the checkpoint was declined"
    );
    store.close();
}

#[test]
fn early_file_answers_stand_down_while_a_launch_checkpoint_is_served() {
    let _integration = crate::integration_lock();
    let root = graph();
    let dir = tempfile::tempdir().unwrap();
    let checkpoint = dir.path().join("graph.bin");
    let options = || OpenOptions {
        watch: WatchMode::Poll,
        launch_checkpoint: Some(checkpoint.clone()),
        ..Default::default()
    };
    let store = Store::open(root.path(), options()).unwrap().0;
    store.view(tine_store::Purpose::Lookup).unwrap();
    assert!(matches!(
        store.write_checkpoint_now(),
        Some(CheckpointWrite::Written { .. })
    ));
    store.close();
    drop(store);
    let held = root.path().join(".tine-test-pause-launch-diff");
    fs::write(&held, "").unwrap();
    fs::write(root.path().join(".tine-test-pause-load"), "").unwrap();
    let store = Store::open(root.path(), options()).unwrap().0;
    assert!(
        probes::first_view_pending(&store),
        "no view before the checkpoint"
    );
    go(root.path());
    // The served checkpoint answers at once, before the launch diff.
    store.whole_graph().unwrap();
    assert!(probes::is_loading(&store));
    assert!(
        !probes::first_view_pending(&store),
        "the journal-day file lookup must not run beside a served checkpoint"
    );
    let today = tine_config::date::JournalDate::today().title();
    assert!(store
        .page_named(&tine_names::persisted_journal(&today))
        .unwrap()
        .is_none());
    fs::remove_file(&held).unwrap();
    store.close();
}

// Review r1 (subagent-tasks/notes/review-og-loading-own-save.md): R1 and the
// F3 scenarios the contract names.

fn feed_files(feed: &Subscription) -> Vec<(Origin, Vec<(String, ChangeKind)>)> {
    std::iter::from_fn(|| feed.try_recv().unwrap())
        .map(|change| {
            let files = (change.files.iter())
                .map(|(id, kind, _)| (id.as_str().to_owned(), *kind))
                .collect();
            (change.origin, files)
        })
        .collect()
}

fn names_c(changes: &[(Origin, Vec<(String, ChangeKind)>)]) -> Vec<Origin> {
    (changes.iter())
        .filter(|(_, files)| files.iter().any(|(id, _)| id == "pages/C.md"))
        .map(|(origin, _)| *origin)
        .collect()
}

/// R1: a config write during loading publishes a view before Ready; the
/// save deferred before it is published first, so C's own changes keep
/// save order, and neither is announced as an outside write.
#[test]
fn a_config_write_during_loading_keeps_own_changes_in_save_order() {
    let _integration = crate::integration_lock();
    let root = graph();
    let store = held_open(root.path());
    let writer = HostWriter::start(&store);
    let feed = store.subscribe();
    let listed = pause();
    probes::set_warm_after_first_page_pause(&store, Some(Arc::clone(&listed)));
    go(root.path());
    wait_hook(&listed);
    let read = store.page(&PageId::from("pages/C.md")).unwrap();
    let first = edit(&writer, "C", read.rev, "own C");
    let cfg = FileId::from("logseq/config.edn".to_owned());
    let (_, config_rev) = store.read(&cfg, None).unwrap();
    let tx = store.transaction(None).replace(
        &cfg,
        config_rev,
        b"{:preferred-format :markdown :x 1}\n".to_vec(),
    );
    assert!(matches!(tx.commit(), TxOutcome::Committed { .. }));
    let second = edit(&writer, "C", first.clone(), "own C two");
    release_hook(&listed);
    assert_once(&store, "C", "own C two");
    std::thread::sleep(Duration::from_millis(200));
    let c: Vec<_> = std::iter::from_fn(|| feed.try_recv().unwrap())
        .filter_map(|change| {
            let rev = (change.files.iter())
                .find(|(id, _, _)| id.as_str() == "pages/C.md")
                .map(|(_, _, rev)| rev.clone())?;
            Some((change.origin, rev))
        })
        .collect();
    assert_eq!(
        c,
        [(Origin::Own, Some(first)), (Origin::Own, Some(second))],
        "C's own changes in save order, none announced as outside"
    );
    store.close();
}

/// F3: a trash during the parse, after it read the page, is gone from the
/// first view, and the own delete is not announced as an outside write.
#[test]
fn a_trash_after_the_parse_read_the_page_is_gone_from_the_first_view() {
    let _integration = crate::integration_lock();
    let root = graph();
    let store = held_open(root.path());
    let writer = HostWriter::start(&store);
    let feed = store.subscribe();
    let listed = pause();
    probes::set_warm_after_first_page_pause(&store, Some(Arc::clone(&listed)));
    go(root.path());
    wait_hook(&listed);
    for name in ["A", "B", "C", "D", "E"] {
        let read = store
            .page(&PageId::from(format!("pages/{name}.md").as_str()))
            .unwrap();
        let mut tx = store.page_plan(Some(EditKind::DeletePage));
        tx.trash(
            &FileId::from(format!("pages/{name}.md")),
            read.rev,
            TrashIf::Any,
        );
        writer.apply(tx.plan().unwrap()).unwrap();
    }
    release_hook(&listed);
    let view = store.whole_graph().unwrap();
    let names: Vec<_> = view
        .corpus(None, false)
        .pages
        .iter()
        .map(|p| p.name.clone())
        .collect();
    for name in ["A", "B", "C", "D", "E"] {
        assert!(
            !names.iter().any(|n| n.eq_ignore_ascii_case(name)),
            "{name} resurrected: {names:?}"
        );
    }
    let got = feed_files(&feed);
    assert!(
        !got.iter().any(
            |(o, f)| *o == Origin::External && f.iter().any(|(id, _)| id.starts_with("pages/"))
        ),
        "own delete announced as outside: {got:?}"
    );
    store.close();
}

/// F3: a rename during the parse, after it read the page: the first view
/// holds the new name once and not the old one.
#[test]
fn a_rename_after_the_parse_read_the_page_holds_the_new_name_once() {
    let _integration = crate::integration_lock();
    let root = graph();
    let store = held_open(root.path());
    let writer = HostWriter::start(&store);
    let listed = pause();
    probes::set_warm_after_first_page_pause(&store, Some(Arc::clone(&listed)));
    go(root.path());
    wait_hook(&listed);
    for name in ["A", "B", "C", "D", "E"] {
        let read = store
            .page(&PageId::from(format!("pages/{name}.md").as_str()))
            .unwrap();
        let mut tx = store.page_plan(Some(EditKind::RenamePage));
        tx.move_file(
            &FileId::from(format!("pages/{name}.md")),
            read.rev,
            &FileId::from(format!("pages/{name}2.md")),
            None,
        );
        writer.apply(tx.plan().unwrap()).unwrap();
    }
    release_hook(&listed);
    let view = store.whole_graph().unwrap();
    let names: Vec<_> = view
        .corpus(None, false)
        .pages
        .iter()
        .map(|p| p.name.to_lowercase())
        .collect();
    for name in ["a", "b", "c", "d", "e"] {
        assert!(
            !names.contains(&name.to_string()),
            "{name} resurrected: {names:?}"
        );
        assert_eq!(
            names.iter().filter(|n| **n == format!("{name}2")).count(),
            1,
            "{names:?}"
        );
    }
    store.close();
}

/// F3: an outside writer (an editor, sync delivery) after a deferred own
/// save: the outside bytes win and are announced as outside.
#[test]
fn an_outside_write_after_a_deferred_save_is_kept_and_announced() {
    let _integration = crate::integration_lock();
    let root = graph();
    let store = held_open(root.path());
    let writer = HostWriter::start(&store);
    let feed = store.subscribe();
    let listed = pause();
    probes::set_warm_after_first_page_pause(&store, Some(Arc::clone(&listed)));
    go(root.path());
    wait_hook(&listed);
    let read = store.page(&PageId::from("pages/C.md")).unwrap();
    edit(&writer, "C", read.rev, "own C");
    std::thread::sleep(Duration::from_millis(30));
    fs::write(root.path().join("pages/C.md"), "- outside C longer bytes\n").unwrap();
    release_hook(&listed);
    assert_once(&store, "C", "outside C");
    std::thread::sleep(Duration::from_millis(200));
    let got = feed_files(&feed);
    assert!(
        names_c(&got).contains(&Origin::External),
        "the outside write was swallowed: {got:?}"
    );
    store.close();
}

/// F3: closing with saves still deferred loses nothing: the bytes are on
/// disk and the next open's first view holds them.
#[test]
fn closing_with_deferred_saves_then_reopening_keeps_them() {
    let _integration = crate::integration_lock();
    let root = graph();
    let store = held_open(root.path());
    let writer = HostWriter::start(&store);
    create(&writer, "New", "durable");
    store.close();
    drop(store);
    let _ = fs::remove_file(root.path().join(".tine-test-pause-load"));
    let (store, _, _) = Store::open(root.path(), Default::default()).unwrap();
    assert_once(&store, "New", "durable");
    store.close();
}

/// Hold and release `pages/A.md` while the graph loads, as a page host does
/// for a click into a block at first paint and Escape (card hB0p3s): open
/// (`hold_current`) and close (`release_hold`), each in its own writer
/// section followed by the transition's publication.
fn open_and_close_a(store: &Store) {
    probes::spell_hold_current(store, "pages/A.md");
    probes::release_hold_under_writer(store, "pages/A.md");
}

#[test]
fn a_page_opened_and_closed_while_loading_builds_no_graph_under_the_writer() {
    let _integration = crate::integration_lock();
    let root = graph();
    let store = held_open(root.path());
    let feed = store.subscribe();
    open_and_close_a(&store);
    assert!(
        !probes::cache_built(&store) && on_demand_builds(&store) == 0,
        "card hB0p3s: the release's reread published at once, building the whole graph \
         under the writer while the graph loaded (on a 10k graph a click at first paint \
         then Escape made Ready ~1 s later than a cold launch); it waits for the first view"
    );
    go(root.path());
    assert_once(&store, "A", "old A");
    assert_eq!(declined_passes(&store), Vec::<String>::new());
    assert_eq!(on_demand_builds(&store), 0);
    assert_eq!(probes::warm_passes(&store), 1);
    let ready = feed.recv().unwrap();
    assert_eq!(ready.origin, Origin::External, "the first view comes first");
    assert!(
        !probes::watch_holds(&store, &root.path().join("pages/A.md")),
        "the page is back with the watcher"
    );
    store.close();
}

#[test]
fn a_page_opened_and_closed_before_a_launch_checkpoint_loads_costs_no_decode() {
    let _integration = crate::integration_lock();
    let root = graph();
    let dir = tempfile::tempdir().unwrap();
    let checkpoint = dir.path().join("graph.bin");
    let options = || OpenOptions {
        watch: WatchMode::Poll,
        launch_checkpoint: Some(checkpoint.clone()),
        ..Default::default()
    };
    let store = Store::open(root.path(), options()).unwrap().0;
    store.view(tine_store::Purpose::Lookup).unwrap();
    assert!(matches!(
        store.write_checkpoint_now(),
        Some(CheckpointWrite::Written { .. })
    ));
    store.close();
    drop(store);
    let store = held_open_with(root.path(), options());
    open_and_close_a(&store);
    go(root.path());
    assert_once(&store, "A", "old A");
    let load = &store.diagnostics()["checkpoint"]["load"];
    assert_eq!(
        load["outcome"], "deferred",
        "card hB0p3s: the release published the first generation with an on-demand \
         build under the writer, so the checkpoint was declined `published` after it \
         waited for that build"
    );
    assert_eq!(
        load["bytes"], 0,
        "card hB0p3s: a launch whose checkpoint is already declined must not read and \
         decode it (about 1 s on a 10k graph) before the cold build"
    );
    assert_eq!(on_demand_builds(&store), 0);
    assert_eq!(declined_passes(&store), Vec::<String>::new());
    assert_eq!(probes::warm_passes(&store), 1);
    store.close();
}

/// A config write during loading publishes at once. With no snapshot yet and
/// a full index build that panics, the publication is contained and leaves no
/// snapshot: the write's answer must not need one (it unwrapped, poisoning
/// the writer).
#[test]
fn a_config_write_during_loading_whose_index_build_panics_keeps_the_writer() {
    let _integration = crate::integration_lock();
    let root = graph();
    let store = held_open(root.path());
    let listed = pause();
    probes::set_warm_after_first_page_pause(&store, Some(Arc::clone(&listed)));
    go(root.path());
    wait_hook(&listed);
    let canonical = fs::canonicalize(root.path()).unwrap();
    probes::push_full_index_panic_root(canonical.clone());
    let config = FileId::from("logseq/config.edn".to_owned());
    let (_, config_rev) = store.read(&config, None).unwrap();
    let committed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let tx = store.transaction(None).replace(
            &config,
            config_rev,
            b"{:preferred-format :markdown :x 1}\n".to_vec(),
        );
        tx.commit()
    }));
    probes::remove_full_index_panic_root(&canonical);
    let poisoned = probes::writer_is_poisoned(&store);
    release_hook(&listed);
    if poisoned {
        std::mem::forget(store); // Dropping a poisoned store aborts the run.
        panic!("the panic poisoned the writer");
    }
    assert!(committed.is_ok(), "the write's answer must not unwind");
    assert_eq!(
        fs::read(root.path().join("logseq/config.edn")).unwrap(),
        b"{:preferred-format :markdown :x 1}\n",
        "the guarded write landed"
    );
    assert!(store.refresh(Depth::Stamps).is_ok(), "a retry recovers it");
    assert!(store.whole_graph().is_ok());
    store.close();
}
