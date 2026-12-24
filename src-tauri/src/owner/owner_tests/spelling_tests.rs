//! Which page a name passed to the CLI means when that page does not exist yet
//! (cards FUceo, FUchU), against a real owner over its socket. Two spellings of
//! one new page are one page whether the commands run in turn or at once; a
//! date no ordinary page claims is that day's journal, as `[[date]]` is in the
//! app (`WholeGraph::link_target`).

use std::sync::Arc;

use serde_json::{json, Value};
use tine_names::PageId;

use super::parallel_writes::{all_landed, at_once, disk, failure_code, ROUNDS, WRITERS};
use super::Graph;
use tine_owner::client::Failure;

/// The files in `dir` whose name, ignoring case, is `stem.md`.
fn files_named(graph: &Graph, dir: &str, stem: &str) -> Vec<String> {
    let want = format!("{}.md", stem.to_lowercase());
    let Ok(entries) = std::fs::read_dir(graph.root.join(dir)) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.to_lowercase() == want)
        .map(|name| format!("{dir}/{name}"))
        .collect()
}

fn add(graph: &Graph, args: Value) -> Result<Value, Failure> {
    graph.connect().call("block.add", args)
}

/// The page `[[name]]` opens in the app: the one answer (`link_target`), then
/// the file (or the file a new page would get) that answer names.
fn app_opens(graph: &Graph, name: &str) -> String {
    let view = graph.store.whole_graph().unwrap();
    let link = view.link_target(name);
    let address = if link.is_journal {
        tine_names::persisted(&link.name, tine_names::PageKind::Journal)
    } else {
        tine_names::persisted(&link.name, tine_names::PageKind::Page)
    };
    view.resolve(&address)
        .file_or_proposed_path()
        .expect("link target resolves to a file or proposal")
        .as_str()
        .to_owned()
}

/// Two spellings of one absent page, written at once, are one page (FUceo).
/// Run in turn they already were: the second finds the first's file.
#[test]
fn parallel_adds_to_two_spellings_of_an_absent_page_land_in_one_page() {
    let graph = Graph::new();
    let slot = Arc::new(graph.slot());
    let (_endpoint, _gate) = super::endpoint(&graph, slot);
    for round in 0..ROUNDS {
        let args: Vec<Value> = (0..WRITERS)
            .map(|i| {
                let name = if i % 2 == 0 { "Twin" } else { "twin" };
                json!({ "page": format!("{name} {round}"), "content": format!("- block {i}") })
            })
            .collect();
        let results = at_once(&graph, "block.add", &args);
        all_landed(&results, &format!("round {round}"));
        let files = files_named(&graph, "pages", &format!("twin {round}"));
        assert_eq!(files.len(), 1, "round {round}: {files:?}");
        let text = disk(&graph, &files[0]);
        for i in 0..WRITERS {
            let line = format!("- block {i}\n");
            assert_eq!(text.matches(&line).count(), 1, "{line}in\n{text}");
        }
    }
    for name in ["Seq", "seq"] {
        add(
            &graph,
            json!({ "page": name, "content": format!("- {name}") }),
        )
        .unwrap();
    }
    assert_eq!(files_named(&graph, "pages", "seq").len(), 1);
}

/// `page create` for two spellings at once: one creates the page, the rest are
/// refused as `page-exists`, not as the store's twin check.
#[test]
fn parallel_creates_of_two_spellings_make_one_page_and_refuse_the_rest() {
    let graph = Graph::new();
    let slot = Arc::new(graph.slot());
    let (_endpoint, _gate) = super::endpoint(&graph, slot);
    for round in 0..ROUNDS {
        let args: Vec<Value> = (0..WRITERS)
            .map(|i| {
                let name = if i % 2 == 0 { "Made" } else { "made" };
                json!({ "name": format!("{name} {round}") })
            })
            .collect();
        let results = at_once(&graph, "page.create", &args);
        let created = results.iter().filter(|r| r.is_ok()).count();
        assert_eq!(created, 1, "round {round}: {results:?}");
        for refused in results.iter().filter(|r| r.is_err()) {
            assert_eq!(failure_code(refused), "refused", "round {round}");
            let Err(Failure::Owner(body)) = refused else {
                unreachable!()
            };
            assert_eq!(
                body.detail.as_ref().unwrap()["reason"],
                "page-exists",
                "round {round}: {body:?}"
            );
        }
        assert_eq!(
            files_named(&graph, "pages", &format!("made {round}")).len(),
            1,
            "round {round}"
        );
    }
}

