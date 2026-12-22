use super::*;
use tine_config::date::JournalDate;
use tine_names::PageKind;

#[test]
fn native_feed_matches_browser_cursor_membership() {
    let masks: Vec<serde_json::Value> = serde_json::from_str(include_str!(
        "../../../tests/fixtures/browser-core-journal-masks.json"
    ))
    .unwrap();
    for mask in masks {
        let mut files: Vec<(String, String)> =
            serde_json::from_value(mask["files"].clone()).unwrap();
        files.extend([
            ("pages/Z.md".into(), "title:: 2000_01_01\n- masked\n".into()),
            ("journals/1999_12_31.md".into(), "- visible\n".into()),
            ("pages/Plan.md".into(), "- [[2000-01-01]]\n".into()),
        ]);
        let expected = mask["referenced_cursor_rows"]
            .as_array()
            .map(|rows| rows.iter().map(|row| row.as_str().unwrap()).collect());
        check_native_feed_membership(&files, &["journals/1999_12_31.md"], expected, 20000103);
    }
    check_native_feed_membership(
        &[
            (
                "logseq/config.edn".into(),
                "{:journal/page-title-format \"yyyy-Md\"}".into(),
            ),
            ("pages/2000-01-11.md".into(), "- Jan 11\n".into()),
            ("pages/2000-11-01.md".into(), "- Nov 1\n".into()),
        ],
        &["pages/2000-11-01.md", "pages/2000-01-11.md"],
        None,
        20001102,
    );
}

fn check_native_feed_membership(
    files: &[(String, String)],
    saved: &[&str],
    referenced: Option<Vec<&str>>,
    before: i64,
) {
    let root = tempfile::tempdir().unwrap();
    for (name, body) in files {
        let path = root.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }
    let store = Store::open(root.path(), Default::default()).unwrap().0;
    store.stop_watcher_for_tests();
    let graph = store.whole_graph().unwrap();
    for before in [None, Some(before)] {
        for references in [false, true] {
            let expected = if references {
                referenced.as_deref().unwrap_or(saved)
            } else {
                saved
            };
            let live = feed_page_through(&store, 10, before, None, references).unwrap();
            let captured = feed_from_index(
                PageSource::View(&graph),
                &graph,
                10,
                before,
                None,
                references,
            )
            .unwrap();
            for (source, feed) in [("live", live), ("captured", captured)] {
                let rows: Vec<_> = feed.pages.iter().map(|page| page.id.as_str()).collect();
                assert_eq!(
                    rows, expected,
                    "source={source} files={files:?} before={before:?} references={references}"
                );
                assert!(feed.done);
            }
        }
    }
    store.close();
}

#[test]
fn feed_and_upcoming_agree_with_direct_day_selection() {
    use crate::page_read_wire::{get_journal_day, journal_feed_page};

    for late_delivery in [false, true] {
        let root = tempfile::tempdir().unwrap();
        for area in ["pages", "journals", "logseq"] {
            std::fs::create_dir(root.path().join(area)).unwrap();
        }
        std::fs::write(
            root.path().join("logseq/config.edn"),
            "{:journal/page-title-format \"yyyy-MM\"}\n",
        )
        .unwrap();
        let mut notes = String::new();
        for year in [2000, 2099] {
            for date in 1..=5 {
                notes.push_str(&format!("- [[{year}-01-{date:02}]]\n"));
            }
            for (file, body) in [
                (
                    format!("journals/{year}_01_01.md"),
                    "- markdown\n".to_owned(),
                ),
                (format!("journals/{year}_01_02.org"), "* org\n".to_owned()),
                (
                    format!("pages/Note-{year}.md"),
                    format!("title:: {year}-01-03\n- titled claimant\n"),
                ),
            ] {
                std::fs::write(root.path().join(file), body).unwrap();
            }
        }
        std::fs::write(root.path().join("pages/Plan.md"), notes).unwrap();
        let deliver = || {
            for year in [2000, 2099] {
                std::fs::write(
                    root.path().join(format!("pages/{year}-01-04.md")),
                    "- alternate\n",
                )
                .unwrap();
            }
        };
        if !late_delivery {
            deliver();
        }
        let store = Store::open(root.path(), Default::default()).unwrap().0;
        store.stop_watcher_for_tests();
        let captured = store.whole_graph().unwrap();
        if late_delivery {
            deliver();
        }
        for source in [PageSource::Live(&store), PageSource::View(&captured)] {
            let feed = journal_feed_page(source, 32, None, None, true).unwrap();
            for (year, rows) in [(2000, &feed.pages), (2099, &feed.upcoming)] {
                for date in 1..=5 {
                    let day = Day::from_ordinal(year * 10000 + 100 + date).unwrap();
                    let direct = get_journal_day(source, day).unwrap().page.unwrap();
                    let row = rows
                        .iter()
                        .find(|row| row.day == Some(day.ordinal()))
                        .unwrap();
                    if late_delivery
                        && matches!(source, PageSource::Live(_))
                        && year == 2099
                        && date == 4
                    {
                        assert!(row.proposed.is_some());
                        assert!(direct.proposed.is_none());
                        assert_eq!(direct.id.as_str(), "pages/2099-01-04.md");
                        continue;
                    }
                    assert_eq!(
                        (&row.id, row.proposed),
                        (&direct.id, direct.proposed),
                        "{day:?}"
                    );
                    assert_eq!(row.doc.kind, direct.doc.kind);
                }
            }
            assert!(feed.upcoming.iter().all(|row| row.doc.blocks.is_empty()));
        }
        store.close();
    }
}

