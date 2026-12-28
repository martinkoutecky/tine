use crate::publication_sources::{parsed_query, run_query};
use crate::quick_share::snapshot_graph;
use std::fs;
use std::path::PathBuf;
use tine_query::wire_parse::QueryTextDialect;
use tine_render::publish_query::{
    plan_query, publish_live, publish_query, query_request_by_uuid, QueryExportRequest,
};
use tine_store::Store;

fn fixture() -> (PathBuf, PathBuf, Store) {
    let base = crate::test_support::fresh_dir("tine-query-publish-");
    let graph = base.join("graph");
    let output = base.join("output");
    fs::create_dir_all(graph.join("pages")).unwrap();
    fs::create_dir_all(graph.join("journals")).unwrap();
    fs::create_dir_all(&output).unwrap();
    fs::write(
        graph.join("pages/Public.md"),
        "public:: true\n- TODO selected\n",
    )
    .unwrap();
    fs::write(graph.join("pages/Secret.md"), "- DOING hidden\n").unwrap();
    let store = Store::open(&graph, Default::default()).unwrap().0;
    (graph, output, store)
}

fn bundle() -> Vec<(String, Vec<u8>)> {
    vec![("index.html".into(), b"<!doctype html><html><head><title>Tine</title></head><body><div id=\"root\"></div></body></html>".to_vec()),
         ("assets/app.js".into(), b"console.log('app')".to_vec())]
}

#[test]
fn query_publish_inventory_work_tracks_only_selected_pages() {
    let _integration_guard = crate::exclusive_integration_lock();
    let mut inventory_work = Vec::new();
    for unrelated in [8, 128] {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("pages")).unwrap();
        fs::write(root.path().join("pages/Selected.md"), "- TODO selected\n").unwrap();
        for index in 0..unrelated {
            fs::write(
                root.path().join(format!("pages/Other{index}.md")),
                "- DONE unrelated\n",
            )
            .unwrap();
        }
        let store = Store::open(root.path(), Default::default()).unwrap().0;
        store.stop_watcher_for_tests();
        let _ = store.whole_graph().unwrap();
        let request = QueryExportRequest {
            argument: "(task TODO)".into(),
            dialect: QueryTextDialect::MacroQuery,
            properties: vec![],
            current_page: None,
            textual_current_page: None,
            name: "Selection".into(),
            host_block_id: None,
            folder: None,
            replace: false,
            asset_budget_bytes: None,
            include_query_text: false,
            include_comments: None,
        };
        let plan = plan_query(&store, &store.plan_view().unwrap(), &request).unwrap();
        assert_eq!(plan.pages.len(), 1);
        tine_base::cost_counters::reset();
        let receipt = publish_query(&store, &request, &plan.fingerprint, &bundle()).unwrap();
        let work = tine_base::cost_counters::snapshot().name_inventory_entries;
        inventory_work.push(work);
        assert_eq!(receipt.pages, 1);
        let snapshot: serde_json::Value = serde_json::from_slice(
            &fs::read(PathBuf::from(&receipt.path).join("app/snapshot.json")).unwrap(),
        )
        .unwrap();
        let corpus = snapshot_graph(&snapshot).corpus(None, true);
        let names: Vec<_> = corpus.pages.iter().map(|page| page.name.as_str()).collect();
        assert!(names.contains(&"Selected"));
        assert!(names.contains(&"Selection"));
        assert_eq!(names.len(), 2, "selected page and synthetic home only");
        eprintln!(
            "source_pages={} selected_pages=1 inventory_entries={work}",
            unrelated + 1
        );
        store.close();
    }
    // Static output builds no name inventory: each written link asks the
    // owner, whatever the source graph's size.
    assert_eq!(
        inventory_work,
        [0, 0],
        "no inventory build, independent of source graph size"
    );
}

#[test]
fn uuid_query_resolution_visits_only_candidate_blocks_at_graph_scale() {
    let _integration_guard = crate::exclusive_integration_lock();
    let uuid = "dde751ae-3413-4afe-a7fc-9e42ddaf3457";
    let mut visits = Vec::new();
    let mut io_work = Vec::new();
    for unrelated in [200, 2000] {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("pages")).unwrap();
        fs::write(
            root.path().join("pages/Query.md"),
            format!(
                "- {{{{query (task TODO)}}}}\n  id:: {}\n",
                uuid.to_ascii_uppercase()
            ),
        )
        .unwrap();
        for index in 0..unrelated {
            fs::write(
                root.path().join(format!("pages/Other{index}.md")),
                format!("- DONE unrelated\n  id:: {index:08X}-ABCD-4ABC-8ABC-ABCDEF123456\n"),
            )
            .unwrap();
        }
        for entry in fs::read_dir(root.path().join("pages")).unwrap() {
            fs::OpenOptions::new()
                .write(true)
                .open(entry.unwrap().path())
                .unwrap()
                .set_times(fs::FileTimes::new().set_modified(
                    std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000),
                ))
                .unwrap();
        }
        let store = Store::open(root.path(), Default::default()).unwrap().0;
        store.stop_watcher_for_tests();
        store.whole_graph().unwrap();
        tine_base::cost_counters::take_query_uuid_blocks(uuid);
        tine_base::cost_counters::reset();
        let started = std::time::Instant::now();
        let request =
            query_request_by_uuid(&store.plan_view().unwrap(), uuid, None, false).unwrap();
        assert_eq!(request.current_page.as_deref(), Some("Query"));
        let count = tine_base::cost_counters::take_query_uuid_blocks(uuid);
        eprintln!(
            "unrelated_pages={unrelated} uuid_blocks={count:?} lookup_us={}",
            started.elapsed().as_micros()
        );
        visits.push(count);
        let io = tine_base::cost_counters::snapshot();
        io_work.push((
            io.readdir,
            io.full_reads,
            io.preamble_reads,
            io.parses,
            io.stamps_by_path,
            io.listing_stamps,
            io.corpus,
        ));
        store.close();
    }
    assert_eq!(visits, [1, 1]);
    // The lookup's walk lists one stamp per page file and, with nothing moved, reads none.
    assert_eq!(io_work, [(0, 0, 0, 0, 0, 201, 0), (0, 0, 0, 0, 0, 2001, 0)]);
}

