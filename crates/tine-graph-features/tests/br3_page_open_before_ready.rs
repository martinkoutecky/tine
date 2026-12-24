//! GH #623 BR3: the app's page open (`get_page`) does not wait for the whole
//! graph when a file is named for the page; a name only the index can
//! resolve (an alias) or that no file claims waits for it and is never
//! reported absent early.
use std::sync::{mpsc, Arc};
use std::time::Duration;
use tine_interface::page_read_wire::{get_page, PageSource, PageWire};
use tine_names::PageKind;
use tine_store::{OpenOptions, Store};

fn ask(store: &Arc<Store>, name: &str) -> mpsc::Receiver<Option<PageWire>> {
    let (send, receive) = mpsc::channel();
    let (store, name) = (Arc::clone(store), name.to_owned());
    std::thread::spawn(move || {
        let _ = send.send(get_page(PageSource::Live(&store), &name, Some(PageKind::Page)).unwrap());
    });
    receive
}

#[test]
fn a_named_page_opens_before_ready_and_an_alias_waits_for_the_index() {
    let _integration_guard = crate::integration_lock();
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join("pages")).unwrap();
    std::fs::create_dir_all(root.path().join("journals")).unwrap();
    std::fs::write(root.path().join("pages/Plain.md"), "- plain body\n").unwrap();
    std::fs::write(
        root.path().join("pages/Owner.md"),
        "alias:: Nick\n\n- owned\n",
    )
    .unwrap();
    let hold = root.path().join(".tine-test-pause-load");
    std::fs::write(&hold, "").unwrap();
    let store = Arc::new(Store::open(root.path(), OpenOptions::default()).unwrap().0);
    assert!(matches!(store.is_graph_ready(), Ok(false)));

    let plain = ask(&store, "plain").recv_timeout(Duration::from_secs(2));
    let alias = ask(&store, "Nick");
    let absent = ask(&store, "Nobody");
    let early_alias = alias.recv_timeout(Duration::from_millis(300));
    let early_absent = absent.recv_timeout(Duration::from_millis(1));
    std::fs::remove_file(&hold).unwrap();

    let plain = plain
        .expect("GH #623 BR3: a page a file is named for opens before the initial parse")
        .expect("exists");
    assert_eq!(plain.id.as_str(), "pages/Plain.md");
    assert!(
        early_alias.is_err() && early_absent.is_err(),
        "an alias or unclaimed name waits for the index rather than reading as absent"
    );
    let owner = alias
        .recv_timeout(Duration::from_secs(10))
        .unwrap()
        .unwrap();
    assert_eq!(owner.id.as_str(), "pages/Owner.md");
    assert!(absent
        .recv_timeout(Duration::from_secs(10))
        .unwrap()
        .is_none());
    store.close();
}

/// BqbeQ: an empty today (no journal file) reads as absent while the initial
/// parse is held, instead of waiting for it, and an existing day opens; a
/// page whose alias spells today's title does not claim the journal, before
/// or after the graph is ready (no alias resolves a journal).
#[test]
fn an_unclaimed_journal_day_is_absent_before_ready_and_aliases_never_claim_it() {
    let _integration_guard = crate::integration_lock();
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join("pages")).unwrap();
    std::fs::create_dir_all(root.path().join("journals")).unwrap();
    std::fs::write(root.path().join("journals/2026_10_18.md"), "- yesterday\n").unwrap();
    std::fs::write(
        root.path().join("pages/Owner.md"),
        "alias:: Oct 19th, 2026\n\n- owns an alias spelled like a journal day\n",
    )
    .unwrap();
    let hold = root.path().join(".tine-test-pause-load");
    std::fs::write(&hold, "").unwrap();
    let store = Arc::new(Store::open(root.path(), OpenOptions::default()).unwrap().0);
    let journal = |name: &str| {
        let (send, receive) = mpsc::channel();
        let (store, name) = (Arc::clone(&store), name.to_owned());
        std::thread::spawn(move || {
            let _ = send
                .send(get_page(PageSource::Live(&store), &name, Some(PageKind::Journal)).unwrap());
        });
        receive
    };
    let today = journal("Oct 19th, 2026").recv_timeout(Duration::from_secs(5));
    let yesterday = journal("Oct 18th, 2026").recv_timeout(Duration::from_secs(5));
    // The id an unclaimed day is created as, also before Ready (`resolve_page`).
    let absent = |name: &str| {
        let (send, receive) = mpsc::channel();
        let (store, name) = (Arc::clone(&store), name.to_owned());
        std::thread::spawn(move || {
            let address = tine_names::persisted(&name, tine_names::PageKind::Journal);
            let _ = send.send(store.absent_day_before_view(&address));
        });
        receive.recv_timeout(Duration::from_secs(5))
    };
    let today_id = absent("Oct 19th, 2026");
    let yesterday_id = absent("Oct 18th, 2026");
    let not_a_day = absent("Owner");
    let held = matches!(store.is_graph_ready(), Ok(false));
    std::fs::remove_file(&hold).unwrap();
    assert!(held);
    assert!(
        today
            .expect("an unclaimed journal day waited for the graph-wide parse")
            .is_none(),
        "the alias owner is not the journal"
    );
    assert_eq!(
        yesterday.unwrap().unwrap().id.as_str(),
        "journals/2026_10_18.md"
    );
    store.whole_graph().unwrap();
    assert!(get_page(
        PageSource::Live(&store),
        "Oct 19th, 2026",
        Some(PageKind::Journal)
    )
    .unwrap()
    .is_none());
    let resolved = store
        .whole_graph()
        .unwrap()
        .resolve(&tine_names::persisted(
            "Oct 19th, 2026",
            tine_names::PageKind::Journal,
        ))
        .proposal()
        .expect("an alias claimed a journal day")
        .path()
        .clone();
    assert_eq!(
        today_id.expect("the absent day's id waited for the graph-wide parse"),
        Some(resolved),
        "the early id is the graph-wide Absent id"
    );
    assert_eq!(
        yesterday_id.unwrap(),
        None,
        "a claimed day is the graph's answer"
    );
    assert_eq!(not_a_day.unwrap(), None, "not a journal day");
    store.close();
}

