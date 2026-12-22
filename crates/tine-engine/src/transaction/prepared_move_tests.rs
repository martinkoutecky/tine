//! A moved page's reference rewrite carried from the caller's planning read
//! (`PagePlan::move_file` with `MoveRewrite::Prepared`): preflight reuses it only for the bytes
//! it was prepared from, and every guard runs against the file as it is at
//! write time. Threat scenarios: an external editor or sync delivery
//! changes the page between the rename's plan and its write (base-revision
//! guard), or a caller hands a proposal for bytes the file no longer holds.
use crate::transaction::WriteEngine;
use crate::{Area, EditKind, MoveRewrite, Store, Why};
use std::fs;
use tine_base::format::Format;
use tine_names::rename::RenameMap;

const PAGE: &str = "title:: Old\n\n- see [[Old]] here\n";

fn graph(text: &str) -> (tempfile::TempDir, std::sync::Arc<Store>) {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("pages")).unwrap();
    fs::write(dir.path().join("pages/Old.md"), text).unwrap();
    let store = std::sync::Arc::new(Store::open(dir.path(), Default::default()).unwrap().0);
    (dir, store)
}

fn map() -> RenameMap {
    tine_names::rename::RenameMap::new([("Old", "New")], None)
}

/// The proposal the rename planner makes for `text`.
fn proposal(text: &str) -> tine_names::refs::RenameProposal {
    tine_names::refs::rename_proposal(
        text,
        false,
        &map(),
        tine_names::refs::RenameFormat::new("pages/Page.md", crate::query_rename_macros()),
    )
    .unwrap()
}

/// The file changed after the plan read it: the base-revision guard refuses
/// the carried move exactly as an uncarried one, and nothing is written.
#[test]
fn a_carried_move_rewrite_planned_before_an_external_edit_is_refused() {
    for carried in [true, false] {
        let (dir, store) = graph(PAGE);
        let from = store.file_id(Area::Pages, "Old.md").unwrap();
        let to = store.file_id(Area::Pages, "New.md").unwrap();
        let rev = store.read(&from, None).unwrap().1;
        let p = proposal(PAGE);
        let edited = "title:: Old\n\n- see [[Old]] here, edited elsewhere\n";
        fs::write(dir.path().join("pages/Old.md"), edited).unwrap();
        let mut tx = store.page_plan(Some(EditKind::RenamePage));
        if carried {
            let renames = map();
            let prepared = MoveRewrite::Prepared {
                renames: std::sync::Arc::new(renames),
                old: PAGE.to_owned(),
                proposal: p,
            };
            tx.move_file(&from, rev, &to, prepared);
        } else {
            tx.move_file(&from, rev, &to, Some(&map()));
        }
        let refused = tx.plan().err();
        assert!(
            matches!(&refused, Some(Why::Conflict { file, .. }) if *file == from),
            "carried {carried}: {refused:?}"
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("pages/Old.md")).unwrap(),
            edited
        );
        assert!(!dir.path().join("pages/New.md").exists());
        store.close();
    }
}

