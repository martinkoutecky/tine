use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Barrier};
use std::time::Duration;
use tine_index::model::{BlockDto, PageDto};
use tine_names::PageKind;
use tine_ops::pages::{create_written, written_proposal, WrittenCreate};
use tine_pagehost::{host_write::AFTER_FLUSH, DraftOwnership, PageHost};
use tine_store::{Depth, EditKind, PageRead, Store};

use crate::test_host_writer::HostWriter;

fn store() -> (tempfile::TempDir, Arc<Store>) {
    let root = tempfile::tempdir().unwrap();
    for area in ["pages", "journals"] {
        fs::create_dir(root.path().join(area)).unwrap();
    }
    let store = Arc::new(Store::open(root.path(), Default::default()).unwrap().0);
    store.whole_graph().unwrap();
    store.stop_watcher_for_tests();
    (root, store)
}

fn graph() -> (tempfile::TempDir, Arc<Store>, HostWriter) {
    let (root, store) = store();
    let host = HostWriter::start(&store);
    (root, store, host)
}

fn after_walk(deliver: impl FnOnce() + 'static) {
    AFTER_FLUSH.with(|hook| *hook.borrow_mut() = Some(Box::new(deliver)));
}

fn file(answer: WrittenCreate) -> PageRead {
    let WrittenCreate::File(page) = answer else {
        panic!("Create should return a written file");
    };
    page
}

#[test]
fn written_proposals_require_a_vacant_name_and_path() {
    let _guard = crate::integration_lock();
    let (view, _) = tine_store::WholeGraph::from_files(
        vec![
            (
                "logseq/config.edn".into(),
                b"{:file/name-format :triple-lowbar}".to_vec(),
            ),
            (
                "pages/Hidden.md".into(),
                b"title:: Other Title\n\n- Occupied".to_vec(),
            ),
            (
                "pages/Twin.md".into(),
                b"title:: Other Title\n\n- Second".to_vec(),
            ),
            (
                "pages/Owner.md".into(),
                b"alias:: Short\n\n- Alias owner".to_vec(),
            ),
            ("pages/Other Title.md".into(), b"- Preferred".to_vec()),
            ("pages/C______D.md".into(), b"- Occupied".to_vec()),
            // This stem decodes to A/B but is also the proposed path of A//B.
            ("pages/A______B.md".into(), vec![0xff]),
        ],
        vec![],
        true,
    )
    .unwrap();
    for name in ["Other Title", "Short", "Hidden", "Twin", "A//B", "C//D"] {
        assert_eq!(written_proposal(&view, name), None, "{name}");
    }
    assert_eq!(
        written_proposal(&view, "E//F"),
        Some(("E//F".into(), "pages/E______F.md".into(), None))
    );
}

#[test]
fn create_returns_the_unwritten_proposal_when_its_draft_cannot_be_recorded() {
    use tine_pagehost::host_faults;

    let _guard = crate::integration_lock();
    for (ownership, name, path, day) in [
        (DraftOwnership::Unowned, "Work", "pages/Work.md", None),
        (
            DraftOwnership::Unowned,
            "Nov 9th, 2026",
            "journals/2026_11_09.md",
            Some(tine_names::Day::from_ordinal(20261109).unwrap()),
        ),
        (DraftOwnership::Owned, "Work", "pages/Work.md", None),
    ] {
        let (root, store) = store();
        let app = tempfile::tempdir().unwrap();
        if matches!(ownership, DraftOwnership::Owned) {
            host_faults::fail(
                host_faults::Phase::DraftTemp,
                std::io::ErrorKind::StorageFull,
                1,
            );
        }
        let host = PageHost::start(
            &store,
            app.path(),
            "proposal",
            ownership,
            |_, _| panic!("a refused operation must not publish"),
            |_| {},
        )
        .unwrap();
        let WrittenCreate::Proposed(id, proposal) = create_written(&store, &host, name).unwrap()
        else {
            panic!("the operation's draft could not be recorded");
        };
        assert_eq!(id.as_str(), path);
        assert_eq!(proposal.day, day);
        assert_eq!(proposal.dto.name, name);
        assert_eq!(proposal.dto.kind, PageKind::from_journal(day.is_some()));
        assert_eq!(proposal.dto.blocks.len(), 1);
        assert!(proposal.dto.blocks[0].raw.is_empty());
        assert!(proposal.dto.rev.is_none());
        assert!(!root.path().join(path).exists());
        assert!(store.whole_graph().unwrap().page(&id).is_none());
    }
}

