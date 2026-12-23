//! Table and board cells edit every matching line of a property.

use tine_text::block_regions::{edit, Edit};

fn cell(key: &str, value: Option<&str>) -> Edit {
    Edit::Property {
        key: key.into(),
        value: value.map(str::to_string),
        exact: true,
    }
}

fn plain(key: &str, value: Option<&str>) -> Edit {
    Edit::Property {
        key: key.into(),
        value: value.map(str::to_string),
        exact: false,
    }
}

const NEWLINES: [&str; 2] = ["\n", "\r\n"];

#[test]
fn a_new_property_must_read_back_in_its_block_format() {
    let unreadable = [
        "bad : key",
        "bad [key]",
        " ",
        " rank",
        "rank ",
        "two\twords",
        "two\u{a0}words",
        "bad[[key",
        "#+name",
        "bad;key",
        "bad((key",
        "bad{{key",
        "bad`key",
        "bad|key",
        "bad\\key",
        "a/b/c",
        "a/2",
        "a/",
        "/a",
    ];
    for (org, nl) in [false, true]
        .into_iter()
        .flat_map(|org| NEWLINES.map(|nl| (org, nl)))
    {
        let raw = if org {
            "Row\n:PROPERTIES:\n:kept: original\n:END:"
        } else {
            "Row\nkept:: original"
        }
        .replace('\n', nl);
        for key in unreadable
            .into_iter()
            .chain(org.then_some(["end", "END"]).into_iter().flatten())
        {
            for attempt in [cell(key, Some("new")), plain(key, Some("new"))] {
                assert!(edit(&raw, org, attempt).is_err(), "{org} {key:?} {nl:?}");
            }
        }
    }
}

#[test]
fn a_space_named_column_keeps_the_existing_field_spelling() {
    for (org, raw) in [
        (false, "Row\ndue-date:: original\nkept:: untouched"),
        (
            true,
            "Row\n:PROPERTIES:\n:due-date: original\n:kept: untouched\n:END:",
        ),
    ] {
        assert_eq!(
            edit(raw, org, cell("Due Date", Some("new"))),
            Ok(raw.replacen("original", "new", 1))
        );
    }
}

#[test]
fn a_space_named_cell_adds_its_folded_key_without_changing_other_bytes() {
    for (org, raw, expected) in [
        (
            false,
            "Row\nkept:: original",
            "Row\nkept:: original\ndue-date:: Friday",
        ),
        (
            false,
            "Row\n> due-date:: quoted text",
            "Row\ndue-date:: Friday\n> due-date:: quoted text",
        ),
        (
            true,
            "Row\n:PROPERTIES:\n:kept: original\n:END:",
            "Row\n:PROPERTIES:\n:kept: original\n:due-date: Friday\n:END:",
        ),
    ] {
        for nl in NEWLINES {
            let raw = raw.replace('\n', nl);
            assert_eq!(
                edit(&raw, org, cell("Due Date", Some("Friday"))),
                Ok(expected.replace('\n', nl))
            );
            assert!(edit(&raw, org, plain("Due Date", Some("Friday"))).is_err());
        }
    }
}

#[test]
fn a_cell_edits_both_lines_when_a_row_holds_both_spellings() {
    // One Markdown node and one Org drawer holding both spellings, in both
    // source orders; both columns, Set and Clear.
    for nl in NEWLINES {
        for org in [false, true] {
            for (first, second) in [("ready", "Ready"), ("Ready", "ready")] {
                let raw = if org {
                    format!("Row{nl}:PROPERTIES:{nl}:{first}: true{nl}:{second}: false{nl}:END:")
                } else {
                    format!("Row{nl}{first}:: true{nl}{second}:: false")
                };
                for key in [first, second] {
                    assert_eq!(
                        edit(&raw, org, cell(key, Some("yes"))),
                        Ok(raw.replace("true", "yes").replace("false", "yes"))
                    );
                    assert_eq!(edit(&raw, org, cell(key, Some("false"))), Ok(raw.clone()));
                    assert_eq!(edit(&raw, org, cell(key, None)), Ok("Row".into()));
                }
            }
        }
    }
}

