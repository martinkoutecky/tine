//! Table and board cells edit the first authored line of a property.

use tine_outline::block_regions::{edit, Edit};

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
fn a_cell_edits_only_the_first_line_when_a_row_holds_both_spellings() {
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
                        Ok(raw.replacen("true", "yes", 1))
                    );
                    let line = if org {
                        format!(":{first}: true{nl}")
                    } else {
                        format!("{first}:: true{nl}")
                    };
                    assert_eq!(edit(&raw, org, cell(key, None)), Ok(raw.replace(&line, "")));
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
fn a_cell_with_repeated_identical_spellings_only_edits_the_first() {
    for nl in NEWLINES {
        let raw = format!("Row{nl}ready:: a{nl}ready:: b");
        assert_eq!(
            edit(&raw, false, cell("ready", Some("c"))),
            Ok(format!("Row{nl}ready:: c{nl}ready:: b"))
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
fn the_gate_reads_only_the_region_the_write_touches() {
    // An Org block's other drawers are not where its properties are written.
    let raw = "Row\n:PROPERTIES:\n:ready: false\n:END:\nBody\n:PROPERTIES:\n:Ready: x\n:END:";
    let spellings: Vec<_> = tine_outline::block_regions::parse(raw, true)
        .properties
        .iter()
        .map(|p| p.key_range.slice(raw).to_string())
        .collect();
    // Both drawers are parsed properties.
    assert_eq!(spellings, ["ready", "Ready"]);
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
