use std::collections::HashSet;
use tine_base::format::Format;
use tine_ops::pdf::{self, Highlight};
use tine_text::doc::{DocBlock, Document};

#[test]
fn annotation_refresh_keeps_literal_properties() {
    let _integration_guard = crate::integration_lock();
    let raw = "Highlight\nls-type:: annotation\nid:: highlight\nhl-color:: yellow\nhl-page:: 1\n```\nhl-color:: literal\nhl-page:: 99\n```";
    let doc = Document {
        pre_block: None,
        roots: vec![DocBlock::new(raw)],
        org: false,
    };
    let h: Highlight = serde_json::from_value(serde_json::json!({"id":"highlight", "page":2, "color":"blue", "position":{"page":2,"bounding":{"top":0,"left":0,"width":1,"height":1},"rects":[]},"text":"Highlight","image":null})).unwrap();
    let out =
        pdf::merge_hls_page_for_format(Some(&doc), "a.pdf", "a", &[h], &HashSet::new(), Format::Md);
    assert!(out.roots[0]
        .raw()
        .contains("```\nhl-color:: literal\nhl-page:: 99\n```"));
    assert!(out.roots[0].raw().contains("hl-color:: blue"));
}
