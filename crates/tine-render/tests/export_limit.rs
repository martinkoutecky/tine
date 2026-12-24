//! #1098: every export holds attachments to one limit, and a refusal names the
//! file, its size, the limit and how to change it.
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use tine_query::wire_parse::QueryTextDialect;
use tine_render::publish_query::{
    plan_query, publish_live, publish_live_home, publish_query, publish_static,
    query_request_on_page, AssetBudgetExceeded, QueryExportRequest,
};
use tine_store::Store;

/// The reporter's three scans, in the order an export copies them.
const SCANS: [(&str, u64); 3] = [
    ("a.pdf", 764_558),
    ("b.pdf", 22_653_650),
    ("c.pdf", 14_880_988),
];
const MIB: u64 = 1024 * 1024;

fn fixture(files: &[(&str, u64)]) -> (PathBuf, Store) {
    let base = crate::test_support::fresh_dir("tine-export-limit-");
    let graph = base.join("graph");
    for dir in ["pages", "journals", "assets"] {
        fs::create_dir_all(graph.join(dir)).unwrap();
    }
    fs::create_dir_all(base.join("output")).unwrap();
    let mut page = String::from("public:: true\n- TODO scans\n");
    for (name, len) in files {
        fs::File::create(graph.join("assets").join(name))
            .unwrap()
            .set_len(*len)
            .unwrap();
        page.push_str(&format!("- ![f](../assets/{name})\n"));
    }
    fs::write(graph.join("pages/Scans.md"), page).unwrap();
    let store = Store::open(&graph, Default::default()).unwrap().0;
    (base, store)
}

fn bundle() -> Vec<(String, Vec<u8>)> {
    vec![(
        "index.html".into(),
        b"<html><head></head><body></body></html>".to_vec(),
    )]
}

fn request() -> QueryExportRequest {
    QueryExportRequest {
        argument: "(task TODO)".into(),
        dialect: QueryTextDialect::MacroQuery,
        properties: vec![],
        current_page: None,
        textual_current_page: None,
        name: "Scans".into(),
        host_block_id: None,
        folder: None,
        replace: false,
        asset_budget_bytes: None,
        include_query_text: false,
        include_comments: None,
    }
}

fn tree(dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.insert(path.clone(), Vec::new());
            tree(&path, out);
        } else {
            out.insert(path.clone(), fs::read(&path).unwrap());
        }
    }
}

fn bytes_under(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    tree(dir, &mut out);
    out
}

fn assert_says_all(error: std::io::Error) {
    assert!(error.get_ref().unwrap().is::<AssetBudgetExceeded>());
    let text = error.to_string();
    for part in [
        "assets/c.pdf",
        "(14.2 MiB)",
        "may copy 30 MiB",
        "already take 22.3 MiB",
        "\"Export attachment size limit\" in Settings → Graph",
        "--attachment-limit-mib",
    ] {
        assert!(text.contains(part), "missing {part}: {text}");
    }
}

#[test]
fn scans_over_32_mib_export_with_the_default_limit() {
    let _integration_guard = crate::integration_lock();
    let (base, store) = fixture(&SCANS);
    let out = base.join("output");
    let stat = publish_static(&store, &out, "static", true, true, None).unwrap();
    let live = publish_live(&store, &out, "live", true, true, &bundle()).unwrap();
    for receipt in [stat, live] {
        for (name, len) in SCANS {
            let copy = Path::new(&receipt.path).join("assets").join(name);
            assert_eq!(fs::metadata(copy).unwrap().len(), len);
        }
    }
}

#[test]
fn attachments_are_not_charged_to_the_rendered_output_cap() {
    let _integration_guard = crate::integration_lock();
    let (base, store) = fixture(&[("big.pdf", 129 * MIB)]);
    publish_static(&store, &base.join("output"), "big", true, true, None).unwrap();
}

#[test]
fn a_refused_export_names_the_file_and_changes_nothing() {
    let _integration_guard = crate::integration_lock();
    let (base, store) = fixture(&SCANS);
    let out = base.join("output");
    let limit = Some(30 * MIB);
    publish_static(&store, &out, "static", true, true, None).unwrap();
    let plan = plan_query(&store, &store.plan_view().unwrap(), &request()).unwrap();
    let first = publish_query(&store, &request(), &plan.fingerprint, &bundle()).unwrap();
    let before = (bytes_under(&out), bytes_under(Path::new(&first.path)));

    assert_says_all(
        publish_static(&store, &out, "static", true, true, limit).expect_err("static over limit"),
    );
    assert_says_all(
        publish_live_home(&store, &out, "live", true, true, None, &bundle(), limit)
            .expect_err("live over limit"),
    );
    let mut replace = request();
    replace.replace = true;
    replace.asset_budget_bytes = limit;
    assert_says_all(
        publish_query(&store, &replace, &plan.fingerprint, &bundle())
            .expect_err("query over limit"),
    );
    assert!(before == (bytes_under(&out), bytes_under(Path::new(&first.path))));
}

#[test]
fn a_page_too_large_to_read_is_named_where_the_export_stops() {
    let _integration_guard = crate::integration_lock();
    let (base, store) = fixture(&[]);
    store.close();
    fs::File::create(base.join("graph/pages/Huge.md"))
        .unwrap()
        .set_len(64 * MIB + 1)
        .unwrap();
    let store = Store::open(&base.join("graph"), Default::default())
        .unwrap()
        .0;
    let id = "pages/Huge.md".to_string().into();
    let error = query_request_on_page(&store.plan_view().unwrap(), &id, None, false)
        .map(|_| ())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("pages/Huge.md") && error.contains("64 MiB"),
        "{error}"
    );
}
