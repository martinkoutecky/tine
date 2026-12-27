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
        "content = 'it''s {'",
        "(#a or #b)",
        "#foo",
    ] {
        for options in ["", " {:limit 5}", "{:title \"it's\"}"] {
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

/// The macro ends where the document parser ends it: a save replaces the
/// extent, so one that runs on deletes the user's text.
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
    // Past a lone `}` or a line break the parser reads the macro that begins there.
    for undrawn in ["{{tine-query #a } b ", "{{query (x\n", "{{query {x} "] {
        let raw = format!("{undrawn}{{{{tine-query #b}}}} KEEP }}}}");
        let found = query_macro_extents(&raw);
        assert_eq!(found.len(), 1, "{raw}");
        assert_eq!(found[0].start, undrawn.len(), "{raw}");
        assert_eq!(found[0].argument, "#b", "{raw}");
    }
}

/// The map needs no space before it, and a tag's own braces are its text.
#[test]
fn an_options_map_right_after_the_form_is_the_map() {
    for form in [
        "#work",
        "#it's",
        "#[[a{b]]",
        "#a{b and #c",
        "[[a]]",
        "#a -- { it's",
        "#a -- :{",
        "content = \"{\"",
        "#a and content = '{'",
    ] {
        for options in ["{:title\"Inbox\"}", "{:limit 5}", "{:a {:b 1}}"] {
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

/// Whatever a block holds: a macro the document parser reads is recovered from
/// its own start to its own end, but for the closing braces that follow it
/// directly, and what stands behind it is there after a save.
#[test]
fn wherever_the_parser_has_a_macro_the_extent_begins_and_ends_with_it() {
    use crate::parse::{parse_query_input, QueryInput};
    use crate::print::{query_print, PrintDialect};
    const PARTS: &[&str] = &[
        "#a",
        "[[b]]",
        " and ",
        "content = 'x",
        "it's",
        "'",
        "\"",
        "{",
        "}",
        "}}",
        "}}}",
        " ",
        "{:a ",
        "{:title \"T\"}",
        "-- ",
        "/* ",
        " */",
        "[[",
        "]]",
        "{{",
        "; ",
        "\\",
        "\n",
        "é",
        ",",
        "(task TODO)",
        "{{tine-query ",
        "{{query ",
    ];
    let mut seed = 7u64;
    let mut next = move |n: usize| {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) as usize % n
    };
    let days = tine_config::date::JournalFormat::default();
    let today = tine_config::date::JournalDate::from_ordinal(20261226);
    let inline = tine_text::bound::parse_inline_bounded;
    let (mut macros, mut saved, mut refused) = (0, 0, 0);
    for _ in 0..40_000 {
        let name = ["tine-query", "query"][next(2)];
        let text: String = (0..1 + next(9)).map(|_| PARTS[next(PARTS.len())]).collect();
        let raw = format!("{{{{{name} {text}");
        let Some(lsdoc::ast::Inline::Macro {
            name: read,
            span: Some(span),
            ..
        }) = inline(&raw, "md").and_then(|nodes| nodes.into_iter().next())
        else {
            continue;
        };
        assert_eq!((read.as_str(), span.0), (name, 0), "{raw}");
        macros += 1;
        let extent = query_macro_extents(&raw).remove(0);
        assert_eq!((extent.start, extent.name.as_str()), (0, name), "{raw}");
        let (inside, beyond) = raw[..extent.end].split_at(span.1);
        assert!(beyond.bytes().all(|byte| byte == b'}'), "{raw}");
        let open = inside.matches('{').count() - 2;
        let closing = raw[span.1..].len() - raw[span.1..].trim_start_matches('}').len();
        assert_eq!(beyond.len(), open.min(closing), "{raw}");

        // A save prints the query anew, or gives it a title, and replaces the extent.
        let (input, dialect) = match name {
            "query" => (QueryInput::MacroQuery, PrintDialect::Og),
            _ => (QueryInput::MacroTql, PrintDialect::TqlMacro),
        };
        let (query, view) = parse_query_input(&extent.argument, input, today, &());
        for preserve in [false, true] {
            let Ok(argument) = query_print(&query, &view, dialect, preserve, &days, inline) else {
                refused += 1;
                continue;
            };
            saved += 1;
            let after = &raw[extent.end..];
            let written = format!("{{{{{name} {argument}}}}}{after}");
            // The macro reads back as written, and the text behind it is no part
            // of it. A `}` directly behind belongs to a brace left open.
            let again = query_macro_extents(&written).remove(0);
            if !after.starts_with('}') {
                assert_eq!(again.argument, argument, "{raw} -> {written}");
                assert_eq!(&written[again.end..], after, "{raw} -> {written}");
            }
            assert!(
                argument.ends_with(query.source.og_options()),
                "{raw} -> {written}"
            );
        }
    }
    assert!(
        macros > 5_000 && saved > 2_000 && refused > 500,
        "{macros} {saved} {refused}"
    );
}

/// The two forms a map can take after text that holds an open brace.
#[test]
fn a_title_after_an_open_brace_is_there_before_and_after_a_save() {
    use crate::parse::{parse_query_input, QueryInput};
    use crate::print::{query_print, PrintDialect};
    let raw = "{{tine-query #a -- { {:title \"T\"}}} KEEP }}";
    let extent = &query_macro_extents(raw)[0];
    assert_eq!(&raw[extent.end..], " KEEP }}");
    let (query, view) = parse_query_input(
        &extent.argument,
        QueryInput::MacroTql,
        tine_config::date::JournalDate::from_ordinal(20261226),
        &(),
    );
    assert!(query.diagnostics.is_empty());
    let printed = query_print(
        &query,
        &view,
        PrintDialect::TqlMacro,
        false,
        &tine_config::date::JournalFormat::default(),
        tine_text::bound::parse_inline_bounded,
    );
    assert_eq!(printed.as_deref(), Ok("@block and [[a]] {:title \"T\"}"));
}

/// An argument that a `}}` cut short is an error with words. The pane shows it
/// whole, and nothing is saved over it.
#[test]
fn a_query_cut_short_says_so_and_is_not_written() {
    use crate::parse::{parse_query_input, QueryInput};
    use crate::print::{query_print, PrintDialect};
    let days = tine_config::date::JournalFormat::default();
    for (raw, after) in [
        ("{{tine-query #a {:title \"a }} b\"} }}", " b\"} }}"),
        ("{{tine-query #a {:title \"a }} b\"}}}", " b\"}}}"),
        ("{{tine-query #a {:a {:b 1}} }}", " }}"),
        (
            "{{tine-query #a and content = 'x}} it's KEEP }}",
            " it's KEEP }}",
        ),
        ("{{tine-query #a and [[x}} y]]}}", " y]]}}"),
        ("{{tine-query #a -- {:title \"a }} b\"}}}", " b\"}}}"),
        ("{{query (task TODO) {:title \"a }} b\"}}}", " b\"}}}"),
        ("{{query (task TODO) {:a {:b 1}} }}", " }}"),
        ("{{query (property k \"x}} y\")}}", " y\")}}"),
        ("{{query (page [[A }} B]])}}", " B]])}}"),
    ] {
        let extent = &query_macro_extents(raw)[0];
        assert_eq!(&raw[extent.end..], after, "{raw}");
        assert!(extent.cut.is_some(), "{raw}");
        let tql = extent.name == "tine-query";
        let (input, dialect) = match tql {
            true => (QueryInput::MacroTql, PrintDialect::TqlMacro),
            false => (QueryInput::MacroQuery, PrintDialect::Og),
        };
        let today = tine_config::date::JournalDate::from_ordinal(20261226);
        let (mut query, view) = parse_query_input(&extent.argument, input, today, &());
        assert_eq!(query.diagnostics.len(), 1, "{raw}");
        assert!(
            query.diagnostics[0]
                .message
                .contains("ends at the first `}}`"),
            "{raw}"
        );
        assert_eq!(
            query.source.original(),
            Some(extent.argument.as_str()),
            "{raw}"
        );
        let print = |query: &_, dialect, preserve| {
            let inline = tine_text::bound::parse_inline_bounded;
            query_print(query, &view, dialect, preserve, &days, inline)
        };
        if tql {
            let pane = print(&query, PrintDialect::Tql, false);
            assert_eq!(pane.as_deref(), Ok(extent.argument.as_str()), "{raw}");
        }
        // As an edit of the filter would, or one of the title.
        query.filter = crate::ir::Filter::True;
        assert!(print(&query, dialect, false).is_err(), "{raw}");
        assert!(
            print(&query, PrintDialect::TqlMacro, false).is_err(),
            "{raw}"
        );
        if let crate::ir::Source::Tql { og_options, .. }
        | crate::ir::Source::Og { og_options, .. } = &mut query.source
        {
            *og_options = "{:title \"T\"}".into();
        }
        assert!(print(&query, dialect, true).is_err(), "{raw}");
    }
}

/// Each place is read once, however many braces might open a map.
#[test]
fn hostile_braces_are_read_in_reasonable_time() {
    for part in [
        "{",
        "{;",
        "{[[",
        "{\"",
        "{\\\"",
        "{ ",
        "{:a ",
        "{a}",
        "{{tine-query { ",
        "{{tine-query {;}} ",
        "{{tine-query {[[}} ",
        "{{tine-query {{{ }} ",
        "{{tine-query -- {\"\\}} ",
    ] {
        let raw = format!("{{{{tine-query -- {}", part.repeat(64 * 1024 / part.len()));
        let started = std::time::Instant::now();
        for extent in query_macro_extents(&raw) {
            let _ = crate::macro_text::cut_short(&extent.argument, crate::FormFamily::Edn);
        }
        for tail in ["", "}"] {
            let argument = format!("#a -- {}{tail}", part.repeat(64 * 1024 / part.len()));
            let _ = crate::macro_text::cut_short(&argument, crate::FormFamily::Tql);
        }
        let took = started.elapsed();
        assert!(took.as_millis() < 1000, "{part:?}: {took:?}");
    }
}
