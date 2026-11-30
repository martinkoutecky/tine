//! The text owner's property writers change only a block's own rows (its first
//! primary property region: Org's own drawer, Markdown's first group). A later
//! drawer, a later `key:: value` group, a `#+key:` line, planning and body text
//! are the user's text: a split's inherited list type, a list type set by a
//! move, an unfold's removal and a template copy's id strip leave them as they
//! are. Each case runs with LF and CRLF line ends.
use crate::support::answer;
use tine_outline::{
    block_regions::{self, Edit},
    editor_text::HidePolicy,
    outline::{self, Format, KeySource, OutlinePage, Place, Verb},
};

const LIST: &str = "logseq.order-list-type";

fn eols(text: &str) -> [String; 2] {
    [text.to_string(), text.replace('\n', "\r\n")]
}

fn page(format: Format, raws: &[&str]) -> OutlinePage {
    let keys: Vec<String> = (0..raws.len()).map(|i| format!("b{i}")).collect();
    let blocks: serde_json::Map<_, _> = (keys.iter().zip(raws))
        .map(|(k, r)| (k.clone(), serde_json::json!({ "raw": r })))
        .collect();
    serde_json::from_value(serde_json::json!({
        "name": "P", "format": format, "roots": keys, "blocks": blocks
    }))
    .unwrap()
}

/// The text of every block the change writes other than `b0`.
fn others(change: &outline::Change) -> Vec<String> {
    let answer = answer(change);
    (answer["pages"][0]["upserts"].as_array().unwrap().iter())
        .filter(|u| u["key"] != "b0")
        .map(|u| u["raw"].as_str().unwrap().to_string())
        .collect()
}

/// The new block's text after Enter before `marker`.
fn split_before(format: Format, raw: &str, marker: &str, hide: &HidePolicy) -> String {
    let marker = if raw.contains("\r\n") {
        marker.replace('\n', "\r\n")
    } else {
        marker.to_string()
    };
    let verb = Verb::Split {
        key: "b0".into(),
        raw_offset: raw.find(&marker).unwrap(),
        force_child: false,
        children_visible: true,
        keep_start_in_scope: false,
    };
    let change = outline::apply_with_policy(&[page(format, &[raw])], &verb, &KeySource::default(), hide);
    let new = others(&change.unwrap());
    assert_eq!(new.len(), 1, "{raw:?}");
    new[0].clone()
}

#[test]
fn a_split_never_writes_the_list_type_over_the_text_it_cuts_off() {
    for (l, r) in [("", ""), ("\u{feff}", ""), ("", "\u{feff}")] {
        let number = format!("{l}number{r}");
        // Markdown: the cut exposes a title-text `bullet` row; the source's own
        // `number` row stays behind (review 8d7197214 F1).
        let md = format!("prefix {LIST}:: bullet\nbody\n{LIST}:: {number}");
        // Org: the second drawer, after the body, becomes the suffix's own one.
        let org = format!("* H\n:PROPERTIES:\n:{LIST}: {number}\n:END:\nbody\n:PROPERTIES:\n:{LIST}: bullet\n:END:");
        let org_more = org.replace(":END:\nbody\n:PROPERTIES:\n", ":END:\nbody\n:PROPERTIES:\n:owner: z\n");
        let cases = [
            (Format::Md, md, format!("{LIST}:: bullet"), format!("{LIST}:: bullet\nbody")),
            (Format::Org, org, "\n:PROPERTIES:".into(), format!(":{LIST}: bullet\n:END:")),
            (Format::Org, org_more, "\n:PROPERTIES:".into(), format!(":owner: z\n:{LIST}: bullet\n:END:")),
        ];
        for (format, raw, marker, kept) in cases {
            for raw in eols(&raw) {
                let new = split_before(format, &raw, &marker, &HidePolicy::Builtin);
                assert!(new.replace('\r', "").contains(&kept), "{raw:?} -> {new:?}");
                assert!(!new.contains("number"), "{raw:?} -> {new:?}");
            }
        }
    }
}

#[test]
fn a_split_keeps_list_rows_the_keys_only_projection_shows() {
    let raw = format!("T\n{LIST}:: number\nx\n{LIST}:: bullet");
    let hide = HidePolicy::Keys {
        keys: vec!["id".into()],
        norm: false,
    };
    for raw in eols(&raw) {
        let new = split_before(Format::Md, &raw, &format!("\n{LIST}:: number"), &hide);
        let want = format!("{LIST}:: number\nx\n{LIST}:: bullet");
        assert_eq!(new.replace('\r', "").trim_start(), want, "{raw:?}");
    }
}