#[test]
fn overwrite_create_preserves_a_file_at_the_proposed_path() {
    let _guard = crate::integration_lock();
    let (root, store, host) = graph();
    let path = root.path().join("pages/Work.md");
    let delivered = b"title:: Other\n\n- original\n";
    after_walk({
        let path = path.clone();
        move || fs::write(path, delivered).unwrap()
    });
    assert!(create_written(&store, &host, "Work").is_err());
    assert_eq!(fs::read(path).unwrap(), delivered);
}

#[test]
fn split_create_publishes_one_file() {
    let _guard = crate::integration_lock();
    let (root, store) = store();
    let app = tempfile::tempdir().unwrap();
    let published = Arc::new(AtomicUsize::new(0));
    let host = PageHost::start(
        &store,
        app.path(),
        "split",
        DraftOwnership::Owned,
        {
            let published = published.clone();
            move |_, kinds| {
                assert_eq!(kinds, &[EditKind::CreatePage]);
                published.fetch_add(1, Ordering::Relaxed);
            }
        },
        |_| {},
    )
    .unwrap();
    let barrier = Arc::new(Barrier::new(2));
    std::thread::scope(|scope| {
        let create = || {
            let barrier = barrier.clone();
            let (store, host) = (&store, &host);
            scope.spawn(move || {
                after_walk(move || {
                    barrier.wait();
                });
                create_written(store, host, "Work")
            })
        };
        let results = [create(), create()].map(|request| request.join().unwrap());
        assert!(results.iter().any(Result::is_ok));
        for result in results {
            match result {
                Ok(answer) => assert_eq!(file(answer).id.as_str(), "pages/Work.md"),
                Err(error) => assert_eq!(error.kind(), std::io::ErrorKind::WouldBlock),
            }
        }
    });
    let existing = file(create_written(&store, &host, "Work").unwrap());
    assert_eq!(existing.id.as_str(), "pages/Work.md");
    assert_eq!(published.load(Ordering::Relaxed), 1);
    assert_eq!(fs::read_dir(root.path().join("pages")).unwrap().count(), 1);
}

#[test]
fn ignore_create_alias_opens_a_claim_published_after_the_walk() {
    let _guard = crate::integration_lock();
    let (root, store, host) = graph();
    let path = root.path().join("pages/Other.md");
    let delivered = b"alias:: Work\n\n- original\n";
    after_walk({
        let (path, store) = (path.clone(), store.clone());
        move || {
            fs::write(path, delivered).unwrap();
            store.refresh(Depth::Stamps).unwrap();
        }
    });
    let opened = file(create_written(&store, &host, "Work").unwrap());
    assert_eq!(opened.id.as_str(), "pages/Other.md");
    assert_eq!(fs::read(path).unwrap(), delivered);
    assert!(!root.path().join("pages/Work.md").exists());
}

#[test]
fn split_exclusive_create_refuses_an_unpublished_alternate_day_stem() {
    let _guard = crate::integration_lock();
    let (root, store, host) = graph();
    let alternate = root.path().join("pages/2026-11-09.md");
    let delivered = b"- syndicated journal\n";
    after_walk({
        let path = alternate.clone();
        move || fs::write(path, delivered).unwrap()
    });
    assert!(create_written(&store, &host, "2026-11-09").is_err());
    assert_eq!(fs::read(alternate).unwrap(), delivered);
    assert!(!root.path().join("journals/2026_11_09.md").exists());
}