#[test]
fn uuid_query_resolution_preserves_all_refusals() {
    let _integration_guard = crate::integration_lock();
    let uuid = "e92892cd-a09c-4eef-9e61-bd2267b061a3";
    for (pages, expected) in [
        (vec![], "unknown block UUID"),
        (
            vec![format!("- ordinary text\n  id:: {uuid}\n")],
            "not a query",
        ),
        (
            vec![format!(
                "- {{{{query (task TODO)}}}}\n  id:: {uuid}\n- duplicate\n  id:: {}\n",
                uuid.to_ascii_uppercase()
            )],
            "ambiguous block UUID",
        ),
        (
            vec![
                format!("- {{{{query (task TODO)}}}}\n  id:: {uuid}\n"),
                format!("- duplicate\n  id:: {}\n", uuid.to_ascii_uppercase()),
            ],
            "ambiguous block UUID",
        ),
    ] {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("pages")).unwrap();
        for (index, text) in pages.iter().enumerate() {
            fs::write(root.path().join(format!("pages/{index}.md")), text).unwrap();
        }
        let store = Store::open(root.path(), Default::default()).unwrap().0;
        let error = query_request_by_uuid(&store.plan_view().unwrap(), uuid, None, false)
            .unwrap_err()
            .to_string();
        assert!(error.contains(expected), "{error}");
        assert!(!root.path().join("published-queries").exists());
        store.close();
    }
}

#[test]
fn uuid_query_selector_uses_the_document_parser_and_host_context() {
    let _integration_guard = crate::integration_lock();
    let (graph, _, initial) = fixture();
    initial.close();
    let uuid = "82400000-0000-4000-8000-000000000003";
    for (raw, argument, dialect, title) in [
        ("{{tine-query @block and content = 'a,b'}}", "@block and content = 'a,b'", QueryTextDialect::MacroTql, None),
        ("{{query (task TODO) {:title \"Tasks\"}}}", "(task TODO) {:title \"Tasks\"}", QueryTextDialect::MacroQuery, None),
        ("#+BEGIN_QUERY\n{:title \"Review\" :query (task TODO) :remove-block-children? false}\n#+END_QUERY", "(task TODO) {:remove-block-children? false}", QueryTextDialect::MacroQuery, Some("Review")),
    ] {
        // Multiline Markdown block continuation, with metadata after the query.
        let raw = raw.replace('\n', "\n  ");
        fs::write(graph.join("pages/Host.md"), format!("- {raw}\n  id:: {uuid}\n  query-table:: true\n  query-properties:: [:block]\n")).unwrap();
        let store = Store::open(&graph, Default::default()).unwrap().0;
        let request = query_request_by_uuid(&store.plan_view().unwrap(), uuid, None, false).unwrap();
        assert_eq!(request.argument, argument);
        assert_eq!(request.dialect, dialect);
        assert_eq!(request.current_page.as_deref(), Some("Host"));
        assert!(request.host_block_id.is_some());
        assert!(request.properties.contains(&("query-table".into(), "true".into())));
        assert!(request.properties.contains(&("query-properties".into(), "[:block]".into())));
        assert!(!request.include_query_text);
        if let Some(title) = title { assert_eq!(request.name, title); }
        store.close();
    }
}

#[test]
fn generated_query_home_preserves_legacy_table_columns_and_sort() {
    let _integration_guard = crate::integration_lock();
    let (graph, _output, store) = fixture();
    let request = QueryExportRequest {
        argument: "(task TODO)".into(),
        dialect: QueryTextDialect::MacroQuery,
        properties: vec![
            ("query-table".into(), "true".into()),
            ("query-properties".into(), "[:owner :block]".into()),
            ("query-sort-by".into(), "owner".into()),
            ("query-sort-desc".into(), "false".into()),
        ],
        current_page: Some("Public".into()),
        textual_current_page: None,
        name: "Legacy".into(),
        host_block_id: None,
        folder: None,
        replace: false,
        asset_budget_bytes: None,
        include_query_text: true,
        include_comments: None,
    };
    let plan = plan_query(&store, &store.plan_view().unwrap(), &request).unwrap();
    publish_query(&store, &request, &plan.fingerprint, &bundle()).unwrap();
    let snapshot: serde_json::Value = serde_json::from_slice(
        &fs::read(graph.join("published-queries/legacy/app/snapshot.json")).unwrap(),
    )
    .unwrap();
    let core = snapshot_graph(&snapshot);
    let corpus = core.corpus(None, true);
    let home = corpus
        .pages
        .iter()
        .find(|page| page.name == "Legacy")
        .unwrap();
    let query = &home.document.roots[0];
    let raw = query.raw();
    for (key, value) in &request.properties {
        assert!(
            raw.contains(&format!("{key}:: {value}")),
            "generated query must retain {key}: {raw}"
        );
    }
    assert!(parsed_query(&core, &request.argument, &query.properties()).legacy_table);
    store.close();
}

