use super::*;
use sha2::{Digest, Sha256};
fn h_version(h: &Host<ModelFs>, key: &str) -> u64 {
    h.pages.get(key).map_or(0, |p| p.version)
}

#[test]
fn clean_and_conflicted_pages_independently_disable_saving() {
    let mut h = host();
    open(&mut h, "a.md");
    assert_eq!(h.start_save("a.md"), Disposition::Disabled);
    edit(&mut h, "a.md", "mine");
    h.fs.external("a.md", text("theirs"), true);
    assert_eq!(h.observe("a.md"), Disposition::Applied);
    assert!(h.pages["a.md"].conflict);
    assert_eq!(h.start_save("a.md"), Disposition::Disabled);
    assert!(h.job.is_none());
}

#[test]
fn gh875_later_delivery_retires_only_exact_buffer_or_saved_base_matches() {
    for (delivered, conflicted) in [("mine", false), ("A", false), ("mine ", true)] {
        let mut h = host();
        open(&mut h, "a.md");
        edit(&mut h, "a.md", "mine");
        h.fs.external("a.md", text("theirs"), true);
        assert_eq!(h.observe("a.md"), Disposition::Applied);
        assert!(h.pages["a.md"].conflict);
        h.fs.external("a.md", text(delivered), true);
        assert_eq!(h.observe("a.md"), Disposition::Applied);
        assert_eq!(h.pages["a.md"].conflict, conflicted);
        assert_eq!(h.pages["a.md"].buf, text("mine"));
    }
}

#[test]
fn draft_envelopes_reject_each_invalid_header_record_and_vehicle_name() {
    fn checksum(bytes: &mut Vec<u8>) {
        bytes.truncate(bytes.len() - 32);
        bytes.extend_from_slice(&Sha256::digest(&*bytes));
    }
    let record = Record {
        over: drafts::Over::Unmarked,
        page: "a.md".into(),
        wseq: 1,
        version: 1,
        base: Base::Known(text("A")),
        bytes: text("A"),
    };
    let encoded = drafts::encode(std::slice::from_ref(&record));
    assert_eq!(drafts::decode(&encoded).unwrap(), vec![record.clone()]);
    assert!(drafts::decode(&encoded[..8]).is_err());
    assert!(drafts::decode(&encoded[..9]).is_err());
    for index in [0, 8] {
        let mut bytes = encoded.clone();
        bytes[index] ^= 1;
        checksum(&mut bytes);
        assert!(drafts::decode(&bytes).is_err());
    }
    for records in [
        vec![],
        vec![Record {
            over: drafts::Over::Unmarked,
            wseq: 0,
            ..record.clone()
        }],
        vec![
            record.clone(),
            Record {
                over: drafts::Over::Unmarked,
                wseq: 2,
                ..record.clone()
            },
        ],
    ] {
        assert!(drafts::decode(&drafts::encode(&records)).is_err());
    }
    let other = Record {
        over: drafts::Over::Unmarked,
        page: "b.md".into(),
        wseq: 2,
        ..record.clone()
    };
    for (name, records) in [
        ("alien.draft", vec![record.clone()]),
        ("p-a.tmp", vec![record.clone()]),
        ("p-many.draft", vec![record.clone(), other.clone()]),
    ] {
        let scan = drafts::scan(vec![(name.into(), drafts::encode(&records))]);
        assert!(scan.logical.is_empty());
        assert!(scan.unreadable.contains(name));
    }
    assert_eq!(
        drafts::scan(vec![(
            "op-a.draft".into(),
            drafts::encode(&[record, other])
        )])
        .logical
        .len(),
        2
    );
}

#[test]
fn retirement_selects_only_older_single_page_vehicles_in_order() {
    let mut files = vec![];
    for seq in [3, 1, 2] {
        let record = Record {
            over: drafts::Over::Unmarked,
            page: "a.md".into(),
            wseq: seq,
            version: seq,
            base: Base::Unknown,
            bytes: text("A"),
        };
        files.push((format!("p-{seq}.draft"), drafts::encode(&[record])));
    }
    let scan = drafts::scan(files);
    assert_eq!(
        drafts::older_vehicles(&scan.files, "a.md", Some(2)),
        vec!["p-1.draft"]
    );
    assert_eq!(
        drafts::older_vehicles(&scan.files, "a.md", None),
        vec!["p-1.draft", "p-2.draft", "p-3.draft"]
    );
    assert!(drafts::older_vehicles(&scan.files, "b.md", None).is_empty());
}

