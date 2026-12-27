use super::io::Phase;
use super::model_fs::{Fault, ModelFs};
use super::*;
use tine_base::format::Format;

#[path = "mutation_tests.rs"]
mod mutation_tests;
#[path = "progress_tests.rs"]
mod progress_tests;

pub(super) fn text(bytes: &str) -> Text {
    Some(Arc::from(bytes.as_bytes()))
}

#[test]
fn review_f6_late_switch_ready_after_stop_cannot_apply() {
    let mut h = host();
    h.stop();
    assert_eq!(h.switch_ready(0), Disposition::Disabled);
    assert!(h.switch_confirmation.is_none());
    assert!(h.admission_open);
    assert!(!h.can_switch());
    h.switch_abort();
    assert_eq!(h.switch_ready(0), Disposition::Disabled);
    assert!(!h.can_switch());
    assert_eq!(h.launch(), Disposition::Applied);
    assert_eq!(h.switch_ready(0), Disposition::Applied);
    assert!(h.can_switch());
    assert_eq!(h.switch_finish(), Disposition::Applied);
    assert_eq!(h.switch_ready(0), Disposition::Disabled);
    assert!(!h.can_switch());
}

#[test]
fn review_f8_production_rename_rebinds_title_with_durable_custody_and_recovery() {
    for power in [false, true] {
        let mut h = host();
        h.fs.external("a.md", text("title:: A\n- body\n"), true);
        h.fs.external("b.md", text("title:: Referrer\n- [[A]]\n"), true);
        assert_eq!(
            h.rename("a.md", "c.md", &BTreeSet::from(["b.md".into()]), "A", "C",),
            Disposition::Pending
        );
        assert!(h.pages.values().all(Page::clean));
        assert_eq!(h.start_save("c.md"), Disposition::Waiting);
        for _ in 0..3 {
            h.advance_draft();
        }
        assert!(
            h.pages.values().all(Page::clean),
            "durable but unapplied vehicle retains old buffers"
        );
        h.advance_draft();
        assert_eq!(h.pages["c.md"].buf, text("title:: C\n- body\n"));
        assert_eq!(h.pages["a.md"].buf, None);
        assert_eq!(h.pages["b.md"].buf, text("title:: Referrer\n- [[C]]\n"));
        let records = h.logical_drafts();
        assert_eq!(records["c.md"].bytes, h.pages["c.md"].buf);
        assert_eq!(records["b.md"].bytes, h.pages["b.md"].buf);
        // RENAME-COST L1: no explosion; the operation vehicle alone holds
        // every page's record, and recovery reads it.
        let files = h.fs.draft_files(true);
        assert_eq!(files.len(), 1);
        assert!(files[0].0.starts_with("op-"));
        restart(&mut h, power, false);
        drain(&mut h);
        saved(&mut h, "c.md");
        assert_eq!(h.fs.files["graph/c.md"].as_ref(), b"title:: C\n- body\n");
    }
}

pub(super) fn host() -> Host<ModelFs> {
    let mut fs = ModelFs::default();
    fs.external("a.md", text("A"), true);
    fs.external("b.md", text("B"), true);
    let locks = ["a.md", "b.md", "c.md"]
        .into_iter()
        .map(|key| (key.into(), Arc::new(Mutex::new(()))))
        .collect();
    Host::new(fs, locks)
}

#[test]
fn l9_root_faults_preserve_admitted_input_in_device_drafts() {
    for fault in [Fault::RootGone(0), Fault::RootReplaced(0)] {
        for phase in [
            Phase::Read,
            Phase::PageTemp,
            Phase::PageRename,
            Phase::PageSync,
        ] {
            // A save over a known present base compares inside its
            // publication (PageRename); a creating save reads first.
            let page = if phase == Phase::Read { "c.md" } else { "a.md" };
            let mut h = host();
            open(&mut h, page);
            edit(&mut h, page, "input after move");
            h.fs.inject(phase, [fault]);
            assert_eq!(h.start_save(page), Disposition::Pending);
            for _ in 0..12 {
                if h.job.is_none() {
                    break;
                }
                h.advance_save();
            }
            assert!(!h.pages[page].clean(), "{phase:?}/{fault:?}");
            draft(&mut h, page);
            assert_eq!(
                drafts::scan(h.fs.draft_files(true)).logical[page].bytes,
                text("input after move")
            );
            assert!(
                !h.fs.files.keys().any(|key| key.starts_with("graph/")),
                "no publication under a detached epoch"
            );
        }
    }
}

#[test]
fn l9_root_faults_between_trash_syscalls_never_create_a_replacement_tree() {
    for offset in 0..6 {
        for fault in [Fault::RootGone(offset), Fault::RootReplaced(offset)] {
            let mut fs = ModelFs::default();
            fs.external("a.md", text("original"), true);
            fs.inject(Phase::TrashMove, [fault]);
            let moved = fs.trash_move("a.md", "payload");
            assert!(moved.result.is_err(), "{offset}/{fault:?}");
            assert_eq!(moved.result.unwrap_err().operation, Some("GraphRootMoved"));
            assert!(!fs.files.keys().any(|key| key.starts_with("dir/")
                || key.starts_with("graph/")
                || key.starts_with("trash/")));
        }
    }
}

pub(super) fn send(host: &mut Host<ModelFs>, key: &str, kind: RequestKind) -> Disposition {
    let request = Request {
        id: host.last_admitted + 1,
        generation: host.generation,
        page: key.into(),
        kind,
    };
    assert_eq!(host.admit(request), Disposition::Applied);
    assert_eq!(host.dequeue(), Disposition::Pending);
    host.apply_request()
}

/// "Use disk" for the text `key` holds now.
pub(super) fn gives_up<F: HostIo>(host: &Host<F>, key: &str) -> RequestKind {
    RequestKind::Discard(host.pages.get(key).map_or(0, |page| page.version), None)
}

pub(super) fn discard(host: &mut Host<ModelFs>, key: &str) -> Disposition {
    let kind = gives_up(host, key);
    send(host, key, kind)
}

pub(super) fn open(host: &mut Host<ModelFs>, key: &str) {
    assert_eq!(send(host, key, RequestKind::Open), Disposition::Applied);
    host.receive(key);
}

pub(super) fn edit(host: &mut Host<ModelFs>, key: &str, bytes: &str) {
    let version = host.pages[key].version;
    assert_eq!(
        send(
            host,
            key,
            RequestKind::Submit {
                bytes: text(bytes),
                version,
                resolve: None,
                from: None,
            }
        ),
        Disposition::Applied
    );
    host.receive(key);
}

pub(super) fn drain(host: &mut Host<ModelFs>) {
    for _ in 0..200 {
        if host.worker.is_none() {
            return;
        }
        host.advance_draft();
    }
    panic!("draft worker failed to reach terminal state on a recovered disk");
}

pub(super) fn draft(host: &mut Host<ModelFs>, key: &str) {
    assert_eq!(host.begin_draft(key), Disposition::Pending);
    drain(host);
}

pub(super) fn risk(host: &mut Host<ModelFs>, key: &str) {
    assert_eq!(host.start_save(key), Disposition::Pending);
    host.fs.inject(Phase::PageTemp, [Fault::Before]);
    host.advance_save();
    assert!(host.pages[key].risk);
}

pub(super) fn saved(host: &mut Host<ModelFs>, key: &str) {
    assert_eq!(host.start_save(key), Disposition::Pending);
    for _ in 0..10 {
        if host.job.is_none() {
            break;
        }
        let epoch = host.fs.epochs.get(key).copied().unwrap_or(0);
        host.advance_save_at(epoch);
    }
    assert!(host.pages[key].clean());
}

pub(super) fn restart(host: &mut Host<ModelFs>, power: bool, keep_drafts: bool) {
    host.stop();
    if power {
        host.fs.power(&BTreeSet::new(), keep_drafts);
    } else {
        host.fs.crash();
    }
    assert!(matches!(
        host.launch(),
        Disposition::Applied | Disposition::Pending
    ));
    drain(host);
}

#[test]
fn custody_survives_dequeue_and_window_generation_change() {
    let mut h = host();
    open(&mut h, "a.md");
    let version = h.pages["a.md"].version;
    let request = Request {
        id: 2,
        generation: h.generation,
        page: "a.md".into(),
        kind: RequestKind::Submit {
            bytes: text("unsaved"),
            version,
            resolve: None,
            from: None,
        },
    };
    h.admit(request.clone());
    assert_eq!(h.abstract_queue(), vec![request.clone()]);
    h.dequeue();
    assert_eq!(h.abstract_queue(), vec![request]);
    h.window_crash();
    assert_eq!(h.apply_request(), Disposition::Applied);
    assert_eq!(h.pages["a.md"].buf, text("unsaved"));
    assert!(h.outbox.is_empty());
}

#[test]
fn outbox_coalesces_newest_push_with_unread_answer() {
    let mut h = host();
    assert_eq!(
        send(&mut h, "a.md", RequestKind::Open),
        Disposition::Applied
    );
    let answer = h.outbox["a.md"].answer.clone();
    h.fs.external("a.md", text("external"), true);
    h.observe("a.md");
    let mail = h.receive("a.md").unwrap();
    assert_eq!(mail.answer, answer);
    assert_eq!(mail.page.unwrap().buf, text("external"));
}

#[test]
fn a_late_submit_keeps_the_text_it_was_typed_on_and_equal_byte_read_keeps_risk() {
    let mut h = host();
    open(&mut h, "a.md");
    let typed_on = h.pages["a.md"].buf.clone();
    let old = h.pages["a.md"].version;
    h.fs.external("a.md", text("external"), true);
    h.observe("a.md");
    send(
        &mut h,
        "a.md",
        RequestKind::Submit {
            bytes: text("mine"),
            version: old,
            resolve: None,
            from: Some(typed_on.clone()),
        },
    );
    assert_eq!(h.pages["a.md"].base, Base::Known(typed_on));
    assert!(h.pages["a.md"].unjoined);
    h.fs.external("a.md", text("mine"), true);
    h.observe("a.md");
    assert_eq!(h.pages["a.md"].base, Base::Known(text("mine")));
    assert!(h.pages["a.md"].risk && h.pages["a.md"].typed);
    assert!(!h.pages["a.md"].apart());
}

