use super::*;

const QUERY_ID: &str = "ad674ffe-93e3-4cbf-873e-548d83f69b0f";
static EXPORT_TEST: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn query_graph() -> Graph {
    Graph::seeded(
        tine_store::WatchMode::Poll,
        &[
            (
                "pages/Query.md",
                &format!("- {{{{query (task TODO)}}}}\n  id:: {QUERY_ID}\n"),
            ),
            ("pages/Selected.md", "- TODO selected\n"),
        ],
    )
}

fn output_files(path: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    fn collect(root: &Path, dir: &Path, files: &mut std::collections::BTreeMap<PathBuf, Vec<u8>>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                collect(root, &path, files);
            } else {
                files.insert(
                    path.strip_prefix(root).unwrap().to_owned(),
                    std::fs::read(path).unwrap(),
                );
            }
        }
    }
    let mut files = Default::default();
    collect(path, path, &mut files);
    files
}

#[test]
fn warm_owner_query_export_matches_shared_publisher_without_source_reopen() {
    let _guard = EXPORT_TEST.lock().unwrap();
    let graph = query_graph();
    graph.store.stop_watcher_for_tests();
    let args = || tine_owner::query_export::Args {
        source: tine_owner::query_export::Source::Uuid {
            uuid: QUERY_ID.into(),
        },
        name: Some("Review".into()),
        force: false,
        no_comments: false,
        epoch: 0,
        asset_budget_bytes: None,
    };
    // Freeze the old path's shared publisher output before using the socket.
    let expected =
        tine_owner::query_export::publish(&graph.store, args(), &crate::cli::bundle()).unwrap();
    let expected_files = output_files(Path::new(&expected.path));
    let slot = Arc::new(graph.slot());
    let gate = Gate::new();
    let _endpoint = Endpoint::bind(
        &graph.paths().socket,
        hello(&graph.root, "app"),
        gate.clone(),
        Arc::new(Owner(slot)),
    )
    .unwrap();
    let mut conn = graph.connect();
    assert_eq!(
        code(conn.call("query.export", json!({"uuid":QUERY_ID,"force":"invalid"}))),
        "bad-args"
    );
    tine_base::cost_counters::take_query_export_work(&graph.root);
    tine_base::cost_counters::take_query_uuid_blocks(QUERY_ID);
    let receipt = conn
        .call(
            "query.export",
            json!({"uuid":QUERY_ID, "name":"Review", "force":true, "epoch":0}),
        )
        .unwrap();
    assert_eq!(receipt["pages"], 1);
    assert_eq!(
        output_files(Path::new(receipt["path"].as_str().unwrap())),
        expected_files
    );
    assert_eq!(
        tine_base::cost_counters::take_query_export_work(&graph.root).opens,
        0
    );
    assert_eq!(
        tine_base::cost_counters::take_query_uuid_blocks(QUERY_ID),
        (1, 0)
    );
    let refused = conn.call(
        "query.export",
        json!({"uuid":QUERY_ID, "name":"Review", "force":false, "epoch":0}),
    );
    match refused {
        Err(Failure::Owner(body)) => assert!(body.message.contains("use --force")),
        other => panic!("{other:?}"),
    }
    gate.pause();
    assert_eq!(
        code(conn.call(
            "query.export",
            json!({"uuid":QUERY_ID,"force":true,"epoch":0})
        )),
        "busy"
    );
}

