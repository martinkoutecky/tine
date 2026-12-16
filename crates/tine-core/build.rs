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

/// The string array at `path` in the JSON file `file`.
fn strings(file: &str, path: &[&str]) -> Vec<String> {
    println!("cargo:rerun-if-changed={file}");
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(file).expect(file)).expect(file);
    let list = path.iter().fold(&json, |value, key| &value[key]);
    list.as_array()
        .unwrap_or_else(|| panic!("{file}: {path:?} is not an array"))
        .iter()
        .map(|name| name.as_str().expect("a string").to_owned())
        .collect()
}