#[test]
fn upcoming_claim_rows_read_no_future_bodies() {
    use tine_base::cost_counters::snapshot;

    if tine_store::test_binary::isolated_cost_case(concat!(
        module_path!(),
        "::upcoming_claim_rows_read_no_future_bodies"
    )) {
        return;
    }

    let root = tempfile::tempdir().unwrap();
    for dir in ["pages", "journals"] {
        std::fs::create_dir(root.path().join(dir)).unwrap();
    }
    let mut references = String::new();
    for date in 1..=24 {
        references.push_str(&format!("- [[2099-01-{date:02}]]\n"));
        let path = root.path().join(format!("journals/2099_01_{date:02}.md"));
        std::fs::write(&path, "- future body\n").unwrap();
        let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000);
        std::fs::OpenOptions::new()
            .write(true)
            .open(path)
            .unwrap()
            .set_times(std::fs::FileTimes::new().set_modified(old))
            .unwrap();
    }
    references.push_str("- [[2099-01-25]]\n");
    std::fs::write(root.path().join("pages/Plan.md"), references).unwrap();
    let store = Store::open(root.path(), Default::default()).unwrap().0;
    store.stop_watcher_for_tests();
    let view = store.whole_graph().unwrap();
    let referenced = indexed_reference_days(&view);
    // A pages file delivered against this publication's missing claim would
    // require a preamble read to decide its day. The row can keep the proposal
    // until the watcher publishes the file.
    std::fs::write(root.path().join("pages/2099-01-25.md"), "- delivered\n").unwrap();
    let before = snapshot();
    let rows = upcoming_days(
        PageSource::Live(&store),
        &referenced,
        Day::from_ordinal(20261102).unwrap(),
    )
    .unwrap();
    let after = snapshot();
    assert_eq!(rows.len(), 25);
    assert!(rows.last().unwrap().proposed.is_some());
    assert!(rows
        .iter()
        .all(|row| row.doc.blocks.is_empty() && row.doc.rev.is_none()));
    assert_eq!(after.full_reads - before.full_reads, 0);
    assert_eq!(after.preamble_reads - before.preamble_reads, 0);
    assert_eq!(after.parses - before.parses, 0);
    assert_eq!(after.stamps_by_path - before.stamps_by_path, 24);
    store.close();
}

fn virtual_day(store: &Store, day: Day) -> PageWire {
    let config = store.config();
    let title = config.journal_format().title(day.date());
    PageWire {
        id: store.day_file_or_proposal(day),
        day: Some(day.ordinal()),
        proposed: None,
        doc: tine_index::model::PageDto {
            stamp: None,
            name: title.clone(),
            title,
            kind: PageKind::Journal,
            pre_block: None,
            blocks: Vec::new(),
            rev: None,
            format: config.preferred_format,
            read_only: false,
            guide: false,
        },
    }
}