/// What the cost costs: creating a page takes the whole graph's turn, so it
/// serializes with every writer; a write to an existing page takes its own
/// page's turn only and waits behind nothing on another page.
#[test]
fn creating_a_page_takes_the_whole_graphs_turn_and_an_existing_page_does_not() {
    let graph = Graph::new();
    let mut slot = graph.slot();
    slot.turn_wait = std::time::Duration::from_millis(150);
    let slot = Arc::new(slot);
    let (_endpoint, _gate) = super::endpoint(&graph, slot.clone());
    let held = tine_owner::write::page_turn(slot.as_ref(), &PageId::from("pages/b.md"))
        .unwrap_or_else(|_| panic!("the line is empty"));
    add(&graph, json!({ "page": "a", "content": "- existing" }))
        .expect("an existing page waits behind no other page");
    let late = add(&graph, json!({ "page": "Brand new", "content": "- new" }));
    assert_eq!(failure_code(&late), "refused", "{late:?}");
    let Err(Failure::Owner(body)) = &late else {
        unreachable!()
    };
    assert_eq!(body.detail.as_ref().unwrap()["reason"], "page-busy");
    assert!(files_named(&graph, "pages", "brand new").is_empty());
    drop(held);
    add(&graph, json!({ "page": "Brand new", "content": "- new" })).unwrap();
}

/// A date no ordinary page claims is that day's journal, whichever way it is
/// spelled and whichever command named it first (FUchU; OG
/// `transact-file-tx-if-not-exists!` files such a page under `journals/`).
#[test]
fn a_date_nothing_claims_is_that_days_journal_for_add_and_create() {
    for spelling in ["2026_11_02", "2026-11-02", "Nov 2nd, 2026"] {
        for page_first in [true, false] {
            let graph = Graph::new();
            let slot = Arc::new(graph.slot());
            let (_endpoint, _gate) = super::endpoint(&graph, slot);
            let by_page = || add(&graph, json!({ "page": spelling, "content": "- by page" }));
            let by_day = || {
                add(
                    &graph,
                    json!({ "journal": "2026-11-02", "content": "- by day" }),
                )
            };
            let (first, second) = if page_first {
                (by_page(), by_day())
            } else {
                (by_day(), by_page())
            };
            let what = format!("{spelling:?}, page first: {page_first}");
            assert_eq!(first.unwrap()["page"], "journals/2026_11_02.md", "{what}");
            assert_eq!(second.unwrap()["page"], "journals/2026_11_02.md", "{what}");
            let text = disk(&graph, "journals/2026_11_02.md");
            assert!(
                text.contains("- by page") && text.contains("- by day"),
                "{what}: {text}"
            );
            assert!(
                files_named(&graph, "pages", "2026_11_02").is_empty(),
                "{what}: a second file under pages/"
            );
        }
    }
    let graph = Graph::new();
    let slot = Arc::new(graph.slot());
    let (_endpoint, _gate) = super::endpoint(&graph, slot);
    let made = graph
        .connect()
        .call("page.create", json!({ "name": "2026_11_05" }))
        .unwrap();
    assert_eq!(made["page"], "journals/2026_11_05.md");
    let again = graph
        .connect()
        .call("page.create", json!({ "name": "Nov 5th, 2026" }));
    assert_eq!(failure_code(&again), "refused", "{again:?}");
    assert!(files_named(&graph, "pages", "2026_11_05").is_empty());
}

