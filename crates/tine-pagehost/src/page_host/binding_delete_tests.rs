//! L2-04: delete a conflict before consuming its input, with both sides recoverable.
use super::*;

#[test]
fn owner_delete_captures_session_at_call_after_a_reload() {
    let live = Live::new(&[("pages/a.md", "- base\n")]);
    let (key, _) = live.open("pages/a.md");
    let page = PageId::from(key.clone());
    // The caller flushed/read in S1, then the window reloaded before delete.
    let session = live.host.session();
    let checked = fs::read(live.root.join(&key)).unwrap();
    live.host.window_reloaded();
    assert_ne!(session, live.host.session());
    assert_eq!(
        live.host.delete(session, &page, Some(&checked)),
        PageOperation::Refused
    );
    assert!(live.root.join(&key).exists());
    assert_eq!(
        live.host.delete(None, &page, Some(&checked)),
        PageOperation::Applied
    );
    assert!(!live.root.join(&key).exists());
    live.host.stop();
}

#[test]
fn f6_recovery_staging_leaves_driver_available_and_checks_the_staged_draft() {
    for absent in [false, true] {
        for change_draft in [false, true] {
            let live = Live::new(&[("pages/a.md", "- base\n")]);
            live.cannot_keep();
            let (key, page) = live.open("pages/a.md");
            if absent {
                fs::remove_file(live.root.join(&key)).unwrap();
            } else {
                fs::write(live.root.join(&key), "- external\n").unwrap();
            }
            let id = live.submit(&key, "- draft\n", page.version, None).unwrap();
            live.answer(&key, id);
            live.wait(&key, "conflict", |mail| {
                mail.page.as_ref().is_some_and(|p| p.conflict)
            });
            let pause: tine_store::test_host_probes::TestPause = Default::default();
            tine_store::test_host_probes::set_marker_copy_pause(&live.store, Some(pause.clone()));
            std::thread::scope(|scope| {
                let deleting = scope.spawn(|| {
                    live.host.delete(
                        live.host.session(),
                        &PageId::from(key.clone()),
                        (!absent).then_some(b"- external\n".as_slice()),
                    )
                });
                let (lock, ready) = &*pause;
                let mut at = lock.lock().unwrap();
                while !at.0 {
                    let answer = ready.wait_timeout(at, Duration::from_secs(10)).unwrap();
                    assert!(!answer.1.timed_out(), "staging was never reached");
                    at = answer.0;
                }
                drop(at);
                let shared = live.host.driver.shared.clone();
                let (send, receive) = mpsc::channel();
                scope.spawn(move || {
                    let _ = send.send(shared.read(|state| state.book.session));
                });
                let available = receive.recv_timeout(Duration::from_secs(1)).is_ok();
                if available && change_draft {
                    let current = key.clone();
                    let version = live
                        .host
                        .driver
                        .shared
                        .read(move |state| state.progress.host.pages[&current].version)
                        .unwrap();
                    let id = live.submit(&key, "- newer draft\n", version, None).unwrap();
                    live.answer(&key, id);
                }
                lock.lock().unwrap().1 = true;
                ready.notify_all();
                let outcome = deleting.join().unwrap();
                assert!(available, "recovery staging blocked the host driver");
                assert_eq!(
                    outcome,
                    if change_draft {
                        PageOperation::Waiting
                    } else {
                        PageOperation::Applied
                    }
                );
            });
            let copies: Vec<_> = fs::read_dir(live.root.join("logseq/.recycle"))
                .unwrap()
                .flatten()
                .collect();
            assert!(copies
                .iter()
                .any(|entry| fs::read(entry.path()).unwrap() == b"- draft\n"));
            if change_draft {
                live.host.driver.shared.with_state_for_tests(|state| {
                    assert_eq!(
                        state.progress.host.pages[&key].buf.as_deref(),
                        Some(b"- newer draft\n".as_slice())
                    );
                });
                assert_eq!(
                    fs::read(live.root.join(&key)).ok(),
                    (!absent).then(|| b"- external\n".to_vec())
                );
            }
            live.host.stop();
        }
    }
}

