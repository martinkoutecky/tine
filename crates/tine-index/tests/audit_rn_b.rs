use tine_base::edn::{self, Edn};
use tine_config::date::JournalDate;
use tine_query::ir::ExecutionContext;
use tine_query::registry::Registry;
use tine_query::{parse_query_input, resolve_for_execution, QueryInput};

#[test]
fn audit_l7s1_03_decoded_strings_keep_authored_source_and_filter_meaning() {
    let today = JournalDate::today();
    for (encoded, decoded) in [
        (r"\u0041", "A"),
        (r"\101", "A"),
        (r"\n", "\n"),
        (r"\t", "\t"),
        (r"\r", "\r"),
        (r"\b", "\u{8}"),
        (r"\f", "\u{c}"),
        (r"\u00e9", "é"),
        (r"\uD83D\uDE00", "😀"),
        (r#"a\"b\\c"#, "a\"b\\c"),
    ] {
        let quoted = edn::to_string(&Edn::Str(decoded.into()));
        for (source, expected) in [
            (
                format!(r#"(property code "{encoded}")"#),
                format!("(property code {quoted})"),
            ),
            (format!(r#""{encoded}""#), quoted.clone()),
            (
                format!(r#"(priority ["{encoded}"])"#),
                format!("(priority [{quoted}])"),
            ),
            (
                format!(r#"[:find (pull ?b [*]) :where (property ?b :code "{encoded}")]"#),
                format!("[:find (pull ?b [*]) :where (property ?b :code {quoted})]"),
            ),
        ] {
            let query =
                parse_query_input(&source, QueryInput::MacroQuery, today, Registry::none()).0;
            let expected =
                parse_query_input(&expected, QueryInput::MacroQuery, today, Registry::none()).0;
            let fmt = tine_config::date::JournalFormat::default();
            let resolved = resolve_for_execution(&query, &ExecutionContext::default(), today, &fmt);
            let expected =
                resolve_for_execution(&expected, &ExecutionContext::default(), today, &fmt);
            assert!(
                resolved.is_executable(),
                "{source}: {:?}",
                resolved.query().diagnostics
            );
            assert_eq!(resolved.query().filter, expected.query().filter, "{source}");
            assert_eq!(
                query.source.original(),
                Some(source.as_str()),
                "authored bytes changed"
            );
        }
    }
}

#[test]
fn audit_l7s1_01_character_literal_delimiters_do_not_end_collections() {
    for literal in [
        r"\}",
        r"\]",
        r"\{",
        r"\[",
        r"\(",
        r"\)",
        r"\;",
        r#"\""#,
        r"\\",
        r"\newline",
        r"\space",
        r"\u007D",
        r"\é",
    ] {
        let source = format!("{{:custom {literal} :hidden [\"pages/Secret\"]}}");
        assert_eq!(
            tine_config::Config::parse(&source).hidden,
            ["pages/Secret"],
            "{literal}"
        );
        let vector = format!("[{literal} \"keep\"]");
        assert_eq!(
            tine_base::edn::read(
                &vector,
                tine_base::edn::QUERY_BYTES,
                tine_base::edn::Mode::SpanCodec
            )
            .unwrap()
            .span
            .end,
            vector.len(),
            "{literal}"
        );
    }
}