#[test]
fn draft_phase_failures_preserve_whether_the_file_step_completed() {
    for initial in [
        Stage::Temp,
        Stage::Rename,
        Stage::CleanupUnlink,
        Stage::Unlink,
    ] {
        for fault in [Fault::Before, Fault::After] {
            let mut fs = ModelFs::default();
            let record = Record {
                over: drafts::Over::Unmarked,
                page: "a.md".into(),
                wseq: 1,
                version: 1,
                base: Base::Unknown,
                bytes: text("A"),
            };
            let mut v = Vehicle::write("p-a.draft".into(), &[record]);
            if initial != Stage::Temp {
                v.advance(&mut fs);
            }
            if matches!(initial, Stage::CleanupUnlink | Stage::Unlink) {
                v.advance(&mut fs);
            }
            if initial == Stage::CleanupUnlink {
                fs.inject(Phase::DraftSync, [Fault::Before; 3]);
                for _ in 0..3 {
                    v.advance(&mut fs);
                }
            }
            if initial == Stage::Unlink {
                v = Vehicle::remove("p-a.draft".into());
            }
            assert_eq!(v.stage, initial);
            let phase = if initial == Stage::Temp {
                Phase::DraftTemp
            } else if initial == Stage::Rename {
                Phase::DraftRename
            } else {
                Phase::DraftUnlink
            };
            fs.inject(phase, [fault]);
            let failures = v.failures;
            v.advance(&mut fs);
            let expected = match (initial, fault) {
                (Stage::Temp, _) | (Stage::Rename, Fault::Before) => Stage::Absent,
                (Stage::Rename, Fault::After) => Stage::CleanupUnlink,
                (Stage::CleanupUnlink, Fault::After) => Stage::CleanupSync,
                (Stage::Unlink, Fault::After) => Stage::UnlinkSync,
                _ => initial,
            };
            assert_eq!(v.stage, expected);
            assert_eq!(v.failures, failures + 1);
        }
    }
}

#[test]
fn review_f7_missing_backend_refusal_guards_are_called_directly() {
    // Neither the scenario decoder nor the oracle is involved in these calls.
    let mut h = host();
    h.fs.inject(Phase::Read, [Fault::Before]);
    assert_eq!(h.load("a.md"), Disposition::Refused);
    assert!(h.pages.is_empty());
    open(&mut h, "a.md");
    let pages = h.pages.clone();
    h.fs.inject(Phase::Read, [Fault::Before]);
    assert_eq!(h.observe("a.md"), Disposition::Refused);
    assert_eq!(h.pages, pages);
    let mut h = host();
    assert_eq!(
        send(
            &mut h,
            "a.md",
            RequestKind::Submit {
                bytes: text("unheld"),
                version: 0,
                resolve: None
            }
        ),
        Disposition::Applied
    );
    assert_eq!(h.fs.kept.len(), 1, "the text is taken, for no page");
    assert!(!h.receive("a.md").unwrap().answer.unwrap().took);
    assert!(h.pages.is_empty());

    for missing in ["a.md", "b.md"] {
        let mut h = host();
        open(&mut h, if missing == "a.md" { "b.md" } else { "a.md" });
        let files = h.fs.files.clone();
        let source_version = h_version(&h, "a.md");
        let receiver_version = h_version(&h, "b.md");
        assert_eq!(
            send(
                &mut h,
                "a.md",
                RequestKind::Move {
                    receiver: "b.md".into(),
                    source_text: text("new source"),
                    receiver_text: text("new receiver"),
                    source_version,
                    receiver_version
                }
            ),
            Disposition::Refused
        );
        assert!(h.worker.is_none());
        assert_eq!(h.fs.files, files);
        for key in ["a.md", "b.md"] {
            assert!(!h.receive(key).unwrap().answer.unwrap().took);
        }
    }
    for stale_source in [true, false] {
        let mut h = host();
        open(&mut h, "a.md");
        open(&mut h, "b.md");
        let pages = h.pages.clone();
        let sv = h.pages["a.md"].version;
        let rv = h.pages["b.md"].version;
        assert_eq!(
            send(
                &mut h,
                "a.md",
                RequestKind::Move {
                    receiver: "b.md".into(),
                    source_text: text("new source"),
                    receiver_text: text("new receiver"),
                    source_version: if stale_source { sv + 1 } else { sv },
                    receiver_version: if stale_source { rv } else { rv + 1 }
                }
            ),
            Disposition::Refused
        );
        assert_eq!(h.pages, pages);
        assert!(h.worker.is_none());
    }

    let mut h = host();
    assert_eq!(h.load("c.md"), Disposition::Applied);
    assert_eq!(h.delete("c.md"), Disposition::Refused);
    assert_eq!(h.delete("unknown.md"), Disposition::Disabled);
    assert_eq!(
        h.rename_with("c.md", "a.md", &BTreeSet::new(), |b, _, _| Ok(b.clone())),
        Disposition::Refused
    );
    assert!(h.worker.is_none());

    for failure_site in ["discovery", "moving", "referrer"] {
        let mut h = host();
        if failure_site == "discovery" {
            open(&mut h, "b.md");
        }
        assert_eq!(
            h.rename_with(
                "a.md",
                "c.md",
                &BTreeSet::from(["b.md".into()]),
                |b, key, moving| {
                    if (failure_site == "moving" && moving)
                        || (failure_site != "moving" && key == "b.md")
                    {
                        Err(())
                    } else {
                        Ok(b.clone())
                    }
                }
            ),
            Disposition::Refused
        );
        assert!(h.worker.is_none());
        assert_eq!(h.fs.files["graph/a.md"].as_ref(), b"A");
        assert!(h.pages.values().all(Page::clean));
    }
    for fail_source in [true, false] {
        let mut h = host();
        if !fail_source {
            assert_eq!(h.load("a.md"), Disposition::Applied);
        }
        h.fs.inject(Phase::Read, [Fault::Before]);
        assert_eq!(
            h.rename_with(
                "a.md",
                "c.md",
                &BTreeSet::from(["b.md".into()]),
                |b, _, _| Ok(b.clone())
            ),
            Disposition::Refused
        );
        assert!(h.worker.is_none());
        assert!(h.pages.values().all(Page::clean));
    }

    let mut h = host();
    assert_eq!(h.switch_ready(0), Disposition::Applied);
    assert_eq!(
        h.admit(Request {
            id: 1,
            generation: h.generation,
            page: "a.md".into(),
            kind: RequestKind::Open
        }),
        Disposition::Refused
    );
    assert!(h.queue.is_empty());

    let mut h = host();
    h.stop();
    let record = Record {
        over: drafts::Over::Unmarked,
        page: "unknown.md".into(),
        wseq: 1,
        version: 1,
        base: Base::Known(None),
        bytes: text("recover"),
    };
    h.fs.draft_temp("p-unknown.draft", &drafts::encode(&[record]))
        .unwrap();
    h.fs.draft_rename("p-unknown.draft").unwrap();
    assert_eq!(h.launch(), Disposition::Refused);
    assert!(!h.alive);
    assert!(h.pages.is_empty());
    assert!(h.fs.files.contains_key("draft/p-unknown.draft"));
}