/// Index unit A19 (H4 + H9): the pre-view day answer reads the kind from the
/// request (`page_address`), so a page-kind ask of a date name answers early
/// too, while non-date names gate before listing. Every early answer equals
/// the view's later answer for the same address, both kinds (including
/// `title::` day owners).
#[test]
fn a19_every_early_day_answer_is_the_views_answer_for_both_kinds() {
    use tine_interface::inventory_wire::{page_address, resolve_name, ResolvedWire};
    let _integration_guard = crate::integration_lock();
    let root = tempfile::tempdir().unwrap();
    for dir in ["pages", "journals", "logseq"] {
        std::fs::create_dir_all(root.path().join(dir)).unwrap();
    }
    std::fs::write(root.path().join("journals/2026_10_18.md"), "- yesterday\n").unwrap();
    std::fs::write(
        root.path().join("pages/Owner.md"),
        "alias:: Oct 19th, 2026\n\n- owns\n",
    )
    .unwrap();
    std::fs::write(
        root.path().join("pages/Oct 20th, 2026.md"),
        "- a page file named as a day\n",
    )
    .unwrap();
    std::fs::write(
        root.path().join("pages/Titled.md"),
        "title:: Oct 22nd, 2026\n\n- titled day\n",
    )
    .unwrap();
    std::fs::write(
        root.path().join("pages/Lower.md"),
        "title:: oct 23rd, 2026\n\n- lower titled day\n",
    )
    .unwrap();
    std::fs::write(root.path().join("pages/Plain.md"), "- plain\n").unwrap();
    let hold = root.path().join(".tine-test-pause-load");
    std::fs::write(&hold, "").unwrap();
    let store = Arc::new(Store::open(root.path(), OpenOptions::default()).unwrap().0);
    let names = [
        "Oct 18th, 2026",
        "Oct 19th, 2026",
        "Oct 20th, 2026",
        "Oct 21st, 2026",
        "oct 21st, 2026",
        "Oct 22nd, 2026",
        "Oct 23rd, 2026",
        "2026_10_21",
        "2026-10-21",
        "Owner",
        "Plain",
        "Nobody",
    ];
    let mut early = Vec::new();
    for name in names {
        for journal in [true, false] {
            let (send, receive) = mpsc::channel();
            let (store, asked) = (Arc::clone(&store), name.to_owned());
            std::thread::spawn(move || {
                let _ = send.send(store.absent_day_before_view(&page_address(&asked, journal)));
            });
            early.push((
                name,
                journal,
                receive.recv_timeout(Duration::from_secs(5)).unwrap(),
            ));
        }
    }
    assert!(matches!(store.is_graph_ready(), Ok(false)), "held");
    std::fs::remove_file(&hold).unwrap();
    let view = store.view(tine_store::Purpose::Lookup).unwrap();
    let mut answered_early = Vec::new();
    for (name, journal, early) in early {
        let late = resolve_name(&view, name, journal);
        let late_json = serde_json::to_string(&late).unwrap();
        if let Some(id) = early {
            answered_early.push((name, journal));
            let expected =
                serde_json::to_string(&ResolvedWire::Absent { id: id.to_string() }).unwrap();
            assert_eq!(late_json, expected, "{name} journal={journal}");
        }
    }
    for (name, journal) in [
        ("Oct 21st, 2026", true),
        ("Oct 21st, 2026", false),
        ("oct 21st, 2026", true),
        ("oct 21st, 2026", false),
    ] {
        assert!(
            answered_early.contains(&(name, journal)),
            "unclaimed day ({name}, journal={journal}) must answer early"
        );
    }
    for (name, journal) in [
        ("Oct 18th, 2026", true),
        ("Oct 20th, 2026", false),
        ("Oct 22nd, 2026", false),
        ("Oct 23rd, 2026", false),
        ("Owner", false),
        ("Plain", false),
        ("Nobody", false),
    ] {
        assert!(
            !answered_early.contains(&(name, journal)),
            "claimed day or non-date ({name}, journal={journal}) must not answer absent early"
        );
    }
    store.close();
}