#[test]
fn l9_04_resolving_submit_copies_disk_before_publish_and_refuses_if_recovery_fails() {
    for blocks in [1, 60] {
        let disk = "- external\n".repeat(blocks);
        let local = "- local\n".repeat(blocks);
        let live = Live::new(&[("pages/a.md", &disk)]);
        let (key, page) = live.open("pages/a.md");
        let trash = live.root.join("logseq/.recycle");
        fs::create_dir_all(trash.parent().unwrap()).unwrap();
        fs::write(&trash, "unavailable recovery").unwrap();
        let token = DiskToken::File(FileRev::from_bytes(disk.as_bytes()));
        assert!(live
            .submit(&key, &local, page.version, Some(&token))
            .is_err());
        assert_eq!(live.disk(&key), disk);
        fs::rename(&trash, trash.with_extension("obstruction")).unwrap();
        let id = live
            .submit(&key, &local, page.version, Some(&token))
            .unwrap();
        let version = live.answer(&key, id).page.unwrap().version;
        live.host.save_now(live.host.session(), &[key.clone()]);
        assert_eq!(
            live.host
                .wait_published(
                    live.host.session(),
                    &vec![(key.clone(), version, None)],
                    Duration::from_secs(10)
                )
                .0,
            PageOperation::Applied
        );
        assert_eq!(live.disk(&key), local);
        let files: Vec<_> = fs::read_dir(trash).unwrap().flatten().collect();
        assert_eq!(files.len(), 1);
        let recovered = fs::read(files[0].path()).unwrap();
        assert_eq!(recovered, disk.as_bytes());
        assert_eq!(recovered.len(), blocks * 11);
        live.host.stop();
    }
}

#[test]
fn l2_04_conflicted_delete_preserves_input_on_refusal_and_deletes_on_success() {
    for blocks in [1, 60] {
        let local = "- local draft\n".repeat(blocks);
        let external = "- external\n".repeat(blocks);
        let live = Live::new(&[("pages/a.md", "- base\n")]);
        let (key, page) = live.open("pages/a.md");
        fs::write(live.root.join(&key), &external).unwrap();
        let id = live.submit(&key, &local, page.version, None).unwrap();
        live.answer(&key, id);
        live.wait(&key, "conflict", |mail| {
            mail.page.as_ref().is_some_and(|p| p.conflict)
        });
        let trash = live.root.join("logseq/.recycle");
        fs::create_dir_all(trash.parent().unwrap()).unwrap();
        fs::write(&trash, "unavailable trash directory").unwrap();
        assert_eq!(
            live.host.delete(
                live.host.session(),
                &PageId::from(key.clone()),
                Some(external.as_bytes())
            ),
            PageOperation::Refused
        );
        assert_eq!(live.disk(&key), external);
        live.host.driver.shared.with_state_for_tests(|state| {
            let page = &state.progress.host.pages[&key];
            assert_eq!(page.buf.as_deref(), Some(local.as_bytes()));
            assert!(page.conflict);
        });
        fs::rename(&trash, trash.with_extension("obstruction")).unwrap();
        assert_eq!(
            live.host.delete(
                live.host.session(),
                &PageId::from(key.clone()),
                Some(external.as_bytes())
            ),
            PageOperation::Applied
        );
        assert!(!live.root.join(&key).exists());
        fn retained(dir: &Path, bytes: &[u8]) -> bool {
            fs::read_dir(dir).unwrap().flatten().any(|entry| {
                let path = entry.path();
                if path.is_dir() {
                    retained(&path, bytes)
                } else {
                    fs::read(path).unwrap() == bytes
                }
            })
        }
        assert!(retained(
            &live.root.join("logseq/.recycle"),
            local.as_bytes()
        ));
        assert!(retained(
            &live.root.join("logseq/.recycle"),
            external.as_bytes()
        ));
        let mut sizes: Vec<_> = fs::read_dir(&trash)
            .unwrap()
            .flatten()
            .map(|entry| fs::metadata(entry.path()).unwrap().len())
            .collect();
        sizes.sort_unstable();
        let mut expected = vec![external.len() as u64, (blocks * 14) as u64];
        expected.sort_unstable();
        assert_eq!(sizes, expected);
        live.host.stop();
    }
}

#[test]
fn a_conflicted_delete_of_an_externally_deleted_file_keeps_the_input_recoverable() {
    // L9 review R1: the file vanished while the page held input; deleting
    // the page has nothing to delete but must copy the draft first. The page
    // keeps its input only while that text cannot be kept beside it.
    let local = "- local draft\n";
    let live = Live::new(&[("pages/a.md", "- base\n")]);
    live.cannot_keep();
    let (key, page) = live.open("pages/a.md");
    fs::remove_file(live.root.join(&key)).unwrap();
    let id = live.submit(&key, local, page.version, None).unwrap();
    live.answer(&key, id);
    live.wait(&key, "conflict", |mail| {
        mail.page.as_ref().is_some_and(|p| p.conflict)
    });
    let page_id = PageId::from(key.clone());
    let trash = live.root.join("logseq/.recycle");
    fs::create_dir_all(trash.parent().unwrap()).unwrap();
    fs::write(&trash, "unavailable trash directory").unwrap();
    assert_eq!(
        live.host.delete(live.host.session(), &page_id, None),
        PageOperation::Refused
    );
    live.host.driver.shared.with_state_for_tests(|state| {
        let page = &state.progress.host.pages[&key];
        assert_eq!(page.buf.as_deref(), Some(local.as_bytes()));
        assert!(page.conflict);
    });
    fs::rename(&trash, trash.with_extension("obstruction")).unwrap();
    assert_eq!(
        live.host.delete(live.host.session(), &page_id, None),
        PageOperation::Applied
    );
    assert!(!live.root.join(&key).exists());
    let copies: Vec<_> = fs::read_dir(&trash).unwrap().flatten().collect();
    assert_eq!(copies.len(), 1);
    assert_eq!(fs::read(copies[0].path()).unwrap(), local.as_bytes());
    // A reappeared file is not this case: the page changed, keep the input.
    fs::write(live.root.join(&key), "- back\n").unwrap();
    assert_eq!(
        live.host.delete(live.host.session(), &page_id, None),
        PageOperation::Stale
    );
    assert_eq!(live.disk(&key), "- back\n");
    live.host.stop();
}