#[test]
fn switch_checks_job_and_representation_worker_after_confirmation() {
    let mut h = host();
    open(&mut h, "a.md");
    edit(&mut h, "a.md", "dirty");
    risk(&mut h, "a.md");
    draft(&mut h, "a.md");
    assert_eq!(h.switch_ready(h.last_admitted), Disposition::Applied);
    assert_eq!(h.start_save("a.md"), Disposition::Pending);
    assert_eq!(h.switch_finish(), Disposition::Waiting);

    // A rename's paired operation draft is immutable: the edit's refresh is
    // a newer page draft beside it, with no representation phase; every
    // record stays durable, so the switch need not wait for one.
    let mut h = host();
    assert_eq!(
        h.rename_with("a.md", "c.md", &BTreeSet::new(), |bytes, _, _| Ok(
            bytes.clone()
        )),
        Disposition::Pending
    );
    for _ in 0..4 {
        h.advance_draft();
    }
    edit(&mut h, "c.md", "edited");
    assert_eq!(h.begin_draft("c.md"), Disposition::Pending);
    for _ in 0..4 {
        h.advance_draft();
    }
    assert!(h.worker.is_none(), "paired: no representation phase");
    let scan = drafts::scan(h.fs.draft_files(true));
    assert_eq!(scan.files.len(), 2, "the operation draft and c's refresh");
    assert_eq!(scan.logical["a.md"].bytes, None, "a's record is kept");
    assert_eq!(scan.logical["c.md"].bytes, text("edited"));
    assert_eq!(h.switch_ready(h.last_admitted), Disposition::Applied);

    // The unpaired operation (no move: the legacy body).
    let mut h = host();
    let effects = BTreeMap::from([
        ("a.md".to_string(), (None, text("A"))),
        ("c.md".to_string(), (text("A"), None)),
    ]);
    assert_eq!(h.apply(&effects, &[]), Disposition::Pending);
    for _ in 0..4 {
        h.advance_draft();
    }
    // RENAME-COST L2: an edit's refresh retires the operation vehicle; its
    // copy of a's record is a representation phase.
    edit(&mut h, "c.md", "edited");
    assert_eq!(h.begin_draft("c.md"), Disposition::Pending);
    for _ in 0..4 {
        h.advance_draft();
    }
    assert!(h.worker.is_some());
    assert!(h.worker.as_ref().unwrap().application.is_none());
    assert_eq!(h.switch_ready(h.last_admitted), Disposition::Applied);
    assert_eq!(h.switch_finish(), Disposition::Waiting);
}

#[test]
fn load_observe_and_draft_guard_dispositions_are_independent() {
    let mut h = host();
    assert_eq!(h.load("unknown.md"), Disposition::Disabled);
    assert_eq!(h.observe("a.md"), Disposition::Disabled);
    assert_eq!(h.load("a.md"), Disposition::Applied);
    assert_eq!(h.load("a.md"), Disposition::Disabled);
    h.stop();
    assert_eq!(h.load("a.md"), Disposition::Disabled);
    assert_eq!(h.observe("a.md"), Disposition::Disabled);
    assert_eq!(h.begin_draft("a.md"), Disposition::Waiting);

    let mut h = host();
    assert_eq!(h.delete("a.md"), Disposition::Pending);
    assert_eq!(h.load("b.md"), Disposition::Waiting);
    assert_eq!(h.begin_draft("b.md"), Disposition::Waiting);
}

