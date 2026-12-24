//! The app exports a live site in two calls: the sheets to compute, then the
//! publish that brings them. Together they read every file once.
use std::fs;
use std::io::Write;
use tine_base::cost_counters;
use tine_render::publish::{sheet_export_inputs, SheetScope};
use tine_render::publish_query::{publish_live, publish_live_with_sheets};
use tine_store::{Depth, Store};

const PAGES: u64 = 12;

/// Files read only to compare their bytes while `run` ran.
fn compared(run: impl FnOnce()) -> u64 {
    cost_counters::reset();
    run();
    cost_counters::snapshot().hash_reads
}

#[test]
fn a_live_export_reads_every_file_once_and_carries_a_delivered_change() {
    let _integration_guard = crate::exclusive_integration_lock();
    let base = crate::test_support::fresh_dir("tine-live-cost-");
    let (graph, out) = (base.join("graph"), base.join("output"));
    for dir in [&graph.join("pages"), &graph.join("journals"), &out] {
        fs::create_dir_all(dir).unwrap();
    }
    // Old enough that an unchanged stamp is believed.
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
    for page in 0..PAGES {
        let mut file = fs::File::create(graph.join(format!("pages/P{page}.md"))).unwrap();
        file.write_all(b"- before\n").unwrap();
        file.set_modified(old).unwrap();
    }
    let store = Store::open(&graph, Default::default()).unwrap().0;
    store.whole_graph().unwrap();
    let bundle = [(
        "index.html".to_owned(),
        b"<!doctype html><html><head></head><body></body></html>".to_vec(),
    )];
    let sheets = || {
        let live = SheetScope::Live {
            all_pages: true,
            include_comments: None,
        };
        assert!(sheet_export_inputs(&store, None, Some(&live))
            .unwrap()
            .is_empty());
    };

    let app = compared(|| {
        sheets();
        publish_live_with_sheets(&store, &out, "App", true, true, &bundle, Vec::new(), None)
            .unwrap();
    });
    let command_line = compared(|| {
        publish_live(&store, &out, "Cli", true, true, &bundle).unwrap();
    });
    assert_eq!((app, command_line), (PAGES, PAGES));

    sheets();
    fs::write(graph.join("pages/P3.md"), "- changed between the calls\n").unwrap();
    store.refresh(Depth::Stamps).unwrap();
    publish_live_with_sheets(
        &store,
        &out,
        "Changed",
        true,
        true,
        &bundle,
        Vec::new(),
        None,
    )
    .unwrap();
    let snapshot = fs::read_to_string(out.join("changed/app/snapshot.json")).unwrap();
    assert!(snapshot.contains("changed between the calls"));
    store.close();
}
