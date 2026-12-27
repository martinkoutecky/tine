//! A feature's planned write as one host operation (host-only-writer P2,
//! DESIGN §3.1), against a real Store.
use super::super::apply::ApplyRefusal;
use super::*;
use tine_engine::{HostEffect as Effect, HostExpected as Expected, HostOp};
use tine_names::PageKind;

#[test]
fn gh964_owner_write_then_typing_on_the_previous_version_preserves_both_sides() {
    let before = "- user\n- agent\n";
    let cli = "- user\n- agent changed\n";
    let typed = "- user typed\n- agent\n";
    let live = Live::new(&[("pages/a.md", before)]);
    let (key, opened) = live.open("pages/a.md");
    let page = PageId::from(key.clone());
    live.host.flush_input(&[page.clone()]).unwrap();
    live.host
        .apply(op(
            vec![(
                &key,
                Effect::Write(bytes(cli)),
                Expected::Bytes(bytes(before)),
            )],
            Input::Flush,
        ))
        .unwrap();
    assert_eq!(live.disk(&key), cli);
    // The window has not consumed the owner's push. Its next input still
    // belongs to the version the successful flush left in that window, which
    // the host says; then it comes with the text it was typed on.
    let id = live.submit(&key, typed, opened.version, None).unwrap();
    let refused = live.answer(&key, id).answer.unwrap();
    let reason = Refusal::Behind;
    assert_eq!(refused.outcome, AnswerOutcome::Refused { reason });
    let id = live.submit_from(&key, typed, before);
    assert!(live.answer(&key, id).answer.unwrap().took);
    live.host.flush_input(&[page]).unwrap();
    assert_eq!(live.disk(&key), "- user typed\n- agent changed\n");
    live.host.stop();
}

#[test]
fn gh964_large_page_typing_without_cli_publishes() {
    let before: String = (0..10_900)
        .map(|i| format!("- synthetic block {i:05} with ordinary note text here\n"))
        .collect();
    assert!(before.len() >= 548_000);
    let live = Live::new(&[("pages/a.md", &before)]);
    let (key, page) = live.open("pages/a.md");
    let typed = before.replacen("synthetic block 00000", "typed block 00000", 1);
    let id = live.submit(&key, &typed, page.version, None).unwrap();
    let mail = live.answer(&key, id);
    assert!(!mail.page.unwrap().conflict);
    live.host.flush_input(&[PageId::from(key.clone())]).unwrap();
    assert_eq!(live.disk(&key), typed);
    live.host.stop();
}

/// GH #964, the reporter's loop: a letter every 150 ms in one block while the
/// command line edits 120 others of a page of 2,500, reading the page again
/// once when it moved under it, as `tine edit` does. No edit is refused and
/// nothing asks.
#[test]
fn gh964_typing_beside_a_loop_of_edits_loses_neither() {
    // The page has 125 times as many blocks: 20 for the page of the report.
    let every = std::env::var("TINE_LOOP_EVERY").map_or(2, |n| n.parse().unwrap());
    let blocks = |typed: &str, edits: usize| -> String {
        let block = |n| match n {
            0 => format!("- block 0 of the page{typed}\n"),
            n if n % every == 0 && n / every <= edits => format!("- block {n} edited\n"),
            n => format!("- block {n} of the page\n"),
        };
        (0..125 * every).map(block).collect()
    };
    let live = Live::new(&[("pages/a.md", &blocks("", 0))]);
    let (key, opened) = live.open("pages/a.md");
    let page = PageId::from(key.clone());
    let done = std::sync::atomic::AtomicBool::new(false);
    let (host, file) = (&live.host, live.root.join(&key));
    let (typed, slowest) = std::thread::scope(|scope| {
        let edits = scope.spawn(|| {
            let mut slowest = Duration::ZERO;
            for n in 1..=120 {
                let start = Instant::now();
                let mut again = [true, false].into_iter();
                loop {
                    host.flush_input(&[page.clone()]).unwrap();
                    let old = fs::read_to_string(&file).unwrap();
                    let (was, now) = (
                        format!("- block {} of the page\n", n * every),
                        format!("- block {} edited\n", n * every),
                    );
                    let new = old.replacen(&was, &now, 1);
                    assert_ne!(new, old, "{was}");
                    let write = Effect::Write(bytes(&new));
                    let write = vec![(&*key, write, Expected::Bytes(bytes(&old)))];
                    match host.apply(op(write, Input::Flush)) {
                        Err(ApplyRefusal::Changed) if again.next().unwrap() => {}
                        applied => break applied.map(|_| ()).unwrap(),
                    }
                }
                slowest = slowest.max(start.elapsed());
            }
            done.store(true, std::sync::atomic::Ordering::Release);
            slowest
        });
        // The window never hears of an edit: each letter is typed on its text
        // before it, which has none of them.
        let (mut typed, mut shown) = (String::new(), live.dto(&key, &blocks("", 0)));
        let id = live.submit_dto_from(&key, &shown, &shown);
        assert!(
            live.answer(&key, id).answer.unwrap().took,
            "{}",
            opened.version
        );
        while !done.load(std::sync::atomic::Ordering::Acquire) && !edits.is_finished() {
            typed.push(char::from(b'a' + (typed.len() % 26) as u8));
            let mut next = live.dto(&key, &blocks(&typed, 0));
            for (now, was) in next.blocks.iter_mut().zip(&shown.blocks) {
                now.id.clone_from(&was.id);
            }
            let id = live.submit_dto_from(&key, &next, &shown);
            assert!(live.answer(&key, id).answer.unwrap().took);
            shown = next;
            std::thread::sleep(Duration::from_millis(150));
        }
        (typed, edits.join().unwrap())
    });
    println!("{} letters, the slowest edit {slowest:?}", typed.len());
    live.host.flush_input(&[page]).unwrap();
    live.until_disk(&key, &blocks(&typed, 120));
    live.host.stop();
}

#[test]
fn a_spelling_move_publishes_once_before_success_or_sync_error() {
    for fail_sync in [false, cfg!(unix)] {
        let live = Live::new(&[("pages/old.md", "- old\n")]);
        live.store.stop_watcher_for_tests();
        let (key, _) = live.open("pages/old.md");
        let changes = live.store.subscribe();
        if fail_sync {
            live.store
                .inject_fault(tine_store::FaultPoint::DirectorySyncIo);
        }
        let dst = PageId::from("pages/Old.md");
        let reply = live.host.move_spelling(
            PageId::from("pages/old.md"),
            dst.clone(),
            key,
            bytes("- old\n"),
            tine_store::test_host_probes::empty_host_view(),
            None,
        );
        let view = live.store.whole_graph().unwrap();
        assert_eq!(
            tine_store::test_host_probes::rev_u64(view.rev()),
            tine_store::test_host_probes::rev_u64(changes.start_rev()) + 1
        );
        assert_eq!(
            view.resolve(&tine_names::persisted("old", PageKind::Page))
                .claimant(),
            Some(&dst)
        );
        if fail_sync {
            assert_eq!(reply, Err(ApplyRefusal::Uncertain));
        } else {
            assert_eq!(reply, Ok(view.rev()));
        }
        assert_eq!(changes.try_recv().unwrap().unwrap().graph_rev, view.rev());
        assert!(changes.try_recv().unwrap().is_none());
        live.host.stop();
    }
}

/// Replacement for a_request_queued_before_a_spelling_move_applies_to_the_same_page_after_it:
/// the driver refuses unsaved input rather than handing it to an external writer.
#[test]
fn a_spelling_move_with_pending_input_is_refused_and_preserves_input_and_spelling() {
    let live = Live::new(&[("pages/old.md", "- old\n")]);
    let src = PageId::from("pages/old.md");
    let dst = PageId::from("pages/Old.md");
    let (key, page) = live.open(src.as_str());
    let pause = live.host.pause_for_tests(&[src.clone()]);
    let id = live
        .submit(&key, "- pending\n", page.version, None)
        .unwrap();
    assert_eq!(
        live.host.move_spelling(
            src.clone(),
            dst,
            key.clone(),
            bytes("- old\n"),
            tine_store::test_host_probes::empty_host_view(),
            None,
        ),
        Err(unsaved_at(src.clone()))
    );
    assert_eq!(live.host.spelling(&key), src);
    assert_eq!(live.disk(&key), "- old\n");
    assert_eq!(
        fs::read_dir(live.root.join("pages"))
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect::<Vec<_>>(),
        [std::ffi::OsString::from("old.md")]
    );
    drop(pause);
    live.answer(&key, id);
    live.until_disk("pages/old.md", "- pending\n");
    assert_eq!(live.host.spelling(&key).as_str(), "pages/old.md");
    live.host.stop();
}

