//! What written text opens through the owner's written request: the text is
//! reduced to its key's boundary and read by the written reader (the title
//! format first), with no kind; journals-directory stems keep the stem
//! reader. Each case drives the store's public entry points.

use std::fs;

use tine_base::cost_counters::name_work;
use tine_names::{Address, Day};
use tine_store::{OpenOptions, Store, WatchMode};

const CROSSED: &str =
    "{:journal/page-title-format \"yyyy_dd_MM\" :journal/file-name-format \"yyyy_MM_dd\"}\n";

fn graph(config: &str, files: &[(&str, &str)]) -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    for sub in ["pages", "journals", "logseq"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    fs::write(dir.path().join("logseq/config.edn"), config).unwrap();
    for (rel, text) in files {
        fs::write(dir.path().join(rel), text).unwrap();
    }
    let options = OpenOptions {
        watch: WatchMode::Poll,
        ..Default::default()
    };
    let store = Store::open(dir.path(), options).unwrap().0;
    (dir, store)
}

/// The file a request opens in the ready view, or its proposal.
fn opens(store: &Store, address: &Address<'_>) -> String {
    let view = store.whole_graph().unwrap();
    let target = view.resolve(address);
    if let Some(id) = target.file() {
        id.as_str().to_owned()
    } else if let Some(proposal) = target.proposal() {
        format!("absent {}", proposal.path().as_str())
    } else {
        "none".to_owned()
    }
}

fn reads(store: &Store, address: &Address<'_>) -> Option<String> {
    let read = store.page_named(address).unwrap();
    read.map(|read| read.id.as_str().to_owned())
}

#[test]
fn under_default_formats_a_journals_iso_stem_still_claims_its_day() {
    let _guard = crate::integration_lock();
    let (_dir, store) = graph("{}\n", &[("journals/2026-11-04.md", "- ISO stem\n")]);
    let file = "journals/2026-11-04.md";
    for text in [
        "Nov 4th, 2026",
        "2026-11-04",
        "2026_11_04",
        " Nov 4th, 2026 ",
    ] {
        assert_eq!(opens(&store, &tine_names::written(text)), file, "{text}");
        assert_eq!(
            reads(&store, &tine_names::written(text)).as_deref(),
            Some(file)
        );
    }
    let persisted = tine_names::persisted_journal("Nov 4th, 2026");
    assert_eq!(opens(&store, &persisted), file);
    // The day's writes land in the file that claims it.
    assert_eq!(
        store
            .day_file_or_proposal(Day::from_ordinal(20261104).unwrap())
            .as_str(),
        file
    );
}

#[test]
fn under_default_formats_a_dated_pages_file_without_a_title_claims_its_day() {
    let _guard = crate::integration_lock();
    let (_dir, store) = graph("{}\n", &[("pages/2026-11-04.md", "- ISO pages stem\n")]);
    let file = "pages/2026-11-04.md";
    for text in ["Nov 4th, 2026", "2026-11-04", "2026_11_04"] {
        assert_eq!(opens(&store, &tine_names::written(text)), file, "{text}");
    }
    assert_eq!(
        store
            .day_file_or_proposal(Day::from_ordinal(20261104).unwrap())
            .as_str(),
        file
    );
}

#[test]
fn under_crossed_formats_a_journals_own_title_opens_its_day_through_the_owner() {
    let _guard = crate::integration_lock();
    let (_dir, store) = graph(
        CROSSED,
        &[("journals/2026_11_04.md", "- November 4 body\n")],
    );
    let file = "journals/2026_11_04.md";
    // Nov 4's title under `yyyy_dd_MM`.
    assert_eq!(opens(&store, &tine_names::written("2026_04_11")), file);
    assert_eq!(
        reads(&store, &tine_names::written("2026_04_11")).as_deref(),
        Some(file)
    );
    // The file-name spelling of the same digits is April 11, by its title.
    assert_eq!(
        opens(&store, &tine_names::written("2026_11_04")),
        "absent journals/2026_04_11.md"
    );
    // The persisted-journal address keeps develop's stem-first reading.
    let persisted = tine_names::persisted_journal("2026_04_11");
    assert_eq!(opens(&store, &persisted), "absent journals/2026_04_11.md");
    assert_eq!(reads(&store, &persisted), None);
}