#[test]
fn an_unchanged_dirty_or_busy_referrer_is_left_out_of_a_rename() {
    let refs = BTreeSet::from(["b.md".into()]);
    let unchanged = |bytes: &Text, _: &str, _: bool| Ok(bytes.clone());
    let changes = |bytes: &Text, key: &str, moving: bool| {
        Ok(if key == "b.md" && !moving {
            text("B renamed")
        } else {
            bytes.clone()
        })
    };
    for state in ["dirty", "saving"] {
        let setup = || {
            let mut h = host();
            open(&mut h, "b.md");
            match state {
                "dirty" => edit(&mut h, "b.md", "B typed"),
                "saving" => {
                    edit(&mut h, "b.md", "B typed");
                    assert_eq!(h.start_save("b.md"), Disposition::Pending);
                }
                _ => unreachable!(),
            }
            h
        };
        let mut h = setup();
        let page = h.pages["b.md"].clone();
        let job = h.job.as_ref().map(|job| job.page.clone());
        assert_eq!(
            h.rename_with("a.md", "c.md", &refs, unchanged),
            Disposition::Pending,
            "{state}"
        );
        let operation = &h.worker.as_ref().unwrap().pages;
        assert_eq!(
            *operation,
            BTreeSet::from(["a.md".into(), "c.md".into()]),
            "{state}"
        );
        assert_eq!(h.pages["b.md"], page, "{state}");
        assert_eq!(h.job.as_ref().map(|job| job.page.clone()), job, "{state}");
        assert!(!h.logical_drafts().contains_key("b.md"), "{state}");
        // Absent source, references only: an empty effective set is the
        // model's disabled step, never an applied operation (the source's
        // visible load is the model's load step).
        let mut h = setup();
        let before = (h.pages["b.md"].clone(), h.fs.files.clone());
        assert_eq!(
            h.rename_with("c.md", "a.md", &refs, unchanged),
            Disposition::Refused,
            "{state}"
        );
        assert!(h.worker.is_none(), "{state}");
        let after = (h.pages["b.md"].clone(), h.fs.files.clone());
        assert_eq!(after, before, "{state}");
        assert!(h.pages.get("c.md").is_none_or(Page::clean), "{state}");
        // The negative neighbour: the rewrite changes the referrer.
        let mut h = setup();
        assert_eq!(
            h.rename_with("a.md", "c.md", &refs, changes),
            Disposition::Refused,
            "{state}"
        );
        assert!(h.worker.is_none(), "{state}");
    }
}

#[test]
fn operation_envelopes_and_unrelated_worker_are_refused_without_changes() {
    for (source, target, refs, dead) in [
        ("unknown.md", "c.md", BTreeSet::new(), false),
        ("a.md", "unknown.md", BTreeSet::new(), false),
        ("a.md", "c.md", BTreeSet::from(["unknown.md".into()]), false),
        ("c.md", "c.md", BTreeSet::from(["b.md".into()]), false),
        ("a.md", "c.md", BTreeSet::from(["a.md".into()]), false),
        ("a.md", "c.md", BTreeSet::from(["c.md".into()]), false),
        ("a.md", "c.md", BTreeSet::new(), true),
    ] {
        let mut h = host();
        if dead {
            h.stop();
        }
        let files = h.fs.files.clone();
        assert_eq!(
            h.rename_with(source, target, &refs, |bytes, _, _| Ok(bytes.clone())),
            Disposition::Refused
        );
        assert!(h.pages.is_empty());
        assert!(h.worker.is_none());
        assert_eq!(h.fs.files, files);
    }
    let mut h = host();
    h.stop();
    assert_eq!(h.delete("a.md"), Disposition::Disabled);
    let mut h = host();
    for key in ["a.md", "b.md", "c.md"] {
        open(&mut h, key);
    }
    edit(&mut h, "a.md", "dirty");
    risk(&mut h, "a.md");
    assert_eq!(h.begin_draft("a.md"), Disposition::Pending);
    let name = h.worker.as_ref().unwrap().task.name.clone();
    assert_eq!(h.delete("b.md"), Disposition::Waiting);
    assert_eq!(
        h.rename_with(
            "c.md",
            "a.md",
            &BTreeSet::from(["b.md".into()]),
            |bytes, _, _| Ok(bytes.clone())
        ),
        Disposition::Waiting
    );
    assert_eq!(h.worker.as_ref().unwrap().task.name, name);
}

#[test]
fn refs_only_rerun_excludes_a_held_target_that_references_the_source() {
    let mut h = host();
    h.fs.external("a.md", text("[[C]]"), true);
    for key in ["a.md", "b.md", "c.md"] {
        open(&mut h, key);
    }
    assert_eq!(
        h.rename("c.md", "a.md", &BTreeSet::from(["b.md".into()]), "C", "A",),
        Disposition::Pending
    );
    drain(&mut h);
    assert_eq!(h.pages["a.md"].buf, text("[[C]]"));
}
#[test]
fn switch_checks_same_version_base_refresh_and_later_same_bytes() {
    for changed_base in [false, true] {
        let mut h = host();
        open(&mut h, "a.md");
        edit(&mut h, "a.md", "dirty");
        risk(&mut h, "a.md");
        draft(&mut h, "a.md");
        if changed_base {
            h.fs.external("a.md", text("dirty"), true);
            assert_eq!(h.observe("a.md"), Disposition::Applied);
        } else {
            edit(&mut h, "a.md", "different");
            edit(&mut h, "a.md", "dirty");
        }
        assert_eq!(h.switch_ready(h.last_admitted), Disposition::Applied);
        assert_eq!(h.switch_finish(), Disposition::Waiting);
        draft(&mut h, "a.md");
        assert_eq!(h.switch_finish(), Disposition::Applied);
    }
}