/// For every kind of name the CLI writes to the file `[[name]]` opens in the
/// app: no second answer to the question (AR-1).
#[test]
fn the_page_a_name_writes_to_is_the_page_the_app_opens() {
    let graph = Graph::new();
    std::fs::create_dir_all(graph.root.join("journals")).unwrap();
    std::fs::write(graph.root.join("journals/2026_11_04.md"), "- day four\n").unwrap();
    std::fs::write(graph.root.join("pages/2026_11_03.md"), "- literal\n").unwrap();
    std::fs::write(
        graph.root.join("pages/Owner.md"),
        "alias:: Shortcut\n- owner\n",
    )
    .unwrap();
    graph.store.refresh(tine_store::Depth::Bytes).unwrap();
    let slot = Arc::new(graph.slot());
    let (_endpoint, _gate) = super::endpoint(&graph, slot);
    let names = [
        "2026_11_02",
        "2026-11-02",
        "Nov 2nd, 2026",
        "Nothing Here",
        "nothing here",
        "2026_11_03",
        "2026-11-03",
        "Nov 3rd, 2026",
        "2026_11_04",
        "2026-11-04",
        "Nov 4th, 2026",
        "Shortcut",
        "shortcut",
        "a",
    ];
    for name in names {
        let opens = app_opens(&graph, name);
        let wrote = add(&graph, json!({ "page": name, "content": "- written" }))
            .unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert_eq!(wrote["page"], opens.as_str(), "[[{name}]]");
    }
    // CM-DAYFILE (D-20261111-CMR14, superseding D-20261107-KD's literal
    // ordinary file): the date-named pages file is the day for every
    // spelling, so all three writes land in it and no journals file is made.
    assert_eq!(
        disk(&graph, "pages/2026_11_03.md")
            .matches("- written")
            .count(),
        3
    );
    assert!(!graph.root.join("journals/2026_11_03.md").exists());
}