#[path = "binding_delete_tests.rs"]
mod delete_tests;
#[path = "binding_l8_tests.rs"]
mod l8_tests;

#[test]
fn review_binding_reports_unsaved_for_settled_dirty_input() {
    let live = Live::new(&[("pages/a.md", "- one\n")]);
    let (key, _page) = live.open("pages/a.md");
    live.pause(true);
    live.host.driver.shared.with_state_for_tests(|state| {
        state.progress.with_host(|host| {
            // Freeze the valid post-submit page shape before the automatic save,
            // and reconcile the production progress bookkeeping at its boundary.
            host.version += 1;
            let page = host.pages.get_mut(&key).unwrap();
            page.buf = Some(bytes("- typed\n"));
            page.typed = true;
            page.version = host.version;
            host.mark(&key);
            assert!(!host.pages[&key].clean());
            assert!(matches!(
                host.logical(&key),
                crate::page_host::Logical::Settled(_)
            ));
        });
    });
    let result = live.host.apply(op(
        vec![(
            "pages/a.md",
            Effect::Write(bytes("- planned\n")),
            Expected::Bytes(bytes("- typed\n")),
        )],
        Input::Refuse,
    ));
    assert_eq!(result, Err(unsaved_at(PageId::from("pages/a.md"))));
    live.host.stop();
}

fn bytes(text: &str) -> Arc<[u8]> {
    Arc::from(text.as_bytes())
}

fn unsaved_at(page: PageId) -> ApplyRefusal {
    ApplyRefusal::Unsaved {
        participant: page.clone(),
        spelling: page,
    }
}

