//! An export's memory does not grow with the sum of its attachments. Each export
//! runs in a process of its own, so that its peak is its own.
use std::fs;
use std::path::Path;
use std::process::Command;
use tine_query::wire_parse::QueryTextDialect;
use tine_render::publish_query::{
    plan_query, publish_live, publish_query, publish_static, QueryExportRequest,
};
use tine_store::Store;

const CHILD: &str = "TINE_EXPORT_MEMORY_CHILD";
const MIB: u64 = 1024 * 1024;
const FILE: u64 = 64 * MIB;
const FILES: u64 = 3;

/// Export `graph` the way `kind` says and print this process's peak in KiB.
fn export(graph: &Path, out: &Path, kind: &str) {
    let store = Store::open(graph, Default::default()).unwrap().0;
    let bundle = vec![(
        "index.html".to_string(),
        b"<html><head></head><body></body></html>".to_vec(),
    )];
    let receipt = match kind {
        "static" => publish_static(&store, out, "static", true, true, None).unwrap(),
        "live" => publish_live(&store, out, "live", true, true, &bundle).unwrap(),
        _ => {
            let request = QueryExportRequest {
                argument: "(task TODO)".into(),
                dialect: QueryTextDialect::MacroQuery,
                properties: vec![],
                current_page: None,
                textual_current_page: None,
                name: "Scans".into(),
                host_block_id: None,
                folder: None,
                replace: true,
                asset_budget_bytes: None,
                include_query_text: false,
                include_comments: None,
            };
            let plan = plan_query(&store, &store.plan_view().unwrap(), &request).unwrap();
            publish_query(&store, &request, &plan.fingerprint, &bundle).unwrap()
        }
    };
    let assets = Path::new(&receipt.path).join("assets");
    for n in 0..FILES {
        let copy = fs::metadata(assets.join(format!("f{n}.pdf")));
        assert_eq!(
            copy.ok().map(|m| m.len()),
            with_assets(graph).then_some(FILE)
        );
    }
    let status = fs::read_to_string("/proc/self/status").unwrap();
    let peak = status.lines().find(|l| l.starts_with("VmHWM")).unwrap();
    println!("PEAK {}", peak.split_whitespace().nth(1).unwrap());
}

fn with_assets(graph: &Path) -> bool {
    graph.join("assets/f0.pdf").exists()
}

fn peak_kib(base: &Path, graph: &str, kind: &str) -> u64 {
    let child = Command::new(tine_store::test_binary::own_test_binary())
        .args([
            "export_memory::attachments_do_not_add_to_export_memory",
            "--exact",
            "--nocapture",
        ])
        .env(CHILD, kind)
        .env("TINE_EXPORT_MEMORY_DIR", base.join(graph))
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&child.stdout);
    assert!(child.status.success(), "{kind} {graph}: {text}");
    let (_, rest) = text.split_once("PEAK ").expect("the child exported");
    rest.split_whitespace().next().unwrap().parse().unwrap()
}

#[test]
fn attachments_do_not_add_to_export_memory() {
    if let Ok(kind) = std::env::var(CHILD) {
        let dir = std::path::PathBuf::from(std::env::var_os("TINE_EXPORT_MEMORY_DIR").unwrap());
        return export(&dir.join("graph"), &dir.join("output"), &kind);
    }
    let _integration_guard = crate::integration_lock();
    let base = crate::test_support::fresh_dir("tine-export-memory-");
    for (name, present) in [("with", true), ("without", false)] {
        let graph = base.join(name).join("graph");
        for dir in ["pages", "journals", "assets"] {
            fs::create_dir_all(graph.join(dir)).unwrap();
        }
        fs::create_dir_all(base.join(name).join("output")).unwrap();
        let mut page = String::from("public:: true\n- TODO scans\n");
        for n in 0..FILES {
            if present {
                fs::File::create(graph.join(format!("assets/f{n}.pdf")))
                    .unwrap()
                    .set_len(FILE)
                    .unwrap();
            }
            page.push_str(&format!("- ![f](../assets/f{n}.pdf)\n"));
        }
        fs::write(graph.join("pages/Scans.md"), page).unwrap();
    }
    for kind in ["static", "live", "query"] {
        let without = peak_kib(&base, "without", kind);
        let with = peak_kib(&base, "with", kind);
        assert!(
            with < without + 16 * 1024,
            "{kind}: {with} KiB with {} MiB of attachments, {without} KiB without",
            FILES * FILE / MIB
        );
    }
}
