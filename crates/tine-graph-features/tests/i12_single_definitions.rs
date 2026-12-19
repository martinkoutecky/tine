use std::fs;
use std::path::Path;

fn violations(file: &str, source: &str) -> Vec<String> {
    let mut found = Vec::new();
    if file.ends_with("pages.rs")
        && (source.contains("fn encoding(") || source.contains(".replace(\"___\""))
    {
        found.push("duplicated page-name encoder".to_owned());
    }
    if (file.ends_with("restore.rs") || file.ends_with("backup.rs"))
        && (source.contains("fn is_graph_text(")
            || source.contains("fn is_asset_sidecar(")
            || source.contains("fn is_sidecar("))
    {
        found.push("duplicated graph-text or sidecar classifier".to_owned());
    }
    if file.ends_with("pages.rs") && !source.contains(".names().destination(") {
        found.push("page feature does not ask the plan view's canonical destination".to_owned());
    }
    // Match whole file names: `restore.rs` must not count as `store.rs`.
    if ["/model.rs", "/watch.rs", "/store.rs"]
        .iter()
        .any(|name| file.ends_with(name))
        && !source.contains("is_graph_text_path")
    {
        found.push("graph-text client does not use file_kind".to_owned());
    }
    let uses_journal_classifier = file.ends_with("journals.rs")
        && (source.contains("tine_store::file_kind::journal_files_sharing_days(")
            || (file.ends_with("tine-interface/src/journals.rs")
                && source
                    .contains("tine_store::parsed_text::area_listing(store, Area::Journals)")));
    let uses_configured_text_classifier =
        file.ends_with("conflicts.rs") && source.contains("tine_store::parsed_text::text_file(");
    if ["journals.rs", "pages.rs", "conflicts.rs"]
        .iter()
        .any(|name| file.ends_with(name))
        && !source.contains("tine_store::is_graph_text(")
        && !uses_journal_classifier
        && !uses_configured_text_classifier
    {
        found.push("feature client does not use FileId graph-text classifier".to_owned());
    }
    if file.ends_with("watch.rs") && !source.contains("is_asset_sidecar_path") {
        found.push("watcher sidecar client does not use file_kind".to_owned());
    }
    if ["watch.rs", "store.rs"]
        .iter()
        .any(|name| file.ends_with(name))
        && (source.contains("Some(\"md\" | \"org\")") || source.contains("Some(\"edn\")"))
    {
        found.push("store client repeats a file-kind literal".to_owned());
    }
    if file.ends_with("query_plan.rs")
        && (source.contains("fn crumb_line(") || !source.contains("crate::query::crumb_line"))
    {
        found.push("query plan duplicates breadcrumb answer".to_owned());
    }
    if file.ends_with("model.rs")
        && (source.contains("let mut h: u64 = 0xcbf2")
            || !source.contains("FileRev::from_bytes(s.as_bytes())"))
    {
        found.push("model duplicates raw revision".to_owned());
    }
    if ["pages.rs", "conflicts.rs", "pdf_graph.rs"]
        .iter()
        .any(|name| file.ends_with(name))
        && !source.contains("tine_store::parsed_text::read(store,")
    {
        found.push("feature client bypasses shared parsed-text admission".to_owned());
    }
    if ["pages.rs", "conflicts.rs", "pdf_graph.rs"]
        .iter()
        .any(|name| file.ends_with(name))
        && (source.contains("parse_input_depth_within_limit")
            || source.contains("headline_levels_within_limit"))
    {
        found.push("feature client repeats parsed-text admission".to_owned());
    }
    found
}

fn assert_clean(file: &str, source: &str) {
    let found = violations(file, source);
    assert!(found.is_empty(), "I-12: use the tine-names filename proposal and tine-store file-kind definitions; exemplar tine_names::proposed_page_leaf. {file}: {found:?}");
}

#[test]
fn new_filename_spelling_delegates_to_base() {
    let _integration_guard = crate::integration_lock();
    let paths = include_str!("../../tine-base/src/graph_paths.rs");
    let outline = include_str!("../../tine-text/src/page_filename.rs");
    let store = include_str!("../../tine-store/src/store.rs");
    let discovery = include_str!("../../tine-store/src/model/page_identity.rs");
    assert!(paths.contains("!portable_part(name)"));
    assert!(outline.contains("!portable_part(&encoded)"));
    assert!(store.contains("graph_paths::portable_part(destination)"));
    assert!(discovery.contains("graph_paths::is_windows_device_stem(stem)"));
    assert!(!discovery.contains("portable_part("));
}