/// R6: page failures use the actual host, whose guarantee is retained input
/// and recoverable deletion, rather than transaction-wide rollback. Keep the
/// independent live/fresh oracle before and after retry and a cold relaunch.
#[test]
fn page_operation_failures_retain_input_and_fresh_indexes_through_relaunch() {
    use crate::test_transactions::conformance_f3::fresh;
    for (action, phase) in [
        ("create", Phase::PageTemp),
        ("create", Phase::PageRename),
        ("replace", Phase::PageTemp),
        ("replace", Phase::PageRename),
        ("move", Phase::PageTemp),
        ("move", Phase::PageRename),
        ("move", Phase::TrashMove),
        ("delete", Phase::TrashMove),
    ] {
        let live = Live::new(&[("pages/A.md", "- original [[Shared]]\n")]);
        let source = PageId::from("pages/A.md");
        let destination = PageId::from("pages/B.md");
        let rev = live.store.read(&source.file(), None).unwrap().1;
        let mut plan = live.store.page_plan(Some(EditKind::ReplacePage));
        match action {
            "create" => {
                plan.create(
                    &destination.file(),
                    tine_engine::Content::Bytes(b"- created [[Shared]]\n".to_vec()),
                );
            }
            "replace" => {
                plan.replace_page_bytes(&source, rev, b"- replacement [[Shared]]\n".to_vec());
            }
            "move" => {
                plan.move_file(&source.file(), rev, &destination.file(), None);
            }
            "delete" => {
                plan.trash(&source.file(), rev, tine_engine::TrashIf::Any);
            }
            _ => unreachable!(),
        }
        let planned = plan.plan().unwrap();
        let effects = planned.pages.clone();
        let at = format!("{action}/{phase:?}");
        fresh(&live.store, &live.root, &["Shared"], &at);
        live.faults(phase, 10_000);
        let outcome = live.host.apply(planned);
        assert!(
            matches!(
                outcome,
                Err(ApplyRefusal::Unwritten(_) | ApplyRefusal::Uncertain)
            ),
            "{at}: {outcome:?}"
        );
        // Failed creates and replaces leave the original untouched. The move
        // may already have published its receiver before source trash fails.
        assert_eq!(
            live.disk(source.as_str()),
            "- original [[Shared]]\n",
            "{at}"
        );
        if action != "move" || phase != Phase::TrashMove {
            assert!(!live.root.join(destination.as_str()).exists(), "{at}");
        } else {
            assert_eq!(live.disk(destination.as_str()), "- original [[Shared]]\n");
        }
        for (page, effect, _) in &effects {
            let expected = match effect {
                Effect::Write(bytes) => Some(bytes.clone()),
                Effect::Delete => None,
            };
            assert_eq!(
                live.host.read(page).unwrap().bytes,
                expected,
                "{at}: {page:?}"
            );
        }
        fresh(&live.store, &live.root, &["Shared"], &at);
        let app = live.app();
        let Live {
            host,
            store,
            root,
            _dir,
            ..
        } = live;
        drop(host);
        store.close();
        let cold = Arc::new(Store::open(&root, Default::default()).unwrap().0);
        fresh(&cold, &root, &["Shared"], &format!("cold {at}"));
        let host = PageHost::start_for_tests(&cold, &app).unwrap();
        for (index, (page, _, _)) in effects.iter().enumerate() {
            host.open(host.session(), index as u64 + 1, page).unwrap();
        }
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let complete = effects.iter().all(|(page, effect, _)| match effect {
                Effect::Write(bytes) => {
                    host.read(page).unwrap().bytes.as_deref() == Some(bytes.as_ref())
                }
                Effect::Delete => host.read(page).unwrap().bytes.is_none(),
            });
            let indexed = host.driver.shared.with_state_for_tests(|state| {
                effects
                    .iter()
                    .all(|(page, _, _)| state.book.index.contains_key(page.as_str()))
            });
            if complete && indexed {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "lost admitted input after relaunch: {at}"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        fresh(&cold, &root, &["Shared"], &format!("relaunched {at}"));
        if matches!(action, "move" | "delete") && !root.join(source.as_str()).exists() {
            let trash = root.join("logseq/.recycle");
            assert!(
                crate::test_transactions::conformance_f3::collect(&trash)
                    .values()
                    .any(|bytes| bytes == b"- original [[Shared]]\n"),
                "{at}"
            );
        }
        drop(host);
        cold.close();
        drop(_dir);
    }
}

#[test]
fn an_uncertain_admitted_apply_records_its_later_publication() {
    let live = Live::new(&[("pages/a.md", "- old\n")]);
    let sink = Arc::new(Mutex::new(BTreeSet::new()));
    let mut planned = op(
        vec![(
            "pages/a.md",
            Effect::Write(bytes("- pulled\n")),
            Expected::Bytes(bytes("- old\n")),
        )],
        Input::Refuse,
    );
    planned.publications = Some(sink.clone());
    // Pause the real draft worker after admission until settle's production
    // deadline expires. No fabricated receipt or reply stands in for it.
    live.pause(true);
    assert_eq!(live.host.apply(planned), Err(ApplyRefusal::Uncertain));
    assert!(sink.lock().unwrap().is_empty());
    assert_eq!(live.disk("pages/a.md"), "- old\n");
    live.pause(false);
    live.until_disk("pages/a.md", "- pulled\n");
    // The same driver transition records the sink before exposing the file
    // to a later command; synchronize with that driver before checking it.
    live.host.driver.shared.with_state_for_tests(|_| ());
    assert_eq!(
        *sink.lock().unwrap(),
        BTreeSet::from([PageId::from("pages/a.md")])
    );
    live.host.stop();
}

#[test]
fn a_window_save_back_to_h_does_not_erase_the_publication_receipt() {
    let live = Live::new(&[("pages/a.md", "- old\n")]);
    let sink = Arc::new(Mutex::new(BTreeSet::new()));
    let mut planned = op(
        vec![(
            "pages/a.md",
            Effect::Write(bytes("- pulled\n")),
            Expected::Bytes(bytes("- old\n")),
        )],
        Input::Refuse,
    );
    planned.publications = Some(sink.clone());
    assert_eq!(live.host.apply(planned), Ok(()));
    let (key, page) = live.open("pages/a.md");
    let request = live.submit(&key, "- old\n", page.version, None).unwrap();
    live.answer(&key, request);
    live.until_disk("pages/a.md", "- old\n");
    assert_eq!(
        *sink.lock().unwrap(),
        BTreeSet::from([PageId::from("pages/a.md")])
    );
    live.host.stop();
}

fn op(pages: Vec<(&str, Effect, Expected)>, policy: Input) -> HostOp {
    tine_engine::test_host_probes::host_op(
        pages
            .into_iter()
            .map(|(page, effect, expected)| (PageId::from(page), effect, expected))
            .collect(),
        vec![EditKind::InsertBlocks],
        policy,
    )
}

#[test]
fn selection_refuses_changed_unsaved_and_new_unindexed_referrers() {
    for newly_held in [false, true] {
        let live = Live::new(&[("pages/a.md", "- old\n")]);
        let empty = live.host.inputs().unwrap();
        let (key, page) = live.open("pages/unindexed.md");
        live.faults(super::super::io::Phase::PageTemp, 10_000);
        let id = live
            .submit(&key, "- already [[New]]\n", page.version, None)
            .unwrap();
        let version = live.answer(&key, id).answer.unwrap().version;
        let inputs = if newly_held {
            empty
        } else {
            live.host.inputs().unwrap()
        };
        let id = live.submit(&key, "- now [[Old]]\n", version, None).unwrap();
        live.answer(&key, id);
        let planned = op(
            vec![(
                "pages/a.md",
                Effect::Write(bytes("- renamed\n")),
                Expected::Bytes(bytes("- old\n")),
            )],
            Input::Refuse,
        );
        assert_eq!(
            live.host.apply_with_inputs(planned, Some(inputs)),
            Err(ApplyRefusal::Changed),
            "newly held: {newly_held}"
        );
        assert_eq!(live.disk("pages/a.md"), "- old\n");
        assert!(!live.root.join("pages/unindexed.md").exists());
        live.host.stop();
    }
}

#[test]
fn a_flush_that_saves_input_invalidates_its_selection_witness() {
    let live = Live::new(&[("pages/a.md", "- old\n")]);
    let (key, page) = live.open("pages/a.md");
    live.faults(super::super::io::Phase::PageTemp, 10_000);
    let id = live.submit(&key, "- typed\n", page.version, None).unwrap();
    live.answer(&key, id);
    let before = live.host.inputs().unwrap();
    live.host
        .driver
        .shared
        .with_state_for_tests(|state| state.progress.host.fs.faults.clear());
    live.host
        .flush_input(&[PageId::from("pages/a.md")])
        .unwrap();
    assert_ne!(live.host.inputs().unwrap(), before);
    assert!(!live
        .host
        .driver
        .shared
        .read(move |state| before.current(&state.progress.host))
        .unwrap());
    live.host.stop();
}

// The preflight bound is exercised by rename::a_rename_or_delete_under_a_held_path_lock_is_bounded,
// whose fixture now plans through PagePlan before applying the HostOp.

/// A save's directory sync precedes its index delivery. A merge cannot
/// report success while that delivery is failing (or waiting for the writer).
#[test]
fn a_merge_waits_for_its_deleted_sources_index_publication() {
    let source = "pages/MiXeD1.md";
    let destination = "pages/Next Space1.md";
    let live = Live::new(&[(source, "- source\n"), (destination, "- kept\n")]);
    live.store.stop_watcher_for_tests();
    let mut planned = op(
        vec![
            (source, Effect::Delete, Expected::Bytes(bytes("- source\n"))),
            (
                destination,
                Effect::Write(bytes("- kept\n- source\n")),
                Expected::Bytes(bytes("- kept\n")),
            ),
        ],
        Input::Refuse,
    );
    planned.moves = vec![(PageId::from(destination), PageId::from(source))];
    live.index_faults(10_000);
    std::thread::scope(|scope| {
        let host = &live.host;
        let (sent, received) = mpsc::channel();
        scope.spawn(move || sent.send(host.apply(planned)).unwrap());
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let synced = live
                .host
                .driver
                .shared
                .read(|state| {
                    state
                        .book
                        .retry
                        .get("pages/MiXeD1.md")
                        .is_some_and(|retry| {
                            retry.publication.bytes.is_none() && retry.publication.own.is_some()
                        })
                })
                .unwrap();
            if synced {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "the merge never synced its files"
            );
            std::thread::yield_now();
        }
        assert!(!live.root.join(source).exists(), "the bytes already merged");
        assert!(
            live.store
                .whole_graph()
                .unwrap()
                .corpus(None, false)
                .pages
                .iter()
                .any(|p| p.name == "MiXeD1"),
            "the index delivery is still pending"
        );
        let early = received.recv_timeout(Duration::from_millis(300));
        // Release the fault before asserting, so a failed test can join its caller.
        live.index_faults(0);
        assert!(
            matches!(early, Err(mpsc::RecvTimeoutError::Timeout)),
            "merge returned before its index publication: {early:?}"
        );
        assert_eq!(
            received.recv_timeout(Duration::from_secs(5)).unwrap(),
            Ok(())
        );
    });
    let view = live.store.whole_graph().unwrap();
    let corpus = view.corpus(None, false);
    assert!(!corpus.pages.iter().any(|p| p.name == "MiXeD1"));
    assert_eq!(
        corpus
            .pages
            .iter()
            .find(|p| p.name == "Next Space1")
            .unwrap()
            .document
            .roots
            .len(),
        2
    );
    live.host.stop();
}

/// The ordinary writer-contention branch needs no index error: the driver
/// revisits the caller while the completed save's delivery is deferred.
#[test]
fn a_delete_waits_for_its_index_while_the_store_writer_is_busy() {
    let source = "pages/MiXeD1.md";
    let live = Live::new(&[(source, "- source\n")]);
    live.store.stop_watcher_for_tests();
    let (key, page) = live.open(source);
    live.until_published(&[(key, page.version, None)]);
    let (ready, at_delivery) = mpsc::channel();
    let (resume, resumed) = mpsc::channel();
    *live.host.launch.kinds.lock().unwrap() = Box::new(move |_, _| {
        ready.send(()).unwrap();
        resumed.recv_timeout(Duration::from_secs(5)).unwrap();
    });
    std::thread::scope(|scope| {
        let host = &live.host;
        let (sent, received) = mpsc::channel();
        scope.spawn(move || {
            sent.send(host.delete(None, &PageId::from(source), Some(b"- source\n")))
                .unwrap();
        });
        at_delivery.recv_timeout(Duration::from_secs(5)).unwrap();
        // The kinds sink runs after the disk witness, before taking the
        // store writer: hold it so that this exact publication is deferred.
        let writer = live.store.host_seam().writing(false);
        resume.send(()).unwrap();
        assert!(live
            .host
            .driver
            .shared
            .read(|state| state.book.delivering)
            .unwrap());
        assert!(!live.root.join(source).exists());
        assert_eq!(live.indexed(source), Some(content_rev("- source\n")));
        let early = received.recv_timeout(Duration::from_millis(300));
        drop(writer);
        assert!(
            matches!(early, Err(mpsc::RecvTimeoutError::Timeout)),
            "delete returned before its deferred index publication: {early:?}"
        );
        assert_eq!(
            received.recv_timeout(Duration::from_secs(5)).unwrap(),
            PageOperation::Applied
        );
    });
    assert!(live
        .store
        .whole_graph()
        .unwrap()
        .corpus(None, false)
        .pages
        .is_empty());
    live.host.stop();
}