#[test]
fn captured_feed_looks_up_only_the_missing_owners_diagnostic() {
    use tine_base::cost_counters::unreadable_path_probes;

    let files = [
        ("journals/2000_01_02.md".into(), vec![0xff]),
        ("pages/Plan.md".into(), b"- [[2000-01-01]]\n".to_vec()),
    ];
    let (graph, _) = WholeGraph::from_files(
        files
            .into_iter()
            .chain((0..511).map(|i| (format!("pages/Bad-{i:03}.md"), vec![0xff])))
            .collect(),
        Vec::new(),
        false,
    )
    .unwrap();
    assert_eq!(graph.unreadable_files().len(), 512);
    let probes = unreadable_path_probes();
    let page = feed_from_index(
        PageSource::View(&graph),
        &graph,
        1,
        Some(20000103),
        None,
        true,
    )
    .unwrap();
    let probes = unreadable_path_probes() - probes;
    assert_eq!(page.unreadable.len(), 1);
    assert!(page.unreadable[0].starts_with("journals/2000_01_02.md: "));
    assert_eq!(page.pages.len(), 1);
    assert_eq!(page.pages[0].doc.title, "Jan 1st, 2000");
    assert!(page.pages[0].doc.blocks.is_empty());
    assert!(
        (1..=11).contains(&probes),
        "{probes} captured diagnostic comparisons"
    );
}

/// Hl2_0 review hold: the feed carried the graph's config restriction in the
/// page's own `read_only`, so a Markdown journal stayed uneditable (and showed
/// the Org banner) after the config was repaired. Like the page adapter, the
/// feed reports only the file's intrinsic restriction; the config one is the
/// graph fact the frontend already holds.
#[test]
fn an_unreadable_config_does_not_mark_a_markdown_journal_read_only_in_the_feed() {
    let root = tempfile::tempdir().unwrap();
    for dir in ["journals", "logseq"] {
        std::fs::create_dir(root.path().join(dir)).unwrap();
    }
    std::fs::write(root.path().join("logseq/config.edn"), b"{:a \"\xff\"}\n").unwrap();
    std::fs::write(root.path().join("journals/2020_01_01.md"), "- day\n").unwrap();
    let store = Store::open(root.path(), Default::default()).unwrap().0;
    store.stop_watcher_for_tests();
    let page = feed_page_through(&store, 3, None, None, true).unwrap();
    let day = page
        .pages
        .iter()
        .find(|p| p.doc.rev.is_some())
        .expect("the journal file");
    assert!(
        !day.doc.read_only,
        "the Markdown file itself stays editable"
    );
    store.close();
}

/// A reference to the earlier century keeps its own day when its proposed
/// filename also spells the later century. A deleted indexed claimant does
/// not turn into a proposal for that later day.
#[test]
fn a_missing_file_does_not_change_the_referenced_day_with_a_short_year_format() {
    for (references, body) in [
        ("- [[1920-01-01]]\n", &b"- body\n"[..]),
        ("- [[1920-01-01]]\n", &b"- \xff\xfe body\n"[..]),
        ("- [[1920-01-01]] [[2020-01-01]]\n", &b"- body\n"[..]),
        (
            "- [[1920-01-01]] [[2020-01-01]]\n",
            &b"- \xff\xfe body\n"[..],
        ),
    ] {
        let root = tempfile::tempdir().unwrap();
        for dir in ["journals", "pages", "logseq"] {
            std::fs::create_dir(root.path().join(dir)).unwrap();
        }
        std::fs::write(
            root.path().join("logseq/config.edn"),
            "{:journal/file-name-format \"yy_MM_dd\"}\n",
        )
        .unwrap();
        std::fs::write(root.path().join("pages/Plan.md"), references).unwrap();
        let path = root.path().join("journals/20_01_01.md");
        std::fs::write(&path, body).unwrap();
        let store = Store::open(root.path(), Default::default()).unwrap().0;
        store.stop_watcher_for_tests();
        store.whole_graph().unwrap();
        std::fs::remove_file(path).unwrap();
        let page = feed_page_through(&store, 3, Some(20000101), None, true).unwrap();
        assert_eq!(
            page.pages
                .iter()
                .map(|p| p.doc.title.as_str())
                .collect::<Vec<_>>(),
            ["Jan 1st, 1920"]
        );
        assert_eq!(page.pages[0].day, Some(19200101));
        assert_eq!(
            serde_json::to_value(&page.pages[0]).unwrap()["proposed"],
            true
        );
        assert!(page.done);
        store.close();
    }
}

