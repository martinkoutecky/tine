use super::*;
use crate::host_write;
use crate::page_host::drafts;
use tine_names::Day;
use tine_store::{feature_refusal::FeatureRefusal, SaveBase};

const PATH: &str = "pages/Planning.md";
const BASE: &str = "- previously saved\n";
const RECOVERED: &str = "- recovered planning notes\n";

fn create_operation(live: &Live, path: &str, day: Option<Day>, dto: &PageDto) -> HostOp {
    let id = PageId::from(path);
    let mut tx = live.store.page_plan(Some(EditKind::CreatePage));
    tx.save_page(&[EditKind::CreatePage], &id, SaveBase::CreateNew, dto);
    let mut op = host_write::plan(tx).unwrap();
    op.journal_create = day.map(|day| (id, day));
    op
}

fn draft_refused(live: &Live, path: &str, day: Option<Day>, dto: &PageDto) {
    let op = create_operation(live, path, day, dto);
    assert_eq!(live.host.apply(op), Err(ApplyRefusal::DraftFailed));
    assert!(live
        .host
        .driver
        .shared
        .read(|state| {
            let host = &state.progress.host;
            host.order.slots() == 0 && host.order.view().next().is_none()
        })
        .unwrap());
    assert!(!live.root.join(path).exists());
    assert!(live
        .store
        .whole_graph()
        .unwrap()
        .page(&PageId::from(path))
        .is_none());
}

fn submit_creation(live: &Live, key: &str, dto: &PageDto, original: &MailPage) -> PageOperation {
    let session = live.host.session();
    let id = live.id();
    live.host
        .submit(
            session,
            id,
            key,
            dto,
            original.version,
            None,
            &[EditKind::CreatePage],
        )
        .unwrap();
    let answer = live.answer(key, id).answer.unwrap();
    assert!(answer.took);
    live.host.save_now(session, &[key.into()]);
    live.host
        .wait_published(
            session,
            &[(key.into(), answer.version, None)],
            Duration::from_secs(20),
        )
        .0
}

#[test]
fn create_draft_refusal_keeps_the_day_for_a_slot_opened_without_it() {
    let path = "journals/2026_11_09.md";
    let alternate = "pages/2026-11-09.md";
    for late_stem in [false, true] {
        let live = Live::unowned(&[]);
        live.store.stop_watcher_for_tests();
        let dto = live.dto(path, "-\n");
        let (key, opened) = live.open(path);
        draft_refused(
            &live,
            path,
            Some(Day::from_ordinal(20261109).unwrap()),
            &dto,
        );
        if late_stem {
            fs::write(live.root.join(alternate), BASE).unwrap();
            assert!(live
                .store
                .whole_graph()
                .unwrap()
                .page(&PageId::from(alternate))
                .is_none());
        }
        let outcome = submit_creation(&live, &key, &dto, &opened);
        if late_stem {
            assert_eq!(outcome, PageOperation::Refused);
            assert!(!live.root.join(path).exists());
            assert_eq!(live.disk(alternate), BASE);
        } else {
            assert_eq!(outcome, PageOperation::Applied);
            let calendar = Live::unowned(&[]);
            let session = calendar.host.session();
            let open = calendar.id();
            let destination = calendar
                .host
                .open_journal_proposal(
                    session,
                    open,
                    &PageId::from(path),
                    Day::from_ordinal(20261109).unwrap(),
                )
                .unwrap();
            let page = calendar.answer(&destination.key, open).page.unwrap();
            let calendar_outcome = submit_creation(&calendar, &destination.key, &dto, &page);
            assert_eq!(calendar_outcome, PageOperation::Applied);
            assert_eq!(live.disk(path), calendar.disk(path));
            calendar.host.stop();
        }
        live.host.stop();
    }
}

#[test]
fn ordinary_creation_after_draft_refusal_checks_a_published_claimant_at_save() {
    let live = Live::unowned(&[]);
    let claimant = "pages/Existing.md";
    let body = "title:: Planning\n\n- claimant\n";
    let dto = live.dto(PATH, "-\n");
    draft_refused(&live, PATH, None, &dto);
    let (key, opened) = live.open(PATH);
    fs::write(live.root.join(claimant), body).unwrap();
    live.store.refresh(tine_store::Depth::Stamps).unwrap();
    assert!(live
        .store
        .whole_graph()
        .unwrap()
        .page(&PageId::from(claimant))
        .is_some());
    assert_eq!(
        submit_creation(&live, &key, &dto, &opened),
        PageOperation::Refused
    );
    assert!(!live.root.join(PATH).exists());
    assert_eq!(live.disk(claimant), body);
    live.host.stop();
}

fn physical_drafts(live: &Live) -> drafts::Scan {
    let dir = live.app().join("drafts-v2/test-graph");
    drafts::scan(
        live.drafts()
            .into_iter()
            .map(|name| {
                let bytes = fs::read(dir.join(&name)).unwrap();
                (name, bytes)
            })
            .collect(),
    )
}

