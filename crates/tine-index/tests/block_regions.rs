use tine_text::block_regions::{parse, Edit};

// OG 6e7afa8eb util/property.cljs remove-empty-properties, called after
// remove-property by handler/editor.cljs set-block-property-aux!.
fn assert_last_org_drawer_entry_removed(tail: &str) {
    for nl in ["\n", "\r\n"] {
        let tail = tail.replace('\n', nl);
        for (entries, edit) in [
            (
                ":color: blue",
                Edit::Property {
                    key: "color".into(),
                    value: None,
                    exact: false,
                },
            ),
            (
                ":collapsed: true",
                Edit::Property {
                    key: "collapsed".into(),
                    value: None,
                    exact: false,
                },
            ),
            (
                ":id: real",
                Edit::Property {
                    key: "id".into(),
                    value: None,
                    exact: false,
                },
            ),
            (":id: real", Edit::StripCopy { template: false }),
            (
                ":id: real\n:template: reusable\n:template-including-parent: true",
                Edit::StripCopy { template: true },
            ),
        ] {
            let entries = entries.replace('\n', nl);
            let raw = format!("Task{nl}:PROPERTIES:{nl}{entries}{nl}:END:{tail}");
            let expected = format!("Task{tail}");
            assert_eq!(
                parse(&raw, true).apply(&raw, true, edit).unwrap(),
                expected,
                "last drawer entry in {raw:?}"
            );
        }
    }
}

#[test]
fn last_org_drawer_entry_before_directive() {
    assert_last_org_drawer_entry_removed("\n#+OWNER: retained");
}

#[test]
fn last_org_drawer_entry_before_quote() {
    assert_last_org_drawer_entry_removed("\n#+BEGIN_QUOTE\nquoted body\n#+END_QUOTE");
}

#[test]
fn last_org_drawer_entry_before_body() {
    assert_last_org_drawer_entry_removed("\nBody text");
}

#[test]
fn last_org_drawer_entry_before_child_headline() {
    assert_last_org_drawer_entry_removed("\n** Child");
}

#[test]
fn last_org_drawer_entry_at_eof() {
    assert_last_org_drawer_entry_removed("");
    assert_last_org_drawer_entry_removed("\n");
}

#[test]
fn stripping_ids_keeps_nonempty_drawers_and_folded_directives() {
    for nl in ["\n", "\r\n"] {
        let raw = "Task\n:PROPERTIES:\n:id: first\n:color: blue\n:END:\n#+OWNER: retained\n:PROPERTIES:\n:id: second\n:END:".replace('\n', nl);
        let expected =
            "Task\n:PROPERTIES:\n:color: blue\n:END:\n#+OWNER: retained".replace('\n', nl);
        assert_eq!(
            parse(&raw, true)
                .apply(&raw, true, Edit::StripCopy { template: false })
                .unwrap(),
            expected
        );
    }
}

#[test]
fn visible_body_only_removes_canonical_org_properties() {
    for nl in ["\n", "\r\n"] {
        let raw = [
            "Heading",
            "SCHEDULED: <2026-09-30 Wed>",
            ":PROPERTIES:",
            ":id: real",
            ":END:",
            "Body",
            ":PROPERTIES:",
            ":note: prose",
            ":END:",
        ]
        .join(nl);
        let regions = parse(&raw, true);
        assert_eq!(regions.id.as_ref().unwrap().value, "real");
        assert!(!regions.property("note").unwrap().primary);
        let expected = [
            "Heading",
            "SCHEDULED: <2026-09-30 Wed>",
            "Body",
            ":PROPERTIES:",
            ":note: prose",
            ":END:",
        ]
        .join(nl);
        assert_eq!(regions.apply(&raw, true, Edit::Visible).unwrap(), expected);
    }
}

#[test]
fn structural_edits_preserve_literals_and_reparse() {
    for org in [false, true] {
        let code = if org {
            "#+BEGIN_SRC text\nid:: literal\n:LOGBOOK:\nCLOCK: [2026-09-29 Tue 09:00]\n:END:\n#+END_SRC"
        } else {
            "```\nid:: literal\n:LOGBOOK:\nCLOCK: [2026-09-29 Tue 09:00]\n:END:\n```"
        };
        let raw = format!("žluťoučký\n{code}");
        let r = parse(&raw, org);
        assert!(r.properties.is_empty());
        assert!(r.drawers.is_empty());
        assert_eq!(r.literals.len(), 1);
        let next = r
            .apply(
                &raw,
                org,
                Edit::Property {
                    key: "klíč".into(),
                    value: Some("値".into()),
                    exact: false,
                },
            )
            .unwrap();
        assert!(next.contains(code));
        assert_eq!(parse(&next, org).property("klíč").unwrap().value, "値");
        let clean = parse(&next, org)
            .apply(
                &next,
                org,
                Edit::Property {
                    key: "klíč".into(),
                    value: None,
                    exact: false,
                },
            )
            .unwrap();
        assert_eq!(clean, raw);
    }
}
#[test]
fn parity_fixture_is_identical_to_native_regions() {
    let fixtures: Vec<serde_json::Value> =
        serde_json::from_str(include_str!("fixtures/block-regions.json")).unwrap();
    if std::env::var("TINE_UPDATE_GOLDEN").as_deref() == Ok("1") {
        let read = |f: &serde_json::Value| {
            let (raw, org) = (f["raw"].as_str().unwrap(), f["org"].as_bool().unwrap());
            serde_json::to_value(parse(raw, org)).unwrap()
        };
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/block-regions-native.json"
        );
        let now = serde_json::Value::from_iter(fixtures.iter().map(read));
        std::fs::write(path, now.to_string()).unwrap();
        return;
    }
    let expected: Vec<serde_json::Value> =
        serde_json::from_str(include_str!("fixtures/block-regions-native.json")).unwrap();
    assert_eq!(fixtures.len(), expected.len());
    for (f, e) in fixtures.iter().zip(expected) {
        assert_eq!(
            serde_json::to_value(parse(
                f["raw"].as_str().unwrap(),
                f["org"].as_bool().unwrap()
            ))
            .unwrap(),
            e
        );
    }
}

#[test]
fn fence_language_starts_after_three_markers_in_both_formats() {
    for org in [false, true] {
        for marker in ["````", "~~~~~"] {
            let raw = format!("{marker}js\nx\n{marker}");
            let regions = parse(&raw, org);
            assert_eq!(regions.literal_blocks[0].delim_end, 3);
            assert_eq!(
                regions.literal_blocks[0].lang,
                format!("{}js", &marker[3..])
            );
        }
    }
}

#[test]
fn folded_directive_metadata_survives_id_removal() {
    let raw = "Task\n:PROPERTIES:\n:id: original\n:END:\n#+OWNER: retained";
    let r = parse(raw, true);
    assert!(r
        .properties
        .iter()
        .any(|p| p.key.eq_ignore_ascii_case("owner")));
    let out = r
        .apply(
            raw,
            true,
            Edit::Property {
                key: "id".into(),
                value: None,
                exact: false,
            },
        )
        .unwrap();
    assert!(out.contains("#+OWNER: retained"));
}

#[test]
fn removing_adjacent_duplicate_metadata_preserves_the_body() {
    for raw in [
        "Body\nid:: first\nid:: second",
        "Body\r\nid:: first\r\nid:: second",
    ] {
        let out = parse(raw, false)
            .apply(raw, false, Edit::StripCopy { template: false })
            .unwrap();
        assert_eq!(out, "Body");
    }
}