#[test]
fn an_inherited_list_type_joins_the_first_group_and_moves_nothing() {
    for raw in eols(&format!("T\n{LIST}:: number\nfoo\na:: 1\nbar\nb:: 2")) {
        let new = split_before(Format::Md, &raw, "\nfoo", &HidePolicy::Builtin);
        assert_eq!(
            new.replace('\r', ""),
            format!("foo\na:: 1\n{LIST}:: number\nbar\nb:: 2"),
            "{raw:?}"
        );
    }
    let cases = [
        (
            Format::Md,
            format!("N\n{LIST}:: number"),
            "T\na:: 1\nbody\nb:: 2",
            format!("T\na:: 1\n{LIST}:: number\nbody\nb:: 2"),
        ),
        (
            Format::Org,
            format!("* N\n:PROPERTIES:\n:{LIST}: number\n:END:"),
            "* H\nbody\nSCHEDULED: <2026-01-01 Thu> prose",
            format!("* H\n:PROPERTIES:\n:{LIST}: number\n:END:\nbody\nSCHEDULED: <2026-01-01 Thu> prose"),
        ),
        (
            Format::Org,
            format!("* N\n:PROPERTIES:\n:{LIST}: number\n:END:"),
            "* H\nbody\nDEADLINE: <2026-01-01 Thu>",
            format!("* H\n:PROPERTIES:\n:{LIST}: number\n:END:\nbody\nDEADLINE: <2026-01-01 Thu>"),
        ),
    ];
    for (format, parent, child, want) in cases {
        for (parent, child) in eols(&parent).into_iter().zip(eols(child)) {
            let verb = Verb::MoveTo {
                keys: vec!["b1".into()],
                to: Place::LastChild { key: "b0".into() },
                inherit_from: Some("b0".into()),
            };
            let pages = [page(format, &[&parent, &child])];
            let change = outline::apply_with_policy(&pages, &verb, &KeySource::default(), &HidePolicy::Builtin);
            let moved = others(&change.unwrap());
            assert_eq!(moved.len(), 1, "{child:?}");
            assert_eq!(moved[0].replace('\r', ""), want, "{child:?}");
        }
    }
}

fn edit(org: bool, raw: &str, edit: Edit) -> String {
    block_regions::edit(raw, org, edit).unwrap()
}

fn unset(key: &str) -> Edit {
    Edit::Property {
        key: key.into(),
        value: None,
        exact: false,
    }
}

#[test]
fn removal_and_strip_copy_keep_rows_outside_the_own_region() {
    let id = "6571a0c4-0000-4000-8000-000000000001";
    // (org, raw, key, the raw after removing `key`, after a template strip).
    // A drawer or `#+` line beside the own rows is in OG's property node (the
    // block's own); after the body it is text.
    let cases = [
        (
            false,
            "T\ncollapsed:: true\nbody\n:PROPERTIES:\n:collapsed: testimony\n:owner: z\n:END:"
                .to_string(),
            "collapsed",
            "T\nbody\n:PROPERTIES:\n:collapsed: testimony\n:owner: z\n:END:".to_string(),
            None,
        ),
        (
            false,
            "T\ncollapsed:: true\nbody\n#+collapsed: example".into(),
            "collapsed",
            "T\nbody\n#+collapsed: example".into(),
            None,
        ),
        (
            false,
            format!("T\nid:: {id}\nbody\n:PROPERTIES:\n:id: y\n:END:"),
            "id",
            "T\nbody\n:PROPERTIES:\n:id: y\n:END:".into(),
            Some("T\nbody\n:PROPERTIES:\n:id: y\n:END:"),
        ),
        (
            false,
            format!("T\nid:: {id}\nbody\n#+id: y"),
            "id",
            "T\nbody\n#+id: y".into(),
            Some("T\nbody\n#+id: y"),
        ),
        (
            false,
            format!("T\nid:: {id}\n:PROPERTIES:\n:id: y\n:END:"),
            "id",
            "T\n:PROPERTIES:\n:END:".into(),
            Some("T\n:PROPERTIES:\n:END:"),
        ),
        (
            true,
            "* T\n:PROPERTIES:\n:collapsed: true\n:id: x\n:END:\nbody\n:PROPERTIES:\n:collapsed: testimony\n:id: y\n:END:".into(),
            "id",
            "* T\n:PROPERTIES:\n:collapsed: true\n:END:\nbody\n:PROPERTIES:\n:collapsed: testimony\n:id: y\n:END:".into(),
            Some("* T\n:PROPERTIES:\n:collapsed: true\n:END:\nbody\n:PROPERTIES:\n:collapsed: testimony\n:id: y\n:END:"),
        ),
        (
            true,
            "* T\n:PROPERTIES:\n:collapsed: true\n:id: x\n:END:\nbody\n#+collapsed: example\n#+id: y".into(),
            "collapsed",
            "* T\n:PROPERTIES:\n:id: x\n:END:\nbody\n#+collapsed: example\n#+id: y".into(),
            Some("* T\n:PROPERTIES:\n:collapsed: true\n:END:\nbody\n#+collapsed: example\n#+id: y"),
        ),
        (
            true,
            "* T\n:PROPERTIES:\n:collapsed: true\n:id: x\n:END:\n#+collapsed: example\n#+id: y".into(),
            "collapsed",
            "* T\n:PROPERTIES:\n:id: x\n:END:\n#+id: y".into(),
            Some("* T\n:PROPERTIES:\n:collapsed: true\n:END:\n#+collapsed: example"),
        ),
    ];
    for (org, raw, key, removed, stripped) in cases {
        for (raw, (removed, stripped)) in eols(&raw)
            .into_iter()
            .zip(eols(&removed).into_iter().zip(eols(stripped.unwrap_or(&raw))))
        {
            assert_eq!(edit(org, &raw, unset(key)), removed, "{raw:?}");
            for template in [false, true] {
                assert_eq!(edit(org, &raw, Edit::StripCopy { template }), stripped, "{raw:?}");
            }
        }
    }
}
