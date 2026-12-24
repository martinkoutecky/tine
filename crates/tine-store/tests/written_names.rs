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
    let persisted = tine_names::persisted("Nov 4th, 2026", tine_names::PageKind::Journal);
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
    // The persisted-journal address shares the same written date reader.
    let persisted = tine_names::persisted("2026_04_11", tine_names::PageKind::Journal);
    assert_eq!(opens(&store, &persisted), file);
    assert_eq!(reads(&store, &persisted).as_deref(), Some(file));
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
        opens(
            &store,
            &tine_names::persisted("Exports", tine_names::PageKind::Page)
        ),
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
    let _guard = crate::integration_lock();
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
    let view = store.view(tine_store::Purpose::Lookup).unwrap();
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

    let all = view.inventory(tine_names::inventory::InventoryScope::All);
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
        ["journals/2026_11_09.org", "pages/Collision.md"]
    );
    assert!(journal.link.is_none());
    assert!(
        all.0.iter().all(|row| row.name != "Nov 9th, 2026/"),
        "slash-titled page claims the day as an alternate, never a separate ordinary row"
    );
    for address in [
        tine_names::persisted("Nov 9th, 2026/", tine_names::PageKind::Page),
        tine_names::persisted("Nov 9th, 2026/", tine_names::PageKind::Journal),
    ] {
        assert_eq!(
            view.resolve(&address).file().map(PageId::as_str),
            Some("journals/2026_11_09.md")
        );
    }

    let child = all
        .0
        .iter()
        .find(|row| row.name == "Nov 9th, 2026/Child")
        .expect("namespace child row present");
    let parent = child.parent.as_ref().expect("child parent");
    assert_eq!(parent.name, "Nov 9th, 2026");
    assert!(parent.is_journal);
}

#[test]
fn slashed_title_format_unifies_written_referenced_journals_query_and_cli() {
    use tine_names::{Day, PageId};
    let _guard = crate::integration_lock();
    let (_dir, store) = graph(
        r#"{:journal/page-title-format "/dd.MM.yyyy/"}"#,
        &[
            (
                "pages/Refs.md",
                "- see [[18.12.2026]] and [[/19.12.2026/]]\n",
            ),
            ("journals/2026_12_01.md", "- Out of range Dec 1\n"),
            ("journals/2026_12_18.md", "- Dec 18 entry\n"),
        ],
    );
    let view = store.view(tine_store::Purpose::Lookup).unwrap();
    let d18 = Day::from_ordinal(20261218).unwrap();
    let d19 = Day::from_ordinal(20261219).unwrap();

    // Card 1: ReferencedJournals and fileless_names must recognize 18.12.2026 and /19.12.2026/
    let ref_days: Vec<Day> = view
        .inventory(tine_names::inventory::InventoryScope::ReferencedJournals)
        .0
        .iter()
        .filter_map(|e| e.day)
        .collect();
    assert!(
        ref_days.contains(&d18),
        "ReferencedJournals missing 20261218: {ref_days:?}"
    );
    assert!(
        ref_days.contains(&d19),
        "ReferencedJournals missing 20261219: {ref_days:?}"
    );

    // Written, both persisted kinds, and CLI read_journal_argument all agree
    for address in [
        tine_names::written("18.12.2026"),
        tine_names::written("/18.12.2026/"),
        tine_names::persisted("18.12.2026", tine_names::PageKind::Page),
        tine_names::persisted("18.12.2026", tine_names::PageKind::Journal),
    ] {
        assert_eq!(
            view.resolve(&address).file().map(PageId::as_str),
            Some("journals/2026_12_18.md"),
            "{address:?}"
        );
    }
    let fmt = view.config().config.journal_format();
    assert_eq!(
        tine_names::read_journal_argument(Some("18.12.2026"), &fmt, d18).unwrap(),
        d18
    );

    // QUERY-TOKEN: (between [[15.12.2026]] [[20.12.2026]]) respects the graph's slashed title format
    let (query, qview) = tine_query::parse_query_input(
        "(between [[15.12.2026]] [[20.12.2026]])",
        tine_query::QueryInput::MacroQuery,
        tine_config::date::JournalDate::from_ordinal(20261218),
        tine_query::registry::Registry::none(),
    );
    let tine_store::IrAnswer::Result(result) = view
        .query_ir(
            tine_store::IrRequest::Run {
                query: &query,
                view: &qview,
                context: &tine_query::ir::ExecutionContext::default(),
            },
            &tine_store::Cancel::default(),
        )
        .unwrap()
        .expect("never cancelled")
    else {
        panic!("expected query result");
    };
    let tine_index::query::QueryRows::Block { groups } = result.rows else {
        panic!("expected block rows");
    };
    let pages: Vec<&str> = groups.iter().map(|g| g.page.as_str()).collect();
    assert!(
        pages.iter().any(|p| p.contains("18.12.2026")),
        "between with custom slashed format should match Dec 18: {pages:?}"
    );
    assert!(
        pages.iter().all(|p| !p.contains("01.12.2026")),
        "between with custom slashed format must exclude out-of-range Dec 1: {pages:?}"
    );
}