#[test]
fn folder_membership_review_is_read_only_and_ignores_unavailable_snapshots() {
    let _integration_guard = crate::integration_lock();
    let (graph, output, store) = fixture();
    let request = QueryExportRequest {
        argument: "(task TODO)".into(),
        dialect: QueryTextDialect::MacroQuery,
        properties: vec![],
        current_page: None,
        textual_current_page: None,
        name: "Review".into(),
        host_block_id: None,
        folder: Some("saved".into()),
        replace: true,
        asset_budget_bytes: None,
        include_query_text: false,
        include_comments: None,
    };
    assert!(plan_query(&store, &store.plan_view().unwrap(), &request)
        .unwrap()
        .previous_pages
        .is_none());
    assert!(!graph.join("published-queries").exists());
    let app = graph.join("published-queries/saved/app");
    fs::create_dir_all(&app).unwrap();
    assert!(plan_query(&store, &store.plan_view().unwrap(), &request)
        .unwrap()
        .previous_pages
        .is_none());
    fs::write(app.join("snapshot.json"), b"invalid").unwrap();
    assert!(plan_query(&store, &store.plan_view().unwrap(), &request)
        .unwrap()
        .previous_pages
        .is_none());
    fs::write(
        app.join("snapshot.json"),
        br#"{"schema":2,"pages":[{"name":"Old","path":"pages/Old.md"}]}"#,
    )
    .unwrap();
    assert!(plan_query(&store, &store.plan_view().unwrap(), &request)
        .unwrap()
        .previous_pages
        .is_none());
    let snapshot =
        br#"{"pages":[{"name":"generated","path":""},{"name":"Old","path":"pages/Old.md"}]}"#;
    fs::write(app.join("snapshot.json"), snapshot).unwrap();
    assert_eq!(
        plan_query(&store, &store.plan_view().unwrap(), &request)
            .unwrap()
            .previous_pages,
        Some(vec!["Old".into()])
    );
    assert_eq!(fs::read(app.join("snapshot.json")).unwrap(), snapshot);
    assert!(
        tine_store::publish::query_publication_destination(&store, "saved", Some(4))
            .unwrap()
            .3
            .is_none()
    );
    assert!(
        tine_store::publish::query_publication_destination(&store, "../outside", Some(1024))
            .is_err()
    );
    #[cfg(unix)]
    {
        let outside = output.join("snapshot.json");
        fs::write(&outside, snapshot).unwrap();
        std::os::unix::fs::symlink(&outside, app.join("outside.json")).unwrap();
        // Replace only the disposable fixture snapshot with an escaping symlink.
        fs::rename(app.join("snapshot.json"), app.join("original.json")).unwrap();
        std::os::unix::fs::symlink(&outside, app.join("snapshot.json")).unwrap();
        assert!(plan_query(&store, &store.plan_view().unwrap(), &request)
            .unwrap()
            .previous_pages
            .is_none());
        assert_eq!(fs::read(&outside).unwrap(), snapshot);
    }
}

#[test]
fn query_publication_reviews_owner_pages_and_rejects_a_stale_plan() {
    let _integration_guard = crate::integration_lock();
    let (graph, _output, store) = fixture();
    let request = QueryExportRequest {
        argument: "(task TODO)".into(),
        dialect: QueryTextDialect::MacroQuery,
        properties: vec![],
        current_page: Some("Public".into()),
        textual_current_page: None,
        name: "My TODOs".into(),
        host_block_id: None,
        folder: None,
        replace: false,
        asset_budget_bytes: None,
        include_query_text: false,
        include_comments: None,
    };
    let plan = plan_query(&store, &store.plan_view().unwrap(), &request).unwrap();
    assert_eq!(plan.anchor, "block");
    assert_eq!(plan.row_count, 1);
    assert_eq!(plan.pages.len(), 1);
    assert_eq!(plan.pages[0].name, "Public");
    assert!(!graph.join("published-queries").exists());

    fs::write(
        graph.join("pages/Public.md"),
        "public:: true\n- TODO changed\n",
    )
    .unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    assert!(publish_query(&store, &request, &plan.fingerprint, &bundle()).is_err());
    assert!(!graph.join("published-queries/my-todos").exists());

    let fresh = plan_query(&store, &store.plan_view().unwrap(), &request).unwrap();
    let receipt = publish_query(&store, &request, &fresh.fingerprint, &bundle()).unwrap();
    assert_eq!(receipt.pages, 1);
    let repeat = plan_query(&store, &store.plan_view().unwrap(), &request).unwrap();
    assert_eq!(
        serde_json::to_value(&repeat).unwrap()["previousPages"],
        serde_json::json!(["Public"])
    );
    assert!(graph
        .join("published-queries/my-todos/public.html")
        .exists());
    assert!(
        fs::read_to_string(graph.join("published-queries/my-todos/app/index.html"))
            .unwrap()
            .contains("tine-published")
    );
    let snapshot: serde_json::Value = serde_json::from_slice(
        &fs::read(graph.join("published-queries/my-todos/app/snapshot.json")).unwrap(),
    )
    .unwrap();
    let core = snapshot_graph(&snapshot);
    let corpus = core.corpus(None, true);
    assert_eq!(corpus.pages.len(), 2);
    let home = corpus
        .pages
        .iter()
        .find(|page| Some(&page.name) == core.config().default_home.as_ref())
        .unwrap();
    let text = String::from_utf8(
        fs::read(graph.join("published-queries/my-todos/app/snapshot.json")).unwrap(),
    )
    .unwrap();
    assert!(!text.contains("(task TODO)"), "query text leaked: {text}");
    assert_eq!(home.document.roots.len(), 1);
    assert_eq!(home.document.roots[0].raw(), "[[Public]]");
    assert!(
        !fs::read_to_string(graph.join("published-queries/my-todos/pages.html"))
            .unwrap()
            .contains("DOING hidden")
    );
    assert!(!graph.join("publish").exists());

    // Ticked, the home carries the query the browser core can run.
    let with_text = QueryExportRequest {
        include_query_text: true,
        include_comments: None,
        replace: true,
        ..request.clone()
    };
    let plan = plan_query(&store, &store.plan_view().unwrap(), &with_text).unwrap();
    assert_ne!(
        plan.fingerprint, fresh.fingerprint,
        "changing the query-text choice requires a new review"
    );
    assert!(
        publish_query(&store, &with_text, &fresh.fingerprint, &bundle())
            .unwrap_err()
            .to_string()
            .contains("review it again")
    );
    publish_query(&store, &with_text, &plan.fingerprint, &bundle()).unwrap();
    let snapshot: serde_json::Value = serde_json::from_slice(
        &fs::read(graph.join("published-queries/my-todos/app/snapshot.json")).unwrap(),
    )
    .unwrap();
    let core = snapshot_graph(&snapshot);
    let corpus = core.corpus(None, true);
    let home = corpus
        .pages
        .iter()
        .find(|page| Some(&page.name) == core.config().default_home.as_ref())
        .unwrap();
    assert_eq!(home.document.roots[0].raw(), "{{query (task TODO)}}");
    assert_eq!(home.document.roots.len(), 1);
    let result = run_query(
        &core,
        &parsed_query(&core, "(task TODO)", &[]),
        Some(&home.name),
    );
    assert_eq!(result.total, 1);
    store.close();
}