#[test]
fn bounded_day_inventory_matches_full_inventory_for_configured_titles() {
    for title_format in ["yyyy-Md", "yyyy", "yyyy-MM", "EEEE, dd.MM.yyyy"] {
        let root = tempfile::tempdir().unwrap();
        for dir in ["journals", "logseq"] {
            std::fs::create_dir(root.path().join(dir)).unwrap();
        }
        std::fs::write(
            root.path().join("logseq/config.edn"),
            format!("{{:journal/page-title-format \"{title_format}\"}}\n"),
        )
        .unwrap();
        let days = [
            19990101, 19991231, 20000101, 20000102, 20000111, 20000201, 20001101,
        ];
        for day in days {
            let date = JournalDate::from_ordinal(day);
            std::fs::write(
                root.path()
                    .join(format!("journals/{}.md", date.file_stem())),
                "- body\n",
            )
            .unwrap();
        }
        let store = Store::open(root.path(), Default::default()).unwrap().0;
        store.stop_watcher_for_tests();
        let graph = store.whole_graph().unwrap();
        for day in days {
            let d = Day::from_ordinal(day).unwrap();
            let stem = d.date().file_stem();
            assert_eq!(
                graph.journal_file_id(d),
                Some(&PageId::from(format!("journals/{stem}.md")))
            );
        }
        let full: BTreeMap<_, _> = graph
            .inventory(InventoryScope::JournalFiles)
            .0
            .iter()
            .filter_map(|entry| {
                let id = entry.target.claimant()?;
                entry.is_journal.then_some((entry.day?, id.clone()))
            })
            .collect();
        for before in [19990101, 20000101, 20000102, 20001102, 20010101] {
            for limit in [0, 1, 3, 10] {
                let actual: Vec<_> = graph
                    .inventory(tine_names::inventory::InventoryScope::JournalFilesBefore {
                        before,
                        limit,
                    })
                    .0
                    .iter()
                    .map(|entry| {
                        let id = entry.target.claimant().expect("file target");
                        (entry.day.unwrap(), id.clone())
                    })
                    .collect();
                let expected: Vec<_> = full
                    .range(..Day::from_ordinal(before).unwrap())
                    .rev()
                    .take(limit)
                    .map(|(&day, id)| (day, id.clone()))
                    .collect();
                assert_eq!(
                    actual, expected,
                    "format={title_format} before={before} limit={limit}"
                );
            }
        }
        store.close();
    }
}

#[test]
fn scroll_refills_across_failed_windows_and_preserves_through_count() {
    for through in [None, Some(20000108)] {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir(root.path().join("journals")).unwrap();
        let path = |n| root.path().join(format!("journals/2000_01_{n:02}.md"));
        for n in 1..=12 {
            std::fs::write(path(n), "- body\n").unwrap();
        }
        let store = Store::open(root.path(), Default::default()).unwrap().0;
        store.stop_watcher_for_tests();
        store.whole_graph().unwrap();
        for n in 8..=12 {
            std::fs::write(path(n), [0xff]).unwrap();
        }
        std::fs::remove_file(path(7)).unwrap();
        let page = feed_page_through(&store, 3, Some(20000113), through, true).unwrap();
        let ids: Vec<_> = page.pages.iter().map(|p| p.id.as_str()).collect();
        let expected = if through.is_some() {
            vec![6, 5, 4, 3, 2]
        } else {
            vec![6, 5, 4]
        };
        assert_eq!(
            ids,
            expected
                .iter()
                .map(|n| format!("journals/2000_01_{n:02}.md"))
                .collect::<Vec<_>>()
        );
        assert_eq!(page.unreadable.len(), 5);
        assert_eq!(
            page.next_before_day,
            Some(20000100 + expected.last().unwrap())
        );
        assert!(!page.done);
        store.close();
    }
}