#[test]
fn a_cell_edits_a_single_other_spelling_then_recreates_the_column_spelling() {
    for nl in NEWLINES {
        for (org, raw) in [
            (false, "Row\nready:: false"),
            (true, "Row\n:PROPERTIES:\n:ready: false\n:END:"),
        ] {
            let raw = raw.replace('\n', nl);
            let edited = edit(&raw, org, cell("Ready", Some("yes"))).unwrap();
            assert_eq!(edited, raw.replace("false", "yes"));
            let cleared = edit(&edited, org, cell("Ready", None)).unwrap();
            assert_eq!(cleared, "Row");
            let set_again = edit(&cleared, org, cell("Ready", Some("again"))).unwrap();
            let expected = if org {
                "Row\n:PROPERTIES:\n:Ready: again\n:END:"
            } else {
                "Row\nReady:: again"
            };
            assert_eq!(set_again, expected);
        }
    }
}

#[test]
fn a_cell_preserves_the_authored_separator() {
    for nl in NEWLINES {
        for (key, line, authored) in [
            ("a_b", "a-b:: false", "a-b"),
            ("a-b", "a_b:: false", "a_b"),
            ("Ship_Ped", "ship-ped:: true", "ship-ped"),
            ("ship-ped", "Ship_Ped:: true", "Ship_Ped"),
            ("Shipped", "shipped:: true", "shipped"),
        ] {
            let raw = format!("Row{nl}{line}");
            assert_eq!(
                edit(&raw, false, cell(key, Some("true"))),
                Ok(format!("Row{nl}{authored}:: true"))
            );
            assert_eq!(edit(&raw, false, cell(key, None)), Ok("Row".into()));
        }
    }
}

#[test]
fn a_cell_without_another_spelling_writes_what_the_plain_edit_writes() {
    for nl in NEWLINES {
        let drawer = "Row\n:PROPERTIES:\n:ready: false\n:END:";
        let cases = [
            (false, "Row\nready:: false", "ready", Some("true")),
            (false, "Row", "Ready", Some("yes")),
            (false, "Row\nready:: false", "ready", None),
            // A lookalike in a code block is not a property.
            (false, "Row\n```\nReady:: x\n```", "ready", Some("true")),
            (true, drawer, "ready", Some("true")),
            (true, drawer, "ready", None),
        ];
        for (org, raw, key, value) in cases {
            let raw = raw.replace('\n', nl);
            let expected = edit(&raw, org, plain(key, value));
            assert!(expected.is_ok(), "{raw:?}");
            assert_eq!(edit(&raw, org, cell(key, value)), expected, "{raw:?} {key}");
        }
    }
}

#[test]
fn a_space_named_column_never_writes_a_built_in_property() {
    for key in ["Created At", "Custom Id", "Updated At", "Background Color"] {
        for org in [false, true] {
            assert_eq!(
                edit("Row", org, cell(key, Some("x"))),
                Err("Invalid property edit".into()),
                "{key} {org}"
            );
        }
    }
}

#[test]
fn a_cell_with_repeated_identical_spellings_edits_all() {
    for nl in NEWLINES {
        let raw = format!("Row{nl}ready:: a{nl}ready:: b");
        assert_eq!(
            edit(&raw, false, cell("ready", Some("c"))),
            Ok(format!("Row{nl}ready:: c{nl}ready:: c"))
        );
    }
}

#[test]
fn a_non_cell_edit_still_folds_case_and_an_invalid_key_keeps_its_error() {
    assert_eq!(
        edit("Row\ncollapsed:: true", false, plain("Collapsed", None)),
        Ok("Row".into())
    );
    assert_eq!(
        edit("Row\nbad:: x", false, cell("bad:key", Some("y"))),
        Err("Invalid property edit".into())
    );
}

#[test]
fn both_top_level_drawers_are_edited_in_place() {
    let raw = "Row\n:PROPERTIES:\n:ready: false\n:END:\nBody\n:PROPERTIES:\n:Ready: x\n:END:";
    let spellings: Vec<_> = tine_text::block_regions::parse(raw, true)
        .properties
        .iter()
        .map(|p| p.key_range.slice(raw).to_string())
        .collect();
    // Both drawers are parsed properties.
    assert_eq!(spellings, ["ready", "Ready"]);
    assert_eq!(
        edit(raw, true, cell("ready", Some("true"))),
        Ok(raw.replace("false", "true").replace(": x", ": true"))
    );
    assert_eq!(
        edit(raw, true, cell("ready", Some("true"))),
        edit(raw, true, plain("ready", Some("true")))
    );
}