#[test]
fn shared_answers_have_one_definition() {
    let _integration_guard = crate::integration_lock();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for file in [
        "crates/tine-ops/src/pages.rs",
        "crates/tine-store/src/restore.rs",
        "src-tauri/src/backup.rs",
        "src-tauri/src/backup/restore.rs",
        "crates/tine-store/src/model.rs",
        "crates/tine-store/src/watch.rs",
        "crates/tine-store/src/store.rs",
        "crates/tine-store/src/query_plan.rs",
        "crates/tine-pagehost/src/journals.rs",
        "crates/tine-interface/src/journals.rs",
        "crates/tine-ops/src/journals.rs",
        "crates/tine-pagehost/src/conflicts.rs",
        "crates/tine-ops/src/pdf_graph.rs",
    ] {
        let mut source = fs::read_to_string(root.join(file)).unwrap();
        if file.ends_with("query_plan.rs") {
            // The block reader moved into a child module. Keep the breadcrumb
            // check over the whole answerer, including that module.
            source.push_str(
                &fs::read_to_string(root.join("crates/tine-store/src/query_plan/blocks.rs"))
                    .unwrap(),
            );
        }
        if file.ends_with("pagehost/src/conflicts.rs") {
            // The derived conflict queue moved into a child module. Keep the
            // classifier and admission checks over the whole Concord module.
            source.push_str(
                &fs::read_to_string(root.join("crates/tine-pagehost/src/conflicts/queue.rs"))
                    .unwrap(),
            );
        }
        if file.ends_with("store/src/watch.rs") {
            // The watcher is split into child modules (the restore baseline
            // walks asset sidecars in `watch/restore.rs`). Keep the file-kind
            // checks over the whole watcher, every child module included.
            let mut children: Vec<_> = fs::read_dir(root.join("crates/tine-store/src/watch"))
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .filter(|path| path.extension().is_some_and(|ext| ext == "rs"))
                .collect();
            children.sort();
            for child in children {
                source.push_str(&fs::read_to_string(child).unwrap());
            }
        }
        assert_clean(file, &source);
    }
    let owner = fs::read_to_string(root.join("crates/tine-store/src/file_kind.rs")).unwrap();
    let names = include_str!("../../tine-names/src/target.rs");
    let page_leaf = names.split_once("fn encode_leaf(").unwrap().1;
    let page_leaf = page_leaf.split_once("\n}").unwrap().0;
    assert!(
        page_leaf.contains("encode_page_name(name, config.file_name_format)"),
        "I-12: filename proposals use the canonical page-name encoder"
    );
    assert!(owner.contains("pub fn is_graph_text(") && owner.contains("pub fn is_asset_sidecar("),
        "I-12: tine-store owns the graph-text and asset-sidecar answers; exemplar tine_store::file_kind");
    assert!(
        owner.contains("pub(crate) fn is_graph_text_path(")
            && owner.contains("pub(crate) fn is_asset_sidecar_path(")
    );
    let configured_text = include_str!("../../tine-store/src/parsed_text.rs")
        .split_once("pub fn text_file(")
        .unwrap()
        .1
        .split_once("\n}")
        .unwrap()
        .0;
    assert!(
        configured_text.contains("crate::is_graph_text("),
        "I-12: configured text file admission asks the file-kind owner"
    );
    let model = fs::read_to_string(root.join("crates/tine-store/src/model.rs")).unwrap();
    let page_file = model
        .split("fn is_page_file(")
        .nth(1)
        .unwrap()
        .split_once("\n}")
        .unwrap()
        .0;
    assert!(
        page_file.contains("crate::file_kind::is_graph_text_path")
            && !page_file.contains("Some(\"md\"")
    );
    let query = fs::read_to_string(root.join("crates/tine-store/src/query.rs")).unwrap();
    assert!(query.contains("pub(crate) fn crumb_line("));
    let wasm = include_str!("../../lsdoc-wasm/src/lib.rs");
    assert!(query.contains("tine_text::render::authored::block_crumb("));
    assert!(wasm.contains("tine_text::render::authored::{body_lines, crumb_label}"));
    let store = fs::read_to_string(root.join("crates/tine-store/src/store.rs")).unwrap();
    assert!(store.contains("tine_base::hash::fnv1a64(bytes)"));
    assert!(store.contains("tine_base::hash::fnv1a64_extend(hash, &buf[..count])"));
    let parsed = fs::read_to_string(root.join("crates/tine-store/src/parsed_text.rs")).unwrap();
    assert!(parsed.contains("pub fn read(") && parsed.contains("headline_levels_within_limit"));
}

#[test]
fn shared_mime_table_and_fingerprint_fold_have_one_owner() {
    let _integration_guard = crate::integration_lock();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |file: &str| fs::read_to_string(root.join(file)).unwrap();
    let render = read("crates/tine-graph-features/src/render.rs");
    assert!(render.contains("tine_base::media_mime::from_path("));
    assert!(!render.contains("\"image/bmp\"") && !render.contains("\"image/avif\""));
    let hash = read("crates/tine-base/src/hash.rs").replace('_', "");
    assert_eq!(hash.matches("0x00000100000001b3").count(), 1);
    for file in [
        "crates/tine-pagehost/src/sync_diff.rs",
        "crates/tine-pagehost/src/sync_diff_trimmed.rs",
        "crates/tine-graph-features/src/render.rs",
        "crates/tine-graph-features/src/render_sheets.rs",
        "crates/tine-owner/src/handles.rs",
        "crates/tine-owner/src/lib.rs",
        "crates/tine-store/src/model.rs",
        "crates/tine-store/src/store.rs",
        "src-tauri/src/root_identity.rs",
    ] {
        let source = read(file).replace('_', "");
        assert!(!source.contains("100000001b3"), "{file} repeats the hash");
    }
}

