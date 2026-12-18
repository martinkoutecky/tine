use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::*;

fn corpora_root() -> PathBuf {
    if let Ok(dir) = std::env::var("TINE_CORPORA_ROOT") {
        return PathBuf::from(dir);
    }
    let mut cur = Path::new(env!("CARGO_MANIFEST_DIR"));
    while let Some(parent) = cur.parent() {
        if parent.join("lsdoc/bench/corpus/logseq-docs").is_dir() {
            return parent.to_path_buf();
        }
        cur = parent;
    }
    panic!("set TINE_CORPORA_ROOT to the directory holding lsdoc/ and tine-probe-graphs-owner3b/");
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn harness_test_binary() -> PathBuf {
    PathBuf::from("/proc/self/exe")
}

#[cfg(any(target_os = "macos", target_os = "ios", target_os = "windows"))]
fn harness_test_binary() -> PathBuf {
    std::env::args_os()
        .next()
        .map(PathBuf::from)
        .expect("test binary path")
}

fn call_json(f: impl FnOnce() -> Result<String, JsValue>) -> String {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(Ok(raw)) => {
            let v: Value = serde_json::from_str(&raw).expect("valid json");
            if let Some(reason) = v
                .get("refused")
                .and_then(|r| r.get("reason"))
                .and_then(|r| r.as_str())
            {
                format!("refused:{reason}")
            } else if let Some(del) = v.get("deleted") {
                if del.is_null() {
                    "deleted:null".to_owned()
                } else {
                    "deleted".to_owned()
                }
            } else {
                raw
            }
        }
        Ok(Err(_)) | Err(_) => "threw".to_owned(),
    }
}

fn run_browser_doors_for_file(
    cases: &mut BTreeMap<String, Value>,
    prefix: &str,
    rel: &str,
    name: &str,
    journal: bool,
    bytes: &[u8],
    extra_files: &[(&str, &[u8])],
    editable: bool,
) {
    let make_files = || -> Vec<(String, Vec<u8>)> {
        let mut v: Vec<(String, Vec<u8>)> = extra_files
            .iter()
            .map(|(k, b)| ((*k).to_owned(), b.to_vec()))
            .collect();
        v.push((rel.to_owned(), bytes.to_vec()));
        v
    };

    // browser_page
    {
        let mut g = open(make_files(), None, editable).unwrap();
        let outcome = call_json(|| g.delete_page_json(name, journal, Some(rel.to_owned())));
        let kept = g.view.page(&PageId::from(rel)).is_some();
        cases.insert(
            format!("{prefix}::browser_page"),
            json!({ "outcome": outcome, "kept": kept }),
        );
    }

    // browser_file
    {
        let mut g = open(make_files(), None, editable).unwrap();
        let ver = g.version(rel);
        let outcome = call_json(|| g.delete_file_json(rel, ver));
        let kept = g.view.page(&PageId::from(rel)).is_some();
        cases.insert(
            format!("{prefix}::browser_file"),
            json!({ "outcome": outcome, "kept": kept }),
        );
    }
}