#[test]
fn legacy_trailing_property_stays_in_place_without_touching_body() {
    let raw = "Title\nbody\nold:: legacy";
    let out = parse(raw, false)
        .apply(
            raw,
            false,
            Edit::Property {
                key: "old".into(),
                value: Some("new".into()),
                exact: false,
            },
        )
        .unwrap();
    assert_eq!(out, "Title\nbody\nold:: new");
}

#[test]
fn glued_planning_edits_detach_and_preserve_body_suffixes() {
    for org in [false, true] {
        for nl in ["\n", "\r\n"] {
            let raw =
                format!("Task{nl}DEADLINE: <2026-07-07 Tue>tail{nl}DEADLINE: <2026-07-08 Wed>尾");
            let regions = parse(&raw, org);
            let changed = regions
                .apply(
                    &raw,
                    org,
                    Edit::Planning {
                        which: "Deadline".into(),
                        value: Some("<2026-07-30 Thu>".into()),
                    },
                )
                .unwrap();
            assert_eq!(
                changed,
                format!("Task{nl}DEADLINE: <2026-07-30 Thu>{nl}tail{nl}尾")
            );
            let removed = regions
                .apply(
                    &raw,
                    org,
                    Edit::Planning {
                        which: "Deadline".into(),
                        value: None,
                    },
                )
                .unwrap();
            assert_eq!(removed, format!("Task{nl}tail{nl}尾"));
            let normalized = regions.apply(&raw, org, Edit::NormalizePlanning).unwrap();
            assert_eq!(normalized, format!("Task{nl}DEADLINE: <2026-07-07 Tue>{nl}DEADLINE: <2026-07-08 Wed>{nl}tail{nl}尾"));
            let inline = "Discuss DEADLINE: <2026-07-07 Tue>tail";
            assert!(parse(inline, org).planning.is_empty());
        }
    }
}

#[test]
fn page_header_is_the_parsers_leading_property_run() {
    use tine_text::block_regions::{page_header, page_header_only};
    let keys = |raw: &str| -> Vec<String> {
        page_header(raw)
            .entries
            .into_iter()
            .map(|e| e.key)
            .collect()
    };
    // OG reads only the first property node: a line after a blank one is prose.
    assert_eq!(keys("title:: A\n\nalias:: B\nprose"), ["title"]);
    // I-12 (Martin 2026-10-01): not properties to the parser, so not header lines.
    assert!(keys("title::A").is_empty());
    // OG (mldoc 1.5.9 + extract-blocks) reads an indented property line as a
    // page property; a `#` key stays a property, as in a block, and a property
    // node after leading prose is opening text (named differences: OG drops
    // the `#` key and reads `title` after the prose).
    assert_eq!(keys(" title:: A"), ["title"]);
    assert_eq!(keys("#tag:: x"), ["#tag"]);
    assert!(keys("prose\ntitle:: A").is_empty());
    assert_eq!(keys("title:: A\n```\nx:: y\n```\nalias:: B"), ["title"]);
    let h = page_header("klíč:: é\r\nb:: c");
    assert_eq!(h.entries.len(), 2);
    assert_eq!(h.end, "klíč:: é\r\nb:: c".len());
    assert!(page_header_only("a:: 1\nb:: 2").is_some());
    assert!(page_header_only("a:: 1\n\nb:: 2").is_none());
    assert!(page_header_only("#a:: 1").is_none());
    assert!(page_header_only("a:: 1\n").is_none());
    assert!(page_header_only("a:: 1\nprose").is_none());
    assert!(page_header_only("a:: 1\nb::2").is_none());
}

#[test]
fn literal_blocks_and_open_fence_follow_the_parser() {
    // Any fence run closes any opener; trailing blank lines are in the literal.
    let raw = "````text\nalpha\n```\nafter";
    let r = parse(raw, false);
    assert_eq!(r.literal_blocks.len(), 1);
    assert_eq!(
        r.literal_blocks[0].range.slice(raw),
        "````text\nalpha\n```\n"
    );
    assert!(r.open_fence.is_none());
    // `- ```js` opens nothing; the final lone run is the editor-state open fence.
    let raw = "- ```js\nx\n```";
    let r = parse(raw, false);
    assert!(r.literal_blocks.is_empty());
    assert_eq!(
        r.open_fence.as_ref().unwrap().start,
        raw.rfind("```").unwrap()
    );
    // Marker/priority spans are located inside the accepted header only.
    let r = parse("\u{feff}TODO [#A] x", false);
    assert_eq!(
        r.header.marker_range.unwrap().slice("\u{feff}TODO [#A] x"),
        "TODO"
    );
    assert_eq!(
        r.header
            .priority_range
            .unwrap()
            .slice("\u{feff}TODO [#A] x"),
        "[#A]"
    );
    assert!(parse("\u{85}TODO x", false).header.marker.is_none());
}

#[test]
fn header_tokens_door_equals_the_regions_header() {
    let fixtures: Vec<serde_json::Value> =
        serde_json::from_str(include_str!("fixtures/block-regions.json")).unwrap();
    for f in fixtures.iter().chain(std::iter::once(
        &serde_json::json!({"raw": "\u{85}TODO [#A] x", "org": false}),
    )) {
        let (raw, org) = (f["raw"].as_str().unwrap(), f["org"].as_bool().unwrap());
        assert_eq!(
            tine_text::block_regions::header_tokens(raw, org),
            parse(raw, org).header,
            "{raw:?}"
        );
    }
}

/// GH #721: OG writes `collapsed:: true` after a block's last line, which mldoc
/// folds into a final quote's lazy continuation. The kernel still owns the row:
/// toggling replaces it in place (never appends), removes every copy, and
/// quoted content is never touched.
#[test]
fn trailing_builtin_rows_swallowed_by_a_final_quote_stay_owned() {
    let raw = "Outside\n> Something\ncollapsed:: true";
    let r = parse(raw, false);
    let p = r.property("collapsed").expect("owned");
    assert!(p.primary);
    assert_eq!(p.value, "true");
    let set = |raw: &str, value: Option<&str>| {
        parse(raw, false)
            .apply(
                raw,
                false,
                Edit::Property {
                    key: "collapsed".into(),
                    value: value.map(str::to_string),
                    exact: false,
                },
            )
            .unwrap()
    };
    // The first collapse of a swallowed row moves it before the quote (the GH #684
    // placement) so the collapse survives a restart (GH #721 F1); it is no longer
    // a true -> true rewrite that leaves the row swallowed.
    assert_eq!(
        set(raw, Some("true")),
        "Outside\ncollapsed:: true\n> Something"
    );
    assert_eq!(set(raw, None), "Outside\n> Something");
    // Already-stacked rows (as in the report) collapse to one on the next write
    // and all disappear on expand.
    let stacked = "Outside\n> Something\ncollapsed:: true\ncollapsed:: true\ncollapsed:: true";
    assert_eq!(parse(stacked, false).properties.len(), 3);
    assert_eq!(
        set(stacked, Some("true")),
        "Outside\ncollapsed:: true\n> Something"
    );
    assert_eq!(set(stacked, None), "Outside\n> Something");
    // Visible text drops the rows.
    assert_eq!(
        parse(stacked, false)
            .apply(stacked, false, Edit::Visible)
            .unwrap(),
        "Outside\n> Something"
    );
    // Quoted rows, ordinary `key::` rows and non-built-in keys stay content.
    for plain in [
        "> collapsed:: true",
        "Outside\n> a\n> collapsed:: true",
        "Outside\n> a\nfoo:: bar",
        "> a\ncollapsed::true",
    ] {
        assert!(
            parse(plain, false).property("collapsed").is_none(),
            "{plain}"
        );
    }
    // A hidden row followed by an ordinary lazy line is not trailing metadata.
    assert!(parse("> a\ncollapsed:: true\nmore", false)
        .property("collapsed")
        .is_none());
    // A trailing accepted property node (id) after the swallowed row is kept.
    let both = "> a\ncollapsed:: true\nid:: 11111111-1111-4111-8111-111111111111";
    let r = parse(both, false);
    assert!(r.property("collapsed").is_some());
    assert!(r.id.is_some());
}

