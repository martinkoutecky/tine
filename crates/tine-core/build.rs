// Lists compiled into core from the checked-in JSON they live in, so the wasm
// modules carry neither the JSON text nor a reader for it:
// - the colour rule's style properties (`fixtures/html-sanitize-policy.json`,
//   `browser.styleProperties`). Link scheme lists live in `tine-names`.
fn main() {
    let policy = "../../fixtures/html-sanitize-policy.json";
    let style = strings(policy, &["browser", "styleProperties"]);
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("build output"));
    std::fs::write(
        out.join("style_properties.rs"),
        format!("const STYLE_PROPERTIES: &[&str] = &{style:?};\n"),
    )
    .expect("style_properties.rs");
}

include!("../tine-names/build_strings.rs");
