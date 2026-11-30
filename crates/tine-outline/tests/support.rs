//! The kernel's closed values as the tests read them: through their serialized
//! form, the window's JSON.
use serde_json::Value;
use tine_outline::outline::{Block, Change};

/// The answer as the window receives it.
pub fn answer(change: &Change) -> Value {
    serde_json::to_value(change).unwrap()
}

/// The upsert of `key` in the answer's first page.
pub fn upsert(change: &Change, key: &str) -> Value {
    answer(change)["pages"][0]["upserts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["key"] == key)
        .unwrap()
        .clone()
}

/// The upsert of `key`'s text.
pub fn upsert_raw(change: &Change, key: &str) -> String {
    upsert(change, key)["raw"].as_str().unwrap().to_string()
}

/// A block's text.
pub fn raw(block: &Block) -> String {
    serde_json::to_value(block).unwrap()["raw"]
        .as_str()
        .unwrap()
        .to_string()
}