#[test]
fn equal_bytes_refresh_selects_wseq_at_same_version_in_both_orders() {
    for reverse in [false, true] {
        let mut h = host();
        open(&mut h, "a.md");
        edit(&mut h, "a.md", "mine");
        risk(&mut h, "a.md");
        draft(&mut h, "a.md");
        let old = h.logical_drafts()["a.md"].clone();
        h.fs.external("a.md", text("mine"), true);
        h.observe("a.md");
        h.begin_draft("a.md");
        for _ in 0..3 {
            h.advance_draft();
        }
        assert_eq!(h.logical_drafts()["a.md"], old, "durable but not applied");
        h.advance_draft();
        let new = h.logical_drafts()["a.md"].clone();
        assert_eq!(old.version, new.version);
        assert!(new.wseq > old.wseq);
        assert_ne!(new.base, old.base);
        let mut files = h.fs.draft_files(false);
        if reverse {
            files.reverse();
        }
        assert_eq!(drafts::scan(files).logical["a.md"], new);
        restart(&mut h, false, false);
        assert_eq!(h.pages["a.md"].base, Base::Known(text("mine")));
    }
}

#[test]
fn failed_move_never_removes_receivers_previous_draft_at_any_cut() {
    for cut in 0..12 {
        for power in [false, true] {
            let mut h = host();
            open(&mut h, "a.md");
            open(&mut h, "b.md");
            edit(&mut h, "b.md", "previous promised");
            risk(&mut h, "b.md");
            draft(&mut h, "b.md");
            let original = h.logical_drafts()["b.md"].clone();
            let sv = h.pages["a.md"].version;
            let dv = h.pages["b.md"].version;
            h.fs.inject(
                Phase::DraftSync,
                [Fault::Before, Fault::Before, Fault::Before],
            );
            assert_eq!(
                send(
                    &mut h,
                    "a.md",
                    RequestKind::Move {
                        receiver: "b.md".into(),
                        source_text: text("source remainder"),
                        receiver_text: text("moved"),
                        source_version: sv,
                        receiver_version: dv,
                    }
                ),
                Disposition::Pending
            );
            for _ in 0..cut {
                h.advance_draft();
            }
            if h.worker.is_none() {
                assert_eq!(h.logical_drafts()["b.md"], original);
                assert!(!h.outbox["b.md"].answer.as_ref().unwrap().took);
            }
            restart(&mut h, power, false);
            let recovered = h.pages["b.md"].buf.clone();
            if !power && (2..=5).contains(&cut) {
                assert_eq!(recovered, text("moved"));
            } else {
                assert_eq!(
                    recovered,
                    text("previous promised"),
                    "cut {cut}, power {power}"
                );
            }
        }
    }
}

#[test]
fn pending_operation_reserves_allocator_and_custody_until_application() {
    let mut h = host();
    open(&mut h, "a.md");
    open(&mut h, "b.md");
    open(&mut h, "c.md");
    let version = h.version;
    let a = h.pages["a.md"].version;
    let b = h.pages["b.md"].version;
    send(
        &mut h,
        "a.md",
        RequestKind::Move {
            receiver: "b.md".into(),
            source_text: text("rest"),
            receiver_text: text("move"),
            source_version: a,
            receiver_version: b,
        },
    );
    let request = h.abstract_queue()[0].clone();
    assert!(h.allocator_busy());
    assert_eq!(h.version, version);
    assert_eq!(h.observe("c.md"), Disposition::Waiting);
    for _ in 0..3 {
        h.advance_draft();
    }
    assert_eq!(h.abstract_queue(), vec![request]);
    assert_eq!(h.pages["b.md"].buf, text("B"));
    assert!(h.outbox.is_empty());
    h.advance_draft();
    assert_eq!(h.pages["b.md"].version, version + 1);
    assert_eq!(h.pages["a.md"].version, version + 2);
    assert!(h.abstract_queue().is_empty());
    drain(&mut h);
    assert!(!h.allocator_busy());
}

#[test]
fn move_changes_receivers_draft_only_when_source_was_already_at_risk() {
    let mut h = host();
    open(&mut h, "a.md");
    open(&mut h, "b.md");
    edit(&mut h, "a.md", "old source draft");
    risk(&mut h, "a.md");
    draft(&mut h, "a.md");
    let old = h.logical_drafts()["a.md"].clone();
    let a = h.pages["a.md"].version;
    let b = h.pages["b.md"].version;
    send(
        &mut h,
        "a.md",
        RequestKind::Move {
            receiver: "b.md".into(),
            source_text: text("new source remainder"),
            receiver_text: text("received"),
            source_version: a,
            receiver_version: b,
        },
    );
    drain(&mut h);
    assert_eq!(h.logical_drafts()["a.md"], old);
    assert_eq!(h.pages["a.md"].buf, text("new source remainder"));
    draft(&mut h, "a.md");
    assert_eq!(
        h.logical_drafts()["a.md"].bytes,
        text("new source remainder")
    );
}

#[test]
fn post_unlink_sync_failure_retries_sync_only_for_cleanup_retirement_and_removal() {
    for cleanup in [false, true] {
        let mut fs = ModelFs::default();
        let record = Record {
            page: "a.md".into(),
            wseq: 1,
            version: 1,
            base: Base::Unknown,
            bytes: text("mine"),
        };
        let mut task = Vehicle::write(drafts::page_name("a.md"), &[record]);
        for _ in 0..3 {
            task.advance(&mut fs);
        }
        task.advance(&mut fs);
        assert_eq!(task.stage, Stage::Present);
        task.stage = if cleanup {
            Stage::CleanupUnlink
        } else {
            Stage::Unlink
        };
        fs.inject(Phase::DraftSync, [Fault::Before]);
        task.advance(&mut fs);
        task.advance(&mut fs);
        let unlink_calls = fs
            .calls
            .iter()
            .filter(|p| **p == Phase::DraftUnlink)
            .count();
        assert_eq!(fs.draft_files(false).len(), 0);
        assert_eq!(fs.draft_files(true).len(), 1);
        task.advance(&mut fs);
        assert_eq!(task.stage, Stage::Absent);
        assert!(fs.draft_files(true).is_empty());
        assert_eq!(
            fs.calls
                .iter()
                .filter(|p| **p == Phase::DraftUnlink)
                .count(),
            unlink_calls
        );
    }
}

#[test]
fn oldest_first_removal_never_uncovers_older_record_and_abs_retains_newest() {
    for cut in 0..10 {
        let mut h = host();
        open(&mut h, "a.md");
        edit(&mut h, "a.md", "mine");
        risk(&mut h, "a.md");
        draft(&mut h, "a.md");
        let latest = h.logical_drafts()["a.md"].clone();
        let mut older = latest.clone();
        older.wseq -= 1;
        // Use a positive, globally distinct sequence for the older vehicle.
        let mut newest = latest.clone();
        newest.wseq = 3;
        older.wseq = 1;
        h.fs.files.clear();
        h.fs.stable.clear();
        for r in [older, newest.clone()] {
            let name = format!("draft/{}", drafts::page_name("a.md"));
            let bytes: Arc<[u8]> = Arc::from(drafts::encode(&[r]));
            h.fs.files.insert(name.clone(), bytes.clone());
            h.fs.stable.insert(name, bytes);
        }
        // User discard ends the current draft obligation when disk differs.
        h.fs.external("a.md", text("different"), true);
        discard(&mut h, "a.md");
        assert!(!h.pages["a.md"].risk);
        h.begin_draft("a.md");
        for _ in 0..cut {
            h.advance_draft();
        }
        if h.worker.is_some() {
            assert_eq!(h.logical_drafts()["a.md"], newest);
        }
        let physical = drafts::scan(h.fs.draft_files(true)).logical;
        assert!(physical.get("a.md").is_none_or(|r| r.wseq == 3));
        restart(&mut h, true, false);
        assert!(h.pages.get("a.md").is_none_or(|p| p.buf == text("mine")));
    }
}

#[test]
fn save_guard_mismatch_and_uncertain_never_report_clean() {
    let mut h = host();
    open(&mut h, "a.md");
    edit(&mut h, "a.md", "mine");
    h.start_save("a.md");
    h.advance_save();
    h.fs.external("a.md", text("external"), true);
    h.advance_save_at(1);
    assert!(h.job.is_none());
    assert!(h.asks("a.md") && h.pages["a.md"].risk);
    let version = h.pages["a.md"].version;
    send(
        &mut h,
        "a.md",
        RequestKind::Submit {
            bytes: text("mine"),
            version,
            resolve: Some(text("external")),
            from: None,
        },
    );
    h.start_save("a.md");
    h.advance_save(); // temp
    h.advance_save_at(1); // publish
    h.fs.inject(Phase::PageSync, [Fault::Before]);
    h.advance_save_at(1);
    assert!(h.pages["a.md"].risk && h.pages["a.md"].typed);
    // What is typed from here on is typed on this file.
    assert_eq!(h.pages["a.md"].base, Base::Known(text("mine")));
    assert_eq!(h.fs.files["graph/a.md"].as_ref(), b"mine");
    assert_eq!(h.fs.stable["graph/a.md"].as_ref(), b"external");
}

#[test]
fn deletion_durably_copies_trash_before_source_removal_at_power_cut() {
    let mut h = host();
    assert_eq!(h.delete("a.md"), Disposition::Pending);
    drain(&mut h);
    h.start_save("a.md");
    h.advance_save(); // guard
    h.advance_save(); // marker
    h.advance_save(); // move
    h.advance_save(); // custody
    assert_eq!(h.job.as_ref().unwrap().phase, SavePhase::DirectorySync);
    assert!(h.fs.stable.contains_key("graph/a.md"));
    assert!(h.fs.stable.keys().any(|k| k.starts_with("trash/a.md/")));
    restart(&mut h, true, false);
    assert_eq!(h.fs.files["graph/a.md"].as_ref(), b"A");
    assert!(h.fs.files.keys().any(|k| k.starts_with("trash/a.md/")));
    assert_eq!(h.pages["a.md"].buf, None);
}