#[test]
fn gf4_ready_feed_matches_legacy_days_bodies_and_cursors() {
    let root = tempfile::tempdir().unwrap();
    for dir in ["pages", "journals"] {
        std::fs::create_dir(root.path().join(dir)).unwrap();
    }
    let today = JournalDate::today();
    let fmt = JournalFormat::new(None, None);
    for (date, body) in [
        (today, ""),
        (JournalDate::from_ordinal(20000101), "- old body\n"),
        (JournalDate::from_ordinal(20990103), "- future body\n"),
    ] {
        std::fs::write(
            root.path()
                .join(format!("journals/{}.md", fmt.file_stem(date))),
            body,
        )
        .unwrap();
    }
    std::fs::write(
        root.path().join("pages/Plan.md"),
        "- [[2000-01-03]] [[2000-01-02]] [[2099-01-03]] [[2099-01-01]]\n",
    )
    .unwrap();
    let store = Store::open(root.path(), Default::default()).unwrap().0;
    let view = store.whole_graph().unwrap();
    let initial = feed_page(&store, 20, None).unwrap();
    assert_eq!(
        initial.view_rev, None,
        "first request must leave graph additions to completion even when Ready"
    );
    assert_eq!(
        initial.pages.len(),
        2,
        "first request reads saved days only"
    );
    // Frozen pre-GF4 algorithm: blocking inventory, descending union,
    // direct body reads with virtual fallback, and first-page Upcoming.
    let legacy = |limit, before_day| {
        let as_of = Day::from_date(today);
        let as_of_day = as_of.ordinal();
        let (entries, unreadable) = feed_days_through(&store, as_of).unwrap();
        let referenced: std::collections::BTreeSet<_> = store
            .whole_graph()
            .unwrap()
            .inventory(tine_names::inventory::InventoryScope::ReferencedJournals)
            .0
            .iter()
            .filter_map(|e| e.day)
            .collect();
        let mut days: BTreeMap<_, _> = entries.into_iter().collect();
        for day in referenced.iter().filter(|d| d.ordinal() <= as_of_day) {
            days.entry(*day)
                .or_insert_with(|| store.day_file_or_proposal(*day));
        }
        let by_id: BTreeMap<_, _> = days.iter().map(|(day, id)| (id.clone(), *day)).collect();
        let mut page = collect_feed_page(
            days.into_iter().rev().collect(),
            limit,
            before_day,
            as_of_day,
            |id| {
                Ok(match store.page(id) {
                    Ok(read) => Loaded::Page(read.into()),
                    Err(StoreError::NotFound(_)) if referenced.contains(&by_id[id]) => {
                        Loaded::Page(virtual_day(&store, by_id[id]))
                    }
                    Err(StoreError::NotFound(_)) => Loaded::Gone,
                    Err(error) => Loaded::Unreadable(std::io::Error::from(error).to_string()),
                })
            },
        )
        .unwrap();
        if before_day.is_none() {
            page.unreadable.splice(0..0, unreadable);
            page.upcoming = referenced
                .into_iter()
                .filter(|d| d.ordinal() > as_of_day)
                .map(|d| virtual_day(&store, d))
                .collect();
        }
        page
    };
    let wire = |page: FeedPage<PageWire>| {
        serde_json::json!({
            "pages": page.pages.into_iter().map(|p| (p.id.as_str().to_owned(), p.doc)).collect::<Vec<_>>(),
            "upcoming": page.upcoming.into_iter().map(|p| (p.id.as_str().to_owned(), p.doc)).collect::<Vec<_>>(),
            "cursor": page.next_before_day, "done": page.done, "as_of_day": page.as_of_day, "unreadable": page.unreadable,
        })
    };
    for limit in [0, 1, 3, 20] {
        for before in [
            None,
            Some(today.ordinal_key()),
            Some(20000103),
            Some(20000101),
        ] {
            let new = feed_page_through(&store, limit, before, None, true).unwrap();
            assert_eq!(new.view_rev, Some(view.rev()));
            assert_eq!(wire(new), wire(legacy(limit, before)));
        }
    }
    let extended = feed_page_through(&store, 1, None, Some(20000101), true).unwrap();
    assert_eq!(extended.pages.len(), 4);
    assert!(extended.done);
    store.close();
}

