use std::collections::HashMap;
use tine_text::doc::DocBlock;

#[test]
fn keep_both_command_preserves_literal_id() {
    let id = "aaaaaaaa-0000-0000-0000-0000000000cd";
    let mine = vec![DocBlock::new(format!("winner\nid:: {id}"))];
    let raw = format!("their text\n```\nid:: {id}\n```\nid:: {id}");
    let theirs = vec![DocBlock::new(&raw)];
    let decisions = HashMap::from([("0".to_string(), "both".to_string())]);
    let out = tine_pagehost::sync_diff::merge_blocks(&mine, &theirs, &decisions).unwrap();
    assert_eq!(out.len(), 2);
    assert_eq!(out[1].raw(), format!("their text\n```\nid:: {id}\n```"));
    assert_eq!(out[1].property("id"), None);
}