#[test]
fn completed_trash_move_error_keeps_observed_removal_and_reports_uncertain() {
    let mut h = host();
    h.delete("a.md");
    drain(&mut h);
    h.start_save("a.md");
    h.advance_save(); // guard
    h.advance_save(); // marker
    h.fs.inject(Phase::TrashMove, [Fault::After]);
    h.advance_save();
    assert!(h.job.is_none());
    assert!(h.pages["a.md"].risk);
    assert!(!h.fs.files.contains_key("graph/a.md"));
    assert!(h.events.contains(&Event::Removed {
        page: "a.md".into(),
        bytes: text("A")
    }));
    assert!(h.events.iter().any(|e| matches!(
        e,
        Event::SaveOutcome { page, outcome: Outcome::Uncertain, .. } if page == "a.md"
    )));
}

#[test]
fn repeated_starts_retain_one_record_of_an_operation() {
    let mut h = host();
    h.delete("a.md");
    drain(&mut h);
    let record = h.fs.draft_files(true);
    assert_eq!(record.len(), 1);
    // A start gives a page its record's version and writes no other record.
    for _ in 0..3 {
        restart(&mut h, false, false);
        assert!(h.worker.is_none());
        assert_eq!(h.fs.draft_files(true), record);
    }
}

/// RENAME-COST L1/L2: an applied operation's pages save at once and its vehicle
/// stands, also through a refresh of one of its pages, done or failed. Once
/// nothing is owed, a removal retires it after a durable copy of a text that
/// still waits (a failed copy is retried).
#[test]
fn operation_vehicle_stands_through_a_refresh_and_its_removal_retries_failed_copy() {
    for refresh_fails in [false, true] {
        let mut h = host();
        h.fs.external("b.md", text("- [[A]] unrelated"), true);
        open(&mut h, "b.md");
        unpaired_operation(&mut h, "- [[A]] unrelated", "- [[C]] unrelated");
        assert_eq!(h.pages["b.md"].buf, text("- [[C]] unrelated"));
        let files = h.fs.draft_files(true);
        assert!(files.len() == 1 && files[0].0.starts_with("op-"));
        edit(&mut h, "b.md", "- [[C]] edited");
        assert_eq!(h.begin_draft("b.md"), Disposition::Pending);
        if refresh_fails {
            h.fs.inject(Phase::DraftTemp, [Fault::Before]);
        }
        drain(&mut h);
        let scan = drafts::scan(h.fs.draft_files(true));
        assert_eq!(scan.files[&files[0].0].len(), 3, "the vehicle stays whole");
        assert_eq!(scan.files.len(), 2 - usize::from(refresh_fails));
        let b = ["- [[C]] edited", "- [[C]] unrelated"][usize::from(refresh_fails)];
        assert_eq!(scan.logical["b.md"].bytes, text(b));
        // Nothing is owed any more, and c's text waits: it needs its own copy.
        saved(&mut h, "a.md");
        saved(&mut h, "b.md");
        h.fs.external("c.md", text("foreign c"), true);
        assert_eq!(h.observe("c.md"), Disposition::Applied);
        assert!(h.asks("c.md"));
        h.fs.inject(Phase::DraftTemp, [Fault::Before]);
        assert_eq!(h.begin_draft("b.md"), Disposition::Pending);
        drain(&mut h);
        let scan = drafts::scan(h.fs.draft_files(true));
        assert_eq!((scan.files.len(), scan.logical.len()), (1, 1));
        assert!(scan.files.keys().all(|name| name.starts_with("p-")));
        assert_eq!(scan.logical["c.md"].bytes, text("A"));
    }
}

/// An operation's three records without a move (the legacy operation body,
/// which a removal absorbs once nothing is owed): a.md's deletion,
/// c.md taking a.md's text, and b.md's `new` over `old`.
pub(super) fn unpaired_operation(h: &mut Host<ModelFs>, old: &str, new: &str) {
    let effects = BTreeMap::from([
        ("a.md".to_string(), (None, text("A"))),
        ("b.md".to_string(), (text(new), text(old))),
        ("c.md".to_string(), (text("A"), None)),
    ]);
    assert_eq!(h.apply(&effects, &[]), Disposition::Pending);
    drain(h);
    let files = h.fs.draft_files(true);
    assert!(files.len() == 1 && drafts::pairs_of(&files[0].1).is_none());
}

/// The paired case of the refresh above: a rename's operation draft is
/// immutable. The refresh is a newer page draft that wins for b's text; the
/// operation draft keeps every record (a's source text included) whole, and
/// a failed refresh keeps it whole too, with b's operation text logical.
#[test]
fn a_paired_operation_draft_stays_whole_through_a_refresh() {
    for refresh_fails in [false, true] {
        let mut h = host();
        h.fs.external("b.md", text("- [[A]] unrelated"), true);
        open(&mut h, "b.md");
        assert_eq!(
            h.rename("a.md", "c.md", &BTreeSet::new(), "A", "C",),
            Disposition::Pending
        );
        drain(&mut h);
        assert_eq!(h.pages["b.md"].buf, text("- [[C]] unrelated"));
        let files = h.fs.draft_files(true);
        assert!(files.len() == 1 && drafts::pairs_of(&files[0].1).is_some());
        let op = files[0].clone();
        edit(&mut h, "b.md", "- [[C]] edited");
        assert_eq!(h.begin_draft("b.md"), Disposition::Pending);
        if refresh_fails {
            h.fs.inject(Phase::DraftTemp, [Fault::Before]);
        }
        drain(&mut h);
        let files = h.fs.draft_files(true);
        assert!(files.contains(&op), "the operation draft stays whole");
        let scan = drafts::scan(files.clone());
        assert_eq!(scan.files[&op.0].len(), 3, "every record kept");
        assert_eq!(scan.logical.len(), 3);
        if refresh_fails {
            assert_eq!(files.len(), 1);
            assert_eq!(scan.logical["b.md"].bytes, text("- [[C]] unrelated"));
            assert!(h
                .events
                .iter()
                .any(|e| matches!(e, Event::DraftError { .. })));
        } else {
            assert_eq!(files.len(), 2, "the operation and b's newer draft");
            assert_eq!(scan.logical["b.md"].bytes, text("- [[C]] edited"));
        }
        saved(&mut h, "c.md");
    }
}

#[test]
fn unclean_referrer_refuses_rename_without_io_or_buffer_side_effects() {
    let mut h = host();
    open(&mut h, "b.md");
    edit(&mut h, "b.md", "- [[A]] mine");
    let before = h.pages.clone();
    let version = h.version;
    assert_eq!(
        h.rename("a.md", "c.md", &BTreeSet::from(["b.md".into()]), "A", "C",),
        Disposition::Refused
    );
    assert_eq!(h.pages, before);
    assert_eq!(h.version, version);
    assert!(h.fs.draft_files(false).is_empty());
}

#[test]
fn switch_waits_for_final_answer_and_durable_draft_removal() {
    let mut h = host();
    open(&mut h, "a.md");
    let version = h.pages["a.md"].version;
    send(
        &mut h,
        "a.md",
        RequestKind::Submit {
            bytes: text("mine"),
            version,
            resolve: None,
            from: None,
        },
    );
    assert_eq!(h.switch_ready(h.last_applied), Disposition::Waiting);
    h.receive("a.md");
    assert_eq!(h.switch_ready(h.last_applied), Disposition::Applied);
    h.switch_request();
    draft(&mut h, "a.md");
    assert!(h.can_switch());
    saved(&mut h, "a.md");
    assert!(!h.can_switch());
    draft(&mut h, "a.md");
    assert!(h.can_switch());
    h.switch_abort();
    assert!(h.admission_open);
}

#[test]
fn launch_seeds_all_readable_versions_and_canonical_unknown_base() {
    let mut h = host();
    let records = [
        Record {
            page: "a.md".into(),
            wseq: 10,
            version: 80,
            base: Base::Unknown,
            bytes: text("mine"),
        },
        Record {
            page: "c.md".into(),
            wseq: 11,
            version: 50,
            base: Base::Known(None),
            bytes: None,
        },
    ];
    let name = drafts::op_name();
    h.fs.draft_temp(&name, &drafts::encode(&records), &Dated::After(vec![]))
        .unwrap();
    h.fs.draft_rename(&name).unwrap();
    restart(&mut h, false, false);
    // Each page at its record's version; the next ones follow the highest.
    assert_eq!(h.pages["a.md"].version, 80);
    assert_eq!(h.pages["c.md"].version, 50);
    assert_eq!((h.version, h.wseq), (80, 11));
    let a = &h.pages["a.md"];
    assert!(a.typed && a.risk && !a.conflict);
    assert_eq!(a.obs, None);
    assert_eq!(a.base, Base::Unknown);
    let scan = drafts::scan(h.fs.draft_files(true));
    assert_eq!((scan.files.len(), scan.logical.len()), (1, 2));
}

