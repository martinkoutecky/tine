//! A property write, an editor save or a merge never deletes a drawer's
//! `:PROPERTIES:` or `:END:` line, the text folded beside it, or the block's id,
//! and never panics, whatever shares the delimiter's line.
use tine_text::{
    block_regions::{self, Edit},
    editor_text::{self, HidePolicy},
};

fn write(org: bool, raw: &str, key: &str, value: Option<&str>) -> String {
    let edit = Edit::Property {
        key: key.into(),
        value: value.map(Into::into),
        exact: false,
    };
    let run = std::panic::catch_unwind(|| block_regions::edit(raw, org, edit));
    match run {
        Ok(Ok(out)) => out,
        Ok(Err(e)) => format!("ERR {e}"),
        Err(_) => "PANIC".into(),
    }
}

fn crlf(s: &str) -> String {
    s.replace('\n', "\r\n")
}

/// `(org, raw, key, value, expected)`; each row also runs with CRLF line ends.
fn check_writes(rows: &[(bool, &str, &str, Option<&str>, &str)], with_crlf: bool) {
    let mut failures = Vec::new();
    for &(org, raw, key, value, expected) in rows {
        let mut cases = vec![(raw.to_string(), expected.to_string())];
        if with_crlf {
            cases.push((crlf(raw), crlf(expected)));
        }
        for (raw, expected) in cases {
            let got = write(org, &raw, key, value);
            if got != expected {
                failures.push(format!(
                    "org={org} {raw:?} {key} {value:?}\n  want {expected:?}\n  got  {got:?}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_markdown_row_after_a_suffixed_closer_is_set_in_place() {
    let n = Some("N");
    check_writes(
        &[
            (
                false,
                "Title\n:PROPERTIES:\n:a: A\n:END: rest\nb:: B\nafter",
                "b",
                n,
                "Title\n:PROPERTIES:\n:a: A\n:END: rest\nb:: N\nafter",
            ),
            (
                false,
                "Title\n:PROPERTIES:\n:a: A\n:END: rest\nb:: B",
                "b",
                n,
                "Title\n:PROPERTIES:\n:a: A\n:END: rest\nb:: N",
            ),
            (
                false,
                ":PROPERTIES:\n:a: A\n:END: rest\nb:: B\nafter",
                "b",
                n,
                ":PROPERTIES:\n:a: A\n:END: rest\nb:: N\nafter",
            ),
        ],
        true,
    );
}

#[test]
fn a_markdown_drawer_after_a_bare_cr_closer_is_set_in_place() {
    let n = Some("N");
    let two = "T\n:PROPERTIES:\n:a: A\n:END:\r:PROPERTIES:\n:b: B\n:END:\nafter";
    let two_set = "T\n:PROPERTIES:\n:a: A\n:END:\r:PROPERTIES:\n:b: N\n:END:\nafter";
    let double = "T\n:PROPERTIES:\n:a: A\n:END:\r\r:PROPERTIES:\n:b: B\n:END:\nafter";
    let double_set = "T\n:PROPERTIES:\n:a: A\n:END:\r\r:PROPERTIES:\n:b: N\n:END:\nafter";
    let three =
        "T\n:PROPERTIES:\n:a: A\n:END:\r:PROPERTIES:\n:b: B\n:END:\r:PROPERTIES:\n:b: C\n:END:\nafter";
    // The duplicate `b` row is refilled too: a set deletes no row (W1g).
    let three_set =
        "T\n:PROPERTIES:\n:a: A\n:END:\r:PROPERTIES:\n:b: N\n:END:\r:PROPERTIES:\n:b: N\n:END:\nafter";
    let titleless = &two[2..];
    let titleless_set = &two_set[2..];
    let id_row = two.replace(":a: A", ":id: A");
    let id_row_set = two_set.replace(":a: A", ":id: A");
    check_writes(
        &[
            (false, two, "b", n, two_set),
            (false, titleless, "b", n, titleless_set),
            (false, &id_row, "b", n, &id_row_set),
            (false, double, "b", n, double_set),
            (false, three, "b", n, three_set),
        ],
        false,
    );
    check_writes(&[(false, three, "b", n, three_set)], true);
}

#[test]
fn a_delimiter_line_is_never_a_property_row() {
    let n = Some("N");
    let x1 = "Title\n:PROPERTIES:\n:ready: false\n:properties: true\n:END:\nafter";
    let end_directive = "Title\n:PROPERTIES:\n:a: A\n:END:\n#+END: own\nafter";
    check_writes(
        &[
            // Markdown: a folded `:END: tail` is the closer, not an `end` row.
            (
                false,
                "Title\nend:: 1\n:PROPERTIES:\n:a: A\n:END: tail\nafter",
                "end",
                None,
                "Title\n:PROPERTIES:\n:a: A\n:END: tail\nafter",
            ),
            (
                false,
                "Title\nend:: 1\n:PROPERTIES:\n:a: A\n:END: tail\nafter",
                "end",
                n,
                "Title\nend:: N\n:PROPERTIES:\n:a: A\n:END: tail\nafter",
            ),
            (
                false,
                "Title\nend:: 1\n:PROPERTIES:\n:a: A\n:END:\nafter",
                "end",
                None,
                "Title\n:PROPERTIES:\n:a: A\n:END:\nafter",
            ),
            // Org: a `properties` or `END` key leaves the drawer's frame alone.
            (
                true,
                x1,
                "properties",
                None,
                "Title\n:PROPERTIES:\n:ready: false\n:END:\nafter",
            ),
            (
                true,
                x1,
                "properties",
                n,
                "Title\n:PROPERTIES:\n:ready: false\n:properties: N\n:END:\nafter",
            ),
            (
                true,
                end_directive,
                "END",
                None,
                "Title\n:PROPERTIES:\n:a: A\n:END:\nafter",
            ),
            (
                true,
                end_directive,
                "END",
                n,
                "Title\n:PROPERTIES:\n:a: A\n:END:\n#+END: N\nafter",
            ),
        ],
        true,
    );
}

fn page_write(org: bool, part: &str, key: &str, value: Option<&str>) -> String {
    let parts = vec![part.to_string()];
    let run =
        std::panic::catch_unwind(|| block_regions::set_page_properties(&parts, org, key, value));
    match run {
        Ok(Ok(out)) => out.concat(),
        Ok(Err(e)) => format!("ERR {e}"),
        Err(_) => "PANIC".into(),
    }
}

#[test]
fn the_page_writer_keeps_the_delimiters_and_a_directive_beside_a_closer() {
    let shared = ":PROPERTIES:\n:a: A\n:END:#+a b: c\nafter";
    let prose = "prose\r#+x: B\nbody";
    let mut rows = vec![
        (shared.to_string(), "a b", None, shared.to_string()),
        // M1 (key-admission): Org space keys are refused on Add (OG valid-property-name?).
        (
            shared.to_string(),
            "a b",
            Some("N"),
            "ERR Invalid page property key".to_string(),
        ),
        (
            crlf(shared),
            "a b",
            Some("N"),
            "ERR Invalid page property key".to_string(),
        ),
        (crlf(shared), "a b", None, crlf(shared)),
        (
            ":PROPERTIES:\n:ready: false\n:properties: true\n:END:\nafter".into(),
            "properties",
            Some("N"),
            ":PROPERTIES:\n:ready: false\n:properties: N\n:END:\nafter".into(),
        ),
        (
            ":PROPERTIES:\n:a: A\n:END:\n#+END: own\nafter".into(),
            "END",
            Some("N"),
            ":PROPERTIES:\n:a: A\n:END:\n#+END: N\nafter".into(),
        ),
        // A directive after a bare CR does not own the prose before it.
        (prose.into(), "x", None, prose.into()),
        (prose.into(), "x", Some("N"), format!("#+x: N\n{prose}")),
    ];
    let mut failures = Vec::new();
    for (part, key, value, expected) in rows.drain(..) {
        let got = page_write(true, &part, key, value);
        if got != expected {
            failures.push(format!(
                "{part:?} {key} {value:?}\n  want {expected:?}\n  got  {got:?}"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn one_char_edit(v: &str) -> String {
    match v.find('\n') {
        Some(i) => format!("{}x{}", &v[..i], &v[i..]),
        None => format!("{v}x"),
    }
}

/// An Org drawer whose delimiters are not its region's own two lines shows as
/// text, and every save writes back exactly what the editor shows.
#[test]
fn the_editor_shows_and_saves_a_folded_org_drawer_as_text() {
    let inputs = [
        "Title\n:PROPERTIES:\n:id: A\n:END:\n:PROPERTIES:\n:collapsed: true\n:END: keep\nafter",
        "Title\n:PROPERTIES:\n:id: A\n:END: keep\nafter",
        ":PROPERTIES:\n:ID: U\n:END:\n#+title: Foo\n",
        ":PROPERTIES:\n:ID: U\n:END:\n#+title: Foo\nbody",
        "Title\n:PROPERTIES:\n:ID: U\n:END:\n#+title: Foo\nbody",
        "Title\n:PROPERTIES:\n:a: A\n:END:\n#+END: own\nafter",
        "Title\n:PROPERTIES:\n:a: A\n:END: \nafter",
    ];
    let mut failures = Vec::new();
    for input in inputs {
        for raw in [input.to_string(), crlf(input)] {
            for policy in [HidePolicy::Builtin, HidePolicy::SheetCell] {
                let run = std::panic::catch_unwind(|| {
                    let split = editor_text::split(&raw, true, &policy);
                    let edited = one_char_edit(&split.visible);
                    (
                        split.clone(),
                        editor_text::set_text_with_policy(&raw, true, &split.visible, &policy),
                        editor_text::join(&split.visible, &split.hidden, true),
                        editor_text::set_text_with_policy(&raw, true, &edited, &policy),
                    )
                });
                let Ok((split, save, joined, save1)) = run else {
                    failures.push(format!("{raw:?} {policy:?}: PANIC"));
                    continue;
                };
                let want = (raw.as_str(), "");
                let got = (split.visible.as_str(), split.hidden.as_str());
                if got != want {
                    failures.push(format!("{raw:?} {policy:?}: split {got:?}"));
                }
                if save.as_deref() != Ok(raw.as_str()) {
                    failures.push(format!("{raw:?} {policy:?}: save {save:?}"));
                }
                if joined.as_deref() != Ok(raw.as_str()) {
                    failures.push(format!("{raw:?} {policy:?}: join {joined:?}"));
                }
                if save1.as_deref() != Ok(one_char_edit(&raw).as_str()) {
                    failures.push(format!("{raw:?} {policy:?}: edit {save1:?}"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// One owner answers which physical lines frame a parser-accepted property
/// drawer. These are develop's answers, kept: page-form boundaries, the
/// editor's dropped frame, Add's closer and the trace's layout lines.
#[test]
fn property_frame_lines_keep_their_answers_for_every_consumer() {
    let bounds = |raw: &str| {
        let frames = block_regions::parse_document(raw, true).property_drawer_boundaries(raw, true);
        (frames.into_iter())
            .map(|(open, close)| (open.0, close.0))
            .collect::<Vec<_>>()
    };
    assert_eq!(bounds(":PROPERTIES:\n:a: A\n:END:\nbody"), [(0, 19)]);
    assert_eq!(bounds(":PROPERTIES:\r\n:a: A\r\n:END:\r\nbody"), [(0, 21)]);
    assert_eq!(bounds(" :properties:\n:a: A\n\t:End:\nbody"), [(0, 20)]);
    // The parser closes the drawer at the token; ` x` is body text.
    assert_eq!(bounds(":PROPERTIES:\n:a: A\n:END: x\nbody"), [(0, 19)]);
    assert_eq!(bounds("body"), []);

    let builtin = |raw: &str| editor_text::split(raw, true, &HidePolicy::Builtin);
    for eol in ["\n", "\r\n"] {
        let id = format!("Title{eol}:PROPERTIES:{eol}:id: X{eol}:END:{eol}body");
        assert_eq!(builtin(&id).visible, format!("Title{eol}body"));
        let mixed = format!("Title{eol}:PROPERTIES:{eol}:id: X{eol}:owner: me{eol}:END:{eol}body");
        let kept = format!("Title{eol}:PROPERTIES:{eol}:owner: me{eol}:END:{eol}body");
        assert_eq!(builtin(&mixed).visible, kept);
        let empty = format!("Title{eol}:PROPERTIES:{eol}:END:{eol}body");
        assert_eq!(builtin(&empty).visible, empty);
    }

    for (s, framed) in [
        (":PROPERTIES:\n", true),
        (" \t\u{c}\u{1a}:end:\r\n", true),
        (":End:", true),
        ("\u{a0}:END:\n", false),
        // Still no layout: a merge may drop layout, and ` x` is body text.
        (":END: x\n", false),
        (":LOGBOOK:\n", false),
        ("x:END:\n", false),
    ] {
        assert_eq!(tine_text::text_trace::layout(s), framed, "{s:?}");
    }
}

/// The parser ends an Org drawer at the `:END:` token; text after it on that
/// line is body text. Add goes before the closer line, Set edits its own row,
/// and removing the last row takes the opener and the token, never the text.
#[test]
fn an_org_closer_with_text_after_it_still_closes_the_drawer() {
    let n = Some("N");
    let mut rows = Vec::new();
    for closer in [":END: x", ":END:x", ":end: x"] {
        let tail = &closer[":END:".len()..];
        let raw = format!("Head\n:PROPERTIES:\n:a: 1\n{closer}\nbody");
        rows.push((
            raw.clone(),
            "b",
            n,
            format!("Head\n:PROPERTIES:\n:a: 1\n:b: N\n{closer}\nbody"),
        ));
        rows.push((
            raw.clone(),
            "a",
            n,
            format!("Head\n:PROPERTIES:\n:a: N\n{closer}\nbody"),
        ));
        rows.push((raw, "a", None, format!("Head\n{tail}\nbody")));
    }
    let rows: Vec<_> = rows
        .iter()
        .map(|(raw, k, v, want)| (true, raw.as_str(), *k, *v, want.as_str()))
        .collect();
    check_writes(&rows, true);
    check_writes(
        &[
            (
                true,
                "Head\n:PROPERTIES:\n:a: 1\n:END: x\rbody",
                "b",
                n,
                "Head\n:PROPERTIES:\n:a: 1\n:b: N\n:END: x\rbody",
            ),
            (
                true,
                "Head\n:PROPERTIES:\n:a: 1\n:END: x\rbody",
                "a",
                None,
                "Head\n x\rbody",
            ),
            // Nothing but blank after the token: the closer line goes whole.
            (
                true,
                "Head\n:PROPERTIES:\n:a: 1\n:END: \nbody",
                "a",
                None,
                "Head\nbody",
            ),
        ],
        false,
    );
}

/// The page header's writer and frame reader take the same closer.
#[test]
fn a_page_header_closer_with_text_after_it_still_closes_the_drawer() {
    for eol in ["\n", "\r\n"] {
        let part = format!(":PROPERTIES:{eol}:a: A{eol}:END: x{eol}after");
        assert_eq!(
            page_write(true, &part, "a", Some("N")),
            format!(":PROPERTIES:{eol}:a: N{eol}:END: x{eol}after")
        );
        assert_eq!(page_write(true, &part, "a", None), format!(" x{eol}after"));
    }
}

/// An `id`-only drawer with such a closer shows as text and re-saves as is.
#[test]
fn an_id_drawer_with_text_after_its_closer_saves_to_the_same_bytes() {
    for closer in [":END: x", ":END:x", ":end: x"] {
        let lf = format!("Title\n:PROPERTIES:\n:id: A\n{closer}\nafter");
        for raw in [lf.clone(), crlf(&lf), lf.replace("x\n", "x\r")] {
            for policy in [HidePolicy::Builtin, HidePolicy::SheetCell] {
                let split = editor_text::split(&raw, true, &policy);
                let save = editor_text::set_text_with_policy(&raw, true, &split.visible, &policy);
                assert_eq!(save.as_deref(), Ok(raw.as_str()), "{raw:?} {policy:?}");
            }
        }
    }
}

/// Add inserts before the drawer's closer line, padding kept.
#[test]
fn org_add_finds_its_closer_through_the_owner() {
    let n = Some("N");
    check_writes(
        &[
            (
                true,
                "Title\n:PROPERTIES:\n:a: A\n:END:\nafter",
                "b",
                n,
                "Title\n:PROPERTIES:\n:a: A\n:b: N\n:END:\nafter",
            ),
            (
                true,
                "Title\n:PROPERTIES:\n:a: A\n  :end:  \nafter",
                "b",
                n,
                "Title\n:PROPERTIES:\n:a: A\n:b: N\n  :end:  \nafter",
            ),
            (
                true,
                "Title\n:PROPERTIES:\n:ready: false\n:END: rest\nafter",
                "new",
                n,
                // The parser closes the drawer at the token, so Add goes above.
                "Title\n:PROPERTIES:\n:ready: false\n:new: N\n:END: rest\nafter",
            ),
        ],
        true,
    );
}

/// Toggling `ready` and then `properties` in an Org drawer keeps the opener
/// and every row (both line endings, three spellings of the key).
#[test]
fn sequential_ready_and_properties_toggles_keep_the_frame() {
    for key in ["properties", "Properties", "PROPERTIES"] {
        for eol in ["\n", "\r\n"] {
            let start = format!("Title{eol}:PROPERTIES:{eol}:ready: false{eol}:END:{eol}after");
            let mut raw = start.clone();
            for (k, v) in [
                ("ready", Some("true")),
                ("ready", Some("false")),
                (key, Some("true")),
                (key, None),
            ] {
                raw = write(true, &raw, k, v);
            }
            assert_eq!(raw, start, "{key} {eol:?}");
        }
    }
}

/// Text after a closer is body text, not the page header's: an Org pre-block
/// shows, indexes and renames it, with or without rows in the drawer.
#[test]
fn text_after_a_page_header_closer_stays_page_text() {
    for drawer in [":PROPERTIES:\n", ":PROPERTIES:\n:a: 1\n"] {
        for eol in ["\n", "\r\n"] {
            let pre = format!("{drawer}:END: see [[Foo]]").replace('\n', eol);
            let prose = tine_text::page_preamble::preamble_content_range(&pre, true)
                .map(|r| &pre[r.0..r.1]);
            assert_eq!(prose, Some(" see [[Foo]]"), "{pre:?}");
        }
    }
    // Removing display metadata keeps the text too.
    let raw = ":PROPERTIES:\n:a: 1\n:END: x\nbody";
    let shown = block_regions::edit(raw, true, Edit::Visible).unwrap();
    assert_eq!(shown, " x\nbody");
}

/// The parser lets a second drawer open on the first one's closer line.
/// Removing either or both drawers takes only their own tokens.
#[test]
fn a_drawer_opened_on_a_closer_line_is_removed_alone() {
    let n = None;
    let two = "T\n:PROPERTIES:\n:a: 1\n:END: :PROPERTIES:\n:b: 2\n:END:\nbody";
    let same = two.replace(":b: 2", ":a: 2");
    check_writes(
        &[
            (true, two, "b", n, "T\n:PROPERTIES:\n:a: 1\n:END: \nbody"),
            (true, two, "a", n, "T\n :PROPERTIES:\n:b: 2\n:END:\nbody"),
            (true, &same, "a", n, "T\n \nbody"),
        ],
        true,
    );
    // The same shape split by lone CRs reads no rows, so nothing is written.
    let cr = "T\r:PROPERTIES:\r:a: 1\r:END:\r:PROPERTIES:\r:a: 2\r:END:\rbody";
    check_writes(&[(true, cr, "a", n, cr)], false);
}