fn run_once() -> Value {
    let mut cases: BTreeMap<String, Value> = BTreeMap::new();

    // A1: Editable .md
    run_browser_doors_for_file(
        &mut cases,
        "A1_editable_md",
        "pages/note.md",
        "note",
        false,
        b"- note\n",
        &[],
        true,
    );

    let corpora = corpora_root();
    // A2: Editable .org (real kitchen-sink/pages/org-sink.org)
    let org_sink =
        std::fs::read(corpora.join("tine-probe-graphs-owner3b/kitchen-sink/pages/org-sink.org"))
            .expect("org-sink.org");
    run_browser_doors_for_file(
        &mut cases,
        "A2_editable_org",
        "pages/org-sink.org",
        "org-sink",
        false,
        &org_sink,
        &[],
        true,
    );

    // A3a-d: All 4 real logseq-docs read-only .org files
    let logseq_docs = corpora.join("lsdoc/bench/corpus/logseq-docs");
    for (id, rel, name, journal) in [
        ("A3a_logseq_docs_about_org", "pages/about.org", "about", false),
        (
            "A3b_logseq_docs_changelog_org",
            "pages/Changelog_2020.org",
            "Changelog 2020",
            false,
        ),
        (
            "A3c_logseq_docs_2020_10_08_org",
            "journals/2020_10_08.org",
            "Oct 8th, 2020",
            true,
        ),
        (
            "A3d_logseq_docs_2020_10_27_org",
            "journals/2020_10_27.org",
            "Oct 27th, 2020",
            true,
        ),
    ] {
        let bytes = std::fs::read(logseq_docs.join(rel)).expect(rel);
        run_browser_doors_for_file(&mut cases, id, rel, name, journal, &bytes, &[], true);
    }

    // A3e: Real worg/archive/fireforg.org
    let fireforg = std::fs::read(corpora.join("lsdoc/bench/corpus/worg/archive/fireforg.org"))
        .expect("fireforg.org");
    run_browser_doors_for_file(
        &mut cases,
        "A3e_worg_fireforg_org",
        "pages/fireforg.org",
        "Fireforg, a Firefox extension for org interaction (EXPERIMENTAL)",
        false,
        &fireforg,
        &[],
        true,
    );

    // A4: Unreadable config.edn (non-UTF-8 and .config.edn.icloud)
    run_browser_doors_for_file(
        &mut cases,
        "A4_bad_config_non_utf8",
        "pages/keep.md",
        "keep",
        false,
        b"- keep\n",
        &[("logseq/config.edn", b"\xff\xfe")],
        true,
    );
    {
        let g = open(
            vec![
                ("logseq/config.edn".into(), b"\xff\xfe".to_vec()),
                ("pages/keep.md".into(), b"- keep\n".to_vec()),
            ],
            None,
            true,
        )
        .unwrap();
        cases.insert(
            "A4_bad_config_non_utf8::view_page_read_only".to_owned(),
            json!({ "outcome": g.view.page_read_only(&PageId::from("pages/keep.md")), "kept": true }),
        );
    }
    run_browser_doors_for_file(
        &mut cases,
        "A4_bad_config_icloud",
        "pages/keep.md",
        "keep",
        false,
        b"- keep\n",
        &[("logseq/.config.edn.icloud", b"")],
        true,
    );

    // A5: Bundled Guide with NO user copy
    for (tag, guide_name) in [
        ("A5_guide_no_copy_display", "Tine-guide/Tine Guide"),
        ("A5_guide_no_copy_upper", "TINE-GUIDE/Tine Guide"),
    ] {
        let mut g = open(vec![("pages/note.md".into(), b"- note\n".to_vec())], None, true).unwrap();
        let outcome = call_json(|| g.delete_page_json(guide_name, false, None));
        cases.insert(
            format!("{tag}::browser_page_none"),
            json!({ "outcome": outcome, "kept": true }),
        );
    }

    // A6a & A6c: Bundled Guide spellings WITH copied pages/tine-guide%2FTine Guide.md
    let copy_rel = "pages/tine-guide%2FTine Guide.md";
    let copy_bytes = b"title:: tine-guide/Tine Guide\n- user copy\n";
    for (tag, guide_name) in [
        ("A6a_guide_over_copy", "Tine-guide/Tine Guide"),
        ("A6c_guide_upper_over_copy", "TINE-GUIDE/Tine Guide"),
        ("A6c_guide_mixed_over_copy", "Tine-Guide/Tine Guide"),
    ] {
        for (exp_tag, exp) in [("none", None), ("some", Some(copy_rel.to_owned()))] {
            let mut g = open(
                vec![(copy_rel.to_owned(), copy_bytes.to_vec())],
                None,
                true,
            )
            .unwrap();
            let outcome = call_json(|| g.delete_page_json(guide_name, false, exp));
            let kept = g.view.page(&PageId::from(copy_rel)).is_some();
            cases.insert(
                format!("{tag}::browser_page_{exp_tag}"),
                json!({ "outcome": outcome, "kept": kept }),
            );
        }
    }

    // A6d (N1): User's own page Tine-Guide/notes (refused by name, deletable by exact file)
    run_browser_doors_for_file(
        &mut cases,
        "A6d_user_guide_prefix_page",
        "pages/Tine-Guide%2Fnotes.md",
        "Tine-Guide/notes",
        false,
        b"- user notes\n",
        &[],
        true,
    );

    // A6b: User's own copy deleted as `tine-guide/Tine Guide` and by exact file
    run_browser_doors_for_file(
        &mut cases,
        "A6b_user_copy_own_name",
        copy_rel,
        "tine-guide/Tine Guide",
        false,
        copy_bytes,
        &[],
        true,
    );

    // A10: Non-editable browser view (run in a child process because on develop
    // `replace_files` returns Err -> `js_error` -> non-unwinding wasm-bindgen stub abort).
    {
        let exe = harness_test_binary();
        let output = std::process::Command::new(exe)
            .args([
                "browser_graph::delete_refusal_harness::probe_a10_non_editable_view",
                "--exact",
                "--ignored",
                "--nocapture",
            ])
            .output()
            .expect("spawn A10 child probe");
        let stdout = String::from_utf8_lossy(&output.stdout);
        let outcome = if output.status.success() {
            stdout
                .lines()
                .find_map(|l| l.strip_prefix("A10_OUTCOME="))
                .unwrap_or("unknown")
                .to_owned()
        } else {
            "threw".to_owned()
        };
        let kept = if output.status.success() {
            stdout
                .lines()
                .find_map(|l| l.strip_prefix("A10_KEPT="))
                .map(|v| v == "true")
                .unwrap_or(true)
        } else {
            true
        };
        cases.insert(
            "A10_non_editable_view::browser_file".to_owned(),
            json!({ "outcome": outcome, "kept": kept }),
        );
    }

    // A11: Non-UTF-8 .org and .md in browser (unindexed -> not-admitted)
    for (tag, rel, bytes) in [
        ("A11_non_utf8_org", "pages/bad.org", b"* \xff\xfe\n".as_slice()),
        ("A11_non_utf8_md", "pages/bad.md", b"- \xff\xfe\n".as_slice()),
    ] {
        let mut g = open(vec![(rel.to_owned(), bytes.to_vec())], None, true).unwrap();
        let ver = g.version(rel);
        let outcome = call_json(|| g.delete_file_json(rel, ver));
        cases.insert(
            format!("{tag}::browser_file"),
            json!({ "outcome": outcome, "kept": true }),
        );
    }

    json!({ "cases": cases })
}

#[test]
#[ignore]
fn probe_a10_non_editable_view() {
    let mut g = open(vec![("pages/note.md".into(), b"- keep\n".to_vec())], None, false).unwrap();
    let ver = g.version("pages/note.md");
    let outcome = call_json(|| g.delete_file_json("pages/note.md", ver));
    let kept = g.view.page(&PageId::from("pages/note.md")).is_some();
    println!("A10_OUTCOME={outcome}");
    println!("A10_KEPT={kept}");
}

#[test]
#[ignore]
fn run_browser_delete_refusal_harness() {
    let w0 = run_once();
    let w1 = run_once();
    assert_eq!(w0, w1, "browser worker 0 and worker 1 outcomes must match");
    let text = serde_json::to_string_pretty(&w0).unwrap();
    if let Ok(out_path) = std::env::var("DELETE_REFUSAL_BROWSER_OUT") {
        std::fs::write(&out_path, &text).unwrap();
    } else {
        println!("HARNESS_BROWSER_JSON_START\n{text}\nHARNESS_BROWSER_JSON_END");
    }
}