/// STEP3 §1: launch plans its path locks before any side effect, so the
/// driver's revalidating poll is the first to quarantine or report.
#[test]
fn launch_takes_its_locks_before_quarantining_an_unreadable_vehicle() {
    let mut h = host();
    let record = Record {
        page: "a.md".into(),
        wseq: 1,
        version: 1,
        base: Base::Unknown,
        bytes: text("one"),
    };
    let name = drafts::page_name("a.md");
    h.fs.draft_temp(&name, &drafts::encode(&[record]), &Dated::After(vec![]))
        .unwrap();
    h.fs.draft_rename(&name).unwrap();
    h.fs.files.insert(
        "draft/p-corrupt.draft".into(),
        Arc::from(b"torn".as_slice()),
    );
    h.stop();
    h.fs.crash();
    h.held = Some(BTreeSet::new());
    assert_eq!(h.launch(), Disposition::Waiting);
    assert_eq!(h.lock_request, Some(BTreeSet::from(["a.md".into()])));
    assert!(h.fs.files.contains_key("draft/p-corrupt.draft"));
    assert!(h.events.is_empty());
    h.held = h.lock_request.take();
    assert!(matches!(
        h.launch(),
        Disposition::Applied | Disposition::Pending
    ));
    assert!(!h.fs.files.contains_key("draft/p-corrupt.draft"));
    assert_eq!(h.pages["a.md"].buf, text("one"));
}

/// M2 (plan v3 §4) on the model filesystem: process-crash survivors that
/// launch cannot sync stay buffered at risk and unretired, every draft
/// effect fails without touching a file, and the census claims no
/// durability. A Retry's sync makes them durable and retires the older.
#[test]
fn m2_an_unsynced_launch_retires_nothing_until_a_retry_syncs_the_census() {
    let mut h = host();
    let mut names = vec![];
    for (wseq, bytes) in [(1, "older"), (2, "newest")] {
        let record = Record {
            page: "a.md".into(),
            wseq,
            version: wseq,
            base: Base::Unknown,
            bytes: text(bytes),
        };
        let name = drafts::page_name("a.md");
        h.fs.draft_temp(&name, &drafts::encode(&[record]), &Dated::After(vec![]))
            .unwrap();
        h.fs.draft_rename(&name).unwrap();
        names.push(name);
    }
    h.stop();
    h.fs.crash();
    h.fs.inject(Phase::DraftSync, [Fault::Before]);
    h.held = Some(BTreeSet::from(["a.md".into()]));
    assert_eq!(h.launch(), Disposition::Applied);
    assert!(h.alive && h.worker.is_none());
    assert!(h.fs.draft_status().unavailable.is_some());
    assert!(h.pages["a.md"].risk && h.pages["a.md"].typed);
    assert_eq!(h.pages["a.md"].buf, text("newest"));
    assert!(h.fs.draft_files(true).is_empty());
    let files = h.fs.files.clone();
    assert!(h.fs.draft_unlink(&names[0]).is_err());
    assert!(h
        .fs
        .draft_temp("p-new.draft", b"x", &Dated::After(vec![]))
        .is_err());
    assert_eq!(h.fs.files, files);
    assert_eq!(h.drafts_retry(), Ok(Disposition::Pending));
    while h.worker.is_some() {
        h.advance_draft();
    }
    assert_eq!(h.fs.draft_status(), DraftStatus::default());
    let durable: Vec<_> = h.fs.draft_files(true).into_iter().map(|(n, _)| n).collect();
    assert_eq!(durable, [names[1].clone()]);
    assert_eq!(h.pages["a.md"].buf, text("newest"));
}

#[test]
fn unreadable_files_are_preserved_and_equal_wseq_disagreement_is_quarantined() {
    let mut h = host();
    let one = Record {
        page: "a.md".into(),
        wseq: 1,
        version: 1,
        base: Base::Unknown,
        bytes: text("one"),
    };
    let mut two = one.clone();
    two.bytes = text("two");
    for records in [vec![one], vec![two]] {
        let name = drafts::page_name("a.md");
        h.fs.draft_temp(&name, &drafts::encode(&records), &Dated::After(vec![]))
            .unwrap();
        h.fs.draft_rename(&name).unwrap();
    }
    h.fs.files.insert(
        "draft/p-corrupt.draft".into(),
        Arc::from(b"torn".as_slice()),
    );
    restart(&mut h, false, false);
    assert!(h.pages.is_empty());
    assert_eq!(
        h.fs.files
            .keys()
            .filter(|k| k.starts_with("unreadable/"))
            .count(),
        3
    );
    assert_eq!(
        h.events
            .iter()
            .filter(|e| matches!(e, Event::Unreadable(_)))
            .count(),
        3
    );
}

#[test]
fn weak_graph_does_not_weaken_app_data_and_power_reverts_only_unsynced_names() {
    let mut h = host();
    h.fs.weak_graph = true;
    open(&mut h, "a.md");
    edit(&mut h, "a.md", "mine");
    risk(&mut h, "a.md");
    draft(&mut h, "a.md");
    saved(&mut h, "a.md");
    assert_eq!(h.fs.stable["graph/a.md"].as_ref(), b"A");
    restart(&mut h, true, false);
    assert_eq!(h.pages["a.md"].buf, text("mine"));
    assert_eq!(h.fs.files["graph/a.md"].as_ref(), b"A");
}
/// The production files that name the page host surface: the census
/// writers (STEP3 §7), the binding's host slot, restore and retirement, the
/// page commands, the graph-window binding that starts the host and
/// answers `load_graph` (step 3b P1, P2b), and the CLI owner's write path,
/// which submits one planned page operation through the same host as the
/// app's commands (CLI slice 2, SLICE2-DESIGN §1).
const CENSUS_CALL_SITES: &[&str] = &[
    "crates/tine-ops/src/pages.rs",
    // Written-name Create applies an exclusive save through the page host.
    "crates/tine-ops/src/pages/create.rs",
    "crates/tine-ops/src/pages_refusal.rs",
    "crates/tine-ops/src/pages_rename_plan.rs",
    // `pages::rename_page_as`, the rename's census-writer entry, split out
    // of pages.rs along the size-ratchet seam (`#[path]` child of `pages`).
    "crates/tine-ops/src/pages_rename_offer.rs",
    // `pages::delete_page_expected` and `pages::delete_page_file` (GH #978),
    // split out of pages.rs along the same seam (`#[path]` child of `pages`).
    "crates/tine-ops/src/pages_delete.rs",
    "crates/tine-pagehost/src/conflicts.rs",
    "crates/tine-pagehost/src/host_write.rs",
    "crates/tine-pagehost/src/lib.rs",
    "crates/tine-ops/src/journals.rs",
    "crates/tine-ops/src/pdf_graph.rs",
    "crates/tine-ops/src/guide.rs",
    "src-tauri/src/state.rs",
    "src-tauri/src/backup/restore.rs",
    "src-tauri/src/host_retirement.rs",
    "src-tauri/src/page_commands.rs",
    "src-tauri/src/graph.rs",
    "crates/tine-owner/src/verbs.rs",
    "crates/tine-owner/src/write.rs",
    "src-tauri/src/owner/mod.rs",
    "crates/tine-owner/src/pages.rs",
    // ADR 0078: audited HostOps, already in write_sites.toml.
    "crates/tine-owner/src/git_pull.rs",
];