#[test]
fn live_publication_is_selection_closed_and_only_uses_a_picked_external_folder() {
    let _integration_guard = crate::integration_lock();
    let (graph, output, store) = fixture();
    let public = publish_live(&store, &output, "Public site", false, true, &bundle()).unwrap();
    assert_eq!(public.pages, 1);
    let snapshot: serde_json::Value =
        serde_json::from_slice(&fs::read(output.join("public-site/app/snapshot.json")).unwrap())
            .unwrap();
    assert_eq!(snapshot_graph(&snapshot).corpus(None, true).pages.len(), 1);
    assert!(!snapshot.to_string().contains("DOING hidden"));
    assert!(publish_live(&store, &output, "Public site", false, true, &bundle()).is_err());
    assert!(publish_live(&store, &graph, "inside", true, true, &bundle()).is_err());
    assert!(!graph.join("inside").exists());
    let all = publish_live(&store, &output, "All pages", true, true, &bundle()).unwrap();
    assert_eq!(all.pages, 2);
    store.close();
}

#[test]
fn live_snapshot_runs_queries_on_selected_pages_and_closes_their_rows() {
    let _integration_guard = crate::integration_lock();
    let (graph, output, store) = fixture();
    fs::write(
        graph.join("pages/Public.md"),
        "public:: true\n- TODO selected\n- {{query (task DOING)}}\n",
    )
    .unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    publish_live(&store, &output, "Dashboard", false, true, &bundle()).unwrap();
    let snapshot: serde_json::Value =
        serde_json::from_slice(&fs::read(output.join("dashboard/app/snapshot.json")).unwrap())
            .unwrap();
    let core = snapshot_graph(&snapshot);
    assert!(core.corpus(None, true).pages[0].document.roots[1]
        .raw()
        .contains("{{query (task DOING)}}"));
    let result = run_query(
        &core,
        &parsed_query(&core, "(task DOING)", &[]),
        Some("Public"),
    );
    assert_eq!(result.total, 0);
    assert!(!snapshot.to_string().contains("DOING hidden"));
    store.close();
}

/// E1: even the static fallback must not disclose how many matches live on
/// pages outside a query export. Exercise both page and block query renderers.
#[test]
fn query_export_nested_queries_do_not_disclose_outside_match_counts() {
    let _integration_guard = crate::integration_lock();
    let (graph, _output, store) = fixture();
    fs::write(
        graph.join("pages/Public.md"),
        "public:: true\n- TODO selected\n- {{query (task DOING)}}\n- {{tine-query @page}}\n",
    )
    .unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    let request = QueryExportRequest {
        argument: "(task TODO)".into(),
        dialect: QueryTextDialect::MacroQuery,
        properties: vec![],
        current_page: None,
        textual_current_page: None,
        name: "Nested queries".into(),
        host_block_id: None,
        folder: None,
        replace: false,
        asset_budget_bytes: None,
        include_query_text: false,
        include_comments: None,
    };
    let plan = plan_query(&store, &store.plan_view().unwrap(), &request).unwrap();
    let receipt = publish_query(&store, &request, &plan.fingerprint, &bundle()).unwrap();
    let html = fs::read_to_string(PathBuf::from(receipt.path).join("public.html")).unwrap();
    assert!(html.contains("No matching blocks."));
    assert!(html.contains("query-count\">1</span>"));
    assert!(
        !html.contains("query-omitted"),
        "I-4/E1: query exports disclose only selected results; exemplar render_query_with_title"
    );
    assert!(!html.contains("DOING hidden"));
    // The graph's own static site (`tine publish`) renders from the same
    // build graph, so a page's queries answer from the published pages only:
    // it reads the same with or without the page it leaves out, and names no
    // result on it (REG-Q13-PUBLISHED-HTML-PRIVATE-COUNT). Before, its count of
    // omitted results changed with the private pages.
    let (site, _) = crate::published_site(&store).unwrap();
    let with_private = fs::read_to_string(PathBuf::from(site).join("public.html")).unwrap();
    assert!(!with_private.contains("DOING hidden"), "{with_private}");
    fs::remove_file(graph.join("pages/Secret.md")).unwrap();
    let (site, _) = crate::published_site(&store).unwrap();
    let without_private = fs::read_to_string(PathBuf::from(site).join("public.html")).unwrap();
    assert_eq!(
        with_private, without_private,
        "the published page depends on a page it leaves out"
    );
    store.close();
}