#[test]
fn slash_wrapped_title_page_does_not_hide_journal_from_feed() {
    use tine_names::{Day, PageId};
    let _guard = crate::integration_lock();
    let (_dir, store) = graph(
        "{}",
        &[
            ("journals/2026_11_02.md", "- November second journal\n"),
            (
                "pages/Collision.md",
                "title:: /Nov 2nd, 2026/\n\n- Ordinary page with slash-wrapped date title\n",
            ),
        ],
    );
    let view = store.view(tine_store::Purpose::Lookup).unwrap();
    let d02 = Day::from_ordinal(20261102).unwrap();

    // Card 2: journals/2026_11_02.md wins day 20261102 and stays in the journal feed
    assert_eq!(
        view.journal_file_id(d02).map(PageId::as_str),
        Some("journals/2026_11_02.md")
    );
    assert_eq!(
        store.journal_feed_file(d02).as_deref(),
        Some("journals/2026_11_02.md")
    );
    // Card 3: written and both persisted kinds all open the journal file
    for address in [
        tine_names::written("/Nov 2nd, 2026/"),
        tine_names::persisted("/Nov 2nd, 2026/", tine_names::PageKind::Page),
        tine_names::persisted("/Nov 2nd, 2026/", tine_names::PageKind::Journal),
    ] {
        assert_eq!(
            view.resolve(&address).file().map(PageId::as_str),
            Some("journals/2026_11_02.md"),
            "{address:?}"
        );
    }
}

/// A command-line date is a date token, read as a query bound is: a strict
/// `YYYY-MM-DD` is that day in every graph, any other text goes by the titles.
#[test]
fn a_journal_argument_in_iso_form_is_that_day_under_a_crossed_title_format() {
    use tine_config::date::JournalFormat;
    use tine_names::{read_journal_argument, Day};
    let _guard = crate::integration_lock();
    let fmt = JournalFormat::new(None, Some("yyyy-dd-MM"));
    let today = Day::from_ordinal(20261224).unwrap();
    for (text, day) in [
        ("2026-05-04", 20260504),
        ("2026-31-12", 20261231),
        ("2026-5-4", 20260405),
        ("2026_05_04", 20260504),
        ("today", 20261224),
        ("yesterday", 20261223),
    ] {
        let read = read_journal_argument(Some(text), &fmt, today).unwrap();
        assert_eq!(read, Day::from_ordinal(day).unwrap(), "{text}");
    }
    assert!(read_journal_argument(Some("no date"), &fmt, today).is_err());
}

#[test]
fn cli_journal_argument_matches_written_on_crossed_formats() {
    use tine_names::Day;
    let _guard = crate::integration_lock();
    let (_dir, store) = graph(
        r#"{:journal/file-name-format "yyyy_MM_dd" :journal/page-title-format "yyyy_dd_MM"}"#,
        &[
            ("journals/2026_04_11.md", "- April 11\n"),
            ("journals/2026_11_04.md", "- November 4\n"),
        ],
    );
    let view = store.view(tine_store::Purpose::Lookup).unwrap();
    let fmt = view.config().config.journal_format();
    let d_apr11 = Day::from_ordinal(20260411).unwrap();
    let d_nov4 = Day::from_ordinal(20261104).unwrap();
    // Written text "2026_11_04" parses title-first (yyyy_dd_MM -> Apr 11 = 20260411),
    // while the physical journal file journals/2026_11_04.md keeps Nov 4 (20261104).
    assert_eq!(
        tine_names::read_journal_argument(Some("2026_11_04"), &fmt, d_nov4).unwrap(),
        d_apr11
    );
    assert_eq!(
        view.resolve(&tine_names::written("2026_11_04"))
            .file()
            .map(tine_names::PageId::as_str),
        Some("journals/2026_04_11.md")
    );
    assert_eq!(
        view.journal_file_id(d_nov4).map(tine_names::PageId::as_str),
        Some("journals/2026_11_04.md")
    );
}

