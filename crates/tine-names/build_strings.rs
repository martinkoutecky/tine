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
