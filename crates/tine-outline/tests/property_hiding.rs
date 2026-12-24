use tine_text::editor_text::{self, HidePolicy};

#[test]
fn merge_keeps_survivor_heading_and_drops_absorbed_heading_per_f2() {
    use tine_base::format::Format;
    use tine_outline::outline::{self, KeySource, OutlinePage, Verb};
    let page: OutlinePage = serde_json::from_value(serde_json::json!({
        "name": "P", "format": Format::Md, "roots": ["a", "b"],
        "blocks": {
            "a": { "raw": "Prev\nheading:: 2" },
            "b": { "raw": "Next\nheading:: true" }
        }
    }))
    .unwrap();
    let merged = outline::apply_with_policy(
        &[page],
        &Verb::Merge {
            survivor: "a".into(),
            absorbed: "b".into(),
            absorbed_referenced: false,
        },
        &KeySource::default(),
        &HidePolicy::Builtin,
    )
    .unwrap();
    let raw = &crate::support::upsert_raw(&merged, "a");
    assert!(raw.contains("heading:: 2"));
    assert!(!raw.contains("heading:: true"));
}

#[test]
fn configured_projection_keeps_metadata_on_enter_and_drops_it_on_merge_per_f2() {
    use tine_base::format::Format;
    use tine_outline::outline::{self, KeySource, OutlinePage, Verb};
    let hide = HidePolicy::Configured {
        keys: vec!["secret".into()],
        sheet_cell: false,
        logbook: false,
    };
    for format in [Format::Md, Format::Org] {
        let org = format.is_org();
        let props = if org {
            ":PROPERTIES:\n:heading: true\n:secret: opaque  \n:END:"
        } else {
            "heading:: true\nsecret:: opaque  "
        };
        let raw = format!("Body\n{props}");
        let page: OutlinePage = serde_json::from_value(serde_json::json!({
            "name": "P", "format": format, "roots": ["a", "b"],
            "blocks": { "a": { "raw": "First" }, "b": { "raw": raw } }
        }))
        .unwrap();
        let merged = outline::apply_with_policy(
            &[page.clone()],
            &Verb::Merge {
                survivor: "a".into(),
                absorbed: "b".into(),
                absorbed_referenced: false,
            },
            &KeySource::default(),
            &hide,
        )
        .unwrap();
        let survivor = crate::support::upsert_raw(&merged, "a");
        assert_eq!(
            editor_text::split(&survivor, org, &hide).visible,
            "FirstBody"
        );
        assert_eq!(editor_text::split(&survivor, org, &hide).hidden, "");
        let split = outline::apply_with_policy(
            &[page],
            &Verb::Split {
                key: "b".into(),
                raw_offset: 4,
                editor_text: None,
                force_child: false,
                children_visible: true,
                keep_start_in_scope: false,
                intent: Default::default(),
            },
            &KeySource::default(),
            &hide,
        )
        .unwrap();
        let original = crate::support::upsert_raw(&split, "b");
        assert_eq!(
            editor_text::split(&original, org, &hide).hidden,
            editor_text::split(&raw, org, &hide).hidden
        );
    }
}
