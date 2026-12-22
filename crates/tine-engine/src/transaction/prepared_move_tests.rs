//! A moved page's reference rewrite carried from the caller's planning read
//! (`PagePlan::move_file` with `MoveRewrite::Prepared`): preflight reuses it only for the bytes
//! it was prepared from, and every guard runs against the file as it is at
//! write time. Threat scenarios: an external editor or sync delivery
//! changes the page between the rename's plan and its write (base-revision
//! guard), or a caller hands a proposal for bytes the file no longer holds.
use crate::transaction::WriteEngine;
use crate::{Area, EditKind, MoveRewrite, RenameMap, Store, Why};
use std::fs;
use tine_base::format::Format;

const PAGE: &str = "title:: Old\n\n- see [[Old]] here\n";

fn graph(text: &str) -> (tempfile::TempDir, std::sync::Arc<Store>) {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("pages")).unwrap();
    fs::write(dir.path().join("pages/Old.md"), text).unwrap();
    let store = std::sync::Arc::new(Store::open(dir.path(), Default::default()).unwrap().0);
    (dir, store)
}

fn map() -> RenameMap {
    RenameMap(vec![("Old".into(), "New".into())])
}

/// The proposal the rename planner makes for `text`.
fn proposal(store: &Store, text: &str) -> tine_names::refs::RenameProposal {
    let keyed = std::collections::HashMap::from([(
        tine_names::page_key("Old").into_string(),
        "New".into(),
    )]);
    tine_names::refs::rename_proposal(
        text,
        false,
        &keyed,
        tine_names::refs::RenameFormat::with_names(
            store.config().file_name_format,
            crate::query_rename_macros(),
        ),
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
        let p = proposal(&store, PAGE);
        let edited = "title:: Old\n\n- see [[Old]] here, edited elsewhere\n";
        fs::write(dir.path().join("pages/Old.md"), edited).unwrap();
        let mut tx = store.page_plan(Some(EditKind::RenamePage));
        if carried {
            let renames = map();
            let prepared = MoveRewrite::Prepared {
                renames: std::sync::Arc::new(renames),
                old: PAGE.to_owned(),
                proposal: p,
                format: store.config().file_name_format,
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
    let names = store.config().file_name_format;
    let plan = std::sync::Arc::new(crate::CheckPlan {
        old: Some("Old".into()),
        destination: "New".into(),
        days: store.config().config.journal_format(),
        names,
    });
    let reading = |text: &str| {
        std::sync::Arc::new(tine_names::cm_check::observe(
            text,
            Format::Md,
            names,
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
    let p = proposal(&store, referrer);
    let ref_reading = reading(referrer);
    let kept = [std::sync::Arc::downgrade(&ref_reading)];
    tx.rewrite_refs_prepared(
        &[EditKind::RenamePage],
        &ref_id,
        store.read(&ref_id.file(), None).unwrap().1,
        (referrer.to_owned(), p.text),
        Some(&renames),
        names,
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
            proposal: proposal(&store, PAGE),
            format: names,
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
