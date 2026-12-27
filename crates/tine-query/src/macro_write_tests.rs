use super::{check_macro_argument, format_macro_literal, format_query_macro, FormFamily};

#[test]
fn query_envelopes_keep_bytes_and_report_existing_refusals() {
    for (family, argument, expected, accepted) in [
        (FormFamily::Edn, "", "{{query }}", true),
        (
            FormFamily::Edn,
            " (page \"Ž,A\") ",
            "{{query  (page \"Ž,A\") }}",
            true,
        ),
        (
            FormFamily::Edn,
            "(page \"A}B\")",
            "{{query (page \"A}B\")}}",
            false,
        ),
        (
            FormFamily::Edn,
            "(task\nTODO)",
            "{{query (task\nTODO)}}",
            false,
        ),
        (FormFamily::Tql, "@block", "{{tine-query @block}}", true),
        (
            FormFamily::Tql,
            "@page and name = 'A,B'",
            "{{tine-query @page and name = 'A,B'}}",
            true,
        ),
        (
            FormFamily::Tql,
            "@page and name = 'A,[[B]]tail'",
            "{{tine-query @page and name = 'A,[[B]]tail'}}",
            false,
        ),
        (
            FormFamily::Tql,
            "@block {:title \"T\"}",
            "{{tine-query @block {:title \"T\"}}}",
            true,
        ),
    ] {
        assert_eq!(format_query_macro(argument, family), expected);
        assert_eq!(
            check_macro_argument(
                argument,
                family,
                &tine_config::date::JournalFormat::default(),
                tine_text::bound::parse_inline_bounded,
            )
            .is_ok(),
            accepted,
            "{expected}"
        );
    }
    assert_eq!(format_macro_literal("QuErY", None), "{{QuErY}}");
    assert_eq!(format_macro_literal("QuErY", Some("")), "{{QuErY }}");
}

/// The window saves the argument the printer answers: a gap the author left before the closing
/// braces is not part of it, so the saved text reads back.
#[test]
fn the_printed_form_of_a_query_with_a_gap_before_its_braces_reads_back() {
    use crate::parse::{parse_query_input, QueryInput};
    use crate::print::{query_print, PrintDialect};
    let today = tine_config::date::JournalDate::from_ordinal(20261222);
    let days = tine_config::date::JournalFormat::default();
    let parse = tine_text::bound::parse_inline_bounded;
    for (argument, name, dialect) in [
        ("(task TODO) {:title \"T\"}", "query", PrintDialect::Og),
        (
            "[:find (pull ?b [*]) :where [?b :block/marker \"TODO\"]] {:title \"T\"}",
            "query",
            PrintDialect::AdvancedMacro,
        ),
        (
            "@block {:title \"T\"}",
            "tine-query",
            PrintDialect::TqlMacro,
        ),
    ] {
        for gap in ["", " ", "  ", "\t"] {
            let raw = format!("{{{{{name} {argument}{gap}}}}}");
            let extent = crate::query_macro_extent(&raw).unwrap();
            let input = match dialect {
                PrintDialect::TqlMacro => QueryInput::MacroTql,
                _ => QueryInput::MacroQuery,
            };
            let (query, view) = parse_query_input(&extent.argument, input, today, &());
            let printed = query_print(&query, &view, dialect, true, &days, parse);
            assert_eq!(printed.as_deref(), Ok(argument), "{raw}");
        }
    }
}

/// Whatever the document reads back as this macro may be saved, and nothing else may.
#[test]
fn a_query_that_ends_in_a_map_is_accepted_exactly_when_it_reads_back() {
    let days = tine_config::date::JournalFormat::default();
    let find = "[:find (pull ?b [*]) :where [?b :block/marker \"TODO\"]]";
    for (argument, accepted) in [
        (format!("{{:query {find}}}"), true),
        (format!("{{:title \"T, a\" :query {find}}}"), true),
        (
            format!("{{:query {find} :inputs [:today \"[[A]]\"]}}"),
            true,
        ),
        (format!("{{:query {find} :title \"[[a]]\"}}"), true),
        ("{:query (task TODO)}".into(), true),
        (format!("{find} :inputs [:today]"), true),
        (format!("{find} {{:title \"T\"}}"), true),
        (format!("{find} :view {{:a 1}}"), true),
        // Braces that close at the very end are left to the raw reader; one before that
        // stops the document parser.
        (format!("{{:query {find} :view {{:a {{:b 1}}}}}}"), true),
        ("(task TODO) {:view {:a 1}}".into(), true),
        (format!("{{:query {find} :inputs [{{:a 1}}]}}"), false),
        (format!("{{:query {find} :view {{:a 1}}}}"), true),
        (format!("{{:title \"a}}b\" :query {find}}}"), false),
        (format!("{{:query {find}}} "), false),
        (format!("{{:query {find} :title \"T}}"), false),
        (format!("{find}}}"), false),
        ("{:query (task TODO) :c \\}}".into(), false),
    ] {
        let raw = format_query_macro(&argument, FormFamily::Edn);
        let read_back = ["md", "org"].iter().all(|format| {
            let nodes = tine_text::bound::parse_inline_bounded(&raw, format).unwrap();
            matches!(nodes.first(), Some(lsdoc::ast::Inline::Macro { .. }))
        }) && crate::query_macro_extent(&raw)
            .is_some_and(|extent| extent.end == raw.len() && extent.argument == argument)
            && super::cut_short(&argument, FormFamily::Edn).is_none();
        let checked = check_macro_argument(
            &argument,
            FormFamily::Edn,
            &days,
            tine_text::bound::parse_inline_bounded,
        );
        println!("{} {read_back} {raw}", checked.is_ok());
        assert_eq!(read_back, accepted, "document: {raw}");
        assert_eq!(checked.is_ok(), accepted, "{raw}");
    }
}