#[test]
fn static_fallback_renders_tql_page_rows_from_the_ir_answerer() {
    let _integration_guard = crate::integration_lock();
    let (graph, output, store) = fixture();
    fs::write(
        graph.join("pages/Public.md"),
        "public:: true\n- {{tine-query @page}}\n",
    )
    .unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    publish_live(&store, &output, "Page query", false, true, &bundle()).unwrap();
    let html = fs::read_to_string(output.join("page-query/public.html")).unwrap();
    assert!(html.contains("query-count\">1</span>"), "{html}");
    assert!(!html.contains("secret.html"));
    store.close();
}

#[test]
fn a_refused_condition_gives_no_rows_no_export_and_none_of_its_own_text_away() {
    let _integration_guard = crate::integration_lock();
    let (graph, output, store) = fixture();
    let hex = |text: &str| -> String { text.bytes().map(|b| format!("{b:02x}")).collect() };
    let queries = [
        ("@block and #private-5.", "A condition does not parse"),
        (
            "frob = 'private-1' and content = 'x'",
            "A condition is not part of the query language",
        ),
        ("content not like 5 or true", "A condition does not parse"),
        ("#private-4. is null or true", "A condition does not parse"),
        ("#work[plan](private-6)", "A condition does not parse"),
        ("#private-7's", "A condition does not parse"),
        ("stat = -7d and private-8", "A condition"),
        ("#a and", "A condition does not parse"),
        ("#a private-9", "A condition does not parse"),
        (
            &format!("raw_hex('syntax', '{}') or true", hex("stat = 'private-2")),
            "A condition does not parse",
        ),
        (
            &format!(
                "raw_hex('not_applicable', '{}') or true",
                hex("task = 'private-3'")
            ),
            "A condition does not apply to this row",
        ),
        // A whole text in a capsule, also one that would run if it stood there.
        (
            &format!("raw_hex('syntax', '{}')", hex("content = 'private-a}'")),
            "A condition does not parse",
        ),
        (
            &format!("raw_hex('syntax', '{}')", hex("content = 'a block x'")),
            "A condition does not parse",
        ),
        (
            &format!("raw_hex('syntax','{}')", hex("")),
            "A condition does not parse",
        ),
    ];
    for (at, (query, says)) in queries.into_iter().enumerate() {
        fs::write(
            graph.join("pages/Public.md"),
            format!("public:: true\n- a block x\n- {{{{tine-query {query}}}}}\n"),
        )
        .unwrap();
        store.refresh(tine_store::Depth::Stamps).unwrap();
        let name = format!("Refused {at}");
        publish_live(&store, &output, &name, false, true, &bundle()).unwrap();
        let page = output.join(format!("refused-{at}/public.html"));
        let html = fs::read_to_string(page).unwrap();
        assert!(html.contains("Query could not run"), "{query}: {html}");
        assert!(html.contains(says), "{query}: {html}");
        assert!(!html.contains("private-"), "{query}: {html}");
        assert!(!html.contains("query-results"), "{query}: {html}");
        let request = QueryExportRequest {
            argument: query.into(),
            dialect: QueryTextDialect::Tql,
            properties: vec![],
            current_page: None,
            textual_current_page: None,
            name: "Refused".into(),
            host_block_id: None,
            folder: None,
            replace: false,
            asset_budget_bytes: None,
            include_query_text: false,
            include_comments: None,
        };
        assert!(
            plan_query(&store, &store.plan_view().unwrap(), &request).is_err(),
            "{query}"
        );
    }
    store.close();
}

#[test]
fn selected_static_page_keeps_outside_references_inert() {
    let _integration_guard = crate::integration_lock();
    let (graph, _output, store) = fixture();
    fs::write(
        graph.join("pages/Public.md"),
        "public:: true\n- TODO selected [[Secret]] and #secret\n",
    )
    .unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    let request = QueryExportRequest {
        argument: "(task TODO)".into(),
        dialect: QueryTextDialect::MacroQuery,
        properties: vec![],
        current_page: None,
        textual_current_page: None,
        name: "Selected".into(),
        host_block_id: None,
        folder: None,
        replace: false,
        asset_budget_bytes: None,
        include_query_text: false,
        include_comments: None,
    };
    let plan = plan_query(&store, &store.plan_view().unwrap(), &request).unwrap();
    publish_query(&store, &request, &plan.fingerprint, &bundle()).unwrap();
    let html = fs::read_to_string(graph.join("published-queries/selected/public.html")).unwrap();
    assert!(html.contains("ref-outside"), "{html}");
    assert!(html.contains("tag tag-outside"), "{html}");
    assert!(!html.contains("href=\"secret.html\""), "{html}");
    store.close();
}