#[test]
fn query_export_source_bytes_match_dialog() {
    let _guard = EXPORT_TEST.lock().unwrap();
    let graph = query_graph();
    graph.store.stop_watcher_for_tests();
    // The dialog passes the parsed macro argument and its host context to
    // this publisher; freeze its clock to compare every output byte.
    let host_id = graph
        .store
        .whole_graph()
        .unwrap()
        .corpus(Some("Query"), true)
        .pages[0]
        .document
        .roots[0]
        .uuid
        .to_string();
    let request = tine_render::publish_query::QueryExportRequest {
        argument: "(task TODO)".into(),
        dialect: tine_query::wire_parse::QueryTextDialect::MacroQuery,
        properties: vec![],
        current_page: Some("Query".into()),
        textual_current_page: None,
        host_block_id: Some(host_id),
        name: "Review".into(),
        folder: None,
        replace: false,
        asset_budget_bytes: None,
        include_query_text: false,
        include_comments: None,
    };
    let plan = tine_render::publish_query::plan_query(
        &graph.store,
        &graph.store.plan_view().unwrap(),
        &request,
    )
    .unwrap();
    let expected = tine_render::publish_query::publish_query_at(
        &graph.store,
        &request,
        &plan.fingerprint,
        &crate::cli::bundle(),
        0,
    )
    .unwrap();
    let expected_files = output_files(Path::new(&expected.path));
    let (_endpoint, _gate) = endpoint(&graph, Arc::new(graph.slot()));
    let mut conn = graph.connect();
    for mut source in [
        json!({"uuid":QUERY_ID}),
        json!({"query":"(task TODO)"}),
        json!({"page":"qUeRy"}),
    ] {
        source["name"] = json!("Review");
        source["force"] = json!(true);
        source["epoch"] = json!(0);
        tine_base::cost_counters::take_query_export_work(&graph.root);
        let receipt = conn.call("query.export", source).unwrap();
        assert_eq!(receipt["pages"], 1);
        assert_eq!(
            output_files(Path::new(receipt["path"].as_str().unwrap())),
            expected_files
        );
        assert!(Path::new(receipt["retired"].as_str().unwrap()).is_dir());
        assert_eq!(
            tine_base::cost_counters::take_query_export_work(&graph.root).opens,
            0
        );
    }
}

#[test]
fn cold_store_owner_query_export_loads_once() {
    let _guard = EXPORT_TEST.lock().unwrap();
    let graph = query_graph();
    graph.store.close();
    tine_base::cost_counters::take_query_export_work(&graph.root);
    let store = Arc::new(Store::open(&graph.root, Default::default()).unwrap().0);
    let mut slot = GraphSlot::new(store, graph.root.clone());
    *slot.host.get_mut().unwrap() =
        PageHostSlot::Running(PageHost::start_for_tests(&slot.store, &graph.app_data).unwrap());
    let (_endpoint, _gate) = endpoint(&graph, Arc::new(slot));
    let mut conn = graph.connect();
    let receipt = conn
        .call(
            "query.export",
            json!({"uuid":QUERY_ID,"force":false,"epoch":86400}),
        )
        .unwrap();
    assert_eq!(receipt["pages"], 1);
    // The invoking CLI's clock stamps the output, not the owner's own
    // environment or time (review hold 4aa451d71: `SOURCE_DATE_EPOCH=… tine
    // export query` against a running owner).
    let snapshot: serde_json::Value = serde_json::from_slice(
        &std::fs::read(Path::new(receipt["path"].as_str().unwrap()).join("app/snapshot.json"))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(snapshot["exported_at"], "1970-01-02T00:00:00Z");
    assert_eq!(
        tine_base::cost_counters::take_query_export_work(&graph.root).opens,
        1
    );
}

#[test]
fn page_source_exports_a_page_saved_on_disk_and_not_yet_published() {
    let _guard = EXPORT_TEST.lock().unwrap();
    let graph = query_graph();
    graph.store.view(tine_store::Purpose::Lookup).unwrap();
    graph.store.stop_watcher_for_tests();
    std::fs::write(
        graph.root.join("pages/Late.md"),
        "- {{query (task TODO)}}\n",
    )
    .unwrap();
    let args = tine_owner::query_export::Args {
        source: tine_owner::query_export::Source::Page {
            page: "Late".into(),
        },
        name: Some("Late review".into()),
        force: false,
        no_comments: false,
        epoch: 0,
        asset_budget_bytes: None,
    };
    let receipt =
        tine_owner::query_export::publish(&graph.store, args, &crate::cli::bundle()).unwrap();
    assert_eq!(receipt.pages, 1);
}