#[test]
fn s31_operation_loads_once_and_failed_read_has_no_operation_effect() {
    let mut h = host();
    assert_eq!(h.delete("a.md"), Disposition::Pending);
    assert_eq!(h.fs.calls.iter().filter(|p| **p == Phase::Read).count(), 1);
    assert!(h.pages["a.md"].clean());
    drain(&mut h);
    assert_eq!(h.pages["a.md"].buf, None);

    let mut h = host();
    h.fs.inject(Phase::Read, [Fault::Before]);
    let files = h.fs.files.clone();
    assert_eq!(h.delete("a.md"), Disposition::Refused);
    assert!(h.pages.is_empty());
    assert!(h.worker.is_none());
    assert_eq!(h.version, 0);
    assert_eq!(h.fs.files, files);

    let mut h = host();
    assert_eq!(
        h.rename_with(
            "a.md",
            "c.md",
            &BTreeSet::from(["b.md".into()]),
            |bytes, _, _| Ok(bytes.clone())
        ),
        Disposition::Pending
    );
    assert_eq!(h.fs.calls.iter().filter(|p| **p == Phase::Read).count(), 3);
    assert!(h.pages.values().all(Page::clean));
    drain(&mut h);
    assert_eq!(h.pages["c.md"].buf, text("A"));
}

#[test]
fn operation_guard_refusals_keep_held_pages_and_files() {
    let mut h = host();
    assert_eq!(h.delete_loaded("a.md"), Disposition::Refused);
    assert!(h.pages.is_empty());
    assert!(h.fs.calls.is_empty());
    for key in ["a.md", "b.md", "c.md"] {
        assert_eq!(h.load(key), Disposition::Applied);
    }
    let before = h.pages.clone();
    let files = h.fs.files.clone();
    assert_eq!(
        h.rename_with("a.md", "b.md", &BTreeSet::new(), |bytes, _, _| Ok(
            bytes.clone()
        )),
        Disposition::Refused
    );
    assert_eq!(h.pages, before);
    assert_eq!(h.fs.files, files);
    edit(&mut h, "a.md", "dirty source");
    let before = h.pages.clone();
    assert_eq!(
        h.rename_with("a.md", "c.md", &BTreeSet::new(), |bytes, _, _| Ok(
            bytes.clone()
        )),
        Disposition::Refused
    );
    assert_eq!(h.delete("a.md"), Disposition::Refused);
    assert_eq!(h.pages, before);
    assert_eq!(h.fs.files, files);
    assert!(h.worker.is_none());
}

#[test]
fn switch_requires_current_draft_even_without_a_pending_worker() {
    let mut h = host();
    open(&mut h, "a.md");
    edit(&mut h, "a.md", "edited");
    risk(&mut h, "a.md");
    assert_eq!(h.switch_ready(h.last_admitted), Disposition::Applied);
    assert_eq!(h.switch_finish(), Disposition::Waiting);
    assert!(h.alive);
    draft(&mut h, "a.md");
    assert_eq!(h.switch_finish(), Disposition::Applied);
}

#[test]
fn admission_rejects_each_invalid_envelope_without_custody_changes() {
    let mut h = host();
    let valid = Request {
        id: 1,
        generation: h.generation,
        page: "a.md".into(),
        kind: RequestKind::Open,
    };
    for request in [
        Request {
            generation: 0,
            ..valid.clone()
        },
        Request {
            id: 0,
            ..valid.clone()
        },
        Request {
            page: "unknown.md".into(),
            ..valid.clone()
        },
        Request {
            kind: RequestKind::Move {
                receiver: "a.md".into(),
                source_text: text("x"),
                receiver_text: text("y"),
                source_version: 0,
                receiver_version: 0,
            },
            ..valid.clone()
        },
        Request {
            kind: RequestKind::Move {
                receiver: "unknown.md".into(),
                source_text: text("x"),
                receiver_text: text("y"),
                source_version: 0,
                receiver_version: 0,
            },
            ..valid.clone()
        },
    ] {
        assert_eq!(h.admit(request), Disposition::Refused);
        assert!(h.queue.is_empty());
        assert!(h.subscriptions.is_empty());
        assert_eq!(h.last_admitted, 0);
    }
    assert_eq!(h.admit(valid.clone()), Disposition::Applied);
    assert_eq!(h.admit(valid.clone()), Disposition::Refused);
    assert_eq!(h.queue.len(), 1);
    h.stop();
    assert_eq!(h.admit(Request { id: 2, ..valid }), Disposition::Refused);
    assert!(h.queue.is_empty());
}
#[test]
fn dequeue_cannot_overwrite_custody_and_apply_waits_for_later_save() {
    let mut h = host();
    open(&mut h, "a.md");
    edit(&mut h, "a.md", "edited");
    let request = Request {
        id: h.last_admitted + 1,
        generation: h.generation,
        page: "a.md".into(),
        kind: RequestKind::Close,
    };
    assert_eq!(h.admit(request.clone()), Disposition::Applied);
    assert_eq!(
        h.admit(Request {
            id: request.id + 1,
            ..request
        }),
        Disposition::Applied
    );
    assert_eq!(h.dequeue(), Disposition::Pending);
    let custody = h.abstract_queue();
    assert_eq!(h.dequeue(), Disposition::Disabled);
    assert_eq!(h.abstract_queue(), custody);
    assert_eq!(h.start_save("a.md"), Disposition::Pending);
    assert_eq!(h.apply_request(), Disposition::Waiting);
    assert_eq!(h.abstract_queue(), custody);
}