fn folded_op(old: &str) -> HostOp {
    let mut planned = op(
        vec![
            ("pages/old.md", Effect::Delete, Expected::Bytes(bytes(old))),
            (
                "pages/Old.md",
                Effect::Write(bytes("title:: Old\n- [[Old]]\n")),
                Expected::Absent,
            ),
            (
                "pages/Ref.md",
                Effect::Write(bytes("- [[Old]]\n")),
                Expected::Bytes(bytes("- [[old]]\n")),
            ),
        ],
        Input::Refuse,
    );
    planned.kinds = vec![EditKind::RenamePage];
    planned
        .moves
        .push((PageId::from("pages/Old.md"), PageId::from("pages/old.md")));
    planned
}

/// Enter the folding wrapper explicitly on Linux's sensitive tmpfs. This
/// proves its entry-first/content protocol; native alias discovery remains
/// covered by the folding-volume tests below on macOS/Windows.
#[test]
fn folded_wrapper_records_both_paths_with_and_without_an_edit() {
    for (from, to) in [
        ("pages/old.md", "pages/Old.md"),
        ("pages/é.md", "pages/É.md"),
    ] {
        for edited in [false, true] {
            let live = Live::new(&[(from, "- old\n")]);
            let src = PageId::from(from);
            let dst = PageId::from(to);
            let (key, spelling, ..) = live.host.try_identify(&src).unwrap();
            let sink = Arc::new(Mutex::new(BTreeSet::new()));
            let new = if edited { "- edited\n" } else { "- old\n" };
            let mut planned = op(
                vec![
                    (
                        src.as_str(),
                        Effect::Delete,
                        Expected::Bytes(bytes("- old\n")),
                    ),
                    (dst.as_str(), Effect::Write(bytes(new)), Expected::Absent),
                ],
                Input::Refuse,
            );
            planned.moves.push((dst.clone(), src.clone()));
            planned.publications = Some(sink.clone());
            planned.kinds = vec![EditKind::RenamePage];
            assert_eq!(
                live.host.apply_spellings(
                    planned,
                    vec![(dst.clone(), src.clone(), key.clone(), spelling)],
                    None,
                ),
                Ok(())
            );
            assert_eq!(
                fs::read(live.root.join(dst.as_str())).unwrap(),
                new.as_bytes()
            );
            assert_eq!(*sink.lock().unwrap(), BTreeSet::from([src, dst]));
            assert!(
                live.kinds
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|(page, kinds)| { page == &key && kinds.contains(&EditKind::RenamePage) }),
                "entry-only completion must still report its edit kinds"
            );
            live.host.stop();
        }
    }
}

