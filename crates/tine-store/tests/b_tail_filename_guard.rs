#[test]
fn filename_codec_is_shared_by_native_and_wasm() {
    let _integration_guard = crate::integration_lock();
    let model = include_str!("../../tine-names/src/identity.rs");
    let refs = include_str!("../../../src/render/pageRefs.ts");
    assert!(model.contains("use tine_outline::page_filename;") && refs.contains("reference_target_name(") && include_str!("../../tine-outline/src/block_regions.rs").split_whitespace().collect::<String>().contains("reference_filename::decode_page_name(stem,legacy_file_names"), "I-12: tine-outline's page_filename.rs owns the codec; identity.rs must use that crate module, pageRefs.ts must call the shared target policy via wasm, and an Org file link decodes with the graph's file-name format");
    assert!(
        !model.contains("fn push_percent_byte") && !refs.contains("replaceAll(\"___\""),
        "I-12: pageRefs.ts and identity.rs must not carry a filename codec twin; use page_filename.rs"
    );
}