#[test]
fn dequeued_move_waits_for_receiver_job_or_unrelated_draft_worker() {
    for unrelated in [false, true] {
        let mut h = host();
        for k in ["a.md", "b.md", "c.md"] {
            open(&mut h, k);
            edit(&mut h, k, "edit");
        }
        let request = Request {
            id: h.last_admitted + 1,
            generation: h.generation,
            page: "a.md".into(),
            kind: RequestKind::Move {
                receiver: "b.md".into(),
                source_text: text("source"),
                receiver_text: text("target"),
                source_version: h.pages["a.md"].version,
                receiver_version: h.pages["b.md"].version,
            },
        };
        assert_eq!(h.admit(request), Disposition::Applied);
        assert_eq!(h.dequeue(), Disposition::Pending);
        if unrelated {
            risk(&mut h, "c.md");
            assert_eq!(h.begin_draft("c.md"), Disposition::Pending);
        } else {
            assert_eq!(h.start_save("b.md"), Disposition::Pending);
        }
        assert_eq!(h.apply_request(), Disposition::Waiting);
        assert!(h.outbox.is_empty());
        assert_eq!(h.abstract_queue().len(), 1);
    }
}

#[test]
fn matching_draft_is_disabled_and_a_second_save_keeps_the_first_job() {
    let mut h = host();
    open(&mut h, "a.md");
    edit(&mut h, "a.md", "edited");
    risk(&mut h, "a.md");
    draft(&mut h, "a.md");
    let sequence = h.wseq;
    assert_eq!(h.begin_draft("a.md"), Disposition::Disabled);
    assert_eq!(h.wseq, sequence);
    open(&mut h, "b.md");
    edit(&mut h, "b.md", "other edit");
    assert_eq!(h.start_save("a.md"), Disposition::Pending);
    let job = h.job.clone();
    assert_eq!(h.start_save("b.md"), Disposition::Disabled);
    assert_eq!(h.job, job);
}

#[test]
fn guard_conflict_never_rewinds_an_unrelated_newer_version() {
    let mut h = host();
    open(&mut h, "a.md");
    edit(&mut h, "a.md", "edited");
    open(&mut h, "b.md");
    let version = h.version;
    h.fs.external("a.md", text("external"), true);
    assert_eq!(h.start_save("a.md"), Disposition::Pending);
    assert_eq!(h.advance_save(), Disposition::Pending);
    assert_eq!(h.advance_save(), Disposition::Applied);
    assert!(h.pages["a.md"].conflict);
    assert_eq!(h.version, version);
    assert_eq!(h.load("c.md"), Disposition::Applied);
    assert_eq!(h.pages["c.md"].version, version + 1);
}

#[test]
fn save_phase_errors_keep_the_observed_completion_classification() {
    for (phase, fault, outcome) in [
        (Phase::PageTemp, Fault::Before, Outcome::Failed),
        (Phase::PageRename, Fault::Before, Outcome::Failed),
        (Phase::PageRename, Fault::After, Outcome::Uncertain),
        (Phase::TrashMove, Fault::Before, Outcome::Failed),
    ] {
        let mut h = host();
        if phase == Phase::TrashMove {
            assert_eq!(h.delete("a.md"), Disposition::Pending);
            drain(&mut h);
        } else {
            open(&mut h, "a.md");
            edit(&mut h, "a.md", "edited");
        }
        h.fs.inject(phase, [fault]);
        assert_eq!(h.start_save("a.md"), Disposition::Pending);
        for _ in 0..8 {
            if h.job.is_none() {
                break;
            }
            h.advance_save();
        }
        assert!(h.job.is_none());
        assert!(h.events.iter().any(
            |e| matches!(e, Event::SaveOutcome { outcome: actual, .. } if *actual == outcome)
        ));
        assert!(h.pages["a.md"].risk);
        if phase == Phase::PageRename && matches!(fault, Fault::After) {
            assert_eq!(h.fs.files["graph/a.md"].as_ref(), b"edited");
            assert!(h.events.iter().any(|e| matches!(e, Event::Renamed { .. })));
        }
    }
}

#[test]
fn trash_collision_retries_with_a_fresh_name_without_removal() {
    let mut h = host();
    assert_eq!(h.delete("a.md"), Disposition::Pending);
    drain(&mut h);
    assert_eq!(h.start_save("a.md"), Disposition::Pending);
    assert_eq!(h.advance_save(), Disposition::Pending); // check
    assert_eq!(h.advance_save(), Disposition::Pending); // marker
    let (marker, payload) = h.job.as_ref().unwrap().marker.clone().unwrap();
    assert_eq!(custody_entries(&h), 1);
    h.fs.inject(Phase::TrashMove, [Fault::Collision]);
    assert_eq!(h.advance_save(), Disposition::Pending);
    assert_eq!(h.job.as_ref().unwrap().phase, SavePhase::Marker);
    assert!(
        h.custody.is_empty(),
        "the unused marker {marker} is retired"
    );
    assert!(custody_entries(&h) == 0);
    assert!(h.worker.is_none(), "a collision rewrites no draft");
    assert_eq!(h.fs.files["graph/a.md"].as_ref(), b"A");
    assert!(!h.events.iter().any(|e| matches!(e, Event::Removed { .. })));
    for _ in 0..8 {
        if h.job.is_none() {
            break;
        }
        h.advance_save();
    }
    assert!(h.pages["a.md"].clean());
    assert!(custody_entries(&h) == 0);
    let trash: Vec<_> =
        h.fs.files
            .keys()
            .filter(|k| k.starts_with("trash/"))
            .collect();
    assert_eq!(trash.len(), 1);
    assert!(!trash[0].ends_with(&payload), "fresh payload name");
}