/// Which journal files share a day, and a graph-text file's stem, are answered
/// once, in `tine_store::file_kind`. The duplicate-day listing and the
/// filename migration ask it, and the migration and conflict listings take
/// their stems from it. Templates read the loaded view and do not scan journal
/// files themselves.
#[test]
fn ops11_shared_days_and_stems_ask_file_kind() {
    let _integration_guard = crate::integration_lock();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |file: &str| fs::read_to_string(root.join(file)).unwrap();
    for file in [
        "crates/tine-pagehost/src/journals.rs",
        "crates/tine-ops/src/journals.rs",
    ] {
        let source = read(file);
        assert!(
            source.contains("tine_store::file_kind::journal_files_sharing_days(")
                && !source.contains("per_day")
                && !source.contains(".or_default().push(entry)"),
            "I-12: {file} counts shared journal days itself; exemplar tine_store::file_kind::journal_files_sharing_days"
        );
    }
    let templates = read("crates/tine-ops/src/templates.rs");
    assert!(
        !templates.contains("per_day")
            && !templates.contains(".or_default().push(entry)")
            && !templates.contains("journal_files_sharing_days"),
        "I-12: crates/tine-ops/src/templates.rs reads the loaded view and must not count shared journal days itself"
    );
    for file in [
        "crates/tine-ops/src/journals.rs",
        "crates/tine-pagehost/src/conflicts.rs",
    ] {
        let source = read(file);
        assert!(
            source.contains("tine_store::file_kind::graph_text_file_stem(")
                && !source.contains("fn stem("),
            "I-12: {file} cuts a graph-text stem itself; exemplar tine_store::file_kind::graph_text_file_stem"
        );
    }
}

#[test]
fn planted_duplicate_classifier_fails() {
    let _integration_guard = crate::integration_lock();
    let fake = "fn is_graph_text(p: &Path) -> bool { true }";
    assert!(
        std::panic::catch_unwind(|| assert_clean("restore.rs", fake)).is_err(),
        "I-12: planted duplicate must fail; exemplar tine_store::file_kind"
    );
}

/// Sheet semantics (row filter, grouping, formulas, aggregates) have ONE definition, the
/// app's `src/sheet/*`. The Rust static export only lays out data the app computed
/// (`render_sheets.rs`, family 7), so it must not name a sheet-semantics property or define
/// a computation over cells. Master carried a ~1.3k-line Rust twin of this logic; this is
/// the guard that keeps it from coming back. Exemplar: render_sheets.rs itself.
fn sheet_semantics(source: &str) -> Vec<String> {
    let code: String = source
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut found: Vec<String> = [
        "tine.group-by",
        "tine.col-aggregates",
        "tine.formula",
        "tine.filter",
        "tine.fields",
        "tine.header",
        "fn aggregate",
        "fn evaluate",
        "fn eval_",
        "fn group",
        "fn sort",
        ".sort(",
        ".sort_by",
        "parse_sheet",
        "sheet_config",
    ]
    .iter()
    .filter(|token| code.contains(**token))
    .map(|token| (*token).to_owned())
    .collect();
    // The single property Rust reads is the candidate marker; validity is the app's call.
    if code.matches("\"tine.").count() != 1 || !code.contains("\"tine.view\"") {
        found.push("reads a sheet property other than the tine.view candidate marker".to_owned());
    }
    found
}

#[test]
fn static_export_sheets_compute_nothing() {
    let _integration_guard = crate::integration_lock();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let source =
        fs::read_to_string(root.join("crates/tine-graph-features/src/render_sheets.rs")).unwrap();
    let found = sheet_semantics(&source);
    assert!(
        found.is_empty(),
        "I-12: render_sheets.rs lays out data the app computed; {found:?} is sheet semantics, which lives only in src/sheet/*. exemplar render_sheets.rs::render_table"
    );
}

#[test]
fn planted_sheet_semantics_in_the_static_export_fail() {
    let _integration_guard = crate::integration_lock();
    for planted in [
        "fn aggregate(values: &[f64]) -> f64 { values.iter().sum() }",
        "let g = props.get(\"tine.group-by\");",
        "rows.sort_by(|a, b| a.cmp(b));",
    ] {
        let source = format!("const K: &str = \"tine.view\";\n{planted}");
        assert!(
            !sheet_semantics(&source).is_empty(),
            "I-12: planted sheet semantics must fail the guard: {planted}"
        );
    }
}