/// Production `PageHost::start(` lines the census below saw.
static PRODUCTION_STARTS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Where a held page's text lives is read through `Host::holding`: the
/// doors that let a key go or report it (the binding files whole, and the
/// door functions of `mod.rs` and `progress.rs` by name) read no applied
/// page, clean, risk or conflict bit, logical state, durable draft or
/// paired-draft retention themselves, outside the listed planners. The
/// applied pages lag admitted input: a barrier that read them vouched for a
/// deletion before its file moved. Textual and line-based: an alias, or an
/// expression split across lines, escapes it.
#[test]
fn barrier_queries_read_the_logical_state() {
    const BANS: &[&str] = &[
        "host.pages",
        ".clean()",
        ".risk",
        ".conflict",
        "exact_copy(",
        "draft_of(",
        "pair_retains(",
        "logical(",
    ];
    // (file, enclosing fn, why it may read them)
    const PLANNERS: &[(&str, &str, &str)] = &[
        (
            "binding.rs",
            "own",
            "an orphan from the start: ownership, not a let-go",
        ),
        (
            "binding.rs",
            "collect",
            "a delivery's ownership, handoff and mail bookkeeping",
        ),
        (
            "binding.rs",
            "source",
            "a submit's source text: admission reads the applied page",
        ),
        (
            "binding_launch.rs",
            "quiescent_for_tests",
            "a test-only drain check",
        ),
        (
            "binding_publication.rs",
            "pages_recoverable",
            "a test-only barrier",
        ),
        (
            "binding_retained.rs",
            "try_identify",
            "whether `open` still runs its create checks; not a barrier answer",
        ),
    ];
    // (file, source, its door functions; None: every function)
    let files: [(&str, &str, Option<&[&str]>); 7] = [
        ("binding.rs", include_str!("binding.rs"), None),
        ("binding_delete.rs", include_str!("binding_delete.rs"), None),
        ("binding_launch.rs", include_str!("binding_launch.rs"), None),
        (
            "binding_publication.rs",
            include_str!("binding_publication.rs"),
            None,
        ),
        (
            "binding_retained.rs",
            include_str!("binding_retained.rs"),
            None,
        ),
        (
            "mod.rs",
            include_str!("mod.rs"),
            Some(&["can_switch", "close_clean"]),
        ),
        (
            "progress.rs",
            include_str!("progress.rs"),
            Some(&["retiring"]),
        ),
    ];
    // A ban ending in a name matches only the whole name (`.conflict`, not
    // `.conflicted_input`).
    let reads = |line: &str, ban: &str| {
        line.match_indices(ban).any(|(at, _)| {
            ban.ends_with(['(', ')'])
                || !(line[at + ban.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_'))
        })
    };
    for (file, source, doors) in files {
        let mut function = "";
        for line in source.lines() {
            let code = line.trim_start();
            if code.starts_with("//") {
                continue;
            }
            let mut decl = code;
            if let Some(rest) = decl.strip_prefix("pub") {
                let rest = rest.strip_prefix('(').and_then(|r| r.split_once(')'));
                decl = rest.map_or(&decl[3..], |(_, r)| r).trim_start();
            }
            if let Some(rest) = decl.strip_prefix("fn ") {
                function = rest.split(['(', '<']).next().unwrap_or("");
            }
            if doors.is_some_and(|doors| !doors.contains(&function)) {
                continue;
            }
            if let Some(ban) = BANS.iter().find(|ban| reads(line, ban)) {
                assert!(
                    PLANNERS
                        .iter()
                        .any(|(f, name, _)| *f == file && *name == function),
                    "where a held page's text lives is read through `Host::holding`: \
                     {file} `{function}` reads `{ban}`: {line}"
                );
            }
        }
    }
}

#[test]
fn host_and_oracle_stay_private_one_path_starts_a_host_and_runtime_has_no_filesystem_escape() {
    let root = option_env!("TINE_HOST_REPO_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
    /// A `#[cfg(test)]` gate, alone or narrowed (`#[cfg(all(test, desktop))]`
    /// keeps a desktop-only test module out of the mobile test builds).
    fn test_gate(line: &str) -> bool {
        line == "#[cfg(test)]" || (line.starts_with("#[cfg(all(test, ") && line.ends_with("))]"))
    }
    /// Whether `parent` declares the sibling `file` as a module, under a test
    /// gate when `gated`.
    fn declares(parent: &str, file: &str, gated: bool) -> bool {
        let stem = file.trim_end_matches(".rs");
        let lines: Vec<_> = parent.lines().collect();
        lines.iter().enumerate().any(|(i, line)| {
            let named = *line == format!("mod {stem};") || *line == format!("#[path = \"{file}\"]");
            named && (!gated || (i > 0 && test_gate(lines[i - 1])))
        })
    }
    fn word_char(c: char) -> bool {
        c.is_alphanumeric() || c == '_'
    }
    fn names(line: &str, name: &str) -> bool {
        line.match_indices(name).any(|(at, _)| {
            !line[..at].chars().next_back().is_some_and(word_char)
                && !line[at + name.len()..]
                    .chars()
                    .next()
                    .is_some_and(word_char)
        })
    }
    /// `in_test`: `dir` is a directory module declared under `#[cfg(test)]`
    /// (`mod x;` gated, with `x/mod.rs`), so all of it is test code.
    fn visit(root: &std::path::Path, dir: &std::path::Path, in_test: bool) {
        let paths: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        let siblings: Vec<String> = paths
            .iter()
            .filter(|path| path.extension().is_some_and(|ext| ext == "rs"))
            .map(|path| std::fs::read_to_string(path).unwrap())
            .collect();
        for path in paths {
            if path.is_dir() {
                let module = format!("{}.rs", path.file_name().unwrap().to_string_lossy());
                let gated = in_test
                    || siblings
                        .iter()
                        .any(|parent| declares(parent, &module, true));
                visit(root, &path, gated);
                continue;
            }
            if path.extension().is_none_or(|ext| ext != "rs") {
                continue;
            }
            // `/`-joined on every platform: Windows paths display with `\`.
            let relative = path
                .strip_prefix(root)
                .unwrap()
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            // An integration test crate cannot name a private module; there
            // "page_host" is only a path string (the I-21 owner census). An
            // example is in no shipped binary: `graph_heap_probe` starts a host
            // to measure it.
            if relative.contains("/page_state/")
                || relative.contains("/page_host/")
                || relative.contains("/tests/")
                || relative.contains("/examples/")
            {
                continue;
            }
            let source = std::fs::read_to_string(&path).unwrap();
            let name = path.file_name().unwrap().to_string_lossy();
            let store_below_host = relative.starts_with("crates/tine-store/")
                && !name.starts_with("test_")
                && !name.ends_with("_tests.rs")
                && name != "tests.rs";
            // Test code: a file a sibling declares under `#[cfg(test)]`, and a
            // top-level `#[cfg(test)] mod … {` up to its closing `}`.
            let mut test_code = in_test
                || name.starts_with("test_")
                || siblings.iter().any(|parent| declares(parent, &name, true));
            let test_file = test_code;
            let lines: Vec<&str> = source.lines().collect();
            for (i, line) in lines.iter().enumerate() {
                if line.trim_start().starts_with("//") {
                    continue;
                }
                if test_gate(line)
                    && lines
                        .get(i + 1)
                        .is_some_and(|next| next.starts_with("mod ") && next.ends_with('{'))
                {
                    test_code = true;
                } else if *line == "}" && !test_file {
                    test_code = false;
                }
                if store_below_host && !test_code {
                    if let Some(name) = [
                        "ApplyRefusal",
                        "DiskToken",
                        "DraftOwnership",
                        "DraftStatus",
                        "HostRead",
                        "HostReadError",
                        "PageHost",
                        "PageMail",
                        "PageOperation",
                        "PublishedRevision",
                        "Reloaded",
                        "StopMode",
                        "StopState",
                        "Stopped",
                        "host_write",
                    ]
                    .into_iter()
                    .find(|name| names(line, name))
                    {
                        panic!("store names host item {name}: {relative}: {line}");
                    }
                }
                // The host-operation surface (approved by Martin 2026-10-10) is named only
                // where a page writer hands a host an operation or the binding
                // keeps one (STEP3 §7). Exactly one production path starts a
                // host, `graph.rs` `launch_host`: the graph-window binding
                // (`load_graph_for_label`, step 3b P2b) and the command-line
                // owner (`owner::serve`, one per graph by the owner lock) both
                // call it. A second would be a second driver on the graph's drafts.
                if !test_code && line.contains("PageHost::start(") {
                    assert_eq!(
                        relative, "src-tauri/src/graph.rs",
                        "a page host starts outside graph.rs launch_host: {relative}: {line}"
                    );
                    PRODUCTION_STARTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    // Its kinds sink is the app's edit-kinds log (N1, OG-RULES
                    // Rule 8, STEP3 §3.2; 318a6f40a dropped the log once).
                    let call = lines[i..]
                        .iter()
                        .take_while(|line| !line.trim_start().starts_with(')'))
                        .any(|line| line.contains("page_commands::log_edit_kinds"));
                    assert!(
                        call,
                        "the page host start does not log edit kinds: {relative}: {line}"
                    );
                }
                assert!(
                    test_code || !line.contains("start_for_tests"),
                    "a production path starts a test page host: {relative}: {line}"
                );
                let exported = [
                    "DiskToken",
                    "DraftStatus",
                    "Input",
                    // `Opened` too, unlisted: a common word (capture_target,
                    // flight_store), reached only through `PageHost::open`.
                    "PageHost",
                    "PageMail",
                    "PageOperation",
                    "PageRefusal",
                    "Reloaded",
                    "HostInputs",
                    "StopMode",
                    "StopState",
                    "Stopped",
                ]
                .into_iter()
                .find(|name| names(line, name));
                if let Some(name) = exported.filter(|_| !test_code) {
                    assert!(
                        CENSUS_CALL_SITES.contains(&relative.as_str())
                            || relative.starts_with("crates/tine-store/")
                            || relative.starts_with("crates/tine-engine/"),
                        "page host name {name} outside the census-writer call sites \
                         (STEP3 §7; exemplar crates/tine-pagehost/src/conflicts.rs \
                         fold_pair): {relative}: {line}"
                    );
                }
                if relative == "crates/tine-pagehost/src/lib.rs"
                    && [
                        "mod page_state;",
                        "mod page_host;",
                        // The Page host export (concept approved by Martin 2026-10-10).
                        "pub use page_host::{",
                        // Fault plants for other crates' tests only, behind
                        // `#[cfg(feature = "test-faults")]` (Q-P2b-2).
                        "pub use page_host::faults as host_faults;",
                    ]
                    .contains(&line.trim())
                {
                    continue;
                }
                assert!(
                    !line.contains("page_state") && !line.contains("page_host"),
                    "production consumer: {relative}: {line}"
                );
            }
        }
    }
    visit(&root, &root.join("crates"), false);
    visit(&root, &root.join("src-tauri/src"), false);
    assert_eq!(
        PRODUCTION_STARTS.load(std::sync::atomic::Ordering::Relaxed),
        1,
        "every production page host starts in one place (graph.rs launch_host)"
    );
    let runtime = [
        ("mod.rs", include_str!("mod.rs")),
        ("binding.rs", include_str!("binding.rs")),
        ("binding_delete.rs", include_str!("binding_delete.rs")),
        ("binding_bridge.rs", include_str!("binding_bridge.rs")),
        ("binding_retained.rs", include_str!("binding_retained.rs")),
        (
            "binding_publication.rs",
            include_str!("binding_publication.rs"),
        ),
        ("binding_apply.rs", include_str!("binding_apply.rs")),
        (
            "binding_test_hooks.rs",
            include_str!("binding_test_hooks.rs"),
        ),
        ("binding_launch.rs", include_str!("binding_launch.rs")),
        ("binding_outside.rs", include_str!("binding_outside.rs")),
        ("binding_read.rs", include_str!("binding_read.rs")),
        ("binding_spelling.rs", include_str!("binding_spelling.rs")),
        ("draft_worker.rs", include_str!("draft_worker.rs")),
        ("drafts.rs", include_str!("drafts.rs")),
        ("driver.rs", include_str!("driver.rs")),
        // Built under the `test-faults` feature only, but scanned as runtime.
        ("faults.rs", include_str!("faults.rs")),
        ("holding.rs", include_str!("holding.rs")),
        ("io.rs", include_str!("io.rs")),
        ("known.rs", include_str!("known.rs")),
        ("logical.rs", include_str!("logical.rs")),
        ("operations.rs", include_str!("operations.rs")),
        ("order.rs", include_str!("order.rs")),
        ("page.rs", include_str!("page.rs")),
        ("progress.rs", include_str!("progress.rs")),
        ("production_guard.rs", include_str!("production_guard.rs")),
        ("save.rs", include_str!("save.rs")),
        ("taken.rs", include_str!("taken.rs")),
        ("settle.rs", include_str!("settle.rs")),
    ];
    // Every runtime file joins this scan; other files are the adapter or a module
    // declared under `#[cfg(test)]` or inside such a module.
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/page_host");
    let mut test_only: BTreeSet<String> = BTreeSet::new();
    let files: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    loop {
        let before = test_only.len();
        for file in &files {
            let gated = runtime
                .iter()
                .any(|(_, parent)| declares(parent, file, true));
            let nested = test_only.iter().any(|parent| {
                declares(
                    &std::fs::read_to_string(dir.join(parent)).unwrap(),
                    file,
                    false,
                )
            });
            if gated || nested {
                test_only.insert(file.clone());
            }
        }
        if test_only.len() == before {
            break;
        }
    }
    for file in &files {
        let runtime_file = runtime.iter().any(|(name, _)| name == file);
        assert!(
            runtime_file
                || file == "production.rs"
                || file == "production_dates.rs"
                || file == "production_drafts.rs"
                || file == "production_read_back.rs"
                || test_only.contains(file),
            "page_host/{file} is runtime code the scan misses"
        );
    }
    let machine = [
        "mod.rs",
        "draft_worker.rs",
        "drafts.rs",
        "holding.rs",
        "io.rs",
        "known.rs",
        "logical.rs",
        "operations.rs",
        "page.rs",
        "order.rs",
        "progress.rs",
        "save.rs",
    ];
    for file in machine {
        assert!(
            runtime.iter().any(|(name, _)| *name == file),
            "page_host/{file} is machine code the scan misses"
        );
    }
    for (file, source) in runtime {
        for line in source
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
        {
            assert!(!line.contains("page_state::"));
            assert!(
                !line.contains("std::fs") && !line.contains("std::io") && !line.contains("cap_std")
            );
            if machine.contains(&file) {
                // In the machine files, crate:: paths may name page_host only,
                // and tine_store:: paths are forbidden.
                // Outside mod.rs, also ban parent-of-parent paths and the
                // binding, production, ProductionIo words and driver:: paths.
                assert!(
                    !line.contains("tine_store::")
                        && line.split("crate::").skip(1).all(|path| {
                            path.split(|c| !word_char(c)).next() == Some("page_host")
                        }),
                    "page host machine names outside page_host: {file}: {line}"
                );
                if file != "mod.rs" {
                    assert!(
                        !line.contains("super::super::")
                            && !line.contains("driver::")
                            && !["binding", "production", "ProductionIo"]
                                .iter()
                                .any(|name| names(line, name)),
                        "page host machine names a binding path or skips its parent: {file}: {line}"
                    );
                }
            }
        }
    }
    let adapter = concat!(
        include_str!("production.rs"),
        include_str!("production_read_back.rs")
    );
    assert!(include_str!("mod.rs").contains("\nmod production;"));
    for line in adapter
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
    {
        for bypass in [
            "fs::write(",
            "fs::rename(",
            "sync_all()",
            "MoveFileExW(",
            "renameat2(",
        ] {
            assert!(
                !line.contains(bypass),
                "adapter bypasses audited primitive: {line}"
            );
        }
    }
}

/// The disk publications (Observed events) since event `from`.
fn observed_since(h: &Host<ModelFs>, from: usize) -> Vec<Text> {
    h.events[from..]
        .iter()
        .filter_map(|event| match event {
            Event::Observed { bytes, .. } => Some(bytes.clone()),
            _ => None,
        })
        .collect()
}

/// V3 (REVIEW-3a), the observation path: an own save of P leaves the last
/// observation at A; reading A back adopts it and publishes it, although
/// it equals that observation. A submit publishes no disk state.
#[test]
fn v3_an_observed_return_to_the_old_observation_publishes_it() {
    let mut h = host();
    open(&mut h, "a.md");
    edit(&mut h, "a.md", "P");
    saved(&mut h, "a.md");
    assert_eq!(h.pages["a.md"].obs, Some(text("A")));
    h.fs.external("a.md", text("A"), true);
    let from = h.events.len();
    assert_eq!(h.observe("a.md"), Disposition::Applied);
    assert_eq!(h.pages["a.md"].buf, text("A"));
    assert_eq!(observed_since(&h, from), vec![text("A")], "V3");
    let from = h.events.len();
    edit(&mut h, "a.md", "Q");
    assert!(observed_since(&h, from).is_empty(), "a submit is no read");
}

/// V3 (REVIEW-3a), the save's mismatch path: after an own save of P the
/// file returns to the old observation A while Q is typed; the next save's
/// guard reads A, conflicts, and publishes A.
#[test]
fn v3_a_save_mismatch_back_to_the_old_observation_publishes_it() {
    let mut h = host();
    open(&mut h, "a.md");
    edit(&mut h, "a.md", "P");
    saved(&mut h, "a.md");
    edit(&mut h, "a.md", "Q");
    h.fs.external("a.md", text("A"), true);
    let from = h.events.len();
    assert_eq!(h.start_save("a.md"), Disposition::Pending);
    for _ in 0..10 {
        if h.job.is_none() {
            break;
        }
        let epoch = h.fs.epochs.get("a.md").copied().unwrap_or(0);
        h.advance_save_at(epoch);
    }
    assert!(h.asks("a.md"));
    assert_eq!(
        h.fs.files["graph/a.md"],
        Arc::from(&b"A"[..]),
        "no overwrite"
    );
    assert_eq!(observed_since(&h, from), vec![text("A")], "V3");
}

/// RENAME-COST review (2026-10-11): an operation's draft file holding a
/// rename's three records, b.md's the operation's newest bytes.
pub(super) fn lazy_operation_group() -> Host<ModelFs> {
    let mut h = host();
    h.fs.external("b.md", text("valuable original b"), true);
    open(&mut h, "b.md");
    assert_eq!(
        h.rename_with(
            "a.md",
            "c.md",
            &BTreeSet::from(["b.md".into()]),
            |bytes, key, _| Ok(if key == "b.md" {
                text("valuable operation b")
            } else {
                bytes.clone()
            })
        ),
        Disposition::Pending
    );
    drain(&mut h);
    assert_eq!(h.fs.draft_files(true).len(), 1);
    h
}

/// The saves the pages still owe, in the order they wait for each other.
fn save_all(h: &mut Host<ModelFs>) {
    for key in ["a.md", "b.md", "c.md"] {
        h.observe(key);
    }
    for key in ["a.md", "b.md", "c.md"].repeat(3) {
        if h.start_save(key) == Disposition::Pending {
            while h.job.is_some() {
                h.advance_save();
            }
        }
    }
}

/// Power cuts at every I/O call of the start after a cut-off rename, whatever
/// of the graph's unsynced names survives, then at none: the renamed page's
/// text is always a page, and the last start ends the rename.
#[test]
fn a_power_cut_at_every_call_of_a_settling_start_loses_no_text() {
    let keys = ["a.md", "b.md", "c.md"];
    let mut deaths = 0;
    // The new page not written, renamed but not synced, or published.
    for written in 0..3 {
        for call in 1.. {
            let mut died = false;
            for mask in 0..8usize {
                let mut h = lazy_operation_group();
                if written == 1 {
                    assert_eq!(h.start_save("c.md"), Disposition::Pending);
                    while h.job.as_ref().unwrap().phase != SavePhase::DirectorySync {
                        h.advance_save();
                    }
                } else if written == 2 {
                    saved(&mut h, "c.md");
                }
                h.stop();
                h.fs.crash();
                let mut fs = h.fs.clone();
                fs.calls.clear();
                fs.planted.insert(call, model_fs::Planted::Death);
                // The dying process: its disk is all that is kept.
                let mut h = Host::new(fs, h.locks.clone());
                h.stop();
                let end = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    h.launch();
                    drain(&mut h);
                    save_all(&mut h);
                }));
                died = end.is_err();
                deaths += usize::from(died);
                let mut fs = h.fs.clone();
                let keep = (0..3).filter(|i| mask >> i & 1 == 1);
                fs.power(&keep.map(|i| keys[i].to_string()).collect(), false);
                let on = |fs: &ModelFs, key: &str| fs.files.get(&format!("graph/{key}")).cloned();
                let a = Some(Arc::from(&b"A"[..]));
                let case = format!("written {written}, call {call}, mask {mask}");
                assert!(on(&fs, "a.md") == a || on(&fs, "c.md") == a, "{case}");
                let locks = keys.map(|key| (key.into(), Arc::new(Mutex::new(()))));
                let mut h = Host::new(fs, locks.into());
                h.stop();
                h.launch();
                drain(&mut h);
                save_all(&mut h);
                assert_eq!((on(&h.fs, "a.md"), on(&h.fs, "c.md")), (None, a), "{case}");
                let b = on(&h.fs, "b.md");
                assert_eq!(b.as_deref(), Some(&b"valuable operation b"[..]), "{case}");
            }
            if !died {
                break;
            }
        }
    }
    assert!(deaths > 100, "{deaths}");
}

