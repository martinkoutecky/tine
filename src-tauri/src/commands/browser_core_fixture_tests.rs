//! Compare the shared read adapters on a disk Store with the desktop captures.

use super::*;
use serde_json::Value;
use tine_graph_features::search::{self, SearchLanes};
use tine_interface::inventory_wire::page_backlink_counts_wire;
use tine_interface::page_read_wire;
use tine_interface::query_wire;
use tine_query::ir::ExecutionContext;
use tine_query::wire_parse::QueryTextDialect;
use tine_store::Cancel;

const UUID: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";

#[test]
fn browser_core_command_wires() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/browser-core-reads.json"
    ))
    .unwrap();
    let root = tempfile::tempdir().unwrap();
    let files: Vec<(String, String)> = serde_json::from_value(fixture["files"].clone()).unwrap();
    for (path, text) in files {
        let file = root.path().join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, text).unwrap();
        std::fs::File::open(file)
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000))
            .unwrap();
    }
    let (store, _, _) = tine_store::Store::open(root.path(), Default::default()).unwrap();
    let view = store.view(tine_store::Purpose::Lookup).unwrap();
    let mut checked = 0;
    let mut record = |name: &str, wire: String| {
        assert_eq!(
            Some(wire.as_str()),
            fixture["expected"][name].as_str(),
            "{name}"
        );
        checked += 1;
    };
    macro_rules! record {
        ($name:literal, $answer:expr) => {
            record($name, serde_json::to_string(&$answer).unwrap())
        };
    }
    let normalized_stamp = |wire: String| {
        let revision = format!(r#"{{"rev":"{}","answer":"#, String::from(view.rev()));
        assert!(wire.starts_with(&revision), "{wire}");
        wire.replacen(&revision, r#"{"rev":"0","answer":"#, 1)
    };
    macro_rules! record_served {
        ($name:literal, $answer:expr) => {
            record(
                $name,
                normalized_stamp(serde_json::to_string(&$answer).unwrap()),
            )
        };
    }

    record!(
        "graph_meta",
        graph_read_wire::graph_meta_wire("/tine-memory-graph".into(), &store.config(),)
    );
    record_served!("page_modified", page_modified_wire(&view));
    let counts = page_backlink_counts_wire(&view);
    let _ = normalized_stamp(serde_json::to_string(&counts).unwrap());
    let (mut files, references) = counts.into_answer();
    // The wire lists files by page slot, and slot order follows the directory listing, which differs between
    // filesystems. All Pages reads the counts by path, so compare by path: put the files in the recorded order.
    let recorded: Value = serde_json::from_str(
        fixture["expected"]["page_backlink_counts"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    files.sort_by_key(|(path, _)| {
        recorded["answer"][0]
            .as_array()
            .unwrap()
            .iter()
            .position(|row| row[0] == *path)
    });
    record_served!("page_backlink_counts", view.served((files, references)));
    record!("resolve_page", resolve_name(&view, "Org Notes", false));
    record!(
        "resolve_namespace",
        resolve_name(&view, "Team/Child", false)
    );
    record!("page_alias_group", alias_group_wire(&view, "Shortcut"));
    let source = || PageSource::Live(&store);
    record!(
        "get_page",
        page_read_wire::get_page(source(), "Shortcut", Some(PageKind::Page)).unwrap()
    );
    record!(
        "get_page_by_path",
        page_read_wire::get_page_by_path(source(), PageId::from("pages/Notes.org".to_owned()))
            .unwrap()
    );
    let today = tine_config::date::JournalDate::today().ordinal_key();
    for (name, before) in [
        ("journal_feed_page", None),
        ("journal_feed_page_before", Some(20260627)),
    ] {
        let wire = fixture["expected"][name].as_str().unwrap();
        let recorded_day = serde_json::from_str::<Value>(wire).unwrap()["as_of_day"]
            .as_i64()
            .unwrap();
        let feed_wire = |before| {
            let mut feed =
                page_read_wire::journal_feed_page(source(), 1, before, None, true).unwrap();
            assert_eq!(feed.as_of_day, today);
            if before.is_none() {
                let proposal = feed.today.take().expect("Today is outside the window");
                assert_eq!(
                    proposal.id,
                    tine_names::propose(
                        view.config(),
                        &view.config().journal_format(),
                        tine_names::ProposalOp::Day(tine_names::Day::from_ordinal(today).unwrap()),
                    )
                    .into_path()
                );
                assert_eq!(proposal.day, Some(today));
                assert_eq!(serde_json::to_value(&proposal).unwrap()["proposed"], true);
                assert!(proposal.doc.blocks.is_empty());
            }
            feed.as_of_day = recorded_day;
            serde_json::to_string(&feed).unwrap()
        };
        if before.is_none() {
            // The browser's first page uses the desktop cursor at its latest bound.
            assert_eq!(feed_wire(Some(today + 1)), wire);
        }
        record(name, feed_wire(before));
    }
    record!(
        "journal_content_days",
        graph_read_wire::journal_content_days(&view)
    );
    record!(
        "page_icons",
        graph_read_wire::page_icons(&view, &["Shortcut".into(), "Missing".into()])
    );
    let backlinks = graph_read_wire::backlinks(&view, "Target")
        .map_err(reference_error)
        .unwrap();
    record_served!("get_backlinks", backlinks);
    let targets = backlinks
        .into_answer()
        .iter()
        .flat_map(|group| {
            group.blocks.iter().map(|block| BacklinkFilterTarget {
                page: group.page.clone(),
                kind: group.kind,
                block_id: block.id.clone(),
            })
        })
        .collect::<Vec<_>>();
    record!(
        "get_backlink_filter_context",
        graph_read_wire::backlink_filter_context(&view, "Target", &targets).unwrap()
    );
    record_served!(
        "get_unlinked_refs",
        graph_read_wire::unlinked_refs(&view, "Target")
            .map_err(reference_error)
            .unwrap()
    );
    record_served!(
        "get_block_ref_counts",
        graph_read_wire::block_ref_counts(&view)
    );
    record_served!(
        "get_block_referrers",
        graph_read_wire::block_referrers(&view, UUID).unwrap()
    );
    record!(
        "resolve_blocks",
        graph_read_wire::resolve_blocks(&view, &[UUID.into(), "missing".into()]).unwrap()
    );
    record!(
        "preview_block",
        graph_read_wire::preview_block(&view, UUID, 1).unwrap()
    );
    let lanes = SearchLanes::default();
    record!(
        "search",
        search::find_blocks_sequenced(&view, &lanes, "alpha searchable", 5, None, None).unwrap()
    );
    record!(
        "capture_quick_switch",
        capture_completion(&view, "Short", 20, false)
    );
    for (name, scope) in [
        ("query_facet_keys", r#"{"keys":true}"#),
        ("query_facet_values", r#"{"key":"color"}"#),
    ] {
        let scope: AutocompleteFacetScope = serde_json::from_str(scope).unwrap();
        record(
            name,
            serde_json::to_string(&graph_read_wire::query_facets(
                &view,
                scope.into_policy().unwrap(),
            ))
            .unwrap(),
        );
    }
    let parsed = query_wire::parse(&view, "(task TODO)", QueryTextDialect::Og, &[]).unwrap();
    let run = query_wire::run_wire(
        &view,
        &parsed.query,
        &parsed.view,
        &ExecutionContext::default(),
        &Cancel::default(),
    )
    .unwrap();
    record!("parse_query", parsed);
    record_served!("query_run", run);
    record_served!(
        "run_graph_search",
        search::run_graph_search_sequenced(
            &view,
            &lanes,
            "alpha".into(),
            5,
            5,
            None,
            None,
            true,
            None,
            None,
            None,
            None,
            false
        )
        .unwrap()
    );

    assert_eq!(checked, fixture["expected"].as_object().unwrap().len());
}

#[test]
fn remaining_native_read_payloads() {
    let (view, _) = WholeGraph::from_files(
        vec![
            ("pages/Recipes.md".into(), b"- Template\n  template:: daily\n  template-including-parent:: false\n\t- First step\n".to_vec()),
            ("journals/2026_06_26.md".into(), format!("- Journal text\n  id:: {UUID}\n").into_bytes()),
        ],
        Vec::new(),
        true,
    )
    .unwrap();
    let day = page_read_wire::get_journal_day(
        PageSource::View(&view),
        tine_names::Day::from_ordinal(20260626).unwrap(),
    )
    .unwrap();
    let resolved = graph_read_wire::resolve_blocks(&view, &[UUID.into()])
        .unwrap()
        .pop()
        .flatten();
    let templates = tine_ops::templates::view_templates(&view, Some("daily"));
    let names = view.template_names();
    let root = tempfile::tempdir().unwrap();
    let (store, _, _) = tine_store::Store::open(root.path(), Default::default()).unwrap();
    let slot = crate::state::GraphSlot::new(store, root.path().to_path_buf());
    let registered =
        super::register_unlinked(&slot, "refs".into(), Some("Recipes".into())).unwrap();
    let payloads = serde_json::json!({
        "journal_day": day,
        "list_templates": templates,
        "list_template_names": names,
        "resolve_block": resolved,
        "register_unlinked_reference": registered,
    });
    assert!(payloads["journal_day"]
        .as_object()
        .unwrap()
        .contains_key("source"));
    assert_eq!(payloads["journal_day"]["source"], Value::Null);
    assert_eq!(
        payloads["journal_day"]["journal"],
        serde_json::json!({
            "day": 20260626, "proposed": false, "unreadable": null
        })
    );
    assert_eq!(payloads["journal_day"]["page"]["day"], 20260626);
    assert_eq!(
        payloads["list_templates"][0]["blocks"][0]["raw"],
        "First step"
    );
    assert_eq!(
        payloads["list_template_names"],
        serde_json::json!(["daily"])
    );
    assert_eq!(payloads["resolve_block"]["kind"], "journal");
    assert_eq!(payloads["register_unlinked_reference"], Value::Null);
    if std::env::var_os("TINE_CAPTURE_NATIVE_READ_PAYLOADS").is_some() {
        println!("{payloads}");
    }
}