/// Re-scan until `done` holds (an outside edit may publish in parts).
fn settle(graph: &Graph, what: &str, done: impl Fn(&tine_store::WholeGraph) -> bool) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        graph.store.refresh(tine_store::Depth::Stamps).unwrap();
        if done(&graph.store.whole_graph().unwrap()) {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "{what}: never converged"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

fn add_to_day(graph: &Graph, day: &str) -> String {
    let wrote = add(graph, json!({ "journal": day, "content": "- added" }))
        .unwrap_or_else(|e| panic!("{day}: {e:?}"));
    wrote["page"].as_str().unwrap().to_owned()
}

/// CM-DAYFILE (D-20261111-CMR14): an add to a day is saved into the file
/// that holds the day, where it lies. A date-named pages file alone takes
/// it; beside a journals file for the same day the add is refused as
/// ambiguous and both stay byte-identical. A file an outside edit
/// retitled off a day is no longer that day: an add to the day it left
/// makes the day's journals file and leaves it alone.
#[test]
fn an_add_to_a_day_is_saved_into_the_file_that_holds_it() {
    let retitled = "pages/2026-11-07.md";
    let graph = Graph::seeded(
        Default::default(),
        &[
            ("pages/2026-11-02.md", "- page side\n"),
            ("journals/2026_11_05.md", "- journal side\n"),
            ("pages/2026-11-05.md", "- page twin\n"),
            (retitled, "title:: 2026-11-08\n\n- notes\n"),
        ],
    );
    let slot = Arc::new(graph.slot());
    let (_endpoint, _gate) = super::endpoint(&graph, slot);
    // Pages-only day: the pages file changes.
    assert_eq!(add_to_day(&graph, "2026-11-02"), "pages/2026-11-02.md");
    assert_eq!(
        disk(&graph, "pages/2026-11-02.md")
            .matches("- added")
            .count(),
        1
    );
    assert!(!graph.root.join("journals/2026_11_02.md").exists());
    // Both files: pinned as it is, the CLI's existing ambiguity guard refuses
    // a write by the day's name while two files claim it (threat: a twin
    // from sync or an external editor; the app shows the conflict), and
    // neither file changes. See the receipt's question.
    let both = ["journals/2026_11_05.md", "pages/2026-11-05.md"];
    let before: Vec<_> = (both.iter())
        .map(|rel| std::fs::read(graph.root.join(rel)).unwrap())
        .collect();
    let refused = add(
        &graph,
        json!({ "journal": "2026-11-05", "content": "- added" }),
    );
    assert_eq!(failure_code(&refused), "ambiguous", "{refused:?}");
    let after: Vec<_> = (both.iter())
        .map(|rel| std::fs::read(graph.root.join(rel)).unwrap())
        .collect();
    assert_eq!(after, before, "neither file changes");
    // The day a title names, then an outside retitle to another day.
    let retitle = "title:: 2026-11-09\n\n- notes, retitled\n";
    std::fs::write(graph.root.join(retitled), retitle).unwrap();
    settle(&graph, "outside retitle", |view| {
        view.resolve(&tine_names::persisted(
            "Nov 9th, 2026",
            tine_names::PageKind::Journal,
        ))
        .is_existing()
    });
    assert_eq!(add_to_day(&graph, "2026-11-08"), "journals/2026_11_08.md");
    assert_eq!(
        disk(&graph, retitled),
        retitle,
        "the old day's add misses it"
    );
    assert_eq!(add_to_day(&graph, "2026-11-09"), retitled);
}

/// When the day's winning file is deleted outside the app, an add goes to
/// its other claimant and the deleted file stays absent.
#[test]
fn an_add_after_a_day_winner_is_deleted_goes_to_its_twin() {
    // P and Q, not A and B: the standard graph already holds pages/a.md and
    // pages/b.md, and on a case-folding volume (NTFS, APFS) writing A.md
    // would overwrite a.md under its old spelling (hosted Windows, nightly
    // 2026-11-19: the day stayed with pages/b.md and never converged).
    let graph = Graph::seeded(
        Default::default(),
        &[
            (
                "logseq/config.edn",
                "{:file/name-format :triple-lowbar :journal/page-title-format \"yy-MM-dd\"}\n",
            ),
            ("pages/P.md", "title:: 2026-11-02\n\n- a\n"),
            ("pages/Q.md", "title:: 2026-11-02\n\n- b\n"),
        ],
    );
    let slot = Arc::new(graph.slot());
    let (_endpoint, _gate) = super::endpoint(&graph, slot);
    std::fs::remove_file(graph.root.join("pages/P.md")).unwrap();
    settle(&graph, "outside delete", |view| {
        let target = view.resolve(&tine_names::persisted(
            "2026-11-02",
            tine_names::PageKind::Journal,
        ));
        target.claimant().map(PageId::as_str) == Some("pages/Q.md")
            && target.alternates().is_empty()
    });
    assert_eq!(add_to_day(&graph, "2026-11-02"), "pages/Q.md");
    assert_eq!(disk(&graph, "pages/Q.md").matches("- added").count(), 1);
    assert!(!graph.root.join("pages/P.md").exists());
    assert!(!graph.root.join("journals/2026_11_02.md").exists());
}

/// An add goes to the requested day when short-year titles are shared by
/// two centuries.
#[test]
fn a_short_year_add_to_a_day_goes_by_its_full_date() {
    let other = "journals/1926_11_02.md";
    let graph = Graph::seeded(
        Default::default(),
        &[
            (
                "logseq/config.edn",
                "{:journal/page-title-format \"yy-MM-dd\"}\n",
            ),
            (other, "- another century\n"),
            ("journals/2026_11_02.md", "- this year\n"),
        ],
    );
    let slot = Arc::new(graph.slot());
    let (_endpoint, _gate) = super::endpoint(&graph, slot);
    assert_eq!(add_to_day(&graph, "2026-11-02"), "journals/2026_11_02.md");
    assert_eq!(
        disk(&graph, "journals/2026_11_02.md")
            .matches("- added")
            .count(),
        1
    );
    assert_eq!(disk(&graph, other), "- another century\n");
}

#[test]
fn an_ambiguous_short_year_link_and_journal_argument_choose_the_same_file() {
    let other = "journals/0002-11-26.md";
    let expected = "journals/0026-11-02.md";
    let graph = Graph::seeded(
        Default::default(),
        &[
            (
                "logseq/config.edn",
                r#"{:journal/file-name-format "yyyy-MM-dd" :journal/page-title-format "dd-MM-y"}"#,
            ),
            (other, "- November 26 of year 2\r\n"),
            (expected, "- November 2 of year 26\n"),
        ],
    );
    let slot = Arc::new(graph.slot());
    let (_endpoint, _gate) = super::endpoint(&graph, slot);
    let opened = app_opens(&graph, "02-11-26");
    let written = add_to_day(&graph, "02-11-26");
    assert_eq!((opened.as_str(), written.as_str()), (expected, expected));
    assert_eq!(
        disk(&graph, expected),
        "- November 2 of year 26\n- added\n  tine.author:: agent\n"
    );
    assert_eq!(disk(&graph, other), "- November 26 of year 2\r\n");
}
