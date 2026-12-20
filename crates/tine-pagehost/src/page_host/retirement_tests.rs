use super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};
use tine_store::test_host_probes::{self as probes, retirement};

const HELD: &str = "pages/b.md";

#[test]
fn a_contained_command_publishes_before_resuming_its_panic() {
    let mut live = Live::new(&[(HELD, "- bee\n")]);
    let store = &live.store;
    store.stop_watcher_for_tests();
    live.host.try_register(HELD, &PageId::from(HELD)).unwrap();
    let changes = store.subscribe();
    let path = live.root.join(HELD);
    let (caught, paused) = mpsc::channel();
    let (resume, wait) = mpsc::channel();
    let shared = live.host.driver.shared.clone();
    std::thread::scope(|scope| {
        let caller = scope.spawn(move || {
            shared.call_writer(store, move |writing, _| {
                writing.hold_observed(HELD.into(), None);
                retirement::PAUSE.set(Some((caught, wait)));
                panic!("contained work");
            })
        });
        paused.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(matches!(
            store.host_seam().try_writing(),
            Err(err) if !tine_store::test_host_probes::no_section_is_poisoned(&err)
        ));
        assert!(probes::has_retired(store) && probes::snapshot_knows(store, &path));
        assert!(changes.try_recv().unwrap().is_none());
        resume.send(()).unwrap();
        assert!(matches!(caller.join().unwrap(), Err(Unanswered::Ended)));
    });
    let panic = catch_unwind(AssertUnwindSafe(|| live.host.driver.join())).unwrap_err();
    assert_eq!(panic.downcast_ref::<&str>(), Some(&"contained work"));
    assert!(!probes::snapshot_knows(store, &path));
    assert!(!probes::has_retired(store));
    assert_eq!(
        probes::rev_u64(changes.try_recv().unwrap().unwrap().graph_rev),
        probes::rev_u64(changes.start_rev()) + 1
    );
    assert!(store.host_seam().try_writing().is_ok());
}

#[test]
fn retirement_faults_preserve_pending_input() {
    for early in [false, true] {
        for phase in [
            retirement::BeforeDrain,
            retirement::Drained,
            retirement::Installed,
        ] {
            assert_eq!(
                reopen_after_panic(early, Some(phase), false),
                text("- pending\n")
            );
        }
    }
}

#[test]
fn early_publication_and_work_panics_recover_the_same_buffer_after_a_newer_edit() {
    let work = reopen_after_panic(true, None, true);
    let early = reopen_after_panic(true, Some(retirement::BeforeDrain), true);
    assert_eq!(early, work);
}

fn reopen_after_panic(early: bool, phase: Option<retirement::Phase>, edit_again: bool) -> Text {
    let mut live = Live::new(&[("pages/a.md", "- original\n"), (HELD, "- bee\n")]);
    let store = &live.store;
    store.stop_watcher_for_tests();
    live.host.try_register(HELD, &PageId::from(HELD)).unwrap();
    let (key, opened) = live.open("pages/a.md");
    let id = live
        .submit(&key, "- landed\n", opened.version, None)
        .unwrap();
    let saved = live.answer(&key, id).page.unwrap();
    live.until_indexed(&key, "- landed\n");
    let path = live.root.join(&key);
    let landed = fs::read(&path).unwrap();
    assert_eq!(landed, b"- landed\n");
    live.faults(Phase::PageTemp, 100);
    let id = live
        .submit(&key, "- pending\n", saved.version, None)
        .unwrap();
    let pending = live.answer(&key, id);
    assert!(pending.answer.unwrap().took);
    let version = pending.page.unwrap().version;
    live.until_recoverable(&[(key.clone(), version)]);
    assert!(!live.drafts().is_empty());
    if edit_again {
        // Keep the durable draft fixed even if the driver gets another draft turn.
        live.faults(Phase::DraftTemp, 100);
        let latest = "- pending and still typing\n";
        let id = live.submit(&key, latest, version, None).unwrap();
        let reply = live.answer(&key, id);
        assert!(reply.answer.unwrap().took);
        assert!(reply.page.unwrap().risk);
    }

    let reply = live
        .host
        .driver
        .shared
        .call_writer(store, move |writing, _| {
            writing.hold_observed(HELD.into(), None);
            let Some(phase) = phase else {
                panic!("writer work")
            };
            retirement::PANIC.set(Some(phase));
            if !early {
                // Skip the answer so the first publication is in Drop.
                panic!("work panic displaced by the end fault");
            }
        });
    assert!(matches!(reply, Err(Unanswered::Ended)));
    let panic = catch_unwind(AssertUnwindSafe(|| live.host.driver.join())).unwrap_err();
    if let Some(phase) = phase {
        assert_eq!(panic.downcast_ref::<retirement::Phase>(), Some(&phase));
    } else {
        assert_eq!(panic.downcast_ref::<&str>(), Some(&"writer work"));
    }
    assert_eq!(fs::read(&path).unwrap(), landed);
    assert_eq!(
        probes::has_retired(store),
        !early && phase == Some(retirement::BeforeDrain)
    );
    assert_eq!(
        probes::snapshot_knows(store, &live.root.join(HELD)),
        phase == Some(retirement::Drained) || (!early && phase == Some(retirement::BeforeDrain))
    );
    if early {
        assert!(store.host_seam().try_writing().is_ok());
    } else {
        assert!(matches!(
            store.host_seam().try_writing(),
            Err(err) if tine_store::test_host_probes::no_section_is_poisoned(&err)
        ));
        assert!(catch_unwind(AssertUnwindSafe(|| store.host_seam().writing(false))).is_err());
        assert!(catch_unwind(AssertUnwindSafe(|| probes::writing_by(
            store,
            tine_base::clock::Instant::now()
        )))
        .is_err());
    }
    let app = live.app();
    drop(live.host);
    assert!(!probes::watch_holds(store, &path));
    store.close();
    assert!(probes::is_closed(store));
    assert_eq!(
        matches!(
            store.host_seam().try_writing(),
            Err(err) if tine_store::test_host_probes::no_section_is_poisoned(&err)
        ),
        !early
    );
    assert_eq!(fs::read(&path).unwrap(), landed);
    let reopened = Arc::new(Store::open(&live.root, Default::default()).unwrap().0);
    let host = PageHost::start_for_tests(&reopened, &app).unwrap();
    let recovered = host.driver.shared.state_for_tests().progress.host.pages[&key]
        .buf
        .clone();
    host.stop();
    recovered
}