#[test]
fn a_cell_keeps_a_same_named_org_directive_and_edits_the_shown_property() {
    let raw = "Row\n#+STATUS: directive\nBody\n:PROPERTIES:\n:Status: displayed\n:END:";
    assert_eq!(
        edit(raw, true, cell("status", Some("updated"))),
        Ok(raw.replace("displayed", "updated"))
    );
}

#[test]
fn a_cell_moves_or_removes_a_row_the_final_quote_swallowed() {
    // The quote holds the row as its text, so a write never leaves it beside a new one.
    for key in ["collapsed", "logseq.order-list-type"] {
        let raw = format!("Outside\n> Something\n{key}:: true");
        assert_eq!(
            edit(&raw, false, cell(key, Some("NEW"))),
            Ok(format!("Outside\n{key}:: NEW\n> Something"))
        );
        assert_eq!(
            edit(&raw, false, cell(key, None)),
            Ok("Outside\n> Something".to_string())
        );
        assert_eq!(
            edit(&raw, false, cell(key, Some("NEW"))),
            edit(&raw, false, plain(key, Some("NEW")))
        );
        assert_eq!(
            edit(&raw, false, cell(key, None)),
            edit(&raw, false, plain(key, None))
        );
        // An accepted row above the quote and a swallowed one below it,
        // asked by the row's spelling or another one.
        let both = format!("Outside\n{key}:: false\n> Something\n{key}:: true");
        for asked in [key.to_string(), key.to_uppercase()] {
            assert_eq!(
                edit(&both, false, cell(&asked, Some("NEW"))),
                Ok(format!("Outside\n{key}:: NEW\n> Something"))
            );
            assert_eq!(
                edit(&both, false, cell(&asked, None)),
                Ok("Outside\n> Something".to_string())
            );
        }
    }
    let author = "Outside\n> Something\ntine.author:: old";
    for value in [Some("NEW"), None] {
        assert_eq!(
            edit(author, false, cell("tine.author", value)),
            edit(author, false, plain("tine.author", value))
        );
    }
}

#[test]
fn a_folded_key_moves_a_quote_swallowed_row_like_the_authored_spelling() {
    let raw = "> quote\nlogseq.order-list-type:: number";
    let authored = edit(raw, false, plain("logseq.order-list-type", Some("bullet"))).unwrap();
    assert_eq!(authored, "logseq.order-list-type:: bullet\n> quote");

    let titled = "Outside\n> quote\nlogseq.order-list-type:: number";
    let authored_titled = edit(
        titled,
        false,
        plain("logseq.order-list-type", Some("bullet")),
    )
    .unwrap();
    assert_eq!(
        authored_titled,
        "Outside\nlogseq.order-list-type:: bullet\n> quote"
    );

    for spelling in [
        "logseq.order_list_type",
        "logseq.order list type",
        "Logseq.Order-List-Type",
        "Logseq.Order_List_Type",
        "LOGSEQ.ORDER LIST TYPE",
    ] {
        assert_eq!(
            edit(raw, false, plain(spelling, Some("bullet"))),
            Ok(authored.clone()),
            "plain set {spelling:?}"
        );
        assert_eq!(
            edit(raw, false, cell(spelling, Some("bullet"))),
            Ok(authored.clone()),
            "cell set {spelling:?}"
        );
        assert_eq!(
            edit(
                raw,
                false,
                Edit::Properties {
                    values: vec![(spelling.into(), "bullet".into())],
                },
            ),
            Ok(authored.clone()),
            "batch set {spelling:?}"
        );
        assert_eq!(
            edit(raw, false, plain(spelling, None)),
            Ok("> quote".to_string()),
            "plain clear {spelling:?}"
        );
        assert_eq!(
            edit(raw, false, cell(spelling, None)),
            Ok("> quote".to_string()),
            "cell clear {spelling:?}"
        );
        assert_eq!(
            edit(titled, false, plain(spelling, Some("bullet"))),
            Ok(authored_titled.clone()),
            "titled plain set {spelling:?}"
        );
    }
}

