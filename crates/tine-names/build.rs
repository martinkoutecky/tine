// Lists compiled into names from the checked-in JSON they live in, so the wasm
// modules carry neither the JSON text nor a reader for it:
// - the refused link schemes (`src-tauri/external-link-schemes.json`, its
//   `refused` array); names is the one answerer of membership and the
//   TypeScript policy imports the same file;
// - the static export's scheme partition (`fixtures/html-sanitize-policy.json`,
//   `native.webSchemes`, `contactSchemes` and `rawOnlySchemes`), read by
//   `link::ExportUrl`.
fn main() {
    let refused = strings("../../src-tauri/external-link-schemes.json", &["refused"]);
    let policy = "../../fixtures/html-sanitize-policy.json";
    let schemes = |group| strings(policy, &["native", group]);
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("build output"));
    for (file, name, list) in [
        ("refused_schemes.rs", "REFUSED_SCHEMES", refused),
        ("web.rs", "WEB", schemes("webSchemes")),
        ("contact.rs", "CONTACT", schemes("contactSchemes")),
        ("raw_only.rs", "RAW_ONLY", schemes("rawOnlySchemes")),
    ] {
        std::fs::write(
            out.join(file),
            format!("const {name}: &[&str] = &{list:?};\n"),
        )
        .expect(file);
    }
}

include!("build_strings.rs");
