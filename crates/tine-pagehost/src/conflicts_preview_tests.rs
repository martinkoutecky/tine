//! The preview of a duplicate day or a sync copy keeps the block's own text;
//! the parser has already removed the bullet. A file of its own, because
//! `conflicts.rs` itself is scanned for direct file access.

use super::*;

#[test]
fn a_preview_keeps_leading_emphasis_and_minus() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("pages")).unwrap();
    std::fs::create_dir_all(root.join("journals")).unwrap();
    std::fs::write(root.join("pages/a.md"), "- **Meeting** notes\n").unwrap();
    std::fs::write(root.join("pages/b.org"), "* **Meeting** notes\n").unwrap();
    std::fs::write(root.join("pages/c.md"), "- -5 degrees outside\n").unwrap();
    let store = Store::open(root, Default::default()).unwrap().0;
    store.whole_graph().unwrap();
    let got: Vec<String> = ["pages/a.md", "pages/b.org", "pages/c.md"]
        .iter()
        .map(|rel| preview(&store, &id(&store, rel).unwrap()).unwrap())
        .collect();
    assert_eq!(
        got,
        [
            "**Meeting** notes",
            "**Meeting** notes",
            "-5 degrees outside"
        ]
    );
    store.close();
}
