//! Reading the example files.

use std::path::PathBuf;

use serde_json::Value;

pub fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

pub fn bytes(path: &str) -> Vec<u8> {
    std::fs::read(dir().join(path)).unwrap_or_else(|e| panic!("fixtures/{path}: {e}"))
}

pub fn text(path: &str) -> String {
    String::from_utf8(bytes(path)).unwrap_or_else(|e| panic!("fixtures/{path}: {e}"))
}

pub fn json(path: &str) -> Value {
    serde_json::from_slice(&bytes(path)).unwrap_or_else(|e| panic!("fixtures/{path}: {e}"))
}

/// The entries of a folder, by name.
pub fn list(path: &str) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir().join(path))
        .unwrap_or_else(|e| panic!("fixtures/{path}: {e}"))
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// The fields of the example files are read strictly: a missing one stops the run instead of passing.
pub trait Get {
    fn s(&self, key: &str) -> &str;
    fn a(&self, key: &str) -> &[Value];
    fn strings(&self) -> Vec<String>;
}

impl Get for Value {
    fn s(&self, key: &str) -> &str {
        self[key].as_str().unwrap_or_else(|| panic!("no string {key:?} in {self}"))
    }
    fn a(&self, key: &str) -> &[Value] {
        self[key].as_array().unwrap_or_else(|| panic!("no list {key:?} in {self}"))
    }
    fn strings(&self) -> Vec<String> {
        let list = self.as_array().unwrap_or_else(|| panic!("not a list: {self}"));
        list.iter().map(|v| v.as_str().expect("a string").to_string()).collect()
    }
}