/// Cost audit 2026-11-02 row 8 (D-10): a Journals scroll step on a loaded
/// graph pages through the view's day index, never the journals directory,
/// and answers exactly what the per-step listing answered; the first page
/// still lists the directory once (unreadable entries, unpublished files).
#[test]
fn scroll_steps_page_from_the_day_index_and_match_the_listing() {
    for journals_enabled in [true, false] {
        let root = tempfile::tempdir().unwrap();
        for dir in ["pages", "journals", "journals/archive", "logseq"] {
            std::fs::create_dir_all(root.path().join(dir)).unwrap();
        }
        if !journals_enabled {
            std::fs::write(
                root.path().join("logseq/config.edn"),
                "{:feature/enable-journals? false}\n",
            )
            .unwrap();
        }
        let fmt = JournalFormat::new(None, None);
        let mut date = JournalDate::from_ordinal(20000101);
        for i in 0..120 {
            // Gaps: every third day has no file.
            if i % 3 != 2 {
                std::fs::write(
                    root.path()
                        .join(format!("journals/{}.md", fmt.file_stem(date))),
                    format!("- day {i}\n"),
                )
                .unwrap();
            }
            date = date.add_days(1);
        }
        let write = |rel: &str, body: &[u8]| std::fs::write(root.path().join(rel), body).unwrap();
        // A journal in a subdirectory, a duplicate-day spelling, an
        // unparseable name, a hidden file, a non-text file and a future day.
        write("journals/archive/1999_12_30.md", b"- archived\n");
        write("journals/2000-01-02.md", b"- dash twin\n");
        write("journals/notes.md", b"- not a day\n");
        write("journals/.1999_12_01.md", b"- hidden\n");
        write("journals/1999_12_02.txt", b"- not text\n");
        write("journals/2099_01_01.md", b"- future\n");
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            std::fs::write(
                root.path()
                    .join("journals")
                    .join(std::ffi::OsStr::from_bytes(b"1999_11_\xff.md")),
                "- bad name\n",
            )
            .unwrap();
        }
        let store = Store::open(root.path(), Default::default()).unwrap().0;
        store.whole_graph().unwrap();
        let wire = |page: FeedPage<PageWire>| {
            serde_json::json!({
                "pages": page.pages.into_iter().map(|p| (p.id.as_str().to_owned(), p.doc)).collect::<Vec<_>>(),
                "upcoming": page.upcoming.into_iter().map(|p| (p.id.as_str().to_owned(), p.doc)).collect::<Vec<_>>(),
                "cursor": page.next_before_day, "done": page.done, "unreadable": page.unreadable,
            })
        };
        // The former step: the same request answered from the listing.
        let legacy_step = |limit, before: i64| {
            let as_of = Day::today();
            let as_of_day = as_of.ordinal();
            let (entries, _) = feed_days_through(&store, as_of).unwrap();
            let days: BTreeMap<_, _> = entries.into_iter().collect();
            collect_feed_page(
                days.into_iter().rev().collect(),
                limit,
                Some(before),
                as_of_day,
                |id| {
                    Ok(match store.page(id) {
                        Ok(read) => Loaded::Page(read.into()),
                        Err(StoreError::NotFound(_)) => Loaded::Gone,
                        Err(error) => Loaded::Unreadable(std::io::Error::from(error).to_string()),
                    })
                },
            )
            .unwrap()
        };
        let listed = journal_listings();
        let opened = feed_page_through(&store, 3, None, None, true).unwrap();
        assert_eq!(journal_listings() - listed, 1, "the first page lists once");
        assert_eq!(
            opened.unreadable.len(),
            usize::from(cfg!(unix)),
            "{:?}",
            opened.unreadable
        );
        let mut cursor = opened.next_before_day;
        let mut steps = 0;
        while let Some(before) = cursor {
            let listed = journal_listings();
            let step = feed_page_through(&store, 3, Some(before), None, true).unwrap();
            assert_eq!(
                journal_listings() - listed,
                0,
                "a scroll step reads no directory (journals enabled: {journals_enabled})"
            );
            cursor = step.next_before_day;
            assert_eq!(
                wire(step),
                wire(legacy_step(3, before)),
                "step before {before}"
            );
            steps += 1;
        }
        assert!(
            steps > 20,
            "the feed paged through the whole history ({steps} steps)"
        );

        // A journal written by another program reaches the view by the
        // ordinary rescan, and the next step shows it.
        write("journals/1999_06_15.md", b"- appeared\n");
        store.refresh(tine_store::Depth::Stamps).unwrap();
        let step = feed_page_through(&store, 200, Some(19990701), None, true).unwrap();
        assert_eq!(wire(step), wire(legacy_step(200, 19990701)));
        store.close();
    }
}

