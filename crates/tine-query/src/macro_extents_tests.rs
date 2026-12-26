//! Shared fixtures for the native macro reader and its compiled wasm entry.
//! `queryMacro.guard.test.ts` pins both hosts to macro_extent.rs (I-12).
//! Rust exposes bytes; the frontend converts to UTF-16. Both boundaries must
//! recover the same text, name and verbatim argument, including parser hazards.

use crate::query_macro_extents;

#[derive(serde::Deserialize)]
struct Case {
    /// Why this case is in the corpus — read it before deleting a row.
    #[allow(dead_code)]
    why: String,
    raw: String,
    extents: Vec<Expected>,
}

#[derive(serde::Deserialize)]
struct Expected {
    /// The exact source slice `[start, end)` must select.
    text: String,
    name: String,
    argument: String,
}

fn cases() -> Vec<Case> {
    // Compiled in: tine-index source does no file I/O (tests/no_file_io.rs).
    serde_json::from_str(include_str!(
        "../../tine-index/src/query/fixtures/query-macro/extents.json"
    ))
    .expect("query-macro/extents.json is valid JSON")
}

#[test]
fn the_raw_extent_reader_matches_the_shared_fixtures() {
    for case in cases() {
        let found = query_macro_extents(&case.raw);
        assert_eq!(
            found.len(),
            case.extents.len(),
            "extent COUNT for {:?} ({})",
            case.raw,
            case.why
        );
        for (found, expected) in found.iter().zip(&case.extents) {
            assert_eq!(
                &case.raw[found.start..found.end],
                expected.text,
                "extent SLICE for {:?} ({})",
                case.raw,
                case.why
            );
            assert_eq!(found.name, expected.name, "macro NAME for {:?}", case.raw);
            assert_eq!(
                found.argument, expected.argument,
                "raw ARGUMENT for {:?} ({}) — this is the byte contract the AST cannot meet",
                case.raw, case.why
            );
        }
    }
}

/// The corpus is only worth anything if it exercises both macro names and the
/// hazards §4.3.1 names. A future edit that quietly trimmed it to the easy cases
/// would leave both readers unpinned exactly where they diverge.
#[test]
fn the_shared_corpus_covers_both_names_and_the_named_hazards() {
    let cases = cases();
    let all: String = cases.iter().map(|c| c.raw.as_str()).collect();
    assert!(all.contains("{{tine-query"), "no TQL macro in the corpus");
    assert!(
        all.contains("{{query-foo"),
        "no lookalike-name rejection case"
    );
    assert!(all.contains("'a,b'"), "no literal-comma case (§4.3.1)");
    assert!(all.contains("[[A }} B]]"), "no page-ref-opacity case");
    assert!(all.contains(";"), "no options-map comment case");
    assert!(
        cases.iter().any(|c| c.extents.is_empty()),
        "no case that must find NOTHING"
    );
    assert!(
        cases.iter().any(|c| c.extents.len() > 1),
        "no multi-macro case (X2)"
    );
}

/// I-22 (og C3 L02): multibyte text where the scanner probes a byte offset
/// is ordinary block text. It is not a query macro and must not panic.
#[test]
fn multibyte_text_at_a_probed_offset_is_not_a_panic() {
    for raw in [
        "{{中文}}",
        "{{ 名前 }}",
        "{{ščř",
        "{{query a}é}",
        "{{中文}} {{tine-quer",
    ] {
        assert!(query_macro_extents(raw).is_empty(), "{raw}");
    }
    let found = query_macro_extents("{{中文}} {{query (task TODO)}}");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].argument, "(task TODO)");
}

/// The macro's end and its options come from the same reading of the text as
/// the query: an apostrophe opens a string only where the query has one.
#[test]
fn an_apostrophe_in_a_name_a_tag_a_comment_or_a_string_ends_nothing() {
    for form in [
        "[[Martin's notes]]",
        "#it's and task = 'TODO'",
        "#[[it's]]",
        "task = 'TODO' -- it's",
        "task = 'TODO' /* it's */",
        "content = 'it''s }}'",
        "(#a or #b)",
        "#foo",
    ] {
        for options in ["", " {:limit 5}", "{:title \"it's }}\"}"] {
            let raw =
                format!("a {{{{tine-query {form}{options}}}}} it's {{{{query (task TODO)}}}}");
            let found = query_macro_extents(&raw);
            assert_eq!(found.len(), 2, "{raw}");
            assert_eq!(found[0].argument, format!("{form}{options}"), "{raw}");
            let split = crate::macro_text::split_trailing_map(
                &found[0].argument,
                crate::FormFamily::Tql,
                &tine_config::date::JournalFormat::default(),
            );
            assert_eq!(
                split,
                (form.to_string(), options.trim().to_string()),
                "{raw}"
            );
        }
    }
}