#[test]
fn a_receipted_spelling_is_not_moved_by_a_stale_retry() {
    for receipted in ["pages/é.md", "pages/É.md"] {
        let live = Live::new(&[("pages/é.md", "- old\n")]);
        let src = PageId::from("pages/é.md");
        let dst = PageId::from("pages/É.md");
        let mut planned = op(
            vec![
                (
                    src.as_str(),
                    Effect::Delete,
                    Expected::Bytes(bytes("- old\n")),
                ),
                (
                    dst.as_str(),
                    Effect::Write(bytes("- old\n")),
                    Expected::Absent,
                ),
            ],
            Input::Refuse,
        );
        planned.moves.push((dst.clone(), src.clone()));
        planned.publications = Some(Arc::new(Mutex::new(BTreeSet::from([PageId::from(
            receipted,
        )]))));
        assert_eq!(live.host.apply(planned), Err(ApplyRefusal::Changed));
        let listed: BTreeSet<_> = fs::read_dir(live.root.join("pages"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert!(listed.contains(&std::ffi::OsString::from("é.md")));
        assert!(!listed.contains(&std::ffi::OsString::from("É.md")));
        assert_eq!(fs::read(live.root.join(src.as_str())).unwrap(), b"- old\n");
        live.host.stop();
    }
}

#[test]
fn spelling_refusal_splits_pre_move_from_post_move_failures() {
    use super::spelling::spelling_refusal;
    // Pure answerer: pre-move clean refusals pass through; unconfirmed or post-move become SpellingIncomplete.
    assert_eq!(
        spelling_refusal(false, ApplyRefusal::Changed),
        ApplyRefusal::Changed
    );
    assert_eq!(
        spelling_refusal(false, ApplyRefusal::Busy),
        ApplyRefusal::Busy
    );
    assert_eq!(
        spelling_refusal(false, ApplyRefusal::Refused),
        ApplyRefusal::Refused
    );
    assert_eq!(
        spelling_refusal(false, ApplyRefusal::Uncertain),
        ApplyRefusal::SpellingIncomplete
    );
    assert_eq!(
        spelling_refusal(true, ApplyRefusal::Changed),
        ApplyRefusal::SpellingIncomplete
    );

    // 1. Pre-move receipted refusal before any move returns Changed.
    {
        let live = Live::new(&[("pages/a.md", "- a\n")]);
        let (sa, da) = (PageId::from("pages/a.md"), PageId::from("pages/A.md"));
        let mut planned = op(
            vec![
                (sa.as_str(), Effect::Delete, Expected::Bytes(bytes("- a\n"))),
                (da.as_str(), Effect::Write(bytes("- a\n")), Expected::Absent),
            ],
            Input::Refuse,
        );
        planned.moves.push((da, sa.clone()));
        planned.publications = Some(Arc::new(Mutex::new(BTreeSet::from([sa]))));
        assert_eq!(live.host.apply(planned), Err(ApplyRefusal::Changed));
        live.host.stop();
    }

    // 2. Post-move second-entry receipted refusal returns SpellingIncomplete.
    {
        let live = Live::new(&[("pages/a.md", "- a\n"), ("pages/b.md", "- b\n")]);
        let (sa, da) = (PageId::from("pages/a.md"), PageId::from("pages/A.md"));
        let (sb, db) = (PageId::from("pages/b.md"), PageId::from("pages/B.md"));
        let mut planned = op(
            vec![
                (sa.as_str(), Effect::Delete, Expected::Bytes(bytes("- a\n"))),
                (da.as_str(), Effect::Write(bytes("- a\n")), Expected::Absent),
                (sb.as_str(), Effect::Delete, Expected::Bytes(bytes("- b\n"))),
                (db.as_str(), Effect::Write(bytes("- b\n")), Expected::Absent),
            ],
            Input::Refuse,
        );
        planned.moves.push((da, sa));
        planned.moves.push((db, sb.clone()));
        planned.publications = Some(Arc::new(Mutex::new(BTreeSet::from([sb]))));
        assert_eq!(
            live.host.apply(planned),
            Err(ApplyRefusal::SpellingIncomplete)
        );
        live.host.stop();
    }

    // 3. Post-move content refusal returns SpellingIncomplete.
    {
        let live = Live::new(&[("pages/a.md", "- a\n"), ("pages/Ref.md", "- [[a]]\n")]);
        let (sa, da) = (PageId::from("pages/a.md"), PageId::from("pages/A.md"));
        let ref_page = PageId::from("pages/Ref.md");
        let mut planned = op(
            vec![
                (sa.as_str(), Effect::Delete, Expected::Bytes(bytes("- a\n"))),
                (
                    da.as_str(),
                    Effect::Write(bytes("- a2\n")),
                    Expected::Absent,
                ),
                (
                    ref_page.as_str(),
                    Effect::Write(bytes("- [[A]]\n")),
                    Expected::Bytes(bytes("- [[a]]\n")),
                ),
            ],
            Input::Refuse,
        );
        planned.moves.push((da, sa));
        planned.publications = Some(Arc::new(Mutex::new(BTreeSet::from([ref_page]))));
        assert_eq!(
            live.host.apply(planned),
            Err(ApplyRefusal::SpellingIncomplete)
        );
        live.host.stop();
    }
}

/// Drive the entry-first postcondition on every filesystem: retain the old
/// key, move its real entry, then admit content through the new spelling.
#[test]
fn entry_first_retained_key_crash_worker() {
    let Ok(root) = std::env::var("TINE_S3_RETAINED_KEY_ROOT") else {
        return;
    };
    let app = std::env::var("TINE_S3_RETAINED_KEY_APP").unwrap();
    let phase = match std::env::var("TINE_S3_RETAINED_KEY_PHASE")
        .unwrap()
        .as_str()
    {
        "rename" => Phase::PageRename,
        "sync" => Phase::PageSync,
        _ => unreachable!(),
    };
    super::super::faults::abort_before(phase, 0);
    let store = Arc::new(Store::open(Path::new(&root), Default::default()).unwrap().0);
    let host = PageHost::start_for_tests(&store, Path::new(&app)).unwrap();
    let src = PageId::from("pages/old.md");
    let dst = PageId::from("pages/Old.md");
    let (key, spelling, ..) = host.try_identify(&src).unwrap();
    host.try_register(&key, &spelling).unwrap();
    let root_dir = tine_store::test_host_probes::root(&store);
    let lock = store.host_seam().page_lock(&dst);
    host.driver
        .shared
        .call_writer(&store, move |_, state| {
            fs::rename(root_dir.join(src.as_str()), root_dir.join(dst.as_str())).unwrap();
            let host = &mut state.progress.host;
            host.fs.spell(&key, dst.as_str());
            host.locks.insert(key, lock);
        })
        .unwrap();
    let result = host.apply(op(
        vec![(
            "pages/Old.md",
            Effect::Write(bytes("title:: Old\n- [[Old]]\n")),
            Expected::Bytes(bytes("title:: old\n- [[old]]\n")),
        )],
        Input::Refuse,
    ));
    panic!("content did not reach {phase:?}: {result:?}");
}

#[cfg(unix)]
#[test]
fn entry_first_retained_key_draft_recovers_through_disk_alias() {
    for phase in ["rename", "sync"] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("graph");
        let app = dir.path().join("app");
        fs::create_dir_all(root.join("pages")).unwrap();
        fs::write(root.join("pages/old.md"), "title:: old\n- [[old]]\n").unwrap();
        let output = std::process::Command::new(tine_store::test_binary::own_test_binary())
            .args([
                "--exact",
                "page_host::binding::tests::apply_tests::entry_first_retained_key_crash_worker",
                "--nocapture",
            ])
            .env("TINE_S3_RETAINED_KEY_ROOT", &root)
            .env("TINE_S3_RETAINED_KEY_APP", &app)
            .env("TINE_S3_RETAINED_KEY_PHASE", phase)
            .output()
            .unwrap();
        use std::os::unix::process::ExitStatusExt;
        assert_eq!(output.status.signal(), Some(6), "{output:?}");
        let records = super::super::drafts::scan(
            fs::read_dir(app.join("drafts-v2/test-graph"))
                .unwrap()
                .filter_map(|entry| {
                    let path = entry.unwrap().path();
                    Some((
                        path.file_name()?.to_str()?.to_owned(),
                        fs::read(&path).ok()?,
                    ))
                })
                .collect(),
        );
        assert_eq!(
            records.logical["pages/old.md"].bytes,
            Some(bytes("title:: Old\n- [[Old]]\n"))
        );
        // As in page_title_identity's alias fixture, a same-directory link
        // supplies Linux with the folding volume's old-path lookup. A native
        // folding volume already provides it, without a link.
        let alias = !root.join("pages/old.md").exists();
        if alias {
            std::os::unix::fs::symlink("Old.md", root.join("pages/old.md")).unwrap();
        }
        let store = Arc::new(Store::open(&root, Default::default()).unwrap().0);
        assert_eq!(
            store
                .host_seam()
                .disk_spelling(&PageId::from("pages/old.md")),
            Some(PageId::from("pages/Old.md"))
        );
        assert!(tine_store::test_host_probes::ensure_write_target(
            &store,
            &tine_store::test_host_probes::root(&store).join("pages/old.md")
        )
        .is_err());
        let host = PageHost::start_for_tests(&store, &app).unwrap();
        assert_eq!(host.spelling("pages/old.md"), PageId::from("pages/Old.md"));
        if alias {
            // All recovery I/O must now use the resolved entry, even when
            // the old-path lookup disappears immediately after launch.
            fs::remove_file(root.join("pages/old.md")).unwrap();
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        while fs::read_to_string(root.join("pages/Old.md")).unwrap() != "title:: Old\n- [[Old]]\n" {
            assert!(
                Instant::now() < deadline,
                "{phase}: {:?}",
                host.draft_status()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        let listed: Vec<_> = fs::read_dir(root.join("pages"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            // The killed temp is crash debris, never a live graph page.
            .filter(|name| {
                let name = name.to_string_lossy();
                !(name.starts_with('.') && name.ends_with(".tmp"))
            })
            .collect();
        assert_eq!(listed, ["Old.md"]);
        host.stop();
        store.close();
    }
}

fn folding(live: &Live) -> bool {
    let folding = super::rename::folds_case(&live.root);
    if !folding {
        eprintln!("S3 skipped: a folding filesystem is required; Linux green proves nothing here");
    }
    folding
}

#[test]
fn a_folded_move_operation_keeps_its_key_and_rewrites_referrers() {
    let live = Live::new(&[
        ("pages/old.md", "title:: old\n- [[old]]\n"),
        ("pages/Ref.md", "- [[old]]\n"),
    ]);
    if !folding(&live) {
        live.host.stop();
        return;
    }
    let (key, _) = live.open("pages/old.md");
    assert_eq!(
        live.host.apply(folded_op("title:: old\n- [[old]]\n")),
        Ok(())
    );
    let listed: Vec<_> = fs::read_dir(live.root.join("pages"))
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert!(listed.contains(&"Old.md".into()) && !listed.contains(&"old.md".into()));
    assert_eq!(live.disk("pages/Old.md"), "title:: Old\n- [[Old]]\n");
    assert_eq!(live.disk("pages/Ref.md"), "- [[Old]]\n");
    assert_eq!(trashed(&live, "title:: old\n- [[old]]\n"), 1);
    assert_eq!(
        live.host
            .try_identify(&PageId::from("pages/Old.md"))
            .unwrap()
            .0,
        key
    );
    live.until_indexed("pages/Old.md", "title:: Old\n- [[Old]]\n");
    let (opened_key, page) = live.open("pages/Old.md");
    assert_eq!(opened_key, key);
    live.submit(&key, "title:: Old\n- edited\n", page.version, None)
        .unwrap();
    live.until_disk("pages/Old.md", "title:: Old\n- edited\n");
    live.host.stop();
}

#[test]
fn a_window_referrer_blocks_the_whole_case_only_namespace_move() {
    let old = "title:: old\n- [[old]]\n";
    let live = Live::new(&[
        ("pages/old.md", old),
        ("pages/old___child.md", "- child\n"),
        ("pages/Ref.md", "- [[old]]\n"),
    ]);
    let entries = || {
        fs::read_dir(live.root.join("pages"))
            .unwrap()
            .map(|entry| {
                let entry = entry.unwrap();
                (
                    entry.file_name().into_string().unwrap(),
                    fs::read(entry.path()).unwrap(),
                )
            })
            .collect::<BTreeMap<_, _>>()
    };
    let before = entries();
    let (key, _) = live.open("pages/Ref.md");
    let plan = || {
        let mut op = folded_op(old);
        let src = PageId::from("pages/old___child.md");
        let dst = PageId::from("pages/Old___child.md");
        op.pages.push((
            src.clone(),
            Effect::Delete,
            Expected::Bytes(bytes("- child\n")),
        ));
        op.pages.push((
            dst.clone(),
            Effect::Write(bytes("- child\n")),
            Expected::Absent,
        ));
        op.moves.push((dst, src));
        op
    };
    let mut protected = plan();
    protected.unsent.insert(key);
    assert_eq!(
        live.host.apply(protected),
        Err(unsaved_at(PageId::from("pages/Ref.md")))
    );
    assert_eq!(entries(), before);
    live.host.apply(plan()).unwrap();
    assert_eq!(
        entries(),
        BTreeMap::from([
            ("Old.md".into(), b"title:: Old\n- [[Old]]\n".to_vec()),
            ("Old___child.md".into(), b"- child\n".to_vec()),
            ("Ref.md".into(), b"- [[Old]]\n".to_vec()),
        ])
    );
    live.host.stop();
}

#[test]
fn a_folded_move_refuses_unsaved_input_before_any_write() {
    let live = Live::new(&[
        ("pages/old.md", "title:: old\n- [[old]]\n"),
        ("pages/Ref.md", "- [[old]]\n"),
    ]);
    if !folding(&live) {
        live.host.stop();
        return;
    }
    let (key, _) = live.open("pages/Ref.md");
    live.pause(true);
    live.host.driver.shared.with_state_for_tests(|state| {
        state.progress.with_host(|host| {
            host.version += 1;
            let page = host.pages.get_mut(&key).unwrap();
            page.buf = Some(bytes("- [[old]] typed\n"));
            page.typed = true;
            page.version = host.version;
            host.mark(&key);
        });
    });
    assert_eq!(
        live.host.apply(folded_op("title:: old\n- [[old]]\n")),
        Err(unsaved_at(PageId::from("pages/Ref.md")))
    );
    assert_eq!(live.disk("pages/old.md"), "title:: old\n- [[old]]\n");
    assert_eq!(live.disk("pages/Ref.md"), "- [[old]]\n");
    live.host.stop();
}

#[test]
fn a_folded_entry_move_publishes_an_unheld_page_before_reply() {
    let live = Live::watching(
        &[("pages/old.md", "title:: Old\n- [[Old]]\n")],
        tine_store::WatchMode::Poll,
    );
    if !folding(&live) {
        live.host.stop();
        return;
    }
    let src = PageId::from("pages/old.md");
    let dst = PageId::from("pages/Old.md");
    let (key, spelling, ..) = live.host.try_identify(&src).unwrap();
    live.host.try_register(&key, &spelling).unwrap();
    assert!(tine_store::test_host_probes::disk_sourced(
        &live.store,
        &live.root.join(src.as_str())
    ));
    assert_eq!(
        live.host
            .move_spelling(
                src.clone(),
                dst.clone(),
                key,
                bytes("title:: Old\n- [[Old]]\n"),
                tine_store::test_host_probes::empty_host_view(),
                None
            )
            .map(|_| ()),
        Ok(())
    );
    assert!(tine_store::test_host_probes::snapshot_knows(
        &live.store,
        &live.root.join(dst.as_str())
    ));
    assert!(!tine_store::test_host_probes::snapshot_knows(
        &live.store,
        &live.root.join(src.as_str())
    ));
    live.host.stop();
}

#[test]
fn a_failed_folded_entry_move_keeps_old_text_and_can_be_retried() {
    let live = Live::new(&[
        ("pages/old.md", "title:: old\n- [[old]]\n"),
        ("pages/Ref.md", "- [[old]]\n"),
    ]);
    if !folding(&live) {
        live.host.stop();
        return;
    }
    live.store
        .inject_fault(tine_store::FaultPoint::CaseMoveAliasRefusal);
    live.store
        .inject_fault(tine_store::FaultPoint::CaseMoveAliasNoop);
    // ... and the move through the temporary entry fails too (GS1).
    live.store
        .inject_fault(tine_store::FaultPoint::CaseMoveTemporaryIo);
    assert_eq!(
        live.host.apply(folded_op("title:: old\n- [[old]]\n")),
        Err(ApplyRefusal::SpellingIncomplete)
    );
    assert_eq!(live.disk("pages/old.md"), "title:: old\n- [[old]]\n");
    assert_eq!(live.disk("pages/Ref.md"), "- [[old]]\n");
    // A provider accepted the syscall but still lists old.md. The driver
    // must keep the key, path lock and index at that observed spelling.
    let (_, spelling, ..) = live
        .host
        .try_identify(&PageId::from("pages/old.md"))
        .unwrap();
    assert_eq!(spelling.as_str(), "pages/old.md");
    let retry = folded_op("title:: old\n- [[old]]\n");
    assert_eq!(live.host.apply(retry), Ok(()));
    let listed: Vec<_> = fs::read_dir(live.root.join("pages"))
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert!(listed.contains(&"Old.md".into()) && !listed.contains(&"old.md".into()));
    live.host.stop();
}

#[cfg(unix)]
#[test]
fn a_folded_entry_sync_error_keeps_the_key_at_the_new_spelling() {
    let live = Live::new(&[
        ("pages/old.md", "title:: old\n- [[old]]\n"),
        ("pages/Ref.md", "- [[old]]\n"),
    ]);
    if !folding(&live) {
        live.host.stop();
        return;
    }
    let (key, _) = live.open("pages/old.md");
    // This transaction fault affects only the entry command's existing
    // directory-sync recipe, before the ordinary content HostOp starts.
    live.store
        .inject_fault(tine_store::FaultPoint::DirectorySyncIo);
    assert_eq!(
        live.host.apply(folded_op("title:: old\n- [[old]]\n")),
        Err(ApplyRefusal::SpellingIncomplete)
    );
    let (same, spelling, ..) = live
        .host
        .try_identify(&PageId::from("pages/Old.md"))
        .unwrap();
    assert_eq!(same, key);
    assert_eq!(spelling.as_str(), "pages/Old.md");
    live.until_indexed("pages/Old.md", "title:: old\n- [[old]]\n");
    assert_eq!(live.disk("pages/Ref.md"), "- [[old]]\n");
    let (_, page) = live.open("pages/Old.md");
    live.submit(&key, "title:: Old\n- after error\n", page.version, None)
        .unwrap();
    live.until_disk("pages/Old.md", "title:: Old\n- after error\n");
    live.host.stop();
}

/// The files under the graph's trash holding `body`.
fn trashed(live: &Live, body: &str) -> usize {
    fn walk(dir: &std::path::Path, body: &str) -> usize {
        let Ok(entries) = fs::read_dir(dir) else {
            return 0;
        };
        entries
            .map(|entry| entry.unwrap().path())
            .map(|path| match path.is_dir() {
                true => walk(&path, body),
                false => usize::from(fs::read(&path).unwrap() == body.as_bytes()),
            })
            .sum()
    }
    walk(&tine_store::test_host_probes::trash_root(&live.root), body)
}

#[test]
fn a_write_and_a_deletion_apply_as_one_operation() {
    let live = Live::new(&[("pages/a.md", "- one\n"), ("pages/b.md", "- b\n")]);
    let applied = live.host.apply(op(
        vec![
            (
                "pages/a.md",
                Effect::Write(bytes("- one\n- two\n")),
                Expected::Bytes(bytes("- one\n")),
            ),
            (
                "pages/b.md",
                Effect::Delete,
                Expected::Bytes(bytes("- b\n")),
            ),
        ],
        Input::Refuse,
    ));
    assert_eq!(applied, Ok(()));
    assert_eq!(live.disk("pages/a.md"), "- one\n- two\n");
    assert!(!live.root.join("pages/b.md").exists());
    assert_eq!(
        trashed(&live, "- b\n"),
        1,
        "the deleted bytes stay recoverable"
    );
    live.until_indexed("pages/a.md", "- one\n- two\n");
    live.host.stop();
}

/// The operation guard: a page that no longer holds the planned bytes
/// refuses the whole operation, and nothing changes (the feature replans).
#[test]
fn a_page_changed_since_the_plan_refuses_the_operation() {
    let live = Live::new(&[("pages/a.md", "- one\n"), ("pages/b.md", "- b changed\n")]);
    let applied = live.host.apply(op(
        vec![
            (
                "pages/a.md",
                Effect::Write(bytes("- two\n")),
                Expected::Bytes(bytes("- one\n")),
            ),
            (
                "pages/b.md",
                Effect::Delete,
                Expected::Bytes(bytes("- b\n")),
            ),
        ],
        Input::Refuse,
    ));
    assert_eq!(applied, Err(ApplyRefusal::Changed));
    assert_eq!(live.disk("pages/a.md"), "- one\n");
    assert_eq!(live.disk("pages/b.md"), "- b changed\n");
    // A page planned as absent that has a file is changed too.
    let created = live.host.apply(op(
        vec![(
            "pages/b.md",
            Effect::Write(bytes("- new\n")),
            Expected::Absent,
        )],
        Input::Refuse,
    ));
    assert_eq!(created, Err(ApplyRefusal::Changed));
    assert_eq!(live.disk("pages/b.md"), "- b changed\n");
    live.host.stop();
}

/// D4: input the host has not saved refuses a `Refuse` writer, by the
/// page's spelling; a `Flush` writer waits for its save, then applies over
/// the saved bytes.
#[test]
fn unsaved_input_refuses_or_is_saved_first() {
    let live = Live::new(&[("pages/a.md", "- one\n")]);
    let (key, page) = live.open("pages/a.md");
    live.pause(true);
    let id = live.submit(&key, "- typed\n", page.version, None).unwrap();
    let planned = |expected: &str| {
        op(
            vec![(
                "pages/a.md",
                Effect::Write(bytes("- typed\n- planned\n")),
                Expected::Bytes(bytes(expected)),
            )],
            Input::Flush,
        )
    };
    let mut refuse = planned("- one\n");
    refuse.policy = Input::Refuse;
    assert_eq!(
        live.host.apply(refuse),
        Err(unsaved_at(PageId::from("pages/a.md")))
    );
    assert_eq!(live.disk("pages/a.md"), "- one\n");
    std::thread::scope(|scope| {
        let host = &live.host;
        let flushed = scope.spawn(move || host.apply(planned("- typed\n")));
        std::thread::sleep(Duration::from_millis(50));
        assert!(!flushed.is_finished(), "the flush waits for the save");
        live.pause(false);
        assert_eq!(flushed.join().unwrap(), Ok(()));
    });
    live.answer(&key, id);
    assert_eq!(live.disk("pages/a.md"), "- typed\n- planned\n");
    live.host.stop();
}

/// REVIEW P2: a feature plans from the store, whose reads answer saved
/// bytes only, so a page that exists only as typed input reads as absent.
/// `flush_input` saves it first (waiting for the save), after which the
/// store reads the typed bytes a plan expects; a clean page returns at once.
#[test]
fn flush_input_saves_a_page_that_exists_only_as_typed_input() {
    let live = Live::new(&[("pages/a.md", "- a\n")]);
    let (key, page) = live.open("pages/new.md");
    live.pause(true);
    let id = live.submit(&key, "- typed\n", page.version, None).unwrap();
    let new = PageId::from("pages/new.md");
    assert!(
        matches!(
            live.store.read(&new.file(), None),
            Err(tine_store::StoreError::NotFound(_))
        ),
        "the plan's read sees no file"
    );
    std::thread::scope(|scope| {
        let host = &live.host;
        let new = &new;
        let flushed = scope.spawn(move || host.flush_input(std::slice::from_ref(new)));
        std::thread::sleep(Duration::from_millis(50));
        assert!(!flushed.is_finished(), "the flush waits for the save");
        live.pause(false);
        assert_eq!(flushed.join().unwrap(), Ok(()));
    });
    live.answer(&key, id);
    assert_eq!(live.disk("pages/new.md"), "- typed\n");
    assert_eq!(
        &*live.store.read(&new.file(), None).unwrap().0,
        b"- typed\n"
    );
    assert_eq!(live.host.flush_input(&[PageId::from("pages/a.md")]), Ok(()));
    assert_eq!(
        live.host.flush_input(&[PageId::from("../outside.md")]),
        Err(ApplyRefusal::Refused)
    );
    live.host.stop();
}

/// REVIEW P2 round 2, finding 1: an imported graph whose `pages/link` is a
/// symlink to a folder outside it. A write under it is not a page of this
/// graph: refused, and nothing is created outside the graph.
#[cfg(unix)]
#[test]
fn a_write_through_a_symlinked_folder_is_refused() {
    let live = Live::new(&[("pages/a.md", "- a\n")]);
    let outside = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), live.root.join("pages/link")).unwrap();
    let applied = live.host.apply(op(
        vec![(
            "pages/link/new.md",
            Effect::Write(bytes("- escaped\n")),
            Expected::Absent,
        )],
        Input::Refuse,
    ));
    assert_eq!(applied, Err(ApplyRefusal::Refused));
    assert_eq!(
        live.host.flush_input(&[PageId::from("pages/link/new.md")]),
        Err(ApplyRefusal::Refused)
    );
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
    live.host.stop();
}

/// A move: the receiver's new bytes took the source's, which the operation
/// deletes; a source planned from absent bytes, a move whose pages are not
/// the operation's, and a page named twice are not operations.
#[test]
fn a_move_applies_and_a_malformed_operation_is_refused() {
    let live = Live::new(&[("pages/a.md", "- a\n"), ("pages/c.md", "- c\n")]);
    let moving = |source: Expected, moved: Option<(&str, &str)>| {
        let mut h = op(
            vec![
                (
                    "pages/b.md",
                    Effect::Write(bytes("- a\n")),
                    Expected::Absent,
                ),
                ("pages/a.md", Effect::Delete, source),
            ],
            Input::Refuse,
        );
        h.moves = moved
            .map(|(dst, src)| (PageId::from(dst), PageId::from(src)))
            .into_iter()
            .collect();
        h
    };
    let refused = Err(ApplyRefusal::Refused);
    assert_eq!(
        live.host
            .apply(moving(Expected::Absent, Some(("pages/b.md", "pages/a.md")))),
        refused
    );
    assert_eq!(
        live.host.apply(moving(
            Expected::Bytes(bytes("- a\n")),
            Some(("pages/b.md", "pages/c.md"))
        )),
        refused
    );
    let twice = op(
        vec![
            (
                "pages/c.md",
                Effect::Delete,
                Expected::Bytes(bytes("- c\n")),
            ),
            (
                "pages/c.md",
                Effect::Delete,
                Expected::Bytes(bytes("- c\n")),
            ),
        ],
        Input::Refuse,
    );
    assert_eq!(live.host.apply(twice), refused);
    assert_eq!(live.host.apply(op(vec![], Input::Refuse)), refused);
    let mut unkinded = op(
        vec![(
            "pages/c.md",
            Effect::Write(bytes("- c2\n")),
            Expected::Bytes(bytes("- c\n")),
        )],
        Input::Refuse,
    );
    unkinded.kinds.clear();
    assert_eq!(
        live.host.apply(unkinded),
        refused,
        "OG-RULES Rule 8: no kind"
    );
    assert_eq!(live.disk("pages/a.md"), "- a\n");
    assert_eq!(live.disk("pages/c.md"), "- c\n");
    let applied = live.host.apply(moving(
        Expected::Bytes(bytes("- a\n")),
        Some(("pages/b.md", "pages/a.md")),
    ));
    assert_eq!(applied, Ok(()));
    assert_eq!(live.disk("pages/b.md"), "- a\n");
    assert!(!live.root.join("pages/a.md").exists());
    live.host.stop();
}

/// REG-RENAME-READ-AFTER-WRITE: keep the source open to force the receiver's
/// Close/cleanup to finish first. All ownership transitions run through the
/// real host and bridge; the test never releases a watcher hold itself.
#[test]
fn a_completed_move_stays_visible_when_the_receiver_closes_first() {
    for watch in [tine_store::WatchMode::Notify, tine_store::WatchMode::Poll] {
        for (source, target) in [
            ("a", "Renamed"),
            ("ns___child", "Moved___child"),
            ("a", "A"),
            ("ns___child", "NS___child"),
        ] {
            let from = format!("pages/{source}.md");
            let to = format!("pages/{target}.md");
            let live = Live::watching(&[(&from, "- body\n")], watch);
            let src = live.root.join(&from);
            let dst = live.root.join(&to);
            if dst.exists() {
                // Folding volumes use one key and the spelling wrapper;
                // their native spelling tests cover that separate path.
                live.host.stop();
                continue;
            }
            let (source_key, _) = live.open(&from);
            let receiver_key = to.clone();
            let mut moving = op(
                vec![
                    (&to, Effect::Write(bytes("- body\n")), Expected::Absent),
                    (&from, Effect::Delete, Expected::Bytes(bytes("- body\n"))),
                ],
                Input::Refuse,
            );
            moving.separate_case_entries = true;
            moving
                .moves
                .push((PageId::from(to.clone()), PageId::from(from.clone())));
            tine_engine::test_host_probes::push_creation_check(
                &mut moving,
                PageId::from(to.clone()),
                true,
                Some(tine_names::FileId::from(from.clone())),
            );
            assert_eq!(live.host.apply(moving), Ok(()), "{watch:?}: {from} -> {to}");
            let target_name = tine_store::test_host_probes::entry_for_path(&live.store, &dst)
                .unwrap()
                .0;
            // Wait for real cleanup, then explicitly deliver the receiver's
            // Close. The source's subscription fixes the adverse schedule.
            let drained = || {
                live.host
                    .driver
                    .shared
                    .read(|state| {
                        let host = &state.progress.host;
                        host.job.is_none()
                            && host.worker.is_none()
                            && host.drafts.is_empty()
                            && host.queue.is_empty()
                            && host.applying.is_none()
                    })
                    .unwrap()
            };
            let wait = || {
                let deadline = Instant::now() + Duration::from_secs(20);
                while !drained() {
                    assert!(Instant::now() < deadline, "{from} -> {to}: cleanup stalled");
                    std::thread::sleep(Duration::from_millis(5));
                }
            };
            wait();
            live.close(&receiver_key);
            wait();
            // A later driver step can run only after the Close's delivery
            // has reached the bridge, including a deferred writer delivery.
            let polls = live.host.driver.shared.read(|state| state.polls).unwrap();
            live.host.driver.shared.call(|_| ()).unwrap();
            let deadline = Instant::now() + Duration::from_secs(20);
            while live.host.driver.shared.read(|state| state.polls).unwrap() == polls {
                assert!(Instant::now() < deadline, "Close delivery did not finish");
                std::thread::sleep(Duration::from_millis(5));
            }
            let visible = || {
                live.store
                    .whole_graph()
                    .unwrap()
                    .resolve(&tine_names::persisted(&target_name, PageKind::Page))
                    .claimant()
                    .map(PageId::as_str)
                    == Some(to.as_str())
            };
            assert!(
                visible(),
                "{watch:?}: {from} -> {to}: completed receiver hidden"
            );
            assert!(dst.exists() && !src.exists());
            {
                let _writer = live.store.host_seam().writing(false);
                // A late removal notification is reconciled against the
                // completed operation, never allowed to erase its receiver.
                tine_store::test_host_probes::reconcile_raced(
                    &live.store,
                    &std::collections::HashSet::from([src]),
                );
            }
            assert!(visible(), "a late source event hid the receiver");
            // A retained receiver must still be an observed page, rather
            // than an orphan index row: real external edits and deletion
            // reach the host through either watcher mode while source stays open.
            fs::write(&dst, "- external edit\n").unwrap();
            live.until_indexed(&to, "- external edit\n");
            fs::remove_file(&dst).unwrap();
            assert!(live
                .store
                .watcher_drained_for_tests(Duration::from_secs(20)));
            let deadline = Instant::now() + Duration::from_secs(20);
            while visible() {
                assert!(Instant::now() < deadline, "external deletion was hidden");
                std::thread::sleep(Duration::from_millis(5));
            }
            fs::write(&dst, "- restored\n").unwrap();
            live.until_indexed(&to, "- restored\n");
            let deadline = Instant::now() + Duration::from_secs(20);
            while !visible() {
                assert!(
                    Instant::now() < deadline,
                    "{from} -> {to}: external restoration hidden"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
            {
                // Eviction collection alone is not the handoff: delay its
                // bridge delivery with the real writer, keeping the new
                // name resolvable until that delivery can finish.
                let _writer = live.store.host_seam().writing(false);
                live.close(&source_key);
                wait();
                assert!(visible(), "a deferred source handoff hid the receiver");
            }
            assert!(
                live.host.quiesce_for_tests(Duration::from_secs(20)),
                "paired keys leaked"
            );
            assert!(visible(), "source handoff hid the receiver");
            fs::remove_file(&dst).unwrap();
            assert!(live
                .store
                .watcher_drained_for_tests(Duration::from_secs(20)));
            assert!(!visible(), "external deletion after handoff was hidden");
            live.host.stop();
        }
    }
}

/// S2: one operation carries several moves (a namespace rename); a page in
/// two moves is not an operation.
#[test]
fn several_moves_apply_as_one_operation_and_a_shared_page_is_refused() {
    let live = Live::new(&[("pages/a.md", "- a\n"), ("pages/c.md", "- c\n")]);
    let pages = || {
        vec![
            (
                "pages/b.md",
                Effect::Write(bytes("- a\n")),
                Expected::Absent,
            ),
            (
                "pages/a.md",
                Effect::Delete,
                Expected::Bytes(bytes("- a\n")),
            ),
            (
                "pages/d.md",
                Effect::Write(bytes("- c\n")),
                Expected::Absent,
            ),
            (
                "pages/c.md",
                Effect::Delete,
                Expected::Bytes(bytes("- c\n")),
            ),
        ]
    };
    let moving = |moves: &[(&str, &str)]| {
        let mut h = op(pages(), Input::Refuse);
        h.moves = moves
            .iter()
            .map(|(dst, src)| (PageId::from(*dst), PageId::from(*src)))
            .collect();
        h
    };
    assert_eq!(
        live.host.apply(moving(&[
            ("pages/b.md", "pages/a.md"),
            ("pages/d.md", "pages/a.md")
        ])),
        Err(ApplyRefusal::Refused),
        "a source in two moves"
    );
    assert_eq!(live.disk("pages/a.md"), "- a\n");
    assert_eq!(live.disk("pages/c.md"), "- c\n");
    assert_eq!(
        live.host.apply(moving(&[
            ("pages/b.md", "pages/a.md"),
            ("pages/d.md", "pages/c.md")
        ])),
        Ok(())
    );
    assert_eq!(live.disk("pages/b.md"), "- a\n");
    assert_eq!(live.disk("pages/d.md"), "- c\n");
    assert!(!live.root.join("pages/a.md").exists());
    assert!(!live.root.join("pages/c.md").exists());
    live.host.stop();
}

/// KEY-LOOKUP: a window's unsent input, named by its host key, refuses an
/// operation that writes its entry, at admission, by key and by the key's
/// current spelling. An empty set allows the write.
#[test]
fn a_window_key_refuses_a_write_to_its_entry_at_admission() {
    let live = Live::new(&[("pages/a.md", "- one\n"), ("pages/b.md", "- b\n")]);
    let (key, _) = live.open("pages/a.md");
    let write = |unsent: &[&str]| {
        let mut op = op(
            vec![(
                "pages/a.md",
                Effect::Write(bytes("- planned\n")),
                Expected::Bytes(bytes("- one\n")),
            )],
            Input::Refuse,
        );
        op.unsent = unsent.iter().map(|k| k.to_string()).collect();
        op
    };
    assert_eq!(
        live.host.apply(write(&[key.as_str()])),
        Err(unsaved_at(PageId::from("pages/a.md")))
    );
    assert_eq!(live.disk("pages/a.md"), "- one\n");
    // B1: another registered key spelled now as the written entry (a folded
    // case move leaves the source key on the destination) refuses too; the
    // first rule (key membership) let this write through.
    let (other, _) = live.open("pages/b.md");
    live.host.respell_for_tests(
        &other,
        &PageId::from("pages/b.md"),
        &PageId::from("pages/a.md"),
    );
    assert_eq!(
        live.host.apply(write(&[other.as_str()])),
        Err(unsaved_at(PageId::from("pages/a.md")))
    );
    assert_eq!(live.disk("pages/a.md"), "- one\n");
    assert_eq!(live.host.apply(write(&[])), Ok(()));
    assert_eq!(live.disk("pages/a.md"), "- planned\n");
    live.host.stop();
}