#[test]
fn live_export_artifact_cost_is_bounded_per_selected_block() {
    let _integration_guard = crate::integration_lock();
    fn bytes_under(path: &std::path::Path) -> u64 {
        fs::read_dir(path)
            .unwrap()
            .map(|entry| {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    bytes_under(&path)
                } else {
                    fs::metadata(path).unwrap().len()
                }
            })
            .sum()
    }
    let (graph, output, store) = fixture();
    for (count, name) in [(1, "one"), (60, "sixty")] {
        let source = format!("public:: true\n{}", "- TODO selected\n".repeat(count));
        fs::write(graph.join("pages/Public.md"), source).unwrap();
        store.refresh(tine_store::Depth::Stamps).unwrap();
        publish_live(&store, &output, name, false, true, &bundle()).unwrap();
        let request = QueryExportRequest {
            argument: "(task TODO)".into(),
            dialect: QueryTextDialect::MacroQuery,
            properties: vec![],
            current_page: None,
            textual_current_page: None,
            name: format!("Query {name}"),
            host_block_id: None,
            folder: None,
            replace: false,
            asset_budget_bytes: None,
            include_query_text: false,
            include_comments: None,
        };
        let plan = plan_query(&store, &store.plan_view().unwrap(), &request).unwrap();
        let receipt = publish_query(&store, &request, &plan.fingerprint, &bundle()).unwrap();
        let bytes = bytes_under(&PathBuf::from(&receipt.path));
        eprintln!(
            "query unit cost: blocks={count} bytes={bytes} files={}",
            receipt.files
        );
        assert_eq!(receipt.pages, 1);
    }
    let one = bytes_under(&output.join("one"));
    let sixty = bytes_under(&output.join("sixty"));
    let one_snap = fs::metadata(output.join("one/app/snapshot.json"))
        .unwrap()
        .len();
    let sixty_snap = fs::metadata(output.join("sixty/app/snapshot.json"))
        .unwrap()
        .len();
    eprintln!("unit cost: full 1={one} 60={sixty}; snapshot 1={one_snap} 60={sixty_snap}");
    assert!(sixty > one && sixty - one < 100_000);
    assert!(sixty_snap > one_snap && sixty_snap - one_snap < 50_000);
    store.close();
}

#[test]
#[ignore = "run with TINE_QUERY_E2E_PARENT and a built dist/ for the browser smoke"]
fn build_real_query_site_for_browser_smoke() {
    let _integration_guard = crate::integration_lock();
    let parent = PathBuf::from(std::env::var("TINE_QUERY_E2E_PARENT").unwrap());
    fs::create_dir_all(&parent).unwrap();
    let graph_path = std::env::var("TINE_QUERY_E2E_GRAPH").ok();
    let store = if let Some(path) = &graph_path {
        Store::open(&PathBuf::from(path), Default::default())
            .unwrap()
            .0
    } else {
        fixture().2
    };
    let request = QueryExportRequest {
        argument: "(task TODO)".into(),
        dialect: QueryTextDialect::MacroQuery,
        properties: vec![],
        current_page: graph_path.is_none().then(|| "Public".into()),
        textual_current_page: None,
        name: "Selected tasks".into(),
        host_block_id: None,
        folder: None,
        replace: false,
        asset_budget_bytes: None,
        include_query_text: true,
        include_comments: None,
    };
    let plan = plan_query(&store, &store.plan_view().unwrap(), &request).unwrap();
    let dist = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../dist");
    let mut built = vec![(
        "index.html".into(),
        fs::read(dist.join("index.html")).unwrap(),
    )];
    for file in fs::read_dir(dist.join("assets")).unwrap() {
        let file = file.unwrap();
        if file.file_type().unwrap().is_file() {
            built.push((
                format!("assets/{}", file.file_name().to_string_lossy()),
                fs::read(file.path()).unwrap(),
            ));
        }
    }
    let receipt = publish_query(&store, &request, &plan.fingerprint, &built).unwrap();
    println!("query browser fixture: {}", receipt.path);
    store.close();
}

/// I-22 (og C3 L02): the macro scanner and the TQL prepass sliced block text
/// at byte offsets, so a multibyte character at the probed offset panicked
/// the whole publication (`publish_live` from the CLI aborts). Every one of
/// these is ordinary text a user can type; none may abort the export.
#[test]
fn live_publication_survives_multibyte_text_at_every_probed_offset() {
    let _integration_guard = crate::integration_lock();
    let (graph, output, store) = fixture();
    fs::write(
        graph.join("pages/Public.md"),
        concat!(
            "public:: true\n",
            "- {{中文}}\n",
            "- {{中文}} {{query (task TODO)}}\n",
            "- {{ 名前 }}\n",
            "- {{ščř\n",
            "- {{query a}é}\n",
            "- {{tine-query @page ab中}}\n",
            "- {{tine-query @block žž}}\n",
            "- {{tine-query @block and #x\n  -- ab中}}\n",
            "- {{tine-query @block and #x\n  -- oř}}\n",
        ),
    )
    .unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    publish_live(&store, &output, "Multibyte", false, true, &bundle()).unwrap();
    assert!(output.join("multibyte/app/snapshot.json").is_file());
    store.close();
}

/// GH #560 (master 350efef1f): "0 pages exported" is the ordinary outcome for
/// a graph with no `public:: true` page; nothing non-public reaches the export.
#[test]
fn live_publication_of_a_graph_without_public_pages_exports_nothing() {
    let _integration_guard = crate::integration_lock();
    let (graph, output, store) = fixture();
    fs::write(graph.join("pages/Public.md"), "- alpha body\n").unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    let receipt = publish_live(&store, &output, "Nothing public", false, true, &bundle()).unwrap();
    assert_eq!(
        receipt.pages, 0,
        "publication is the public-page capability"
    );
    let mut stack = vec![output.join("nothing-public")];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let text = String::from_utf8_lossy(&fs::read(&path).unwrap()).into_owned();
                assert!(
                    !text.contains("alpha body") && !text.contains("DOING hidden"),
                    "a non-public page reached {}",
                    path.display()
                );
            }
        }
    }
    store.close();
}

