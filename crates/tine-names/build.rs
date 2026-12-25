// Lists compiled into names from the checked-in JSON they live in, so the wasm
// modules carry neither the JSON text nor a reader for it:
// - the refused link schemes (`src-tauri/external-link-schemes.json`, its
//   `refused` array); names is the one answerer of membership and the
//   TypeScript policy imports the same file;
// - the shared sanitizer and export scheme partition (`fixtures/html-sanitize-policy.json`,
//   `schemes.web`, `schemes.contact` and `schemes.rawOnly`), read by
//   `link::browser_href`, `link::html_schemes`, and `link::preview_resource`.
fn main() {
    let refused = strings("../../src-tauri/external-link-schemes.json", &["refused"]);
    let policy = "../../fixtures/html-sanitize-policy.json";
    let schemes = |group| strings(policy, &["schemes", group]);
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("build output"));
    for (file, name, list) in [
        ("refused_schemes.rs", "REFUSED_SCHEMES", refused),
        ("web.rs", "WEB", schemes("web")),
        ("contact.rs", "CONTACT", schemes("contact")),
        ("raw_only.rs", "RAW_ONLY", schemes("rawOnly")),
        (
            "style_properties.rs",
            "STYLE_PROPERTIES",
            strings(policy, &["styleProperties"]),
        ),
    ] {
        std::fs::write(
            out.join(file),
            format!("const {name}: &[&str] = &{list:?};\n"),
        )
        .expect(file);
    }
}

include!("build_strings.rs");