#[test]
fn plain_and_batch_property_edits_fold_field_spellings_under_debug_invariants() {
    for nl in NEWLINES {
        // Markdown: plain set, clear, and Edit::Properties on folded spellings.
        let md = "a\ncreated_at:: old\nfoo:: 1".replace('\n', nl);
        assert_eq!(
            edit(&md, false, plain("created-at", Some("V"))),
            Ok("a\ncreated_at:: V\nfoo:: 1".replace('\n', nl))
        );
        assert_eq!(
            edit(&md, false, plain("created-at", None)),
            Ok("a\nfoo:: 1".replace('\n', nl))
        );
        assert_eq!(
            edit(
                &md,
                false,
                Edit::Properties {
                    values: vec![
                        ("created-at".into(), "V".into()),
                        ("FOO".into(), "2".into())
                    ],
                },
            ),
            Ok("a\ncreated_at:: V\nfoo:: 2".replace('\n', nl))
        );
        assert_eq!(
            edit("created_at:: old", false, plain("created-at", Some("V"))),
            Ok("created_at:: V".into())
        );
        assert_eq!(
            edit("created_at:: old", false, plain("created-at", None)),
            Ok(String::new())
        );

        // Org drawer: set, clear, and Edit::Properties on folded spellings.
        let org_only = ":PROPERTIES:\n:created_at: old\n:END:".replace('\n', nl);
        assert_eq!(
            edit(&org_only, true, plain("created-at", Some("V"))),
            Ok(":PROPERTIES:\n:created_at: V\n:END:".replace('\n', nl))
        );
        assert_eq!(
            edit(&org_only, true, plain("created-at", None)),
            Ok(String::new())
        );
        assert_eq!(
            edit(
                &org_only,
                true,
                Edit::Properties {
                    values: vec![("created-at".into(), "V".into())],
                },
            ),
            Ok(":PROPERTIES:\n:created_at: V\n:END:".replace('\n', nl))
        );
        let org_with_sibling =
            "a\n:PROPERTIES:\n:created_at: old\n:foo: 1\n:END:".replace('\n', nl);
        assert_eq!(
            edit(&org_with_sibling, true, plain("created-at", Some("V"))),
            Ok("a\n:PROPERTIES:\n:created_at: V\n:foo: 1\n:END:".replace('\n', nl))
        );
        assert_eq!(
            edit(&org_with_sibling, true, plain("created-at", None)),
            Ok("a\n:PROPERTIES:\n:foo: 1\n:END:".replace('\n', nl))
        );

        // Space-folded key on existing underscore-authored row.
        assert_eq!(
            edit("Due_Date:: a", false, plain("due date", Some("Friday"))),
            Ok("Due_Date:: Friday".into())
        );
        assert_eq!(
            edit("Due_Date:: a", false, plain("due date", None)),
            Ok(String::new())
        );
        assert_eq!(
            edit(
                "Due_Date:: a",
                false,
                Edit::Properties {
                    values: vec![("due date".into(), "Friday".into())],
                },
            ),
            Ok("Due_Date:: Friday".into())
        );
    }
}