/// Before/after numbers for row 8 on a generated graph
/// (`scripts/generate-realistic-graph.mjs`), never a real one:
/// `TINE_PERF_GRAPH=<root> cargo test -p tine-graph-features --lib
/// realistic_graph_scroll_steps -- --ignored --nocapture`.
#[test]
#[ignore = "measurement on a generated graph named by TINE_PERF_GRAPH"]
fn realistic_graph_scroll_steps() {
    let Ok(root) = std::env::var("TINE_PERF_GRAPH") else {
        return;
    };
    let store = Store::open(std::path::Path::new(&root), Default::default())
        .unwrap()
        .0;
    store.whole_graph().unwrap();
    let as_of = Day::today();
    let as_of_day = as_of.ordinal();
    let opened = feed_page_through(&store, 3, None, None, true).unwrap();
    let mut cursors = Vec::new();
    let mut cursor = opened.next_before_day;
    while let Some(before) = cursor {
        if cursors.len() == 40 {
            break;
        }
        cursors.push(before);
        cursor = feed_page_through(&store, 3, Some(before), None, true)
            .unwrap()
            .next_before_day;
    }
    // The former step's day list: a directory listing per step.
    let t = std::time::Instant::now();
    for _ in &cursors {
        std::hint::black_box(feed_days_through(&store, as_of).unwrap());
    }
    let old_days = t.elapsed() / cursors.len() as u32;
    let t = std::time::Instant::now();
    for &before in &cursors {
        let (entries, _) = feed_days_through(&store, as_of).unwrap();
        let days: BTreeMap<_, _> = entries.into_iter().collect();
        let page = collect_feed_page(
            days.into_iter().rev().collect(),
            3,
            Some(before),
            as_of_day,
            |id| {
                Ok(match store.page(id) {
                    Ok(read) => Loaded::Page(PageWire::from(read)),
                    Err(StoreError::NotFound(_)) => Loaded::Gone,
                    Err(error) => Loaded::Unreadable(std::io::Error::from(error).to_string()),
                })
            },
        )
        .unwrap();
        std::hint::black_box(page);
    }
    let old_step = t.elapsed() / cursors.len() as u32;
    let graph = store.whole_graph().unwrap();
    let t = std::time::Instant::now();
    for &before in &cursors {
        std::hint::black_box(graph.inventory(
            tine_names::inventory::InventoryScope::JournalFilesBefore { before, limit: 4 },
        ));
    }
    let new_days = t.elapsed() / cursors.len() as u32;
    drop(graph);
    let listed = journal_listings();
    let t = std::time::Instant::now();
    for &before in &cursors {
        std::hint::black_box(feed_page_through(&store, 3, Some(before), None, true).unwrap());
    }
    let new_step = t.elapsed() / cursors.len() as u32;
    println!(
        "8 scroll step: {} steps; old day list (directory listing) {old_days:?}/step, old step (listing + 3 page reads) {old_step:?}/step; new day list (day index) {new_days:?}/step; whole new step (day index + referenced-journal inventory + 3 page reads) {new_step:?}/step; listings during steps {}",
        cursors.len(),
        journal_listings() - listed
    );
    store.close();
}