/// PC-9 (PRINCIPLES 2): a rename step's certificate and the model's reading
/// of its old text are read by that step's preflight and check only, so the
/// plan keeps neither once its steps are prepared; a graph-wide rename does
/// not hold every referrer's (about 28 bytes per input byte) to the end.
/// Both the referrer rewrite (`PreparedRewrite::reuse`) and the moved page
/// (`reuse_proposal`) are covered; the bytes are the same as without them.
#[test]
fn a_prepared_step_keeps_neither_its_certificate_nor_its_reading() {
    let referrer = "- see [[Old]] and #Old\n";
    let (dir, store) = graph(PAGE);
    fs::write(dir.path().join("pages/Ref.md"), referrer).unwrap();
    let plan = std::sync::Arc::new(crate::CheckPlan {
        map: std::sync::Arc::new(map()),
        names: store.config().file_name_format,
    });
    let reading = |text: &str| {
        std::sync::Arc::new(tine_names::cm_check::observe(
            text,
            Format::Md,
            "pages/Page.md",
            crate::query_rename_macros(),
        ))
    };
    let check = |page: &str, observed| crate::RenameCheck {
        plan: std::sync::Arc::clone(&plan),
        page: page.into(),
        fixed: false,
        observed: Some(observed),
        source: None,
    };
    let (from, to) = (
        store.file_id(Area::Pages, "Old.md").unwrap(),
        store.file_id(Area::Pages, "New.md").unwrap(),
    );
    let ref_id = tine_names::PageId::from("pages/Ref.md");
    let renames = std::sync::Arc::new(map());
    let mut tx = store.page_plan(Some(EditKind::RenamePage));
    let p = proposal(referrer);
    let ref_reading = reading(referrer);
    let kept = [std::sync::Arc::downgrade(&ref_reading)];
    tx.rewrite_refs_prepared(
        &[EditKind::RenamePage],
        &ref_id,
        store.read(&ref_id.file(), None).unwrap().1,
        (referrer.to_owned(), p.text),
        Some(&renames),
        p.trace,
    );
    tx.check(&ref_id.file(), check("ref", ref_reading));
    let moved_reading = reading(PAGE);
    let kept = [kept[0].clone(), std::sync::Arc::downgrade(&moved_reading)];
    tx.move_file(
        &from,
        store.read(&from, None).unwrap().1,
        &to,
        MoveRewrite::Prepared {
            renames: std::sync::Arc::clone(&renames),
            old: PAGE.to_owned(),
            proposal: proposal(PAGE),
        },
    );
    tx.check(&from, check("old", moved_reading));
    let writer = store.host_seam().writing(false);
    let prepared = tx.prepare_steps(&writer).map_err(|(_, why)| why).unwrap();
    assert_eq!(
        prepared[0].new.as_deref(),
        Some("- see [[New]] and #New\n".as_bytes())
    );
    assert_eq!(
        prepared[1].new.as_deref(),
        Some("title:: New\n\n- see [[New]] here\n".as_bytes())
    );
    for (step, reading) in tx.steps.iter().zip(&kept) {
        assert!(
            matches!(
                step,
                super::Step::Rewrite {
                    prepared: None,
                    check: None,
                    ..
                } | super::Step::Move {
                    prepared: None,
                    check: None,
                    ..
                }
            ),
            "PC-9: a prepared step still holds its certificate or check"
        );
        assert!(
            reading.upgrade().is_none(),
            "PC-9: the model's reading outlived its step's check"
        );
    }
    drop(writer);
    store.close();
}

/// A plan's checks run only in its own store's write section: its view,
/// set-aside reads and section come from one store. Both checks refuse, in a
/// release build too, and neither graph changes.
#[test]
fn a_plan_refuses_another_stores_section() {
    let (dir_a, store) = graph(PAGE);
    let (dir_b, other) = graph(PAGE);
    let file = store.file_id(Area::Pages, "New.md").unwrap();
    let mut plan = store.page_plan(Some(EditKind::ReplacePage));
    plan.create(&file, crate::Content::Bytes(b"- new\n".to_vec()));
    {
        let foreign = other.host_seam().writing(false);
        let why = plan.own_section(&foreign).unwrap_err();
        assert!(matches!(why, Why::Refused(_)), "{why:?}");
        let expected = format!("{:?}", Some((0, why)));
        for refused in [
            plan.preflight_names(&foreign).err(),
            plan.prepare_steps(&foreign).err(),
        ] {
            assert_eq!(format!("{refused:?}"), expected);
        }
    }
    for dir in [&dir_a, &dir_b] {
        assert!(!dir.path().join("pages/New.md").exists());
        assert_eq!(
            fs::read_to_string(dir.path().join("pages/Old.md")).unwrap(),
            PAGE
        );
    }
    // The same plan passes both checks in its own section.
    {
        let own = store.host_seam().writing(false);
        assert_eq!(plan.preflight_names(&own).unwrap(), [file]);
        assert!(plan.prepare_steps(&own).is_ok());
    }
    store.close();
    other.close();
}