/// A deletion bound to bytes the page no longer has (another program
/// changed the file after the caller read it) answers `Stale` and deletes
/// nothing, whether the host held the page or loads it for the deletion.
#[test]
fn a_checked_delete_over_changed_bytes_answers_stale() {
    let live = Live::new(&[("pages/a.md", "- base\n"), ("pages/b.md", "- other\n")]);
    let (key, _) = live.open("pages/a.md");
    assert_eq!(
        live.host
            .delete(None, &PageId::from(key.clone()), Some(b"- older\n")),
        PageOperation::Stale
    );
    assert_eq!(live.disk(&key), "- base\n");
    assert_eq!(
        live.host
            .delete(None, &PageId::from("pages/b.md"), Some(b"- older\n")),
        PageOperation::Stale
    );
    assert_eq!(live.disk("pages/b.md"), "- other\n");
    live.host.stop();
}

/// A conflicted page's deletion rereads the file: bytes other than the
/// checked ones answer `Stale`; a read that fails stays `Refused`. Either
/// way the file and the conflicted input stay.
#[test]
fn a_conflicted_delete_over_changed_disk_answers_stale_and_a_read_error_refuses() {
    let live = Live::new(&[("pages/a.md", "- base\n")]);
    let (key, page) = live.open("pages/a.md");
    fs::write(live.root.join(&key), "- external\n").unwrap();
    let id = live.submit(&key, "- draft\n", page.version, None).unwrap();
    live.answer(&key, id);
    live.wait(&key, "conflict", |mail| {
        mail.page.as_ref().is_some_and(|p| p.conflict)
    });
    let page_id = PageId::from(key.clone());
    let session = live.host.session();
    assert_eq!(
        live.host.delete(session, &page_id, Some(b"- base\n")),
        PageOperation::Stale
    );
    let reads = key.clone();
    live.host.driver.shared.with_state_for_tests(move |state| {
        (state.progress.host.fs.read_faults).insert(reads, [std::io::ErrorKind::Other].into());
    });
    assert_eq!(
        live.host.delete(session, &page_id, Some(b"- external\n")),
        PageOperation::Refused
    );
    assert_eq!(live.disk(&key), "- external\n");
    let held = key.clone();
    live.host.driver.shared.with_state_for_tests(move |state| {
        let page = &state.progress.host.pages[&held];
        assert_eq!(page.buf.as_deref(), Some(b"- draft\n".as_slice()));
        assert!(page.conflict);
    });
    live.host.stop();
}

/// `deleting` runs while the host applies no window request, which is
/// released after a moment: the request stays queued while the deletion is
/// admitted or refused.
fn while_queued<T: Send>(live: &Live, deleting: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|scope| {
        let deleting = scope.spawn(deleting);
        std::thread::sleep(Duration::from_millis(300));
        live.pause(false);
        deleting.join().unwrap()
    })
}

/// A deletion bound to the file's bytes while a typed edit of the page is
/// still queued refuses: the file stays and the edit saves, not into a
/// conflict over a trashed file.
#[test]
fn a_checked_delete_with_a_queued_submit_refuses_and_keeps_both() {
    let live = Live::new(&[("pages/a.md", "- base\n")]);
    let (key, page) = live.open("pages/a.md");
    let page_id = PageId::from(key.clone());
    live.pause(true);
    let id = live.submit(&key, "- queued\n", page.version, None).unwrap();
    let deleted = while_queued(&live, || {
        live.host.delete(None, &page_id, Some(b"- base\n"))
    });
    assert_eq!(deleted, PageOperation::Refused);
    let mail = live.answer(&key, id);
    assert!(!mail.page.unwrap().conflict);
    live.host
        .flush_input(std::slice::from_ref(&page_id))
        .unwrap();
    assert_eq!(live.disk(&key), "- queued\n");
    live.host.stop();
}

