use std::fs;
use std::path::Path;
use tine_ops::assets::{ASSET_INGRESS_MAX_BYTES, ASSET_INGRESS_MAX_MIB, MAX_RECORDING_BYTES};
use tine_query::{
    macro_text::{format_macro_literal, format_query_macro},
    FormFamily,
};

fn window_constant_declarations() -> String {
    // Logseq's `logseq.db.default/built-in-markers`, in its order: "Any status" is written as this list.
    let og = [
        "NOW",
        "LATER",
        "DOING",
        "DONE",
        "CANCELED",
        "CANCELLED",
        "IN-PROGRESS",
        "TODO",
        "WAIT",
        "WAITING",
    ];
    let markers =
        serde_json::to_string(&(tine_base::MARKERS, tine_base::DONE_MARKERS, og)).unwrap();
    let macro_names = serde_json::to_string(&tine_base::macro_names::QUERY_MACRO_NAMES).unwrap();
    let query_opener = serde_json::to_string(tine_query::BEGIN_QUERY_OPENER).unwrap();
    let query_closer = serde_json::to_string(tine_query::BEGIN_QUERY_CLOSER).unwrap();
    let exports_overview = serde_json::to_string(&format_query_macro(
        &tine_render::export_definition::definitions_query(),
        FormFamily::Edn,
    ))
    .unwrap();
    let query_templates =
        [FormFamily::Edn, FormFamily::Tql].map(|family| format_query_macro("$1", family));
    let macro_templates = serde_json::json!({
        "query": query_templates,
        "literal": [format_macro_literal("$1", None), format_macro_literal("$1", Some("$2"))],
    });
    let render = tine_text::render::window_vocabulary();
    let (video, labels) = (&render["video"], &render["labels"]);
    let media_mime: std::collections::BTreeMap<&str, &str> =
        tine_base::media_mime::entries().collect();
    let media_mime = serde_json::to_string(&media_mime).unwrap();
    format!(
        "export const TASK_MARKERS = {markers} as const;\n\
         export const QUERY_MACRO_NAMES = {macro_names} as const;\n\
         export const MACRO_TEMPLATES = {macro_templates} as const;\n\
         export const EXPORTS_OVERVIEW = {exports_overview};\n\
         export const BEGIN_QUERY_OPENER = {query_opener};\n\
         export const BEGIN_QUERY_CLOSER = {query_closer};\n\
         export const ASSET_INGRESS_MAX_MIB = {ASSET_INGRESS_MAX_MIB};\n\
         export const ASSET_INGRESS_MAX_BYTES = {ASSET_INGRESS_MAX_BYTES};\n\
         export const DESKTOP_RECORDING_MAX_BYTES = {MAX_RECORDING_BYTES};\n\
         export const VIDEO = {video} as const;\n\
         export const LABELS = {labels} as const;\n\
         export const MEDIA_MIME: Readonly<Record<string, string>> = {media_mime};\n"
    )
}

pub(crate) fn assert_window_constants_current() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/interface/wasm/lsdoc_wasm_bytes.ts");
    let source =
        fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let committed: Vec<_> = source
        .lines()
        .filter(|line| {
            let line = line.trim_start();
            line.starts_with("export ")
                && !line.starts_with("export const LSDOC_TAG = ")
                && !line.starts_with("export const WASM_B64 = ")
        })
        .collect();
    let rendered = window_constant_declarations();
    let expected: Vec<_> = rendered.lines().collect();
    assert_eq!(
        committed,
        expected,
        "{} is stale. Run npm run build:wasm",
        path.display()
    );
}

#[cfg(not(test))]
fn main() {
    if std::env::args().nth(1).as_deref() == Some("--check") {
        assert_window_constants_current();
    } else {
        print!("{}", window_constant_declarations());
    }
}