/// `lazy_operation_group`'s three records from an unpaired operation (no
/// move: the legacy body, which a removal absorbs).
pub(super) fn lazy_unpaired_group() -> Host<ModelFs> {
    let mut h = host();
    h.fs.external("b.md", text("valuable original b"), true);
    open(&mut h, "b.md");
    unpaired_operation(&mut h, "valuable original b", "valuable operation b");
    h
}

/// A page belongs to one record at a time. A pull still owes b; a merge takes
/// c, which that pull made, away. The process dies at any disk call of the
/// merge, or its first call fails there: c never comes back, and b is written.
#[test]
fn a_page_an_operation_takes_over_never_comes_back_with_the_older_one() {
    let effect = |new: Option<&str>, old: Option<&str>| (new.and_then(text), old.and_then(text));
    let mut deaths = 0;
    for fails in [false, true] {
        for call in 1.. {
            let mut h = host();
            let pull = [
                ("b.md", Some("pulled b"), Some("B")),
                ("c.md", Some("made"), None),
            ];
            let pull = pull.map(|(key, new, old)| (key.to_string(), effect(new, old)));
            assert_eq!(h.apply(&pull.into(), &[]), Disposition::Pending);
            drain(&mut h);
            saved(&mut h, "c.md");
            h.fs.calls.clear();
            let plant = if fails {
                model_fs::Planted::Failure
            } else {
                model_fs::Planted::Death
            };
            h.fs.planted.insert(call, plant);
            let merge = [
                ("a.md", Some("A made"), Some("A")),
                ("c.md", None, Some("made")),
            ];
            let merge = merge.map(|(key, new, old)| (key.to_string(), effect(new, old)));
            let moves = [("a.md".to_string(), "c.md".to_string())];
            let end = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                // Refused when it cannot read its pages.
                h.apply(&merge.into(), &moves);
                drain(&mut h);
                save_all(&mut h);
                if h.begin_draft_retiring("a.md") == Disposition::Pending {
                    drain(&mut h);
                }
            }));
            deaths += usize::from(end.is_err());
            let reached = h.fs.calls.len() >= call;
            if end.is_err() {
                let mut fs = h.fs.clone();
                fs.crash();
                let locks = ["a.md", "b.md", "c.md"].map(|key| (key.into(), Default::default()));
                h = Host::new(fs, locks.into());
                h.stop();
                h.launch();
                drain(&mut h);
            }
            // Before the merge's record is whole, nothing of it happened.
            let records = drafts::scan(h.fs.draft_files(false)).logical;
            let recorded = records
                .get("a.md")
                .is_some_and(|r| r.bytes == text("A made"));
            let merged = recorded || h.fs.files["graph/a.md"].as_ref() == b"A made";
            for start in 1..=3 {
                h.fs.planted.clear();
                restart(&mut h, false, false);
                drain(&mut h);
                save_all(&mut h);
                for key in ["a.md", "b.md", "c.md"] {
                    if h.begin_draft_retiring(key) == Disposition::Pending {
                        drain(&mut h);
                    }
                }
                let on = |key: &str| h.fs.files.get(&format!("graph/{key}")).cloned();
                let now = [on("a.md"), on("b.md"), on("c.md")];
                let (a, c) = if merged {
                    ("A made", None)
                } else {
                    ("A", Some("made"))
                };
                let end = [Some(a), Some("pulled b"), c].map(|t| t.and_then(text));
                let case = format!("call {call}, fails {fails}, start {start}");
                assert_eq!(now, end, "{case}");
                assert!(h.pages.values().all(|p| !p.conflict && !p.risk), "{case}");
                assert!(h.fs.draft_files(true).is_empty(), "{case}");
            }
            if !reached {
                break;
            }
        }
    }
    assert!(deaths > 15, "{deaths}");
}