/// Audit row 9 numbers on a generated graph, never a real one: what one
/// Journals feed restart costs, the reads `Page.tsx` `restartJournalFeed` and
/// `completeJournalFeed` issue after a journal edit fired `days` (first page
/// without references, then the reference-inclusive merge through the oldest
/// loaded day). `TINE_PERF_GRAPH=<root> cargo test --release -p
/// tine-graph-features --lib realistic_graph_feed_restart -- --ignored
/// --nocapture`.
#[test]
#[ignore = "measurement on a generated graph named by TINE_PERF_GRAPH"]
fn realistic_graph_feed_restart() {
    let Ok(root) = std::env::var("TINE_PERF_GRAPH") else {
        return;
    };
    let store = Store::open(std::path::Path::new(&root), Default::default())
        .unwrap()
        .0;
    store.whole_graph().unwrap();
    let opened = feed_page_through(&store, 3, None, None, true).unwrap();
    let oldest = opened.pages.last().map(|page| page.doc.name.clone());
    let through = oldest
        .and_then(|name| format(&store).parse_stem(&name))
        .map(|day| day.ordinal_key());
    let rounds = 9;
    let listed = journal_listings();
    let t = std::time::Instant::now();
    for _ in 0..rounds {
        std::hint::black_box(feed_page_through(&store, 3, None, None, false).unwrap());
        std::hint::black_box(feed_page_through(&store, 3, None, through, true).unwrap());
    }
    println!(
        "9 feed restart: {:?}/restart (first page + reference merge), {} journal listings per restart",
        t.elapsed() / rounds,
        (journal_listings() - listed) / rounds as usize
    );
    store.close();
}

/// CM-DAYFILE (D-20261111-CMR14): a date-named pages file is its day's
/// journal, so the Journals feed shows that day from that file, on the first
/// page and when scrolling, and once when a journals-directory file holds
/// the same day (that one shows; the other is a conflict).
#[test]
fn the_feed_shows_a_day_held_by_a_date_named_pages_file_once() {
    for journal in [false, true] {
        let root = tempfile::tempdir().unwrap();
        for dir in ["journals", "pages"] {
            std::fs::create_dir(root.path().join(dir)).unwrap();
        }
        std::fs::write(root.path().join("pages/2020-01-02.md"), "- page day\n").unwrap();
        std::fs::write(root.path().join("journals/2020_01_03.md"), "- later\n").unwrap();
        if journal {
            std::fs::write(
                root.path().join("journals/2020_01_02.md"),
                "- journal day\n",
            )
            .unwrap();
        }
        let expected = if journal {
            "journals/2020_01_02.md"
        } else {
            "pages/2020-01-02.md"
        };
        let store = Store::open(root.path(), Default::default()).unwrap().0;
        store.stop_watcher_for_tests();
        let ids = |page: FeedPage<PageWire>| -> Vec<String> {
            page.pages
                .iter()
                .map(|read| read.id.as_str().to_owned())
                .collect()
        };
        for wait in [false, true] {
            assert_eq!(
                ids(feed_page_through(&store, 5, None, None, wait).unwrap()),
                ["journals/2020_01_03.md", expected],
                "first page, waiting {wait}, journal file present {journal}"
            );
        }
        assert_eq!(
            ids(feed_page_through(&store, 5, Some(20200103), None, true).unwrap()),
            [expected],
            "scrolled page, journal file present {journal}"
        );
        store.close();
    }
}

#[test]
fn a_short_year_file_leaves_the_feed_after_requiring_four_digits() {
    for path in ["journals/26_11_02.md", "pages/26-11-02.md"] {
        let root = tempfile::tempdir().unwrap();
        for dir in ["journals", "pages"] {
            std::fs::create_dir(root.path().join(dir)).unwrap();
        }
        std::fs::write(root.path().join(path), "- old short year\r\n").unwrap();
        let dated = "journals/0026_11_03.md";
        std::fs::write(root.path().join(dated), "- padded year\n").unwrap();
        let store = Store::open(root.path(), Default::default()).unwrap().0;
        store.stop_watcher_for_tests();
        for wait in [false, true] {
            let feed = feed_page_through(&store, 5, None, None, wait).unwrap();
            let ids: Vec<_> = feed.pages.iter().map(|read| read.id.as_str()).collect();
            assert_eq!(ids, [dated], "{path}, wait {wait}");
        }
        assert_eq!(
            std::fs::read(root.path().join(path)).unwrap(),
            b"- old short year\r\n"
        );
        store.close();
    }
}