/// The same for a queued block move naming the page as its receiver.
#[test]
fn a_checked_delete_of_a_queued_moves_receiver_refuses_and_keeps_both() {
    let live = Live::new(&[("pages/a.md", "- a\n"), ("pages/b.md", "- b\n- moved\n")]);
    let (a, pa) = live.open("pages/a.md");
    let (b, pb) = live.open("pages/b.md");
    live.pause(true);
    let id = live.id();
    live.host
        .move_blocks(
            live.host.session(),
            id,
            (&b, &live.dto(&b, "- b\n"), pb.version),
            (&a, &live.dto(&a, "- a\n- moved\n"), pa.version),
            &[EditKind::MoveBlocks],
        )
        .unwrap();
    let receiver = PageId::from(a.clone());
    let deleted = while_queued(&live, || live.host.delete(None, &receiver, Some(b"- a\n")));
    assert_eq!(deleted, PageOperation::Refused);
    live.answer(&b, id);
    live.host
        .flush_input(&[receiver.clone(), PageId::from(b.clone())])
        .unwrap();
    assert_eq!(live.disk(&a), "- a\n- moved\n");
    assert_eq!(live.disk(&b), "- b\n");
    live.host.stop();
}

#[test]
fn delete_refuses_read_only_org_non_utf8_and_unreadable_config() {
    let ro_org = "* a\n*** skipped-level\n";
    let live = Live::new(&[("pages/ro.org", ro_org), ("pages/a.md", "- keep\n")]);
    assert_eq!(
        live.host.delete(
            live.host.session(),
            &PageId::from("pages/ro.org"),
            Some(ro_org.as_bytes())
        ),
        PageOperation::ReadOnly
    );
    assert_eq!(live.disk("pages/ro.org"), ro_org);

    for (rel, bytes) in [
        ("pages/bad.org", b"* \xff\xfe\n".as_slice()),
        ("pages/bad.md", b"- \xff\xfe\n".as_slice()),
    ] {
        fs::write(live.root.join(rel), bytes).unwrap();
        assert_eq!(
            live.host
                .delete(live.host.session(), &PageId::from(rel), Some(bytes)),
            PageOperation::ReadOnly,
            "{rel}"
        );
        assert_eq!(fs::read(live.root.join(rel)).unwrap(), bytes);
    }

    fs::create_dir_all(live.root.join("logseq")).unwrap();
    fs::write(live.root.join("logseq/config.edn"), b"\xff\xfe").unwrap();
    let (bad_store, _, _) = Store::open(&live.root, Default::default()).unwrap();
    bad_store.stop_watcher_for_tests();
    let bad_store = Arc::new(bad_store);
    let bad_host = PageHost::start(
        &bad_store,
        &live._dir.path().join("app-bad-cfg"),
        "bad-cfg",
        DraftOwnership::Owned,
        |_, _| {},
        |_| {},
    )
    .unwrap();
    assert_eq!(
        bad_host.delete(
            bad_host.session(),
            &PageId::from("pages/a.md"),
            Some(b"- keep\n")
        ),
        PageOperation::ReadOnly
    );
    assert_eq!(live.disk("pages/a.md"), "- keep\n");
    bad_host.stop();
    bad_store.close();
    live.host.stop();
}

#[test]
fn unowned_host_refuses_delete_with_no_owner_lock_without_staging_marker_copy() {
    let live = Live::unowned(&[("pages/a.md", "- base\n")]);
    let (key, page) = live.open("pages/a.md");
    let page_id = PageId::from(key.clone());
    assert_eq!(
        live.host
            .delete(live.host.session(), &page_id, Some(b"- base\n")),
        PageOperation::NoOwnerLock
    );
    assert_eq!(live.disk(&key), "- base\n");

    // Conflicted page on an unowned host also refuses NoOwnerLock before staging any marker copy.
    fs::write(live.root.join(&key), "- external\n").unwrap();
    let id = live.submit(&key, "- draft\n", page.version, None).unwrap();
    live.answer(&key, id);
    live.wait(&key, "conflict", |mail| {
        mail.page.as_ref().is_some_and(|p| p.conflict)
    });
    assert_eq!(
        live.host
            .delete(live.host.session(), &page_id, Some(b"- external\n")),
        PageOperation::NoOwnerLock
    );
    assert_eq!(live.disk(&key), "- external\n");
    assert!(
        !tine_store::test_host_probes::trash_root(&live.root).exists(),
        "unowned delete must not stage an orphan recovery marker copy"
    );
    live.host.stop();
}