#[test]
fn bounded_create_leaves_an_unpublished_title_only_claim_intact() {
    let _guard = crate::integration_lock();
    let (root, store, host) = graph();
    let original = root.path().join("pages/Planning.md");
    let delivered = b"title:: 2026-11-09\n\n- syndicated journal\n";
    after_walk({
        let path = original.clone();
        move || fs::write(path, delivered).unwrap()
    });
    let written = file(create_written(&store, &host, "2026-11-09").unwrap());
    assert_eq!(written.id.as_str(), "journals/2026_11_09.md");
    assert!(root.path().join(written.id.as_str()).is_file());
    assert_eq!(fs::read(original).unwrap(), delivered);
}

#[test]
fn a_journal_title_creates_the_same_file_as_the_calendars_first_save() {
    let _guard = crate::integration_lock();
    let (calendar_root, calendar) = store();
    let (created_root, store, host) = graph();
    let app = tempfile::tempdir().unwrap();
    let (deliver, mail) = mpsc::channel();
    let calendar_host = PageHost::start(
        &calendar,
        app.path(),
        "calendar",
        DraftOwnership::Owned,
        |_, _| {},
        move |message| {
            let _ = deliver.send(serde_json::to_value(message).unwrap());
        },
    )
    .unwrap();
    let day = tine_names::Day::from_ordinal(20261109).unwrap();
    let title = calendar.whole_graph().unwrap().journal_title(day);
    let (day, selection) = calendar
        .journal_destination(day, tine_store::store::DayDepth::Read)
        .unwrap()
        .into_selection();
    let tine_store::store::DaySelection::Proposed(id) = selection else {
        panic!("the calendar's day has no file yet");
    };
    let session = serde_json::to_value(calendar_host.window_reloaded()).unwrap()["session"]
        .as_u64()
        .unwrap();
    let opened = calendar_host
        .open_journal_proposal(session, 1, &id, day)
        .unwrap();
    let opened = serde_json::to_value(opened).unwrap();
    let key = opened["key"].as_str().unwrap();
    let answer = std::iter::from_fn(|| mail.recv_timeout(Duration::from_secs(5)).ok())
        .find(|message| message["answer"]["id"].as_u64() == Some(1))
        .expect("the calendar received the journal open");
    let version = answer["page"]["version"].as_u64().unwrap();
    let dto = PageDto {
        stamp: None,
        name: title.clone(),
        title: title.clone(),
        kind: PageKind::Journal,
        pre_block: None,
        blocks: vec![BlockDto::default()],
        rev: None,
        format: calendar.config().preferred_format,
        read_only: false,
        guide: false,
    };
    calendar_host
        .submit(session, 2, key, &dto, version, None, &[EditKind::SaveBlock])
        .unwrap();
    calendar_host
        .flush_input(std::slice::from_ref(&id))
        .unwrap();

    let written = file(create_written(&store, &host, &title).unwrap());
    assert_eq!(written.id, id);
    assert_eq!(written.doc.kind, PageKind::Journal);
    assert_eq!(
        fs::read(created_root.path().join(id.as_str())).unwrap(),
        fs::read(calendar_root.path().join(id.as_str())).unwrap()
    );
}