/// K6 (2): a collision retries under a fresh name, but a persistent one is
/// counted. The third consecutive collision on one job fails the save, so the
/// failure bound (backoff, then the save-error notice) applies; no retry loop
/// runs uncounted. Scenario: sync delivery or an external tool keeps
/// occupying the trash name, or a platform reports target-exists for a move
/// it cannot make (the Windows livelock, J7).
#[test]
fn a_persistent_trash_collision_fails_the_save_on_the_third() {
    let mut h = host();
    assert_eq!(h.delete("a.md"), Disposition::Pending);
    drain(&mut h);
    h.fs.inject(Phase::TrashMove, [Fault::Collision; 6]);
    for attempt in 0..2 {
        let start = h.events.len();
        assert_eq!(h.start_save("a.md"), Disposition::Pending);
        for _ in 0..12 {
            if h.job.is_none() {
                break;
            }
            h.advance_save();
        }
        assert!(
            h.job.is_none(),
            "attempt {attempt}: the collision loop ended"
        );
        let outcomes: Vec<_> = h.events[start..]
            .iter()
            .filter_map(|e| match e {
                Event::SaveOutcome { outcome, .. } => Some(*outcome),
                _ => None,
            })
            .collect();
        assert_eq!(outcomes, [Outcome::Failed], "attempt {attempt}");
        assert!(h.pages["a.md"].risk);
        assert_eq!(h.fs.files["graph/a.md"].as_ref(), b"A");
        assert_eq!(custody_entries(&h), 0, "every unused marker retired");
        assert!(!h.fs.files.keys().any(|k| k.starts_with("trash/")));
    }
    // The next attempt's move lands: the bound counted, it did not refuse.
    assert_eq!(h.start_save("a.md"), Disposition::Pending);
    for _ in 0..12 {
        if h.job.is_none() {
            break;
        }
        h.advance_save();
    }
    assert!(!h.fs.files.contains_key("graph/a.md"));
    assert_eq!(custody_entries(&h), 0);
}
#[test]
fn switch_confirmation_checks_both_admitted_and_applied_watermarks() {
    let mut h = host();
    open(&mut h, "a.md");
    let old = h.last_applied;
    assert_eq!(
        h.admit(Request {
            id: old + 1,
            generation: h.generation,
            page: "a.md".into(),
            kind: RequestKind::Close
        }),
        Disposition::Applied
    );
    assert_eq!(h.switch_ready(old), Disposition::Waiting);
    assert_eq!(h.switch_ready(old + 1), Disposition::Waiting);
    assert!(h.admission_open);
    assert_eq!(h.dequeue(), Disposition::Pending);
    assert_eq!(h.apply_request(), Disposition::Applied);
    assert_eq!(h.switch_ready(old + 1), Disposition::Applied);
}

#[test]
fn draft_error_is_surfaced_on_the_third_failure_and_custody_terminates() {
    let mut h = host();
    open(&mut h, "a.md");
    edit(&mut h, "a.md", "edited");
    risk(&mut h, "a.md");
    assert_eq!(h.begin_draft("a.md"), Disposition::Pending);
    h.advance_draft();
    h.advance_draft();
    h.fs.inject(Phase::DraftSync, [Fault::Before; 3]);
    for _ in 0..2 {
        h.advance_draft();
        assert!(!h
            .events
            .iter()
            .any(|e| matches!(e, Event::DraftError { .. })));
    }
    h.advance_draft();
    assert!(h
        .events
        .iter()
        .any(|e| matches!(e, Event::DraftError { failures: 3, .. })));
    drain(&mut h);
    assert!(h.worker.is_none());
    assert!(h.lock_ownership.is_empty());
}

/// Physical entries in the custody directory, temps included (V2 census).
fn custody_entries(h: &Host<ModelFs>) -> usize {
    h.fs.files
        .keys()
        .filter(|k| k.starts_with("draft/trash-custody/"))
        .count()
}
/// RO3 (a) review F2: a power cut may lose a deleted page's data only when
/// another program wrote it unflushed (R-UNFLUSHED). Tine's own saved bytes
/// survive every cut once custody completed. Fails if `cuts()` lists stable
/// trash names regardless of `volatile` (exempting Tine's bytes from the
/// refinement), or stops listing them (overclaiming against production).
#[test]
fn ro3a_power_cut_loses_only_unflushed_external_trash_data() {
    let payload = "trash/a.md/p-1";
    for external in [false, true] {
        let mut fs = ModelFs::default();
        if external {
            fs.external("a.md", text("A"), false);
        } else {
            fs.page_temp("a.md", &text("A")).unwrap();
            fs.page_publish("a.md", None).unwrap();
            assert_eq!(fs.page_sync("a.md").unwrap(), Witness::Durable);
        }
        assert!(fs.trash_move("a.md", "p-1").result.is_ok());
        assert_eq!(fs.trash_sync("a.md", "p-1").unwrap(), Witness::Durable);
        assert_eq!(fs.volatile.contains(payload), external);
        let cuts = fs.cuts(&BTreeSet::new());
        let losing = cuts.iter().filter(|cut| cut.lose.contains(payload)).count();
        if external {
            assert!(losing > 0, "unflushed external data may be lost");
        } else {
            assert!(
                cuts.iter().all(|cut| cut.lose.is_empty()),
                "Tine's own synced bytes are never in a cut's lose set"
            );
        }
        for cut in &cuts {
            let mut after = fs.clone();
            after.power_cut(&BTreeSet::new(), false, cut);
            assert_eq!(
                after.files.get(payload).cloned(),
                (!cut.lose.contains(payload)).then(|| text("A").unwrap()),
                "external={external}"
            );
        }
    }
}