#[test]
fn written_text_has_no_kind_and_reads_through_the_key_boundary() {
    let _guard = crate::integration_lock();
    let files = [
        ("journals/Exports.md", "- Undated journal body\n"),
        ("pages/Owner.md", "alias:: Al\n\n- Owner body\n"),
        (
            "pages/Date title.md",
            "title:: 2026-11-06\n\n- Date title body\n",
        ),
    ];
    let (_dir, store) = graph("{}\n", &files);
    // A non-date name is one identity whatever directory holds it.
    assert_eq!(
        opens(&store, &tine_names::written("Exports")),
        "journals/Exports.md"
    );
    assert_eq!(
        opens(&store, &tine_names::persisted_page("Exports")),
        "absent pages/Exports.md"
    );
    assert_eq!(
        opens(&store, &tine_names::written(" al ")),
        "pages/Owner.md"
    );
    // A slashed date reads as its key reads.
    assert_eq!(
        opens(&store, &tine_names::written("/2026-11-06/")),
        "pages/Date title.md"
    );
    // A proposal is the trimmed spelling, as Create trims it.
    assert_eq!(
        opens(&store, &tine_names::written(" Missing ")),
        "absent pages/Missing.md"
    );
}

#[test]
fn a_written_and_a_day_request_read_the_name_index_a_bounded_number_of_times() {
    let _guard = crate::integration_lock();
    let files = [
        ("journals/2026_11_04.md", "- November 4 body\n"),
        ("pages/Foo.md", "- Foo body\n"),
    ];
    let (_dir, store) = graph("{}\n", &files);
    let view = store.whole_graph().unwrap();
    // Lower bound: a day reads its title's claimant bucket, and only when
    // none holds it the alias keys; a page name reads its two kinds'
    // buckets, then the alias keys. A day request reads the day index once.
    for (text, bound) in [
        ("Nov 4th, 2026", 1),
        ("Nov 5th, 2026", 2),
        ("Foo", 2),
        ("Missing", 3),
    ] {
        let before = name_work();
        let _ = view.resolve(&tine_names::written(text));
        let after = name_work();
        assert_eq!(after.0 - before.0, 1, "{text}: one written request");
        assert_eq!(after.1 - before.1, bound, "{text}: index reads");
    }
    let before = name_work();
    let _ = view
        .names()
        .vacant_journal_proposal(Day::from_ordinal(20261105).unwrap());
    assert_eq!(
        name_work().1 - before.1,
        1,
        "a day request reads the day index once"
    );
}

/// Trace `onePathProbe` and `privateProbe`: a written day whose proposal is
/// vacant finds a file at another accepted stem written outside Tine before
/// the watcher saw it (the bounded probe), and publishes it through the
/// owner, so a second request for the same day gets the same file.
#[test]
fn a_written_day_probes_its_accepted_stems_and_publishes_what_it_finds() {
    let _guard = crate::integration_lock();
    let (dir, store) = graph("{}\n", &[("pages/Foo.md", "- Foo body\n")]);
    let _ = store.whole_graph().unwrap();
    store.stop_watcher_for_tests();
    assert_eq!(
        opens(&store, &tine_names::written("Nov 4th, 2026")),
        "absent journals/2026_11_04.md"
    );
    fs::write(dir.path().join("journals/2026-11-04.md"), "- outside\n").unwrap();
    let file = Some("journals/2026-11-04.md");
    assert_eq!(
        reads(&store, &tine_names::written("Nov 4th, 2026")).as_deref(),
        file
    );
    assert_eq!(
        opens(&store, &tine_names::written("2026-11-04")),
        file.unwrap()
    );
    assert_eq!(
        reads(&store, &tine_names::written("2026_11_04")).as_deref(),
        file
    );
}