/// Creating a page refuses while the host holds text for it that never reached
/// disk: here, text recovered from the last run's draft on a disk that is
/// still full. The text is kept, and no empty page is written in its place.
#[test]
fn create_refuses_while_unsaved_text_for_the_page_is_held() {
    use tine_pagehost::host_faults::{fail, Phase};
    use tine_store::feature_refusal::FeatureRefusal;
    let _guard = crate::integration_lock();
    let (root, store) = store();
    let app = tempfile::tempdir().unwrap();
    let id = tine_names::PageId::from("pages/Work.md");
    let (deliver, mail) = mpsc::channel();
    let start = |failures| {
        fail(Phase::PageTemp, std::io::ErrorKind::StorageFull, failures);
        let deliver = deliver.clone();
        PageHost::start(
            &store,
            app.path(),
            "recovered",
            DraftOwnership::Owned,
            |_, _| {},
            move |message| {
                let _ = deliver.send(serde_json::to_value(message).unwrap());
            },
        )
        .unwrap()
    };
    let answer = |id: u64| {
        std::iter::from_fn(|| mail.recv_timeout(Duration::from_secs(10)).ok())
            .find(|message| message["answer"]["id"].as_u64() == Some(id))
            .expect("the window's answer")
    };

    let typed_in = start(1_000);
    let window = serde_json::to_value(typed_in.window_reloaded()).unwrap();
    let session = window["session"].as_u64().unwrap();
    let next = window["nextId"].as_u64().unwrap();
    let opened = typed_in.open(session, next, &id).unwrap();
    let opened = serde_json::to_value(opened).unwrap();
    let version = answer(next)["page"]["version"].as_u64().unwrap();
    let dto = PageDto {
        stamp: None,
        name: "Work".into(),
        title: "Work".into(),
        kind: PageKind::Page,
        pre_block: None,
        blocks: vec![BlockDto {
            raw: "typed before the crash".into(),
            ..Default::default()
        }],
        rev: None,
        format: store.config().preferred_format,
        read_only: false,
        guide: false,
    };
    let key = opened["key"].as_str().unwrap();
    typed_in
        .submit(
            session,
            next + 1,
            key,
            &dto,
            version,
            None,
            &[EditKind::SaveBlock],
        )
        .unwrap();
    assert_eq!(answer(next + 1)["answer"]["took"], true);
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    let drafts = app.path().join("drafts-v2/recovered");
    let recorded = || {
        let entries = fs::read_dir(&drafts).into_iter().flatten().flatten();
        entries.map(|entry| entry.path()).any(|path| {
            path.extension().is_none_or(|ext| ext != "tmp")
                && fs::read(path).is_ok_and(|bytes| {
                    String::from_utf8_lossy(&bytes).contains("typed before the crash")
                })
        })
    };
    while !recorded() {
        assert!(std::time::Instant::now() < deadline, "no draft was written");
        std::thread::sleep(Duration::from_millis(5));
    }
    let held = || typed_in.read(&id).unwrap().bytes.expect("the typed text");
    assert!(held().starts_with(b"- typed before the crash"));
    let Err(error) = create_written(&store, &typed_in, "Work") else {
        panic!("Create must refuse while the page's text is unsaved");
    };
    assert_eq!(FeatureRefusal::unsaved_page(&error), Some(&id), "{error:?}");
    assert!(held().starts_with(b"- typed before the crash"));
    assert!(!root.path().join(id.as_str()).exists());
    drop(typed_in);

    // At the next start that text is on no page: it is kept, and holds up no
    // new page of the name.
    let host = start(0);
    let kept = || serde_json::to_value(host.draft_status()).unwrap()["kept"].clone();
    assert_eq!(kept(), serde_json::json!([id.as_str()]));
    assert_eq!(host.read(&id).unwrap().bytes, None);
    create_written(&store, &host, "Work").unwrap();
    assert!(root.path().join(id.as_str()).exists());
    assert_eq!(kept(), serde_json::json!([id.as_str()]));
}

/// Logseq joins folder settings as paths, so `pages/` and `./pages` are the
/// folder `pages`: a page there is found, and a new one lands beside it.
#[test]
fn a_folder_setting_in_any_spelling_is_the_same_folder() {
    let _guard = crate::integration_lock();
    for dir in ["pages", "pages/", "./pages", "pages//", "./pages/."] {
        let root = tempfile::tempdir().unwrap();
        for area in ["pages", "journals", "logseq"] {
            fs::create_dir(root.path().join(area)).unwrap();
        }
        let config = format!("{{:pages-directory {dir:?}}}\n");
        fs::write(root.path().join("logseq/config.edn"), config).unwrap();
        fs::write(root.path().join("pages/Old.md"), "- old\n").unwrap();
        let store = Arc::new(Store::open(root.path(), Default::default()).unwrap().0);
        store.whole_graph().unwrap();
        store.stop_watcher_for_tests();
        let host = HostWriter::start(&store);
        let old = file(create_written(&store, &host, "Old").unwrap());
        assert_eq!(old.id.as_str(), "pages/Old.md", "{dir}");
        let fresh = file(create_written(&store, &host, "Fresh").unwrap());
        assert_eq!(fresh.id.as_str(), "pages/Fresh.md", "{dir}");
        assert!(root.path().join("pages/Fresh.md").is_file(), "{dir}");
    }
}
