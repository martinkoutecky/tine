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
