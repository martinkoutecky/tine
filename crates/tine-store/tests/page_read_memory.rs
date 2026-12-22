//! A page read holds the file's text once: the bytes it read become the text.
use crate::query_unit_cost::peak_heap_of;
use std::fs;
use tine_store::{Area, Store};

#[test]
fn a_page_read_holds_one_copy_of_the_text() {
    let _integration_guard = crate::integration_lock();
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("pages")).unwrap();
    // Long lines: the nesting check's 16-byte slice per line stays small beside the text.
    let text = format!("- {}\n", "word ".repeat(400)).repeat(1_000);
    fs::write(root.path().join("pages/Large.md"), &text).unwrap();
    let store = Store::open(root.path(), Default::default()).unwrap().0;
    store.whole_graph().unwrap();
    let file = store.file_id(Area::Pages, "Large.md").unwrap();
    let (read, peak) = peak_heap_of(|| store.read_text(&file).unwrap());
    assert_eq!(read.0, text);
    let copies = peak as f64 / text.len() as f64;
    assert!(
        (1.0..1.1).contains(&copies),
        "{copies} times the file's bytes were held"
    );
}