#[test]
fn trailing_builtin_spellings_refill_in_place_without_duplicating_at_head() {
    for nl in NEWLINES {
        let cases: &[(&str, &str, &[&str])] = &[
            (
                "title\nbody\n\nid:: 123",
                "title\nbody\n\nid:: V",
                &["id", "ID", "Id", " id "],
            ),
            (
                "title\nbody\n\nID:: 123",
                "title\nbody\n\nID:: V",
                &["id", "ID", "Id", " id "],
            ),
            (
                "a\nfoo:: 1\n> quote\nid:: 1",
                "a\nfoo:: 1\n> quote\nid:: V",
                &["id", "ID", "Id", " id "],
            ),
            (
                "title\nbody\n\ncollapsed:: true",
                "title\nbody\n\ncollapsed:: V",
                &["collapsed", "Collapsed", "COLLAPSED", " collapsed "],
            ),
            (
                "title\nbody\n\nCollapsed:: true",
                "title\nbody\n\nCollapsed:: V",
                &["collapsed", "Collapsed", "COLLAPSED", " collapsed "],
            ),
            (
                "title\nbody\n\nlogseq.order-list-type:: number",
                "title\nbody\n\nlogseq.order-list-type:: V",
                &[
                    "logseq.order-list-type",
                    "logseq.order_list_type",
                    "Logseq.Order-List-Type",
                    "LOGSEQ.ORDER_LIST_TYPE",
                    "logseq.order list type",
                    " logseq.order-list-type ",
                ],
            ),
            (
                "title\nbody\n\nlogseq.order_list_type:: number",
                "title\nbody\n\nlogseq.order_list_type:: V",
                &[
                    "logseq.order-list-type",
                    "logseq.order_list_type",
                    "Logseq.Order-List-Type",
                    "logseq.order list type",
                ],
            ),
        ];
        for (raw_lf, expected_lf, spellings) in cases {
            let raw = raw_lf.replace('\n', nl);
            let expected = expected_lf.replace('\n', nl);
            for &key in *spellings {
                assert_eq!(
                    edit(&raw, false, plain(key, Some("V"))),
                    Ok(expected.clone()),
                    "plain {raw:?} {key:?}"
                );
                assert_eq!(
                    edit(&raw, false, cell(key, Some("V"))),
                    Ok(expected.clone()),
                    "cell {raw:?} {key:?}"
                );
                assert_eq!(
                    edit(
                        &raw,
                        false,
                        Edit::Properties {
                            values: vec![(key.into(), "V".into())],
                        },
                    ),
                    Ok(expected.clone()),
                    "single batch {raw:?} {key:?}"
                );
                // Mixed batch: refills trailing built-in in place and adds sibling at head.
                let mixed = edit(
                    &raw,
                    false,
                    Edit::Properties {
                        values: vec![(key.into(), "V".into()), ("rank".into(), "2".into())],
                    },
                )
                .unwrap_or_else(|e| panic!("mixed {raw:?} {key:?}: {e}"));
                let parsed = tine_text::block_regions::parse(&mixed, false);
                let target_folded = tine_base::property_key::fold_property_key(key.trim());
                let matching_count = parsed
                    .properties
                    .iter()
                    .filter(|p| tine_base::property_key::fold_property_key(&p.key) == target_folded)
                    .count();
                assert_eq!(
                    matching_count, 1,
                    "no duplicate row for {key:?} in {mixed:?}"
                );
                assert!(
                    parsed
                        .properties
                        .iter()
                        .any(|p| p.key == "rank" && p.value == "2"),
                    "sibling added in {mixed:?}"
                );
            }
        }
    }
}

#[test]
fn new_non_literal_builtin_rows_place_as_trailers_like_literal_spellings() {
    for nl in NEWLINES {
        let body = "title\nbody line".replace('\n', nl);
        for key in [
            "ID",
            "Id",
            "Collapsed",
            "COLLAPSED",
            "logseq.order_list_type",
            "Logseq.Order-List-Type",
        ] {
            // A new fold row goes where the fold command puts it: after the title.
            let fold = key.eq_ignore_ascii_case("collapsed");
            let place = |rows: String| match fold {
                true => Ok(format!("title{nl}{rows}{nl}body line")),
                false => Ok(format!("title{nl}body line{nl}{rows}")),
            };
            assert_eq!(
                edit(&body, false, plain(key, Some("V"))),
                place(format!("{key}:: V")),
                "new trailer {key:?}"
            );
            // Batch partners move to the tail together, matching literal built-ins.
            assert_eq!(
                edit(
                    &body,
                    false,
                    Edit::Properties {
                        values: vec![(key.into(), "V".into()), ("rank".into(), "2".into())],
                    },
                ),
                place(format!("{key}:: V{nl}rank:: 2")),
                "new batch trailer {key:?}"
            );
            // Quote-ending block still places before the quote.
            let quoted = format!("title{nl}> quote");
            assert_eq!(
                edit(&quoted, false, plain(key, Some("V"))),
                Ok(format!("title{nl}{key}:: V{nl}> quote")),
                "quote-ending {key:?}"
            );
            // Org keeps drawer placement.
            let org_raw = format!("title{nl}:PROPERTIES:{nl}:foo: 1{nl}:END:{nl}body");
            assert_eq!(
                edit(&org_raw, true, plain(key, Some("V"))),
                Ok(format!(
                    "title{nl}:PROPERTIES:{nl}:foo: 1{nl}:{key}: V{nl}:END:{nl}body"
                )),
                "org drawer {key:?}"
            );
        }
    }
}