/// A start leaves a record its date: killed again before the user answers,
/// the page saved after it still only gets a question.
#[test]
fn a_record_older_than_the_later_save_stays_older_at_every_start() {
    let mut h = lazy_unpaired_group();
    saved(&mut h, "b.md");
    edit(&mut h, "b.md", "valuable original b");
    saved(&mut h, "b.md");
    for start in 1..=3 {
        restart(&mut h, false, false);
        assert_eq!(h.pages["b.md"].buf, text("valuable operation b"), "{start}");
        assert_eq!(h.pages["b.md"].base, Base::Unknown, "start {start}");
        assert_eq!(h.fs.draft_files(true).len(), 1, "start {start}");
    }
    assert_eq!(h.fs.files["graph/b.md"].as_ref(), b"valuable original b");
}

/// The unpaired operation: a removal's first sibling copy fails, and the
/// sibling's newest bytes still recover. The paired case has no copy to fail
/// (`a_paired_removal_copies_nothing_and_keeps_the_sibling_after_crash`).
#[test]
fn rename_cost_removal_first_copy_failure_preserves_sibling_after_crash() {
    for phase in [Phase::DraftTemp, Phase::DraftRename] {
        for power in [false, true] {
            let mut h = lazy_unpaired_group();
            saved(&mut h, "c.md");
            h.fs.external("b.md", text("foreign b"), true);
            assert_eq!(h.observe("b.md"), Disposition::Applied);
            assert!(h.asks("b.md"));
            assert_eq!(discard(&mut h, "a.md"), Disposition::Applied);
            h.receive("a.md");
            assert!(!h.op_waits("a.md"));
            assert_eq!(h.begin_draft_retiring("a.md"), Disposition::Pending);
            let w = h.worker.as_ref().unwrap();
            assert!(matches!(w.application, Some(Application::Removal)));
            assert_eq!(
                drafts::decode(w.task.bytes.as_ref().unwrap()).unwrap()[0].page,
                "b.md"
            );
            h.fs.inject(phase, [Fault::Before]);
            drain(&mut h);
            restart(&mut h, power, false);
            assert_eq!(h.pages.get("b.md").map(|p| p.buf.clone()), Some(text("valuable operation b")),
                "{phase:?}, power={power}: an acknowledged operation's newest sibling bytes must recover");
        }
    }
}

/// The paired case: a rename's operation draft is immutable while its pair
/// is owed, so a's removal step copies nothing (the injected copy fault
/// never fires) and absorbs nothing; every record stays, and b's newest
/// operation bytes recover after a crash or power cut.
#[test]
fn a_paired_removal_copies_nothing_and_keeps_the_sibling_after_crash() {
    for phase in [Phase::DraftTemp, Phase::DraftRename] {
        for power in [false, true] {
            let mut h = lazy_operation_group();
            saved(&mut h, "c.md");
            h.fs.external("b.md", text("foreign b"), true);
            assert_eq!(h.observe("b.md"), Disposition::Applied);
            assert!(h.asks("b.md"));
            assert_eq!(discard(&mut h, "a.md"), Disposition::Applied);
            h.receive("a.md");
            // Use Disk on the source decided its pair (`sourceDisk`, model
            // `decideDisk`): a's removal is no longer owed, and its pair's
            // records still stay with the pair.
            assert!(!h.op_waits("a.md"), "the source's choice decided the pair");
            // The rename ended: b's text moves to a record of its own.
            assert_eq!(h.begin_draft_retiring("a.md"), Disposition::Pending);
            h.fs.inject(phase, [Fault::Before]);
            drain(&mut h);
            restart(&mut h, power, false);
            assert_eq!(h.pages.get("b.md").map(|p| p.buf.clone()), Some(text("valuable operation b")),
                "{phase:?}, power={power}: an acknowledged operation's newest sibling bytes must recover");
        }
    }
}

/// The unpaired operation's first sibling copy takes b's path lock first.
/// A paired operation draft has no copy: its removal step does no I/O.
#[test]
fn rename_cost_removal_first_copy_requires_sibling_path_lock() {
    let mut h = lazy_operation_group();
    saved(&mut h, "c.md");
    assert_eq!(discard(&mut h, "a.md"), Disposition::Applied);
    h.held = Some(BTreeSet::from(["a.md".into()]));
    let calls = h.fs.calls.len();
    assert_eq!(h.begin_draft_retiring("a.md"), Disposition::Waiting);
    assert_eq!(h.fs.calls.len(), calls, "paired: no copy, no I/O");
    let mut h = lazy_unpaired_group();
    saved(&mut h, "c.md");
    h.fs.external("b.md", text("foreign b"), true);
    assert_eq!(h.observe("b.md"), Disposition::Applied);
    assert!(h.asks("b.md"));
    assert_eq!(discard(&mut h, "a.md"), Disposition::Applied);
    h.held = Some(BTreeSet::from(["a.md".into()]));
    assert_eq!(h.begin_draft_retiring("a.md"), Disposition::Pending);
    h.held = Some(BTreeSet::new());
    h.lock_request = None;
    let calls = h.fs.calls.len();
    assert_eq!(
        h.advance_draft(),
        Disposition::Waiting,
        "the first sibling copy must request b.md's path lock before I/O"
    );
    assert_eq!(h.fs.calls.len(), calls);
}

#[test]
fn rename_cost_retire_owns_its_pages_and_holds_up_no_read() {
    let mut h = lazy_operation_group();
    assert!(h.op_waits("c.md"));
    restart(&mut h, true, false);
    assert_eq!(h.pages["b.md"].buf, text("valuable operation b"));
    saved(&mut h, "c.md");
    saved(&mut h, "b.md");
    // A fresh group, to exercise actual L1.
    let mut h = lazy_operation_group();
    saved(&mut h, "c.md");
    saved(&mut h, "b.md");
    saved(&mut h, "a.md");
    assert_eq!(h.begin_draft_retiring("a.md"), Disposition::Pending);
    assert!(matches!(
        h.worker.as_ref().unwrap().application,
        Some(Application::Retire)
    ));
    for key in ["a.md", "b.md", "c.md"] {
        assert!(h.busy(key));
        assert_eq!(h.observe(key), Disposition::Applied);
    }
    drain(&mut h);
    assert!(h.fs.draft_files(true).is_empty());
}

/// RENAME-COST L1 crash cuts (REVIEW-rename-cost F2): a published operation
/// retired whole, cut after every step, by crash and by power loss. A page
/// recovers nothing but what it published, and no cut raises a conflict.
#[test]
fn rename_cost_retire_every_cut_recovers_only_published_bytes() {
    for power in [false, true] {
        let mut completed = false;
        for k in 0..12 {
            let mut h = lazy_operation_group();
            for key in ["c.md", "b.md", "a.md"] {
                saved(&mut h, key);
            }
            let published: BTreeMap<PageKey, Text> = ["a.md", "b.md", "c.md"]
                .iter()
                .map(|key| (key.to_string(), h.pages[*key].buf.clone()))
                .collect();
            assert_eq!(h.begin_draft_retiring("a.md"), Disposition::Pending);
            assert!(matches!(
                h.worker.as_ref().unwrap().application,
                Some(Application::Retire)
            ));
            for _ in 0..k {
                if h.worker.is_none() {
                    break;
                }
                h.advance_draft();
            }
            completed |= h.worker.is_none();
            restart(&mut h, power, false);
            for (key, bytes) in &published {
                if let Some(page) = h.pages.get(key) {
                    assert_eq!(&page.buf, bytes, "cut {k} power {power}: {key}");
                    assert!(!page.conflict, "cut {k} power {power}: {key} conflict");
                }
            }
        }
        assert!(completed, "the cuts reach the retirement's end");
    }
}