/// A brace is the options map's only when that map is the last thing in the
/// macro. Any other is text, and the macro ends where the document parser ends
/// it: a save replaces the extent, so one that runs on deletes the user's text.
#[test]
fn a_brace_that_opens_no_options_map_does_not_move_the_macros_end() {
    for argument in [
        "#a -- '{{'",
        "#a -- \"{{\"",
        "#a -- {{",
        "#a -- {{x",
        "#a -- '{'",
        "#a -- '{\"'",
        "#a -- '{;'",
        "#a -- '{[['",
        "#a -- {:a {:b ",
        "#a -- {{query x",
        "#a /* {{ */",
        "#a /* '{{' */ and #b",
        "#a {{",
        "#a{{",
        "#a and content = \"x",
        "#a and content = \"it's",
        "#a and content = \"{\"",
        "#{{",
    ] {
        let node = format!("{{{{tine-query {argument}}}}}");
        let parsed = tine_text::bound::parse_inline_bounded(&node, "md").unwrap();
        assert!(
            matches!(&parsed[..], [lsdoc::ast::Inline::Macro { .. }]),
            "{node}"
        );
        for after in [
            "",
            " KEEP }}",
            " say \"y\" }}",
            " {{tine-query #b {:limit 5}}} KEEP }}",
        ] {
            let raw = format!("{node}{after}");
            let found = query_macro_extents(&raw);
            assert_eq!(found[0].end, node.len(), "{raw}");
            assert_eq!(found[0].argument, argument, "{raw}");
            if after.contains("#b") {
                assert_eq!(found.len(), 2, "{raw}");
                assert_eq!(found[1].argument, "#b {:limit 5}", "{raw}");
            }
        }
    }
    // Where the parser sees no macro, neither does this reader.
    for raw in ["{{tine-query #a } b}}", "{{tine-query -- {{x} y}}"] {
        assert!(query_macro_extents(raw).is_empty(), "{raw}");
    }
}

/// The map needs no space before it, and a tag's own braces are its text.
#[test]
fn an_options_map_right_after_the_form_is_the_map() {
    for form in [
        "#work",
        "#it's",
        "#[[a}b]]",
        "#a{b} and #c",
        "[[a]]",
        "#a -- {note}",
    ] {
        for options in [
            "{:title\"Inbox\"}",
            "{:limit 5}",
            "{:title \"a }} b\"}",
            "{:a {:b 1}}",
        ] {
            let argument = format!("{form}{options}");
            let raw = format!("{{{{tine-query {argument}}}}} KEEP }}}}");
            let found = query_macro_extents(&raw);
            assert_eq!(found[0].argument, argument, "{raw}");
            let split = crate::macro_text::split_trailing_map(
                &argument,
                crate::FormFamily::Tql,
                &tine_config::date::JournalFormat::default(),
            );
            assert_eq!(split, (form.to_string(), options.to_string()), "{raw}");
        }
    }
}

/// One look ahead per brace that may open a map, and none inside another's.
#[test]
fn hostile_braces_are_read_in_reasonable_time() {
    for part in [
        "{",
        "{;",
        "{[[",
        "{\"",
        "{a}",
        "{{tine-query { ",
        "{{tine-query {;}} ",
        "{{tine-query {[[}} ",
        "{{tine-query {{{ }} ",
        "{{tine-query -- {\"\\}} ",
    ] {
        let raw = format!("{{{{tine-query -- {}", part.repeat(64 * 1024 / part.len()));
        let started = std::time::Instant::now();
        query_macro_extents(&raw);
        let took = started.elapsed();
        assert!(took.as_millis() < 1000, "{part:?}: {took:?}");
    }
}