/// Trace `keepCold`, native side: a written alias asked while the graph
/// loads is not answered from the alias-free listing; the read waits for the
/// first ready publication and opens the alias owner.
#[test]
fn a_written_alias_read_while_loading_opens_the_owner_once_ready() {
    let _guard = crate::integration_lock();
    let dir = tempfile::tempdir().unwrap();
    for sub in ["pages", "journals", "logseq"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    fs::write(dir.path().join("logseq/config.edn"), "{}\n").unwrap();
    fs::write(
        dir.path().join("pages/Owner.md"),
        "alias:: Work\n\n- Owner body\n",
    )
    .unwrap();
    let pause = dir.path().join(".tine-test-pause-load");
    fs::write(&pause, "").unwrap();
    let options = OpenOptions {
        watch: WatchMode::Poll,
        ..Default::default()
    };
    let store = std::sync::Arc::new(Store::open(dir.path(), options).unwrap().0);
    assert!(!store.is_graph_ready().unwrap());
    let reader = std::sync::Arc::clone(&store);
    let read = std::thread::spawn(move || reads(&reader, &tine_names::written("work")));
    std::thread::sleep(std::time::Duration::from_millis(50));
    fs::remove_file(pause).unwrap();
    assert_eq!(read.join().unwrap().as_deref(), Some("pages/Owner.md"));
}

#[test]
fn ordinary_trailing_slash_collision_keeps_journal_winner_and_separate_inventory_rows() {
    use tine_names::PageId;
    let (_dir, store) = graph(
        "{}",
        &[
            ("journals/2026_11_09.md", "- November ninth\n"),
            ("journals/2026_11_09.org", "* November ninth duplicate\n"),
            (
                "pages/Collision.md",
                "title:: Nov 9th, 2026/\n\n- Ordinary collision\n",
            ),
            ("pages/Nov 9th, 2026%2FChild.md", "- Journal-title child\n"),
        ],
    );
    let view = store.whole_graph_reconciled().unwrap();
    for spelling in [
        "Nov 9th, 2026",
        "Nov 9th, 2026/",
        "nov 9th, 2026",
        "2026-11-09",
    ] {
        assert_eq!(
            reads(&store, &tine_names::written(spelling)).as_deref(),
            Some("journals/2026_11_09.md"),
            "{spelling}"
        );
        assert_eq!(
            view.resolve(&tine_names::written(spelling))
                .file()
                .map(PageId::as_str),
            Some("journals/2026_11_09.md"),
            "{spelling}"
        );
        let link = view.link_target(spelling);
        assert_eq!(link.name, "Nov 9th, 2026", "{spelling}");
        assert!(link.is_journal, "{spelling}");
    }

    let all = view.inventory(tine_store::InventoryScope::All);
    let journal = all
        .0
        .iter()
        .find(|row| row.name == "Nov 9th, 2026")
        .expect("journal row present");
    assert!(journal.is_journal);
    assert_eq!(
        journal.target.claimant().map(PageId::as_str),
        Some("journals/2026_11_09.md")
    );
    assert_eq!(
        journal
            .target
            .alternates()
            .iter()
            .map(PageId::as_str)
            .collect::<Vec<_>>(),
        ["journals/2026_11_09.org"]
    );
    assert!(journal.link.is_none());

    let ordinary = all
        .0
        .iter()
        .find(|row| row.name == "Nov 9th, 2026/")
        .expect("colliding ordinary page row present");
    assert!(!ordinary.is_journal);
    assert_eq!(
        ordinary.target.claimant().map(PageId::as_str),
        Some("pages/Collision.md")
    );
    assert!(ordinary.target.alternates().is_empty());
    let redirect = ordinary.link.as_ref().expect("written link redirects");
    assert_eq!(redirect.name, "Nov 9th, 2026");
    assert!(redirect.is_journal);

    let child = all
        .0
        .iter()
        .find(|row| row.name == "Nov 9th, 2026/Child")
        .expect("namespace child row present");
    let parent = child.parent.as_ref().expect("child parent");
    assert_eq!(parent.name, "Nov 9th, 2026");
    assert!(parent.is_journal);
}