/// RENAME-COST L2 crash cuts (REVIEW-rename-cost F2): op1 (a.md → c.md, b.md
/// a referrer) published but its vehicle live; op2 renames c.md → d.md. Cut
/// after every step, by crash and by power loss: b.md recovers only its
/// published bytes and nothing conflicts. Uncut, both records leave together
/// once c.md, which both name, has nothing more to record.
#[test]
fn rename_cost_an_op_over_an_older_op_keeps_published_bytes_at_every_cut() {
    for power in [false, true] {
        let mut completed = false;
        for k in 0..40 {
            let mut h = lazy_group_with_d();
            for key in ["c.md", "b.md", "a.md"] {
                saved(&mut h, key);
            }
            let published_b = h.pages["b.md"].buf.clone();
            let renamed = h.rename_with("c.md", "d.md", &BTreeSet::new(), |bytes, _, _| {
                Ok(bytes.clone())
            });
            assert_eq!(renamed, Disposition::Pending, "op2 admitted");
            for _ in 0..k {
                if h.worker.is_none() {
                    break;
                }
                h.advance_draft();
            }
            if h.worker.is_none() && !completed {
                completed = true;
                saved(&mut h, "d.md");
                assert_eq!(h.begin_draft_retiring("c.md"), Disposition::Disabled);
                saved(&mut h, "c.md");
                assert_eq!(h.begin_draft_retiring("c.md"), Disposition::Pending);
                drain(&mut h);
                assert!(h.fs.draft_files(true).is_empty(), "both records left");
                continue;
            }
            restart(&mut h, power, false);
            if let Some(b) = h.pages.get("b.md") {
                assert_eq!(b.buf, published_b, "cut {k} power {power}: b.md");
                assert!(!b.conflict, "cut {k} power {power}: b.md conflict");
            }
            let a_conflict = h.pages.get("a.md").is_some_and(|a| a.conflict);
            assert!(!a_conflict, "cut {k} power {power}: a.md conflict");
        }
        assert!(completed, "the cuts reach op2's end");
    }
}

fn lazy_group_with_d() -> Host<ModelFs> {
    let mut fs = ModelFs::default();
    fs.external("a.md", text("A"), true);
    fs.external("b.md", text("valuable original b"), true);
    let locks = ["a.md", "b.md", "c.md", "d.md"]
        .into_iter()
        .map(|key| (key.into(), Arc::new(Mutex::new(()))))
        .collect();
    let mut h = Host::new(fs, locks);
    open(&mut h, "b.md");
    let renamed = h.rename_with(
        "a.md",
        "c.md",
        &BTreeSet::from(["b.md".into()]),
        |bytes, key, _| {
            Ok(if key == "b.md" {
                text("valuable operation b")
            } else {
                bytes.clone()
            })
        },
    );
    assert_eq!(renamed, Disposition::Pending);
    drain(&mut h);
    assert_eq!(h.fs.draft_files(true).len(), 1);
    h
}

/// Bench events (`tine_base::bench_events`): a save's `save_begin` comes before
/// its `published`, under one key, and `published` carries the version
/// and text the host recorded as Published.
#[test]
fn bench_events_a_save_begins_then_publishes_under_one_key() {
    use tine_base::bench_events::capture_on_this_thread;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("events.ndjson");
    let h = capture_on_this_thread(&path, || {
        let mut h = host();
        open(&mut h, "a.md");
        edit(&mut h, "a.md", "A2");
        saved(&mut h, "a.md");
        h
    })
    .unwrap();
    let lines: Vec<serde_json::Value> = std::fs::read_to_string(&path)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .filter(|line: &serde_json::Value| line["ev"] == "save_begin" || line["ev"] == "published")
        .collect();
    assert_eq!(lines.len(), 2, "{lines:?}");
    let (begin, published) = (&lines[0], &lines[1]);
    assert_eq!(begin["ev"], "save_begin");
    assert_eq!(published["ev"], "published");
    assert_eq!(begin["key"], published["key"]);
    assert_eq!(begin["path"], "a.md");
    assert_eq!(published["path"], "a.md");
    assert_eq!(published["version"], h.pages["a.md"].version);
    assert_eq!(published["text"], "A2");
    assert_eq!(published["bytes_len"], 2);
    assert!(begin["t"].as_f64().unwrap() <= published["t"].as_f64().unwrap());
}

/// The publication wait and the pre-write flush poll each needed page's
/// conflict bit: `in_conflict` is `reported`'s bit, read from the flag, so
/// a clean page's cost does not grow with its size (equal, distinct 1 MiB
/// buffer and base, against 1 byte).
#[test]
fn the_conflict_bit_a_refusal_polls_costs_no_buffer_compare() {
    let mut h = host();
    open(&mut h, "a.md");
    let reported = |h: &Host<ModelFs>| h.holding("a.md").reported().is_some_and(|(_, c)| c);
    assert!(!h.holding("a.md").in_conflict() && !reported(&h), "clean");
    h.pages.get_mut("a.md").unwrap().conflict = true;
    let conflicted = h.holding("a.md").in_conflict() && reported(&h);
    assert!(conflicted, "conflicted");
    h.pages.get_mut("a.md").unwrap().conflict = false;
    let time = |h: &Host<ModelFs>, len: usize| {
        let page = h.pages.get("a.md").unwrap();
        assert!(page.clean() && page.buf.as_ref().unwrap().len() == len);
        (0..5)
            .map(|_| {
                let start = std::time::Instant::now();
                for _ in 0..2_000 {
                    assert!(!std::hint::black_box(h.holding("a.md")).in_conflict());
                }
                start.elapsed()
            })
            .min()
            .unwrap()
    };
    let page = h.pages.get_mut("a.md").unwrap();
    page.buf = Some(Arc::from(vec![b'x'; 1 << 20]));
    page.base = Base::Known(Some(Arc::from(vec![b'x'; 1 << 20])));
    let big = time(&h, 1 << 20);
    let page = h.pages.get_mut("a.md").unwrap();
    (page.buf, page.base) = (text("x"), Base::Known(text("x")));
    let small = time(&h, 1);
    assert!(big < small * 20, "1 MiB {big:?} against 1 byte {small:?}");
}

/// Departure asks the door's own terms (its draft-failure search) only
/// once the page's cheap rejects passed: a clean page, a need past the
/// held version, a busy key or vehicle debt never runs it.
#[test]
fn departure_asks_its_draft_failures_only_after_the_cheap_rejects() {
    let mut h = host();
    open(&mut h, "a.md");
    let version = h.pages["a.md"].version;
    let asked = std::cell::Cell::new(0);
    let leaves = |h: &Host<ModelFs>, need: u64| {
        let terms = || {
            asked.set(asked.get() + 1);
            true
        };
        h.holding("a.md").leaves_to_draft(need, terms)
    };
    assert!(!leaves(&h, version), "clean");
    h.pages.get_mut("a.md").unwrap().conflict = true;
    assert!(!leaves(&h, version + 1), "past the held version");
    h.paused_for_tests.insert("a.md".into());
    assert!(!leaves(&h, version), "busy");
    h.paused_for_tests.clear();
    h.vehicle_debt.insert("a.md".into());
    assert!(!leaves(&h, version), "vehicle debt");
    assert_eq!(asked.get(), 0, "a cheap reject ran the door's terms");
    h.vehicle_debt.clear();
    assert!(!leaves(&h, version), "no exact durable draft");
    assert_eq!(asked.get(), 1, "the terms run once the cheap rejects pass");
}

/// The model scheduler's query-macro hooks: machine files name no `crate::` path outside `page_host`.
pub(super) fn query_macros() -> &'static dyn tine_names::rename::QueryMacros {
    tine_store::query_rename_macros()
}

/// The model scheduler's rename policy: rewrite references, rebind the
/// moved page's title. Production supplies planned HostOp effects.
impl<F: HostIo> Host<F> {
    fn rewrite(bytes: &Text, key: &str, from: &str, to: &str) -> Result<Text, ()> {
        let Some(bytes) = bytes else { return Ok(None) };
        let text = std::str::from_utf8(bytes).map_err(|_| ())?;
        Ok(Some(Arc::from(
            tine_names::refs::rename_rewrite(
                text,
                Format::from_path(std::path::Path::new(key)) == Format::Org,
                &tine_names::rename::RenameMap::new([(from, to)], None),
                tine_names::refs::RenameFormat::new("pages/Page.md", query_macros()),
            )
            .into_bytes(),
        )))
    }

    /// Referrer discovery's index portion belongs to the caller; held buffers
    /// are checked here so an unindexed held reference is never missed.
    pub(super) fn rename(
        &mut self,
        source: &str,
        target: &str,
        referrers: &BTreeSet<PageKey>,
        from: &str,
        to: &str,
    ) -> Disposition {
        self.rename_with(source, target, referrers, |bytes, key, moving| {
            if !moving {
                return Self::rewrite(bytes, key, from, to);
            }
            let Some(raw) = bytes else { return Ok(None) };
            let text = std::str::from_utf8(raw).map_err(|_| ())?;
            let syntax = Format::from_path(std::path::Path::new(source));
            if tine_names::page_title::own_title_span(text, syntax, from).is_none() {
                return Ok(bytes.clone());
            }
            // The title's one producer, with no reference edits: the title
            // only, as a move rebinds it.
            let org = syntax == Format::Org;
            let none = Default::default();
            let mut proposal = tine_names::refs::rename_proposal(
                text,
                org,
                &none,
                tine_names::refs::RenameFormat::new("pages/Page.md", query_macros()),
            )
            .map_err(drop)?;
            proposal.rebind_title(org, to).map_err(drop)?;
            Ok(Some(Arc::from(proposal.text.into_bytes())))
        })
    }
}