fn relaunch(existing: bool, ownership: DraftOwnership) -> Live {
    let live = Live::new(if existing { &[(PATH, BASE)] } else { &[] });
    let (key, page) = live.open(PATH);
    live.faults(Phase::PageTemp, 1000);
    let id = live.submit(&key, RECOVERED, page.version, None).unwrap();
    let version = live.answer(&key, id).answer.unwrap().version;
    live.until_recoverable(&[(key.clone(), version)]);
    let before = physical_drafts(&live);
    let draft = &before.logical[&key];
    assert_eq!(draft.bytes.as_deref(), Some(RECOVERED.as_bytes()));
    assert_eq!(
        draft.base,
        Base::Known(existing.then(|| Arc::from(BASE.as_bytes())))
    );

    let app = live.app();
    let Live {
        _dir,
        root,
        store,
        host,
        ..
    } = live;
    host.stop();
    store.close();
    if existing {
        fs::rename(root.join(PATH), _dir.path().join("externally-removed.md")).unwrap();
    } else {
        crate::page_host::faults::fail(Phase::PageTemp, std::io::ErrorKind::Other, 1000);
    }
    let store = Arc::new(Store::open(&root, Default::default()).unwrap().0);
    store.view(tine_store::Purpose::Lookup).unwrap();
    let (sender, mail) = mpsc::channel();
    let kinds = Kinds::default();
    let host = PageHost::start(
        &store,
        &app,
        "test-graph",
        ownership,
        recording(&kinds),
        move |mail| {
            let _ = sender.send(mail);
        },
    )
    .unwrap();
    let window = host.window_reloaded();
    Live {
        _dir,
        root,
        store,
        host,
        mail,
        kinds,
        id: std::cell::Cell::new(window.next_id - 1),
    }
}

fn assert_recovered_text_is_preserved(existing: bool, ownership: DraftOwnership) {
    let live = relaunch(existing, ownership);
    if !existing {
        live.store.refresh(tine_store::Depth::Stamps).unwrap();
    }
    let deadline = Instant::now() + Duration::from_secs(20);
    while !live
        .host
        .draft_status()
        .unsaved
        .iter()
        .any(|page| page.path == PATH && page.recovered && page.conflict)
    {
        assert!(
            Instant::now() < deadline,
            "the host did not retain the recovered page"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(live
        .host
        .driver
        .shared
        .read(|state| state.progress.host.subscriptions.is_empty())
        .unwrap());

    let dto = live.dto(PATH, "-\n");
    let op = create_operation(&live, PATH, None, &dto);
    let error = host_write::operation(
        &live.host,
        Input::Refuse,
        &[],
        "creating a page",
        "name changed",
        || Ok(Some(op.clone())),
    )
    .unwrap_err();
    assert_eq!(
        FeatureRefusal::unsaved_page(&error),
        Some(&PageId::from(PATH))
    );
    assert!(!FeatureRefusal::draft_failed(&error));
    assert!(!live.root.join(PATH).exists());
    let after = physical_drafts(&live);
    assert_eq!(
        after.logical[PATH].bytes.as_deref(),
        Some(RECOVERED.as_bytes())
    );
    live.host.stop();
}

/// A start that does not own the records keeps no text apart.
#[test]
fn create_refuses_recovered_text_after_external_deletion() {
    assert_recovered_text_is_preserved(true, DraftOwnership::Unowned);
}

/// A start that owns them does: the page is free, and creating it replaces
/// nothing.
#[test]
fn a_page_deleted_elsewhere_is_created_beside_its_kept_text() {
    let live = relaunch(true, DraftOwnership::Owned);
    let kept = |live: &Live| {
        let texts = live.host.kept().texts;
        assert_eq!(texts.len(), 1);
        (texts[0].page.clone(), texts[0].text.clone())
    };
    assert_eq!(kept(&live), (PATH.to_string(), RECOVERED.to_string()));
    let dto = live.dto(PATH, "-\n");
    let op = create_operation(&live, PATH, None, &dto);
    let input = Input::Refuse;
    host_write::operation(
        &live.host,
        input,
        &[],
        "creating a page",
        "name changed",
        || Ok(Some(op.clone())),
    )
    .unwrap();
    assert!(live.root.join(PATH).exists());
    assert_eq!(kept(&live), (PATH.to_string(), RECOVERED.to_string()));
    live.host.stop();
}

#[test]
fn create_refuses_recovered_text_on_a_never_written_file() {
    // A start that owns the records keeps the text apart instead
    // (`newest::a_new_page_killed_before_its_first_save_is_offered_as_a_kept_text`).
    assert_recovered_text_is_preserved(false, DraftOwnership::Unowned);
}