#[test]
fn query_date_token_agrees_across_simple_advanced_and_tql_under_crossed_formats() {
    use tine_config::date::JournalDate;
    use tine_index::query::QueryRows;
    use tine_query::ir::ExecutionContext;
    use tine_query::{parse_query_input, QueryInput};

    let _guard = crate::integration_lock();
    let today = JournalDate::from_ordinal(20260601);
    let march_5_noon_ms = JournalDate::from_ordinal(20260305).to_days() * 86_400_000 + 43_200_000;
    let may_3_noon_ms = JournalDate::from_ordinal(20260503).to_days() * 86_400_000 + 43_200_000;

    for (label, config, mar5_file, may3_file) in [
        (
            "crossed file yyyy-dd-MM",
            r#"{:journal/file-name-format "yyyy-dd-MM"}"#,
            "journals/2026-05-03.md",
            "journals/2026-03-05.md",
        ),
        (
            "crossed title yyyy-dd-MM",
            r#"{:journal/file-name-format "yyyy-MM-dd" :journal/page-title-format "yyyy-dd-MM"}"#,
            "journals/2026-03-05.md",
            "journals/2026-05-03.md",
        ),
    ] {
        let mar5_body = format!("- March fifth entry\n  created-at:: {march_5_noon_ms}\n");
        let may3_body = format!("- May third entry\n  created-at:: {may_3_noon_ms}\n");
        let (_dir, store) = graph(config, &[(mar5_file, &mar5_body), (may3_file, &may3_body)]);
        let view = store.view(tine_store::Purpose::Lookup).unwrap();
        let tine_store::IrAnswer::Registry(registry) = view
            .query_ir(
                tine_store::IrRequest::Registry,
                &tine_store::Cancel::default(),
            )
            .unwrap()
            .expect("never cancelled")
        else {
            panic!("expected registry");
        };

        let run = |source: &str, input: QueryInput| -> Vec<String> {
            let (query, qview) = parse_query_input(source, input, today, &*registry);
            let advanced = matches!(query.source, tine_query::ir::Source::Advanced { .. });
            if !advanced {
                assert!(
                    !query.is_invalid(),
                    "{label} {source}: {:?}",
                    query.diagnostics
                );
            }
            let tine_store::IrAnswer::Result(result) = view
                .query_ir(
                    tine_store::IrRequest::Run {
                        query: &query,
                        view: &qview,
                        context: &ExecutionContext {
                            current_page: None,
                            day: Some(today.ordinal_key()),
                        },
                    },
                    &tine_store::Cancel::default(),
                )
                .unwrap()
                .expect("never cancelled")
            else {
                panic!("expected query result");
            };
            let QueryRows::Block { groups } = result.rows else {
                panic!("expected block rows");
            };
            groups
                .into_iter()
                .flat_map(|g| g.blocks.into_iter().map(|b| b.raw))
                .collect()
        };

        // A strict ISO token is read as ISO before the title format (C2808, BEHAVIOUR.tsv:
        // date reader crossed-format token row), so under both crossed formats `2026-05-03`
        // is May 3. Every dialect — simple OG, advanced datalog, TQL, and created-at — agrees.
        let simple = run("(between 2026-05-03 2026-05-03)", QueryInput::MacroQuery);
        let advanced = run(
            r#"[:find (pull ?b [*]) :where (between ?b "2026-05-03" "2026-05-03")]"#,
            QueryInput::MacroQuery,
        );
        let tql = run("page.day = '2026-05-03'", QueryInput::Tql);
        let created = run(
            "(between created-at 2026-05-03 2026-06-03)",
            QueryInput::MacroQuery,
        );

        for (dialect, rows) in [
            ("simple", &simple),
            ("advanced", &advanced),
            ("tql", &tql),
            ("created-at", &created),
        ] {
            assert_eq!(rows.len(), 1, "{label} {dialect}: {rows:?}");
            assert!(
                rows[0].contains("May third entry"),
                "{label} {dialect}: expected May 3, got {rows:?}"
            );
        }
        assert_eq!(simple, advanced, "{label}: simple vs advanced");
        assert_eq!(simple, tql, "{label}: simple vs tql");
    }
}

