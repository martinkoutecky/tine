//! The selection outputs (query review, confirm, quick share, the uuid query
//! source) read the disk after one stat walk: another program's save that the
//! watcher has not yet published is in what they put out.
use std::fs;
use std::path::{Path, PathBuf};
use tine_query::wire_parse::QueryTextDialect;
use tine_render::publish_query::{
    plan_query, publish_query_at, query_request_by_uuid, QueryExportRequest,
};
use tine_render::quick_share;
use tine_store::{OpenOptions, Store, WatchMode};

const UUID: &str = "6512aaaa-0000-4000-8000-000000000001";

/// A Poll-mode graph with `Seen.md` published, whose watcher never runs, so a
/// later write stays ahead of the published view until something walks.
fn graph() -> (tempfile::TempDir, PathBuf, Store) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("g");
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::write(root.join("pages/Seen.md"), "kind:: zqx\n\n- old body\n").unwrap();
    let options = OpenOptions {
        watch: WatchMode::Poll,
        ..Default::default()
    };
    let store = Store::open(&root, options).unwrap().0;
    store.view(tine_store::Purpose::Lookup).unwrap();
    store.stop_watcher_for_tests();
    (tmp, root, store)
}

fn request(name: &str) -> QueryExportRequest {
    QueryExportRequest {
        argument: "(page-property kind zqx)".into(),
        dialect: QueryTextDialect::MacroQuery,
        properties: vec![],
        current_page: None,
        textual_current_page: None,
        name: name.into(),
        host_block_id: None,
        folder: None,
        replace: false,
        asset_budget_bytes: None,
        include_query_text: false,
        include_comments: None,
    }
}

fn bundle() -> Vec<(String, Vec<u8>)> {
    vec![(
        "index.html".into(),
        b"<!doctype html><html><head></head><body></body></html>".to_vec(),
    )]
}

fn tree_contains(dir: &Path, needle: &str) -> bool {
    fs::read_dir(dir).unwrap().flatten().any(|entry| {
        let path = entry.path();
        if path.is_dir() {
            tree_contains(&path, needle)
        } else {
            let bytes = fs::read(&path).unwrap();
            bytes.windows(needle.len()).any(|w| w == needle.as_bytes())
        }
    })
}

#[test]
fn review_lists_a_page_saved_on_disk_and_not_yet_published() {
    let _guard = crate::integration_lock();
    let (_tmp, root, store) = graph();
    fs::write(root.join("pages/Late.md"), "kind:: zqx\n\n- late body\n").unwrap();
    let plan = plan_query(&store, &store.plan_view().unwrap(), &request("Review")).unwrap();
    let mut names: Vec<_> = plan.pages.iter().map(|page| page.name.as_str()).collect();
    names.sort();
    assert_eq!(names, ["Late", "Seen"]);
}

#[test]
fn confirm_after_a_disk_edit_asks_for_a_fresh_review_then_publishes_the_edit() {
    let _guard = crate::integration_lock();
    let (_tmp, root, store) = graph();
    let request = request("Confirm");
    let reviewed = plan_query(&store, &store.plan_view().unwrap(), &request).unwrap();
    fs::write(
        root.join("pages/Seen.md"),
        "kind:: zqx\n\n- new body, longer\n",
    )
    .unwrap();
    let refused = publish_query_at(&store, &request, &reviewed.fingerprint, &bundle(), 0)
        .unwrap_err()
        .to_string();
    assert!(
        refused.contains("query export changed; review it again"),
        "{refused}"
    );
    assert!(!Path::new(&reviewed.path).exists(), "no output folder");
    let fresh = plan_query(&store, &store.plan_view().unwrap(), &request).unwrap();
    let receipt = publish_query_at(&store, &request, &fresh.fingerprint, &bundle(), 0).unwrap();
    assert!(tree_contains(Path::new(&receipt.path), "new body, longer"));
    assert!(!tree_contains(Path::new(&receipt.path), "old body"));
}

#[test]
fn quick_share_carries_the_text_saved_on_disk() {
    let _guard = crate::integration_lock();
    let (_tmp, root, store) = graph();
    fs::write(
        root.join("pages/Seen.md"),
        "kind:: zqx\n\n- new body, longer\n",
    )
    .unwrap();
    let prepared = quick_share::prepare(&store, &request("Share"), "2026-11-29T00:00:00Z").unwrap();
    let doc = quick_share::gunzip_bounded(&prepared.payload).unwrap();
    let has = |needle: &str| doc.windows(needle.len()).any(|w| w == needle.as_bytes());
    assert!(has("new body, longer"));
    assert!(!has("old body"));
}

#[test]
fn uuid_source_finds_a_query_block_saved_on_disk_and_not_yet_published() {
    let _guard = crate::integration_lock();
    let (_tmp, root, store) = graph();
    fs::write(
        root.join("pages/Late.md"),
        format!("- {{{{query (task TODO)}}}}\n  id:: {UUID}\n"),
    )
    .unwrap();
    let request = query_request_by_uuid(&store.plan_view().unwrap(), UUID, None, false).unwrap();
    assert_eq!(request.current_page.as_deref(), Some("Late"));
}
