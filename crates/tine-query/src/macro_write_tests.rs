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
            .is_some_and(|extent| extent.end == raw.len() && extent.argument == argument);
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