/// A settlement rewrite commits at its original's unlink: while both paired
/// drafts are on disk the subset copy is ignored (cleanup only, its decisions
/// stale), and once the original is gone the copy is the operation. A
/// superseding decision is acted on for a source member only.
#[test]
fn an_uncommitted_settlement_rewrite_is_ignored_until_its_original_leaves() {
    let rec = |page: &str, wseq: u64, base: Option<&str>, bytes: Option<&str>| Record {
        over: drafts::Over::Unmarked,
        page: page.into(),
        wseq,
        version: wseq,
        base: Base::Known(base.map(|b| Arc::from(b.as_bytes()))),
        bytes: bytes.map(|b| Arc::from(b.as_bytes())),
    };
    // Two moves a -> c, b -> d over the shared referrer r.
    let records = vec![
        rec("a.md", 1, Some("A"), None),
        rec("b.md", 2, Some("B"), None),
        rec("c.md", 3, None, Some("A")),
        rec("d.md", 4, None, Some("B")),
        rec("r.md", 5, Some("R"), Some("R2")),
    ];
    let old_id = [1u8; 16];
    let new_id = [2u8; 16];
    let old = drafts::op_vehicle(&old_id);
    let new = drafts::op_vehicle(&new_id);
    let full = drafts::encode_operation(&records, &[(2, 0), (3, 1)]);
    let kept = vec![records[1].clone(), records[3].clone(), records[4].clone()];
    let rewritten = drafts::encode_operation(&kept, &[(1, 0)]);
    let decision = |op: [u8; 16], member: u32, superseding: bool| drafts::Decision {
        op,
        member,
        wseq: 9,
        choice: if superseding {
            drafts::Choice::Text {
                superseding: true,
                version: 7,
                base: Base::Known(None),
                bytes: text("B2"),
            }
        } else {
            drafts::Choice::TakeDisk
        },
    };
    let moved = drafts::decision_vehicle("b.md", &new_id, 0);
    let moved_bytes = drafts::encode_decision(&decision(new_id, 0, true));
    let both = drafts::scan(vec![
        (old.clone(), full.clone()),
        (new.clone(), rewritten.clone()),
        (moved.clone(), moved_bytes.clone()),
    ]);
    assert_eq!(both.pairs.keys().collect::<Vec<_>>(), vec![&old]);
    assert!(both.rewrites.contains(&new) && !both.files.contains_key(&new));
    assert!(both.stale_decisions.contains(&moved));
    assert_eq!(
        both.logical["a.md"], records[0],
        "the original keeps a's record"
    );
    let committed = drafts::scan(vec![(new.clone(), rewritten), (moved.clone(), moved_bytes)]);
    assert_eq!(committed.pairs[&new], vec![(1, 0)]);
    assert!(committed.rewrites.is_empty() && committed.blocking.is_empty());
    assert!(committed.decisions[&moved].choice.superseding());
    assert!(!committed.logical.contains_key("a.md"));
    // Superseding input on a receiver is not acted on: it blocks.
    let on_receiver = drafts::decision_vehicle("c.md", &old_id, 2);
    let blocked = drafts::scan(vec![
        (old.clone(), full),
        (
            on_receiver.clone(),
            drafts::encode_decision(&decision(old_id, 2, true)),
        ),
    ]);
    assert_eq!(blocked.blocking.get(&on_receiver), Some(&old));
}

/// Unit cost of a settlement rewrite: the new operation draft is the old one
/// less the settled pair's two records and its index pair. Fixture: 9-byte
/// page names, 1,000-byte texts, one referrer.
#[test]
fn a_settlement_rewrite_writes_the_operation_less_its_settled_pair() {
    let body = |c: u8| Some(Arc::from(vec![c; 1000].as_slice()));
    let operation = |n: usize| {
        let mut records = Vec::new();
        for i in 0..n {
            let source = |page: String| Record {
                over: drafts::Over::Unmarked,
                page,
                wseq: 1,
                version: 1,
                base: Base::Known(body(b'a')),
                bytes: None,
            };
            let receiver = |page: String| Record {
                over: drafts::Over::Unmarked,
                page,
                wseq: 1,
                version: 1,
                base: Base::Known(None),
                bytes: body(b'a'),
            };
            records.push(source(format!("src-{i}.md")));
            records.push(receiver(format!("dst-{i}.md")));
        }
        records.push(Record {
            over: drafts::Over::Unmarked,
            page: "page-x.md".into(),
            wseq: 1,
            version: 1,
            base: Base::Known(body(b'b')),
            bytes: body(b'c'),
        });
        let pairs: Vec<_> = (0..n as u32).map(|i| (2 * i + 1, 2 * i)).collect();
        drafts::encode_operation(&records, &pairs).len()
    };
    assert_eq!((operation(2), operation(1)), (6137, 4101));
    assert_eq!((operation(5), operation(4)), (12245, 10209));
}