/// GH #721 review B1: the kernel must never claim an identity the parser (and
/// therefore the backend uuid index, which reads the lsdoc Properties facet)
/// does not see. lsdoc folds an uppercase `ID::` row after a final quote into
/// the quote; were the kernel to claim it, Copy block ref would reuse that id
/// without writing a parser-accepted row and the `((uuid))` would not resolve.
#[test]
fn a_swallowed_row_never_becomes_a_frontend_only_block_id() {
    let uuid = "6a1b0000-0000-4000-8000-000000000001";
    for raw in [
        format!("Intro\n> quoted\nID:: {uuid}"),
        format!("> quoted\nId:: {uuid}"),
        format!("> quoted\ncollapsed:: true\nID:: {uuid}"),
        format!("> quoted\nid:: {uuid}"),
        format!("> quoted\ncollapsed:: true\nid:: {uuid}"),
    ] {
        let kernel = parse(&raw, false).id.map(|p| p.value);
        let facet = tine_text::DocBlock::new(raw.clone()).property("id");
        assert_eq!(kernel, facet, "{raw:?}");
    }
}

#[test]
fn swallowed_rows_leave_the_render_ast_but_not_quoted_text() {
    use lsdoc::ast::{Block, Inline};
    fn quote_text(blocks: &[Block]) -> String {
        let mut out = String::new();
        for b in blocks {
            if let Block::Quote { children, .. } = b {
                for c in children {
                    if let Block::Paragraph { inline, .. } = c {
                        for i in inline {
                            match i {
                                Inline::Plain { text, .. } => out.push_str(text),
                                Inline::Break { .. } => out.push('|'),
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
        out
    }
    for (raw, expected) in [
        ("Outside\n> Something\ncollapsed:: true", "Something|"),
        (
            "Outside\n> Something\ncollapsed:: true\ncollapsed:: true\ncollapsed:: true",
            "Something|",
        ),
        ("> a\n> b\ncollapsed:: true", "a|b|"),
        ("> a\nmore\ncollapsed:: true", "a|more|"),
        // Not metadata: kept as text.
        ("> a\nfoo:: bar", "a|foo:: bar|"),
        ("> a\n> collapsed:: true", "a|collapsed:: true|"),
    ] {
        let mut text = tine_text::render::parse_block(raw, false);
        tine_text::block_regions::strip_swallowed_rows(raw, &mut text);
        assert_eq!(quote_text(text.tree()), expected, "{raw:?}");
    }
}

#[test]
fn fold_edits_round_trip_without_rewriting_other_rows() {
    for (org, open, true_row, false_row, insertion) in [
        (
            false,
            "Parent\ncollapsed:: Keep this\n#+collapsed: false",
            "collapsed:: true",
            "collapsed:: false",
            2,
        ),
        (
            false,
            "Parent\n:PROPERTIES:\n:collapsed: Keep this\n:END:",
            "collapsed:: true",
            "collapsed:: false",
            1,
        ),
        (
            true,
            "Parent\n:PROPERTIES:\n:collapsed: Keep this\n:END:\n#+collapsed: true",
            ":collapsed: true",
            ":collapsed: false",
            3,
        ),
    ] {
        for nl in ["\n", "\r\n"] {
            let source = open.replace('\n', nl);
            let with_rows = |rows: &[&str]| {
                let mut lines: Vec<_> = open.split('\n').collect();
                lines.splice(insertion..insertion, rows.iter().copied());
                lines.join(nl)
            };
            let read = |raw: &str| {
                let mut block = tine_text::DocBlock::new(raw);
                block.set_org(org);
                block.collapsed()
            };
            let write = |raw: &str, value| {
                parse(raw, org)
                    .apply(raw, org, Edit::Fold { value })
                    .unwrap()
            };

            assert!(!read(&source), "{source:?}");
            let folded = write(&source, Some(true));
            assert_eq!(folded, with_rows(&[true_row]));
            assert!(read(&folded));
            assert_eq!(write(&folded, Some(true)), folded);
            let duplicates = with_rows(&[true_row, true_row]);
            assert_eq!(write(&duplicates, None), source);
            let expanded = write(&duplicates, Some(false));
            assert_eq!(expanded, with_rows(&[false_row, false_row]));
            let mixed = with_rows(&[true_row, false_row]);
            assert!(!read(&mixed));
            assert_eq!(write(&mixed, Some(false)), mixed);
            assert_eq!(write(&mixed, Some(true)), duplicates);
            assert!(!read(&expanded));
            assert_eq!(write(&expanded, Some(false)), expanded);
            assert_eq!(write(&expanded, Some(true)), duplicates);
        }
    }
}

/// GH #721 follow-up F1: a collapse edit moves a swallowed row to a position
/// where the parser declares it as a property.
#[test]
fn collapsing_a_block_with_a_swallowed_row_writes_a_parser_accepted_row() {
    let set = |raw: &str, key: &str, value: Option<&str>| {
        parse(raw, false)
            .apply(
                raw,
                false,
                Edit::Property {
                    key: key.into(),
                    value: value.map(str::to_string),
                    exact: false,
                },
            )
            .unwrap()
    };
    let swallowed = "Outside\n> Something\ncollapsed:: true";
    let loaded = tine_text::DocBlock::new(swallowed);
    assert!(loaded.collapsed());
    assert_eq!(loaded.property("collapsed"), None);
    for (raw, expected) in [
        (swallowed, "Outside\ncollapsed:: true\n> Something"),
        // A titleless quote: the row goes above it.
        ("> a\n> b\ncollapsed:: true", "collapsed:: true\n> a\n> b"),
        // Stacked rows collapse to one.
        (
            "Outside\n> Something\ncollapsed:: true\ncollapsed:: true",
            "Outside\ncollapsed:: true\n> Something",
        ),
        // CRLF is kept.
        (
            "Outside\r\n> Something\r\ncollapsed:: true",
            "Outside\r\ncollapsed:: true\r\n> Something",
        ),
        // `collapsed:: false` swallowed, collapsing sets true before the quote.
        (
            "Outside\n> Something\ncollapsed:: false",
            "Outside\ncollapsed:: true\n> Something",
        ),
    ] {
        let out = set(raw, "collapsed", Some("true"));
        assert_eq!(out, expected, "{raw:?}");
        let reopened = tine_text::DocBlock::new(out.clone());
        assert!(reopened.collapsed(), "{raw:?}");
        assert_eq!(
            reopened.property("collapsed").as_deref(),
            Some("true"),
            "{raw:?}"
        );
        assert_eq!(set(&out, "collapsed", Some("true")), out, "{raw:?}");
        assert_eq!(set(&out, "collapsed", None).replace("\r\n", "\n"), {
            let mut body = raw.replace("\r\n", "\n");
            body = body
                .lines()
                .filter(|l| !l.starts_with("collapsed::"))
                .collect::<Vec<_>>()
                .join("\n");
            body
        });
    }
    // The other swallowed built-in moves the same way.
    assert_eq!(
        set(
            "Outside\n> Something\nlogseq.order-list-type:: number",
            "logseq.order-list-type",
            Some("number")
        ),
        "Outside\nlogseq.order-list-type:: number\n> Something"
    );
    // A row the parser already accepts (after an id node that ends the quote) and
    // quoted/ordinary lines are not swallowed: nothing moves.
    let accepted = "> a\nid:: 11111111-1111-4111-8111-111111111111\ncollapsed:: true";
    assert!(tine_text::DocBlock::new(accepted.to_string()).collapsed());
    assert_eq!(set(accepted, "collapsed", Some("true")), accepted);
    let quoted = "> a\n> collapsed:: true";
    assert_eq!(
        set(quoted, "collapsed", Some("true")),
        "collapsed:: true\n> a\n> collapsed:: true"
    );
}

/// GH #721 follow-up F3: adding a property to a block whose body is a quote must
/// place the row where the parser accepts it (before the quote, as the TS
/// `joinProps` and OG's `insert-property` do), never as a lazy quote line.
#[test]
fn a_property_added_to_a_quote_block_goes_before_the_quote() {
    let set = |raw: &str, key: &str, value: &str| {
        parse(raw, false)
            .apply(
                raw,
                false,
                Edit::Property {
                    key: key.into(),
                    value: Some(value.to_string()),
                    exact: false,
                },
            )
            .unwrap()
    };
    for (raw, key, expected) in [
        ("> q", "foo", "foo:: 1\n> q"),
        ("> q", "collapsed", "collapsed:: 1\n> q"),
        ("> a\n> b", "foo", "foo:: 1\n> a\n> b"),
        ("Title\n> q", "foo", "Title\nfoo:: 1\n> q"),
        ("Title\n> q", "collapsed", "Title\ncollapsed:: 1\n> q"),
        // After the property node already at the head.
        (
            "Title\nbar:: 2\n> q",
            "collapsed",
            "Title\nbar:: 2\ncollapsed:: 1\n> q",
        ),
        ("bar:: 2\n> q", "foo", "bar:: 2\nfoo:: 1\n> q"),
        // Several quotes: titleless rows go above the first line, never into it.
        ("> a\n\n> b", "foo", "foo:: 1\n> a\n\n> b"),
        ("Title\n> a\n\n> b", "foo", "Title\nfoo:: 1\n> a\n\n> b"),
        (
            "> a\n\n> b\ncollapsed:: true",
            "collapsed",
            "collapsed:: 1\n> a\n\n> b",
        ),
        // A titleless quote followed by ordinary text: the first line is still quoted.
        ("> a\n\nbody", "foo", "foo:: 1\n> a\n\nbody"),
        ("> a\n\nbody", "collapsed", "collapsed:: 1\n> a\n\nbody"),
        // A callout is a quote.
        ("> [!TIP]\n> helpful", "foo", "foo:: 1\n> [!TIP]\n> helpful"),
        // A swallowed built-in row does not drag the new row into the quote.
        (
            "> q\ncollapsed:: true",
            "foo",
            "foo:: 1\n> q\ncollapsed:: true",
        ),
        // CRLF.
        ("> q\r\n> r", "foo", "foo:: 1\r\n> q\r\n> r"),
        // Bodies that are not a trailing quote keep their placement.
        ("Title\nbody", "foo", "Title\nfoo:: 1\nbody"),
        ("Title\nbody", "collapsed", "Title\ncollapsed:: 1\nbody"),
        ("a > b", "foo", "a > b\nfoo:: 1"),
    ] {
        let out = set(raw, key, "1");
        assert_eq!(out, expected, "{raw:?} + {key}");
        // The parser accepts the new row, and the quote text is untouched.
        let doc = tine_text::DocBlock::new(out.clone());
        assert_eq!(doc.property(key).as_deref(), Some("1"), "{out:?}");
    }
}

/// A Markdown block that opens with a drawer (`- :LOGBOOK:` with no title).
/// Before: the head position was "after the first line", i.e. inside the
/// drawer, so a new property or planning line was written into the logbook
/// (debug builds: the I-4 drawer assertion panicked; release builds and the
/// window's wasm: the row silently became logbook text, so the property was
/// lost on reload and the logbook gained a foreign line). OG
/// `frontend.util.property/insert-property` prepends the property when
/// `frontend.util.block-content/has-title?` is false (the first AST node is a
/// Drawer, not a Paragraph/Heading): Markdown `(cons new-property-s lines)`.
/// With a title it goes after the title (and planning), before the drawer; Org
/// builds `[title] scheduled deadline [properties] body`. An Org block's first
/// line is its heading (an empty heading is the leading `\n` below).
#[test]
fn a_property_added_to_a_block_opening_with_a_logbook_stays_outside_the_drawer() {
    const CLOCK: &str = "CLOCK: [2026-10-01 Wed 10:00]--[2026-10-01 Wed 10:05] =>  00:05:00";
    let lb = format!(":LOGBOOK:\n{CLOCK}\n:END:");
    let logbook = |raw: &str, org: bool| -> Vec<String> {
        parse(raw, org)
            .drawers
            .iter()
            .map(|d| {
                d.range
                    .slice(raw)
                    .trim_end_matches(['\r', '\n'])
                    .to_string()
            })
            .collect()
    };
    let accepted = |raw: &str, org: bool, key: &str| {
        let mut b = tine_text::DocBlock::new(raw.to_string());
        b.set_org(org);
        b.property(key)
    };
    let set = |raw: &str, org: bool, key: &str| {
        parse(raw, org)
            .apply(
                raw,
                org,
                Edit::Property {
                    key: key.into(),
                    value: Some("true".into()),
                    exact: false,
                },
            )
            .unwrap()
    };
    // (raw, org, key, expected) for LF; each also runs as CRLF.
    let cases: Vec<(String, bool, &str, String)> = vec![
        // Titleless Markdown: OG prepends, a fold row too. `id` keeps Tine's trailer
        // placement (end of block), which never entered the drawer.
        (lb.clone(), false, "foo", format!("foo:: true\n{lb}")),
        (
            lb.clone(),
            false,
            "heading",
            format!("heading:: true\n{lb}"),
        ),
        (lb.clone(), false, "id", format!("{lb}\nid:: true")),
        (
            lb.clone(),
            false,
            "collapsed",
            format!("collapsed:: true\n{lb}"),
        ),
        (
            format!("{lb}\nbody"),
            false,
            "foo",
            format!("foo:: true\n{lb}\nbody"),
        ),
        (
            ":LOGBOOK:\n:END:".into(),
            false,
            "foo",
            "foo:: true\n:LOGBOOK:\n:END:".into(),
        ),
        // Titleless Org (empty heading): the drawer follows the empty title.
        (
            format!("\n{lb}"),
            true,
            "foo",
            format!("\n:PROPERTIES:\n:foo: true\n:END:\n{lb}"),
        ),
        (
            format!("\n{lb}"),
            true,
            "collapsed",
            format!("\n:PROPERTIES:\n:collapsed: true\n:END:\n{lb}"),
        ),
        (
            "\n:LOGBOOK:\n:END:".into(),
            true,
            "id",
            "\n:PROPERTIES:\n:id: true\n:END:\n:LOGBOOK:\n:END:".into(),
        ),
        // Titled (the card's shape): after the title, before the drawer.
        (
            format!("title\n{lb}"),
            false,
            "foo",
            format!("title\nfoo:: true\n{lb}"),
        ),
        (
            format!("title\n{lb}"),
            false,
            "collapsed",
            format!("title\ncollapsed:: true\n{lb}"),
        ),
        (
            format!("title\n{lb}"),
            true,
            "collapsed",
            format!("title\n:PROPERTIES:\n:collapsed: true\n:END:\n{lb}"),
        ),
        // Planning plus logbook: after the planning, before the drawer.
        (
            format!("title\nSCHEDULED: <2026-10-01 Wed>\nDEADLINE: <2026-10-02 Thu>\n{lb}"),
            false,
            "foo",
            format!(
                "title\nSCHEDULED: <2026-10-01 Wed>\nDEADLINE: <2026-10-02 Thu>\nfoo:: true\n{lb}"
            ),
        ),
        (
            format!("title\nSCHEDULED: <2026-10-01 Wed>\n{lb}"),
            true,
            "foo",
            format!("title\nSCHEDULED: <2026-10-01 Wed>\n:PROPERTIES:\n:foo: true\n:END:\n{lb}"),
        ),
        // Logbook after existing properties: the new row joins them.
        (
            format!("title\nbar:: 1\n{lb}"),
            false,
            "foo",
            format!("title\nbar:: 1\nfoo:: true\n{lb}"),
        ),
        (
            format!("bar:: 1\n{lb}"),
            false,
            "foo",
            format!("bar:: 1\nfoo:: true\n{lb}"),
        ),
        (
            format!("title\n:PROPERTIES:\n:bar: 1\n:END:\n{lb}"),
            true,
            "foo",
            format!("title\n:PROPERTIES:\n:bar: 1\n:foo: true\n:END:\n{lb}"),
        ),
    ];
    for (raw, org, key, expected) in cases {
        for nl in ["\n", "\r\n"] {
            let (raw, expected) = (raw.replace('\n', nl), expected.replace('\n', nl));
            let out = set(&raw, org, key);
            assert_eq!(out, expected, "org={org} {raw:?} + {key}");
            assert_eq!(
                logbook(&out, org),
                logbook(&raw, org),
                "logbook bytes {out:?}"
            );
            assert_eq!(accepted(&out, org, key).as_deref(), Some("true"), "{out:?}");
        }
    }
}

/// Sibling of the drawer-first head position: a planning line (date picker,
/// `Edit::Planning`) also goes before an opening Markdown logbook, never into it.
#[test]
fn planning_never_enters_an_opening_logbook() {
    for nl in ["\n", "\r\n"] {
        let lb = ":LOGBOOK:\nCLOCK: [2026-10-01 Wed 10:00]\n:END:".replace('\n', nl);
        let out = parse(&lb, false)
            .apply(
                &lb,
                false,
                Edit::Planning {
                    which: "Scheduled".into(),
                    value: Some("<2026-10-03 Sat>".into()),
                },
            )
            .unwrap();
        // After an empty first line: the block has no title text (GH #1012).
        assert_eq!(out, format!("{nl}SCHEDULED: <2026-10-03 Sat>{nl}{lb}"));
        // Read back as the block's schedule (inside the drawer it was not).
        let block = tine_text::doc::DocBlock::new(out.replace("\r\n", "\n"));
        assert!(
            block
                .scheduled()
                .is_some_and(|date| date.contains("2026-10-03")),
            "{:?}",
            block.scheduled()
        );
    }
}

/// The edit-exit planning tidy-up (`Block.tsx` runs `normalizePlanning`
/// whenever editing ends) moves a SCHEDULED line written after a leading
/// logbook to above the drawer, where it is read, never into the logbook.
#[test]
fn edit_exit_planning_tidy_up_hoists_above_an_opening_logbook() {
    for nl in ["\n", "\r\n"] {
        let lb = ":LOGBOOK:\nCLOCK: [2026-10-01 Wed 10:00]\n:END:".replace('\n', nl);
        let raw = format!("{lb}{nl}SCHEDULED: <2026-10-03 Sat>");
        let out = parse(&raw, false)
            .apply(&raw, false, Edit::NormalizePlanning)
            .unwrap();
        assert_eq!(out, format!("{nl}SCHEDULED: <2026-10-03 Sat>{nl}{lb}"));
        let block = tine_text::doc::DocBlock::new(out.replace("\r\n", "\n"));
        assert!(block
            .scheduled()
            .is_some_and(|date| date.contains("2026-10-03")));
        // A fixed point: tidying again changes nothing.
        assert_eq!(
            parse(&out, false)
                .apply(&out, false, Edit::NormalizePlanning)
                .unwrap(),
            out
        );
    }
}

fn planning(which: &str, value: &str) -> Edit {
    Edit::Planning {
        which: which.into(),
        value: Some(value.into()),
    }
}

/// GH #1012: Logseq reads a block's first line as its title and takes no date
/// from it, so planning written on a block without title text goes after an
/// empty first line. Every
/// kind the edit accepts, both formats, CRLF, and a second kind picked after
/// the first (which goes below the first, as on a titled block).
#[test]
fn planning_on_a_block_without_title_text_goes_after_an_empty_first_line() {
    const S: &str = "SCHEDULED: <2026-10-03 Sat>";
    const D: &str = "DEADLINE: <2026-10-04 Sun>";
    const LB: &str = ":LOGBOOK:\nCLOCK: [2026-10-01 Wed 10:00]\n:END:";
    // (org, metadata the block opens with); "" is an empty block.
    let shapes: [(bool, &str); 7] = [
        (false, ""),
        (false, LB),
        (false, "id:: 6679-abc"),
        (false, "foo:: bar"),
        (true, ""),
        (true, LB),
        (true, ":PROPERTIES:\n:id: 6679-abc\n:END:"),
    ];
    for (org, rest) in shapes {
        for nl in ["\n", "\r\n"] {
            if !rest.contains('\n') && nl == "\r\n" {
                continue; // a one-line block has no line ending to follow
            }
            let rest = rest.replace('\n', nl);
            let tail = |lines: &[&str]| {
                let mut out = format!("{nl}{}", lines.join(nl));
                if !rest.is_empty() {
                    out.push_str(nl);
                    out.push_str(&rest);
                }
                out
            };
            for (first, first_line, second, second_line) in [
                ("Scheduled", S, "Deadline", D),
                ("Deadline", D, "Scheduled", S),
            ] {
                let value = |line: &str| line.split_once(": ").unwrap().1.to_string();
                let once = parse(&rest, org)
                    .apply(&rest, org, planning(first, &value(first_line)))
                    .unwrap();
                assert_eq!(once, tail(&[first_line]), "org={org} {rest:?} + {first}");
                let twice = parse(&once, org)
                    .apply(&once, org, planning(second, &value(second_line)))
                    .unwrap();
                assert_eq!(
                    twice,
                    tail(&[first_line, second_line]),
                    "org={org} {rest:?} + {first} + {second}"
                );
                // Both lists the parser keeps have both dates, neither on line 0.
                let regions = parse(&twice, org);
                let mut kinds: Vec<_> = regions.planning.iter().map(|p| p.kind.as_str()).collect();
                kinds.sort();
                assert_eq!(kinds, ["Deadline", "Scheduled"], "{twice:?}");
                assert!(regions.planning.iter().all(|p| p.line.0 > 0), "{twice:?}");
                let text = tine_text::render::parse_block(&twice, org);
                let shown = tine_text::block_regions::top_level_render_planning(&twice, &text);
                let mut kinds: Vec<_> = shown.iter().map(|p| p.kind).collect();
                kinds.sort();
                assert_eq!(kinds, ["Deadline", "Scheduled"], "{twice:?}");
                assert!(shown.iter().all(|p| p.line_start > 0), "{twice:?}");
            }
            // Closed, which the edit also accepts, follows the same rule.
            let closed = parse(&rest, org)
                .apply(&rest, org, planning("Closed", "[2026-10-05 Mon 09:00]"))
                .unwrap();
            assert_eq!(
                closed,
                tail(&["CLOSED: [2026-10-05 Mon 09:00]"]),
                "{rest:?}"
            );
            let regions = parse(&closed, org);
            assert!(
                regions
                    .planning
                    .iter()
                    .any(|p| p.kind == "Closed" && p.line.0 > 0),
                "{closed:?}"
            );
        }
    }
}

/// Replacing or clearing a date on a block without title text keeps the empty
/// first line.
#[test]
fn replace_and_clear_below_an_empty_first_line() {
    let lb = ":LOGBOOK:\nCLOCK: [2026-10-01 Wed 10:00]\n:END:";
    for org in [false, true] {
        let raw = "\nSCHEDULED: <2026-10-03 Sat>";
        let edit = |raw: &str, value: Option<&str>| {
            parse(raw, org)
                .apply(
                    raw,
                    org,
                    Edit::Planning {
                        which: "Scheduled".into(),
                        value: value.map(Into::into),
                    },
                )
                .unwrap()
        };
        assert_eq!(
            edit(raw, Some("<2026-10-09 Fri>")),
            "\nSCHEDULED: <2026-10-09 Fri>"
        );
        assert_eq!(edit(raw, None), "");
        let with_lb = format!("\nSCHEDULED: <2026-10-03 Sat>\n{lb}");
        let cleared = edit(&with_lb, None);
        assert_eq!(cleared, format!("\n{lb}"), "org={org}");
        assert_eq!(
            edit(&cleared, Some("<2026-10-09 Fri>")),
            format!("\nSCHEDULED: <2026-10-09 Fri>\n{lb}"),
            "org={org}"
        );
    }
    // A titled block is unchanged by the rule.
    assert_eq!(
        parse("x", false)
            .apply("x", false, planning("Scheduled", "<2026-10-03 Sat>"))
            .unwrap(),
        "x\nSCHEDULED: <2026-10-03 Sat>"
    );
}

/// The edit-exit tidy-up hoists planning written below an opening logbook; on a
/// block without title text the hoisted planning goes after an empty first line,
/// and tidying again is a fixed point. A new Org properties drawer moves nothing.
#[test]
fn hoisted_planning_goes_after_an_empty_first_line() {
    for nl in ["\n", "\r\n"] {
        let lb = ":LOGBOOK:\nCLOCK: [2026-10-01 Wed 10:00]\n:END:".replace('\n', nl);
        let raw = format!("{lb}{nl}SCHEDULED: <2026-10-03 Sat>");
        for org in [false, true] {
            let out = parse(&raw, org)
                .apply(&raw, org, Edit::NormalizePlanning)
                .unwrap();
            assert_eq!(
                out,
                format!("{nl}SCHEDULED: <2026-10-03 Sat>{nl}{lb}"),
                "org={org}"
            );
            assert_eq!(
                parse(&out, org)
                    .apply(&out, org, Edit::NormalizePlanning)
                    .unwrap(),
                out
            );
        }
        let out = parse(&raw, true)
            .apply(
                &raw,
                true,
                Edit::Property {
                    key: "foo".into(),
                    value: Some("bar".into()),
                    exact: false,
                },
            )
            .unwrap();
        assert_eq!(out, format!(":PROPERTIES:{nl}:foo: bar{nl}:END:{nl}{raw}"));
    }
}

/// The window's region JSON names `opaque_regions` only when a region is
/// opaque; the checkpoint's positional binary form always carries the field,
/// so a decoded block keeps its opaque regions.
#[test]
fn opaque_regions_travel_in_json_and_in_the_binary_form() {
    let plain = parse("Title\n:PROPERTIES:\n:id: A\n:END:\nafter", true);
    let opaque = parse("Title\n:PROPERTIES:\n:id: A\n:END: keep\nafter", true);
    assert!(plain.opaque_regions.is_empty());
    assert_eq!(opaque.opaque_regions, [0]);
    for regions in [&plain, &opaque] {
        let json = serde_json::to_string(regions).unwrap();
        assert_eq!(
            json.contains("opaque_regions"),
            !regions.opaque_regions.is_empty()
        );
        let bytes = postcard::to_stdvec(regions).unwrap();
        let back: tine_text::block_regions::BlockRegions = postcard::from_bytes(&bytes).unwrap();
        assert_eq!(&back, regions);
    }
}

/// GH #1012, the way back: a date picked on a block an older Tine dated on its first
/// line takes that date's place below an empty first line, and is read there. A date
/// of another kind and other words stay.
#[test]
fn a_picked_date_replaces_the_first_line_date_of_its_kind() {
    const OLD: &str = "SCHEDULED: <2026-10-03 Sat 09:30 .+1w>";
    const NEW: &str = "SCHEDULED: <2026-10-09 Fri>";
    const D: &str = "DEADLINE: <2026-10-04 Sun>";
    const LB: &str = ":LOGBOOK:\nCLOCK: [2026-10-01 Thu 10:00]\n:END:";
    const ASK: &str = "SCHEDULED: <ask Alice about the release>";
    const LATER: &str = "SCHEDULED: <2026-10-03 100 people>";
    const BARE: &str = "SCHEDULED: <2026-10-03>";
    const RANGE: &str = "SCHEDULED: <2026-10-03 09:00-10:00>";
    const LONG: &str = "SCHEDULED: <2026-10-03 Sat 09:00-10:00>";
    const OPEN: &str = "SCHEDULED: <2026-10-03 09:00";
    const PROPS: &str = ":PROPERTIES:\n:id: 6679-abc\n:END:";
    let cases = [
        (OLD.to_string(), format!("\n{NEW}")),
        // Only the date lsdoc reads at the start of the line is replaced. One without a
        // weekday, a later one, and words in the brackets stand as they are.
        (BARE.into(), format!("{BARE}\n{NEW}")),
        (RANGE.into(), format!("{RANGE}\n{NEW}")),
        (format!("{D} {OLD}"), format!("{D} {OLD}\n{NEW}")),
        (format!("{D} {LONG}"), format!("{D} {LONG}\n{NEW}")),
        (format!("{OLD}  {LONG} "), format!("{LONG} \n{NEW}")),
        (format!("{BARE} {OLD}"), format!("{BARE} {OLD}\n{NEW}")),
        (format!("{OPEN}\nmore"), format!("{OPEN}\n{NEW}\nmore")),
        (ASK.into(), format!("{ASK}\n{NEW}")),
        (LATER.into(), format!("{LATER}\n{NEW}")),
        (format!("{OLD}  \n{LB}"), format!("\n{NEW}\n{LB}")),
        (format!("{OLD}\n{PROPS}"), format!("\n{NEW}\n{PROPS}")),
        (format!("{OLD}\nmore text"), format!("\n{NEW}\nmore text")),
        (format!("{OLD} {D}"), format!("{D}\n{NEW}")),
        (D.to_string(), format!("{D}\n{NEW}")),
        (format!("{OLD}\n{OLD}"), format!("\n{NEW}")),
        // The date is asked for in the text without the old title: here it is read.
        (format!("{OLD}\n: meaning"), format!("\n{NEW}\n: meaning")),
        // Words beside it: the block's date as before, and still its date after.
        (format!("{OLD} call Bob"), format!("\n{NEW}\n call Bob")),
    ];
    for org in [false, true] {
        for nl in ["\n", "\r\n"] {
            for (raw, expected) in &cases {
                if nl == "\r\n" && !raw.contains('\n') {
                    continue; // a one-line block has no line ending to follow
                }
                let (raw, expected) = (raw.replace('\n', nl), expected.replace('\n', nl));
                let out = parse(&raw, org)
                    .apply(&raw, org, planning("Scheduled", "<2026-10-09 Fri>"))
                    .unwrap();
                assert_eq!(out, expected, "org={org} {raw:?}");
                let mut block = tine_text::doc::DocBlock::new(&out);
                block.set_org(org);
                assert_eq!(block.scheduled(), Some("2026-10-09 Fri"), "{out:?}");
            }
        }
    }
}

/// GH #1012: clearing a date takes away every date the picker acts on, the one the title
/// line starts with too. Every other date on that line and other words stay.
#[test]
fn clearing_a_date_takes_the_first_line_date_of_its_kind_too() {
    const OLD: &str = "SCHEDULED: <2026-10-03 Sat 09:30 .+1w>";
    const D: &str = "DEADLINE: <2026-10-04 Sun>";
    const LB: &str = ":LOGBOOK:\nCLOCK: [2026-10-01 Thu 10:00]\n:END:";
    const ASK: &str = "SCHEDULED: <ask Alice about the release>";
    const BARE: &str = "SCHEDULED: <2026-10-03 09:30 .+1w>";
    let cases = [
        (OLD.to_string(), String::new()),
        (BARE.into(), BARE.into()),
        (format!("{BARE}\n{OLD}\nmore"), format!("{BARE}\nmore")),
        (format!("{OLD}\n{LB}"), format!("\n{LB}")),
        (format!("{OLD}\nmore text"), "\nmore text".into()),
        (format!("{OLD} {D}"), D.into()),
        (format!("{D} {OLD}\nmore"), format!("{D} {OLD}\nmore")),
        (format!("{OLD}\n{D}"), format!("\n{D}")),
        (format!("{OLD}\n{OLD}\n{D}\nmore"), format!("\n{D}\nmore")),
        (D.into(), D.into()),
        (ASK.into(), ASK.into()),
        (format!("{ASK}\n{OLD}\nmore"), format!("{ASK}\nmore")),
    ];
    for org in [false, true] {
        for nl in ["\n", "\r\n"] {
            for (raw, expected) in &cases {
                let (raw, expected) = (raw.replace('\n', nl), expected.replace('\n', nl));
                let clear = Edit::Planning {
                    which: "Scheduled".into(),
                    value: None,
                };
                let out = parse(&raw, org).apply(&raw, org, clear).unwrap();
                assert_eq!(out, expected, "org={org} {raw:?}");
                let after = parse(&out, org);
                assert_eq!(after.picked_over_date("Scheduled"), None, "{out:?}");
            }
        }
    }
}

/// GH #1012: every small block, every clear and every write of a date: the dates the
/// picker acts on go, the new one is the block's, and all else stands in its order.
#[test]
fn a_date_written_or_cleared_leaves_the_rest_of_every_small_block() {
    const ROWS: [&str; 4] = ["SCHEDULED:", "DEADLINE:", "word", ""];
    const TITLES: [&[&str]; 18] = [
        &[""],
        &["title"],
        &["SCHEDULED: <2026-10-01>"],
        &["SCHEDULED: <2026-10-01 09:00-10:00>"],
        &["SCHEDULED: <2026-10-01 call Bob>"],
        &["SCHEDULED: <ask Alice about the release>"],
        &["SCHEDULED: <2026-10-01"],
        &["SCHEDULED: <2026-10-01 Thu"],
        &["SCHEDULED: <2026-10-01>", "DEADLINE: <2026-10-02 Fri>"],
        &["SCHEDULED: <2026-10-01>", "deadline: <2026-10-02>"],
        &["SCHEDULED: <2026-10-01>", "CLOSED: [2026-11-21]"],
        &["SCHEDULED: <2026-10-01 Thu>", "CLOSED: [2026-11-21]"],
        &[
            "DEADLINE: <2026-10-01 Thu>",
            "SCHEDULED: <2026-10-02 Fri 09:00-10:00>",
        ],
        &["SCHEDULED: <2026-10-01 Thu 09:30 .+1w>"],
        &["DEADLINE: <2026-10-01 Thu>"],
        &["SCHEDULED: <2026-10-01 Thu>", "call Bob"],
        &["SCHEDULED: <2026-10-01 Thu>", "DEADLINE: <2026-10-02 Fri>"],
        &["DEADLINE: <2026-10-01 Thu>", "SCHEDULED: <2026-10-02 Fri>"],
    ];
    // Each date below the title is its own; the middle one has a time and a repeat.
    let row = |row: usize, at: usize| match (ROWS[row], at) {
        (key, 1) if row < 2 => format!("{key} <2026-10-11 Sun 10:00 ++2d>"),
        (key, _) if row < 2 => format!("{key} <2026-10-1{at} {}>", ["Sat", "", "Mon"][at]),
        (text, _) => text.to_string(),
    };
    let mut bodies: Vec<Vec<String>> = vec![vec![]];
    for at in 0..3 {
        let longest: Vec<_> = bodies.iter().filter(|b| b.len() == at).cloned().collect();
        for body in longest {
            bodies.extend((0..ROWS.len()).map(|r| [body.clone(), vec![row(r, at)]].concat()));
        }
    }
    assert_eq!(bodies.len(), 85);
    let bodies = &bodies;
    let forms = (0..8).map(|n| (["\n", "\r\n"][n & 1], n & 2 > 0, n & 4 > 0));
    let every = |(nl, end, org): (&str, bool, bool)| {
        for (title, body) in TITLES
            .iter()
            .flat_map(|t| bodies.iter().map(move |b| (t, b)))
        {
            let mut raw = [&[title.join(" ")], &body[..]].concat().join(nl);
            raw.push_str(if end { nl } else { "" });
            for (which, value) in ["Scheduled", "Deadline"].into_iter().flat_map(|which| {
                [
                    None,
                    Some("<2026-11-09 Mon>"),
                    Some("<2026-11-09 Mon 08:15 .+1w>"),
                ]
                .map(|value| (which, value))
            }) {
                let label = format!("org={org} {raw:?} {which} {value:?}");
                let edit = |raw: &str| {
                    let edit = Edit::Planning {
                        which: which.into(),
                        value: value.map(Into::into),
                    };
                    std::panic::catch_unwind(|| parse(raw, org).apply(raw, org, edit).unwrap())
                        .unwrap_or_else(|_| panic!("{label}"))
                };
                let out = edit(&raw);
                let key = format!("{}:", which.to_uppercase());
                let new = value.map(|value| format!("{key} {value}"));
                let mut rest = out.clone();
                if let Some(new) = &new {
                    assert_eq!(out.matches(new.as_str()).count(), 1, "{label} -> {out:?}");
                    rest = out.replacen(new.as_str(), "", 1);
                }
                // What stands beside the dates taken, word for word and in its order.
                // On the title line that is the first, if lsdoc reads it: a word after the
                // day is a weekday to it, any word.
                let weekday = [" Thu", " call"].iter().any(|word| title[0].contains(word));
                let first = title[0].starts_with(&key) && weekday && title[0].ends_with('>');
                let own = body.iter().map(String::as_str);
                let own = own.filter(|text| !text.starts_with(&key));
                let kept = title.iter().copied().skip(usize::from(first)).chain(own);
                let kept: Vec<_> = kept.flat_map(str::split_whitespace).collect();
                let left: Vec<_> = rest.split_whitespace().collect();
                assert_eq!(left, kept, "{label} -> {out:?}");
                let bare = |text: &str| text.replace("\r\n", "").contains(['\r', '\n']);
                assert!(!raw.contains("\r\n") || !bare(&out), "{label} -> {out:?}");
                let mut block = tine_text::doc::DocBlock::new(&out);
                block.set_org(org);
                let shown = [block.scheduled(), block.deadline()][usize::from(which == "Deadline")];
                assert_eq!(
                    shown,
                    value.map(|v| &v[1..v.len() - 1]),
                    "{label} -> {out:?}"
                );
                let picked = parse(&out, org).picked_over_date(which).is_some();
                assert_eq!(picked, value.is_some(), "{label} -> {out:?}");
                if value.is_none() {
                    assert_eq!(edit(&out), out, "again: {label}");
                }
            }
        }
    };
    std::thread::scope(|threads| {
        for form in forms {
            threads.spawn(move || every(form));
        }
    });
}

/// GH #1012: the picker starts from the date its pick replaces, with the time and repeat,
/// also where that date is title text; it starts from none a pick leaves standing.
#[test]
fn the_picker_starts_from_the_date_a_pick_replaces() {
    let week = serde_json::json!([["Dotted"], ["Week"], 1]);
    for org in [false, true] {
        for (raw, day, timed) in [
            ("SCHEDULED: <2026-11-21 Sat 09:00 .+1w>", 21, true),
            // The block's own date comes before the one in its title.
            (
                "SCHEDULED: <2026-11-21 Sat>\nSCHEDULED: <2026-11-22 Sun>",
                22,
                false,
            ),
        ] {
            let regions = parse(raw, org);
            let date = regions.picked_over_date("Scheduled").unwrap();
            assert_eq!(date["date"]["day"], day, "org={org} {raw:?}");
            assert_eq!(date["time"]["hour"] == 9, timed, "org={org} {raw:?}");
            assert_eq!(date["repetition"] == week, timed, "org={org} {raw:?}");
        }
        for raw in [
            "SCHEDULED: <ask Alice>",
            "SCHEDULED: <2026-11-21>",
            "SCHEDULED: <2026-11-21 09:00-10:00>",
            "DEADLINE: <2026-11-20 Fri> SCHEDULED: <2026-11-21 Sat>",
            "DEADLINE: <2026-11-20 Fri>",
            "<2026-11-20 Fri>",
            "x",
        ] {
            assert_eq!(parse(raw, org).picked_over_date("Scheduled"), None, "{raw}");
        }
    }
}

/// GH #1012: no edit turns a dated block into an undated one by leaving its date as
/// the first line. Every edit that can empty the lines above a date, both formats.
#[test]
fn an_edit_never_leaves_a_blocks_date_as_its_first_line() {
    const S: &str = "SCHEDULED: <2026-10-03 Sat>";
    let remove = |key: &str| Edit::Property {
        key: key.into(),
        value: None,
        exact: false,
    };
    let drawer = |rows: &str| format!(":PROPERTIES:\n{rows}\n:END:\n");
    let mut cases = Vec::new();
    for date in [
        S,
        "SCHEDULED: <2026-10-03>",
        "SCHEDULED: <2026-10-03 09:00",
        "\u{feff}SCHEDULED: <2026-10-03 Sat>",
        "CLOSED: [2026-10-03 Sat]",
    ] {
        cases.extend([
            (false, format!("foo:: bar\n{date}"), remove("foo")),
            (false, format!("id:: x1\n{date}"), remove("id")),
            (false, format!("id:: x1\n{date}"), Edit::Visible),
            (
                false,
                format!("collapsed:: true\n{date}"),
                Edit::Fold { value: None },
            ),
            (
                false,
                format!("id:: x1\n{date}"),
                Edit::StripCopy { template: true },
            ),
            (
                true,
                format!("{}{date}", drawer(":foo: bar")),
                remove("foo"),
            ),
            (true, format!("{}{date}", drawer(":id: x1")), Edit::Visible),
            (
                true,
                format!("{}{date}", drawer(":id: x1")),
                Edit::StripCopy { template: true },
            ),
        ]);
    }
    for (org, raw, edit) in cases {
        let label = format!("org={org} {raw:?} {edit:?}");
        let date = raw.lines().last().unwrap().to_string();
        let out = parse(&raw, org).apply(&raw, org, edit).unwrap();
        assert_eq!(out, format!("\n{date}"), "{label}");
    }
    // CRLF keeps its line ending.
    let raw = format!("foo:: bar\r\n{S}");
    let out = parse(&raw, false).apply(&raw, false, remove("foo"));
    assert_eq!(out.unwrap(), format!("\r\n{S}"));
    // A copy that loses the id it shares keeps its date.
    let raw = format!("id:: x1\n{S}");
    let out = parse(&raw, false).strip_primary_id(&raw, false);
    assert_eq!(out, format!("\n{S}"));
    // A date that was title text before the edit stays title text.
    let raw = format!("{S}\nfoo:: bar");
    let out = parse(&raw, false).apply(&raw, false, remove("foo"));
    assert_eq!(out.unwrap(), S);
}

/// `title_dates` is in the window's JSON only when there are any, and always in the
/// checkpoint's positional binary form.
#[test]
fn title_dates_travel_in_json_and_in_the_binary_form() {
    for (raw, titled, date) in [
        ("x\nSCHEDULED: <2026-10-03 Sat>", false, false),
        ("SCHEDULED: <2026-10-03>", true, false),
        ("SCHEDULED: <2026-10-03 Sat>", true, true),
    ] {
        let regions = parse(raw, false);
        assert_eq!(regions.title_dates.is_some(), titled);
        assert_eq!(regions.title_date.is_some(), date);
        let json = serde_json::to_string(&regions).unwrap();
        assert_eq!(json.contains("title_date"), titled);
        let bytes = postcard::to_stdvec(&regions).unwrap();
        let back: tine_text::block_regions::BlockRegions = postcard::from_bytes(&bytes).unwrap();
        assert_eq!(back, regions);
    }
}
