use tine_outline::outline::{self, KeySource, OutlinePage, Reason, Verb};
use tine_text::editor_text::HidePolicy;

fn crlf(s: &str) -> String {
    s.replace('\n', "\r\n")
}

fn org_page(blocks: &[(&str, &str)]) -> OutlinePage {
    let map: serde_json::Map<_, _> = blocks
        .iter()
        .map(|(k, raw)| (k.to_string(), serde_json::json!({ "raw": raw })))
        .collect();
    let roots: Vec<_> = blocks.iter().map(|(k, _)| *k).collect();
    serde_json::from_value(serde_json::json!({
        "name": "P", "format": "org", "roots": roots, "blocks": map
    }))
    .unwrap()
}

/// A merge would show a folded drawer as the survivor's own text and drop the
/// survivor's hidden id, so it refuses and both blocks stay as they are.
#[test]
fn a_merge_refuses_a_block_with_a_folded_org_drawer() {
    let plain = "S\n:PROPERTIES:\n:id: A\n:END:";
    let folded = [
        "L\n:PROPERTIES:\n:id: B\n:END: keep",
        "L\n:PROPERTIES:\n:id: B\n:END: keep\nafter",
        "L\n:PROPERTIES:\n:id: B\n:END:\n#+title: T",
        ":PROPERTIES:\n:id: B\n:END: keep",
    ];
    let mut failures = Vec::new();
    for gone in folded {
        for (keep, absorbed) in [(plain, gone), (gone, plain)] {
            for raws in [
                (keep.to_string(), absorbed.to_string()),
                (crlf(keep), crlf(absorbed)),
            ] {
                let page = org_page(&[("a", &raws.0), ("b", &raws.1)]);
                for referenced in [false, true] {
                    let verbs = [
                        Verb::Merge {
                            survivor: "a".into(),
                            absorbed: "b".into(),
                            absorbed_referenced: referenced,
                        },
                        Verb::MergeMany {
                            survivor: "a".into(),
                            absorbed: vec!["b".into()],
                            referenced: if referenced { vec!["b".into()] } else { vec![] },
                        },
                    ];
                    for verb in verbs {
                        let got = outline::apply_with_policy(
                            std::slice::from_ref(&page),
                            &verb,
                            &KeySource::default(),
                            &HidePolicy::Builtin,
                        );
                        if !matches!(got, Err(Reason::Unparseable)) {
                            failures.push(format!("{raws:?} {verb:?}: {got:?}"));
                        }
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