/// DS-8: another program swaps the destination's folder for a link that leads
/// out of the graph, before each resolution of the destination in turn. The
/// swaps fall after the plan's check and between the move's two writes too;
/// each refuses, writes nothing outside, and keeps the page's bytes.
#[cfg(unix)]
#[test]
fn a_destination_folder_swapped_for_a_link_out_is_refused_at_every_step() {
    let (mut after_plan, mut between_writes) = (0, 0);
    for swap_at in 1.. {
        let (dir, store) = graph(PAGE);
        let elsewhere = tempfile::tempdir().unwrap();
        let outside = elsewhere.path().to_owned();
        let folder = dir.path().join("pages/sub");
        let aside = dir.path().join("pages/aside");
        fs::create_dir(&folder).unwrap();
        let from = store.file_id(Area::Pages, "Old.md").unwrap();
        let to = store.file_id(Area::Pages, "sub/New.md").unwrap();
        let mut tx = store.page_plan(Some(EditKind::RenamePage));
        tx.move_file(&from, store.read(&from, None).unwrap().1, &to, Some(&map()));
        let seen = std::rc::Rc::new(std::cell::Cell::new((0, false)));
        let hook = {
            let (seen, folder, aside, outside) =
                (seen.clone(), folder.clone(), aside.clone(), outside.clone());
            move || {
                let count = seen.get().0 + 1;
                seen.set((count, seen.get().1));
                if count == swap_at {
                    seen.set((count, folder.join("New.md").exists()));
                    fs::rename(&folder, &aside).unwrap();
                    std::os::unix::fs::symlink(&outside, &folder).unwrap();
                }
            }
        };
        tine_store::test_host_probes::before_destination_resolutions(Some(Box::new(hook)));
        let outcome = tx.commit_timed(&mut crate::write_door::SaveTiming::start(1));
        tine_store::test_host_probes::before_destination_resolutions(None);
        let (resolutions, first_written) = seen.get();
        if resolutions < swap_at {
            assert!(matches!(outcome, crate::TxOutcome::Committed { .. }));
            store.close();
            break;
        }
        assert!(
            matches!(outcome, crate::TxOutcome::NotCommitted { .. }),
            "swap {swap_at}: {outcome:?}"
        );
        assert_eq!(fs::read_dir(&outside).unwrap().count(), 0, "swap {swap_at}");
        let kept = if first_written {
            between_writes += 1;
            aside.join("New.md")
        } else {
            after_plan += usize::from(swap_at > 1);
            dir.path().join("pages/Old.md")
        };
        assert_eq!(fs::read_to_string(kept).unwrap(), PAGE, "swap {swap_at}");
        store.close();
    }
    assert!(after_plan >= 2 && between_writes >= 1);
}

/// Each resolution walks the destination's folders on disk: one when the plan
/// checks the destination, one before the step, one at each of its two writes.
#[test]
fn a_moved_file_resolves_its_destination_four_times() {
    let (dir, store) = graph(PAGE);
    let from = store.file_id(Area::Pages, "Old.md").unwrap();
    let to = store.file_id(Area::Pages, "New.md").unwrap();
    let mut tx = store.page_plan(Some(EditKind::RenamePage));
    tx.move_file(&from, store.read(&from, None).unwrap().1, &to, Some(&map()));
    let resolved = std::rc::Rc::new(std::cell::Cell::new(0));
    let count = resolved.clone();
    let hook = move || count.set(count.get() + 1);
    tine_store::test_host_probes::before_destination_resolutions(Some(Box::new(hook)));
    let outcome = tx.commit_timed(&mut crate::write_door::SaveTiming::start(1));
    tine_store::test_host_probes::before_destination_resolutions(None);
    assert_eq!(resolved.get(), 4);
    assert!(matches!(outcome, crate::TxOutcome::Committed { .. }));
    assert!(dir.path().join("pages/New.md").exists());
    store.close();
}