#[test]
fn query_export_uses_the_graph_leaf_and_reports_missing_assets() {
    let _integration_guard = crate::integration_lock();
    let (graph, _output, store) = fixture();
    fs::write(
        graph.join("pages/Public.md"),
        "- TODO ![missing](../assets/missing.png)\n",
    )
    .unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    let request = QueryExportRequest {
        argument: "(task TODO)".into(),
        dialect: QueryTextDialect::MacroQuery,
        properties: vec![],
        current_page: None,
        textual_current_page: None,
        name: "Portable".into(),
        host_block_id: None,
        folder: None,
        replace: false,
        asset_budget_bytes: None,
        include_query_text: false,
        include_comments: None,
    };
    let plan = plan_query(&store, &store.plan_view().unwrap(), &request).unwrap();
    let receipt = publish_query(&store, &request, &plan.fingerprint, &bundle()).unwrap();
    // The receipt reports the Store's resolved root, as master does (verbatim `\\?\` form on Windows).
    assert_eq!(
        fs::canonicalize(&receipt.path).unwrap(),
        fs::canonicalize(graph.join("published-queries/portable")).unwrap(),
        "I-12: the query action commits through Store into its graph output leaf"
    );
    let wire = serde_json::to_value(&receipt).unwrap();
    assert!(
        wire["warnings"].as_array().is_some_and(|warnings| warnings
            .iter()
            .any(|w| w.as_str().unwrap().contains("missing.png"))),
        "I-4: omitted assets must be reported before a leaf is moved"
    );
    store.close();
}

#[test]
fn query_export_default_budget_accepts_assets_above_the_old_ceiling() {
    let _integration_guard = crate::integration_lock();
    let (graph, _output, store) = fixture();
    fs::create_dir_all(graph.join("assets")).unwrap();
    fs::File::create(graph.join("assets/video.mp4"))
        .unwrap()
        .set_len(33 * 1024 * 1024)
        .unwrap();
    fs::write(
        graph.join("pages/Public.md"),
        "- TODO [video](../assets/video.mp4)\n",
    )
    .unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    let request = QueryExportRequest {
        argument: "(task TODO)".into(),
        dialect: QueryTextDialect::MacroQuery,
        properties: vec![],
        current_page: None,
        textual_current_page: None,
        name: "Video".into(),
        host_block_id: None,
        folder: None,
        replace: false,
        asset_budget_bytes: None,
        include_query_text: false,
        include_comments: None,
    };
    let plan = plan_query(&store, &store.plan_view().unwrap(), &request).unwrap();
    let result = publish_query(&store, &request, &plan.fingerprint, &bundle());
    assert!(
        result.is_ok(),
        "the 1 GiB query budget replaces the fixed 32 MiB ceiling: {result:?}"
    );
    store.close();
}

