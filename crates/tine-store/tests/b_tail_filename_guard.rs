#[test]
fn filename_codec_is_shared_by_native_and_wasm() {
    let _integration_guard = crate::integration_lock();
    let model = include_str!("../../tine-names/src/identity.rs");
    let refs = include_str!("../../../src/render/pageRefs.ts");
    let filename = include_str!("../../tine-outline/src/page_filename.rs");
    let regions = include_str!("../../tine-text/src/block_regions.rs");
    let wasm = include_str!("../../lsdoc-wasm/src/lib.rs");
    assert!(
        model.contains("use tine_outline::page_filename;")
            && refs.contains("reference_target_name(")
            && wasm.contains("tine_outline::page_filename::reference_target_name(")
            && filename.matches("fn reference_target_name(").count() == 1
            && filename.contains("decode_page_name(stem, legacy_file_names)")
            && filename.contains("block_regions::reference_target_name(kind, value, label, org)")
            && regions.matches("fn reference_target_name(").count() == 1
            && !regions.contains("decode_page_name("),
        "I-12: page_filename.rs owns decoding for filename candidates, including through wasm, and delegates other accepted links to block_regions.rs"
    );
    assert!(
        !model.contains("fn push_percent_byte") && !refs.contains("replaceAll(\"___\""),
        "I-12: pageRefs.ts and identity.rs must not carry a filename codec twin; use page_filename.rs"
    );
}