#[test]
fn custom_title_format_created_at_between_parses_prints_and_runs() {
    use tine_config::date::JournalDate;
    use tine_index::query::QueryRows;
    use tine_query::ir::ExecutionContext;
    use tine_query::print::{og_expressible, query_print, PrintDialect};
    use tine_query::{parse_query_input, QueryInput};

    let _guard = crate::integration_lock();
    let today = JournalDate::from_ordinal(20260601);
    let jan_7_noon_ms = JournalDate::from_ordinal(20260107).to_days() * 86_400_000 + 43_200_000;
    let feb_1_noon_ms = JournalDate::from_ordinal(20260201).to_days() * 86_400_000 + 43_200_000;
    let jan7_body = format!("- January seventh\n  created-at:: {jan_7_noon_ms}\n");
    let feb1_body = format!("- February first\n  created-at:: {feb_1_noon_ms}\n");
    let (_dir, store) = graph(
        r#"{:journal/page-title-format "dd.MM.yyyy"}"#,
        &[
            ("journals/2026_01_07.md", &jan7_body),
            ("journals/2026_02_01.md", &feb1_body),
        ],
    );
    let view = store.view(tine_store::Purpose::Lookup).unwrap();
    let fmt = view.config().config.journal_format();
    let tine_store::IrAnswer::Registry(registry) = view
        .query_ir(
            tine_store::IrRequest::Registry,
            &tine_store::Cancel::default(),
        )
        .unwrap()
        .expect("never cancelled")
    else {
        panic!("expected registry");
    };

    // Parser gate + OG printer accept custom-title timestamp bounds under the graph's format.
    let src = "(between created-at [[05.01.2026]] [[10.01.2026]])";
    let (query, qview) = parse_query_input(src, QueryInput::MacroQuery, today, &*registry);
    assert!(!query.is_invalid(), "{:?}", query.diagnostics);
    assert!(og_expressible(&query, &qview, &fmt));
    assert_eq!(
        query_print(
            &query,
            &qview,
            PrintDialect::Og,
            false,
            &fmt,
            tine_text::bound::parse_inline_bounded,
        )
        .unwrap(),
        src
    );
    let tine_store::IrAnswer::Result(result) = view
        .query_ir(
            tine_store::IrRequest::Run {
                query: &query,
                view: &qview,
                context: &ExecutionContext {
                    current_page: None,
                    day: Some(today.ordinal_key()),
                },
            },
            &tine_store::Cancel::default(),
        )
        .unwrap()
        .expect("never cancelled")
    else {
        panic!("expected query result");
    };
    let QueryRows::Block { groups } = result.rows else {
        panic!("expected block rows");
    };
    let hits: Vec<String> = groups
        .into_iter()
        .flat_map(|g| g.blocks.into_iter().map(|b| b.raw))
        .collect();
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert!(hits[0].contains("January seventh"), "{hits:?}");

    // Macro splitting recognizes custom-format bare date tokens before trailing options.
    let (with_opts, _) = parse_query_input(
        "(between 05.01.2026 10.01.2026) {:title \"Jan\"}",
        QueryInput::MacroQuery,
        today,
        &*registry,
    );
    assert!(!with_opts.is_invalid(), "{:?}", with_opts.diagnostics);
    assert_eq!(with_opts.source.og_options(), "{:title \"Jan\"}");

    // Advanced dialect reads the same custom-format date bounds.
    let (adv, adv_view) = parse_query_input(
        r#"[:find (pull ?b [*]) :where (between ?b "05.01.2026" "10.01.2026")]"#,
        QueryInput::MacroQuery,
        today,
        &*registry,
    );
    let tine_store::IrAnswer::Result(adv_res) = view
        .query_ir(
            tine_store::IrRequest::Run {
                query: &adv,
                view: &adv_view,
                context: &ExecutionContext {
                    current_page: None,
                    day: Some(today.ordinal_key()),
                },
            },
            &tine_store::Cancel::default(),
        )
        .unwrap()
        .expect("never cancelled")
    else {
        panic!("expected query result");
    };
    let QueryRows::Block { groups } = adv_res.rows else {
        panic!("expected block rows");
    };
    assert_eq!(groups.len(), 1);
    assert!(groups[0].blocks[0].raw.contains("January seventh"));
}