#[test]
fn query_leaf_assets_survive_a_move_and_budget_refusal_leaves_old_output() {
    let _integration_guard = crate::integration_lock();
    let (graph, output, store) = fixture();
    for (path, bytes) in [
        ("left/pic.png", b"left".as_slice()),
        ("right/pic.png", b"right".as_slice()),
        ("notes.pdf", b"pdf".as_slice()),
        ("clip.ogg", b"audio".as_slice()),
        ("space name.png", b"space".as_slice()),
    ] {
        let path = graph.join("assets").join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    let text = "- TODO assets\n  ![left](../assets/left/pic.png) ![right](../assets/right/pic.png)\n  [PDF](../assets/notes.pdf) [audio](../assets/clip.ogg) ![space](../assets/space%20name.png)\n";
    fs::write(graph.join("pages/Public.md"), text).unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    let mut request = QueryExportRequest {
        argument: "(task TODO)".into(),
        dialect: QueryTextDialect::MacroQuery,
        properties: vec![],
        current_page: None,
        textual_current_page: None,
        name: "Assets".into(),
        host_block_id: None,
        folder: None,
        replace: false,
        asset_budget_bytes: None,
        include_query_text: false,
        include_comments: None,
    };
    let plan = plan_query(&store, &store.plan_view().unwrap(), &request).unwrap();
    let first = publish_query(&store, &request, &plan.fingerprint, &bundle()).unwrap();
    let old_html = fs::read(PathBuf::from(&first.path).join("public.html")).unwrap();
    assert!(first.warnings.is_empty(), "{:?}", first.warnings);
    request.replace = true;
    request.asset_budget_bytes = Some(4);
    let error = publish_query(&store, &request, &plan.fingerprint, &bundle()).unwrap_err();
    assert!(
        error
            .get_ref()
            .unwrap()
            .is::<tine_render::publish_query::AssetBudgetExceeded>(),
        "typed refusal is the UI action boundary"
    );
    assert_eq!(
        fs::read(PathBuf::from(&first.path).join("public.html")).unwrap(),
        old_html
    );
    assert!(
        !graph.join("logseq/.recycle").exists(),
        "asset budget fails before retirement"
    );
    request.asset_budget_bytes = None;
    let replacement = publish_query(&store, &request, &plan.fingerprint, &bundle()).unwrap();
    assert_eq!(
        fs::read(PathBuf::from(replacement.retired.unwrap()).join("public.html")).unwrap(),
        old_html
    );
    let separate = plan_query(&store, &store.plan_view().unwrap(), &request)
        .unwrap()
        .suggested_folder
        .unwrap();
    request.folder = Some(separate);
    request.replace = false;
    let second = publish_query(&store, &request, &plan.fingerprint, &bundle()).unwrap();
    fs::rename(&second.path, output.join("moved")).unwrap();
    for (path, expected) in [
        ("left/pic.png", "left"),
        ("right/pic.png", "right"),
        ("notes.pdf", "pdf"),
        ("clip.ogg", "audio"),
        ("space name.png", "space"),
    ] {
        assert_eq!(
            fs::read(output.join("moved/assets").join(path)).unwrap(),
            expected.as_bytes()
        );
    }
    let html = fs::read_to_string(output.join("moved/public.html")).unwrap();
    assert!(!html.contains("../assets/"));
    assert!(html.contains("assets/left/pic.png"));
    assert!(html.contains("assets/notes.pdf"));
    assert!(html.contains("assets/clip.ogg"));
    assert_eq!(
        fs::read(graph.join("pages/Public.md")).unwrap(),
        text.as_bytes()
    );
    store.close();
}

/// REG-QUERY-EXPORT-PRIVATE-PAGES (D-20261017-SD1): a query export publishes the
/// pages its query selects, minus `public:: false` pages and the exports page
/// (`tine/exports:: true`, Markdown or Org, with or without `public:: false`),
/// and the plan names what it left out. The live site drops the exports page
/// even when every page is public.
#[test]
fn query_export_leaves_out_private_pages_and_the_exports_page() {
    let _integration_guard = crate::integration_lock();
    let (graph, output, store) = fixture();
    fs::write(
        graph.join("pages/Private.md"),
        "public:: false\n- TODO private text\n",
    )
    .unwrap();
    fs::write(
        graph.join("pages/Exports.md"),
        "tine/exports:: true\n- TODO exports md\n",
    )
    .unwrap();
    fs::write(
        graph.join("pages/Org exports.org"),
        "#+tine/exports: true\n* TODO exports org\n",
    )
    .unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    let request = QueryExportRequest {
        argument: "(task TODO)".into(),
        dialect: QueryTextDialect::MacroQuery,
        properties: vec![],
        current_page: Some("Public".into()),
        textual_current_page: None,
        name: "All TODOs".into(),
        host_block_id: None,
        folder: None,
        replace: false,
        asset_budget_bytes: None,
        include_query_text: false,
        include_comments: None,
    };
    let plan = plan_query(&store, &store.plan_view().unwrap(), &request).unwrap();
    let names: Vec<_> = plan.pages.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Public"]);
    let mut left: Vec<_> = plan
        .left_out
        .iter()
        .map(|p| {
            (
                p.name.to_lowercase(),
                serde_json::to_value(p.reason).unwrap(),
            )
        })
        .collect();
    left.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        left,
        [
            ("exports".to_owned(), serde_json::json!("exportsPage")),
            ("org exports".to_owned(), serde_json::json!("exportsPage")),
            ("private".to_owned(), serde_json::json!("private")),
        ]
    );
    assert!(plan.selects_host_page, "the query's own page is exported");
    publish_query(&store, &request, &plan.fingerprint, &bundle()).unwrap();
    let text =
        fs::read_to_string(graph.join("published-queries/all-todos/app/snapshot.json")).unwrap();
    for leaked in ["private text", "exports md", "exports org"] {
        assert!(!text.contains(leaked), "{leaked} was published");
    }

    // Ticked, the export still shares only the selected public source.
    let ticked = QueryExportRequest {
        include_query_text: true,
        include_comments: None,
        replace: true,
        ..request.clone()
    };
    let plan = plan_query(&store, &store.plan_view().unwrap(), &ticked).unwrap();
    assert_eq!(plan.row_count, 4, "the review counts source graph results");
    publish_query(&store, &ticked, &plan.fingerprint, &bundle()).unwrap();
    let text =
        fs::read_to_string(graph.join("published-queries/all-todos/app/snapshot.json")).unwrap();
    assert!(text.contains("(task TODO)"));
    for leaked in ["private text", "exports md", "exports org"] {
        assert!(
            !text.contains(leaked),
            "{leaked} was published with the query text"
        );
    }

    let site = publish_live(&store, &output, "All public", true, true, &bundle()).unwrap();
    let snapshot =
        fs::read_to_string(std::path::Path::new(&site.path).join("app/snapshot.json")).unwrap();
    assert!(!snapshot.contains("exports md") && !snapshot.contains("exports org"));
    assert!(snapshot.contains("TODO selected"));
    store.close();
}

#[test]
fn query_export_refuses_when_every_selected_page_is_left_out() {
    let _integration_guard = crate::integration_lock();
    let (graph, _output, store) = fixture();
    fs::write(
        graph.join("pages/Private.md"),
        "public:: false\n- DONE only private\n",
    )
    .unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    let request = QueryExportRequest {
        argument: "(task DONE)".into(),
        dialect: QueryTextDialect::MacroQuery,
        properties: vec![],
        current_page: None,
        textual_current_page: None,
        name: "Done".into(),
        host_block_id: None,
        folder: None,
        replace: false,
        asset_budget_bytes: None,
        include_query_text: false,
        include_comments: None,
    };
    let error = plan_query(&store, &store.plan_view().unwrap(), &request).unwrap_err();
    assert!(error.to_string().contains("private"), "{error}");
    store.close();
}
