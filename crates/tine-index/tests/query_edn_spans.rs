use tine_base::edn::{self, Kind, Mode, QUERY_BYTES};
use tine_query::query_edn;

fn read_edn(source: &str) -> Option<edn::Form> {
    edn::read(source, QUERY_BYTES, Mode::SpanCodec)
}

#[test]
fn spans_and_discards_do_not_shift_map_pairs() {
    let source = r##"{:x #_ :title [:title "keep"] #_ [:title "discard"] :title #_ "old" "café"}"##;
    let form = read_edn(source).unwrap();
    assert_eq!(form.kind, Kind::Map);
    assert_eq!(form.children.len(), 4);
    assert_eq!(&source[form.children[2].span.clone()], ":title");
    assert_eq!(
        query_edn::options(source).unwrap().title.as_deref(),
        Some("café")
    );
    assert_eq!(
        query_edn::edit_title(source, "new").unwrap(),
        source.replace("\"café\"", "\"new\"")
    );
    let nested_discard = "{:x #_ #_ :discard :also-discard 7 :title \"real\"}";
    assert_eq!(
        query_edn::options(nested_discard).unwrap().title.as_deref(),
        Some("real")
    );
}

#[test]
fn direct_title_splices_preserve_authored_bytes() {
    let source =
        "{ :x [:title \"keep\"] ; comment\n :title #_ \"discard\" \"old\" , :y #uuid \"abc\" }";
    assert_eq!(
        query_edn::edit_title(source, "é😀\n\t\\\"").unwrap(),
        source.replace("\"old\"", "\"é😀\\n\\t\\\\\\\"\"")
    );
    let removed = query_edn::edit_title(source, "").unwrap();
    assert_eq!(
        removed,
        "{ :x [:title \"keep\"] ; comment\n  #_ \"discard\"  , :y #uuid \"abc\" }"
    );
    assert_eq!(
        query_edn::edit_title("{:x [:title \"keep\"]}", "new").unwrap(),
        "{:title \"new\" :x [:title \"keep\"]}"
    );
    assert_eq!(
        query_edn::options("{:x [:title \"keep\" :collapsed? true :table-view? true]}")
            .unwrap()
            .title,
        None
    );
    assert!(
        !query_edn::options("{:x [:collapsed? true]}")
            .unwrap()
            .collapsed
    );
}

#[test]
fn title_edits_refuse_to_cut_metadata_or_trivia() {
    for value in [
        "#^:tag []",
        r#"^"tag" []"#,
        "^:tag []",
        "^Tag []",
        r#"#^"tag" []"#,
        "^:outer #^:inner []",
        r#"[:span #_ :keep "old"]"#,
        "[:span ; keep\n \"old\"]",
        "#queue ; keep\n []",
        "#queue #_ :keep []",
        "[:span ^:tag []]",
    ] {
        for (open, key) in [("{", ":title"), ("#:ns{:title \"nested\" ", ":_/title")] {
            let source = format!("{open}{key} {value} :_/collapsed? true}}");
            let options = read_edn(&source);
            assert!(options.is_some(), "{source}");
            for title in ["New", ""] {
                assert_eq!(query_edn::edit_title(&source, title), None, "{source}");
            }
        }
    }

    let source = r#"{:title ; keep
#_ [:note] "Old", :collapsed? true}"#;
    let cleared = query_edn::edit_title(source, "").unwrap();
    assert_eq!(cleared, "{ ; keep\n#_ [:note] , :collapsed? true}");
    assert!(query_edn::options(&cleared).unwrap().collapsed);
    let edited = query_edn::edit_title(source, "New").unwrap();
    assert_eq!(edited, source.replace("\"Old\"", "\"New\""));
    assert_eq!(
        query_edn::options(&edited).unwrap().title.as_deref(),
        Some("New")
    );
}

#[test]
fn plain_title_edits_preserve_options_through_print_and_reopen() {
    use tine_config::date::JournalDate;
    use tine_query::registry::Registry;
    use tine_query::{
        ir::Source,
        parse_query_input,
        print::{query_print, PrintDialect},
        QueryInput,
    };
    let options = r#"{:title #_ [:note] "Old" , :collapsed? true :x ["Other"]}"#;
    let before = format!("(task TODO) {options}");
    for (title, changed) in [
        ("New", options.replace("\"Old\"", "\"New\"")),
        (
            "",
            r#"{ #_ [:note]  , :collapsed? true :x ["Other"]}"#.into(),
        ),
    ] {
        let parse = |source: &str| {
            parse_query_input(
                source,
                QueryInput::MacroQuery,
                JournalDate::today(),
                Registry::none(),
            )
        };
        let (mut query, view) = parse(&before);
        let Source::Og { og_options, .. } = &mut query.source else {
            panic!("expected an OG macro")
        };
        *og_options = query_edn::edit_title(options, title).unwrap();
        let saved = query_print(
            &query,
            &view,
            PrintDialect::Og,
            true,
            &tine_config::date::JournalFormat::default(),
            tine_text::bound::parse_inline_bounded,
        )
        .unwrap();
        assert_eq!(saved, format!("(task TODO) {changed}"));
        let (reopened, _) = parse(&saved);
        let decoded = query_edn::options(reopened.source.og_options()).unwrap();
        assert!(decoded.collapsed);
        assert_eq!(
            decoded.title.as_deref(),
            (!title.is_empty()).then_some(title)
        );
    }
}

#[test]
fn malformed_ambiguous_or_deep_options_refuse() {
    for source in [
        "{:x}",
        "{:x [)}",
        "{:title \"\\q\"}",
        "{:x #_}",
        "{:title 1 :title 2}",
        "{:x 1} trailing",
        "{:x #{1 2}",
        "{:x #uuid}",
    ] {
        assert!(
            query_edn::edit_title(source, "new").is_none(),
            "accepted {source}"
        );
    }
    let deep = format!("{{:x {}1{}}}", "[".repeat(128), "]".repeat(128));
    assert!(query_edn::edit_title(&deep, "new").is_none());
    let huge = format!("{{:x \"{}\"}}", "a".repeat(1024 * 1024));
    assert!(query_edn::edit_title(&huge, "new").is_none());
    assert_eq!(read_edn("#{1 2 3}").unwrap().children.len(), 3);
}

#[test]
fn native_macro_printer_refuses_unreadable_options() {
    use tine_query::ir::DiagnosticKind;
    use tine_query::{macro_text::macro_safe, FormFamily};
    // TQL's lexical boundary locates the malformed trailing map; the same
    // shared reader then refuses it at native macro serialization.
    let error = macro_safe(
        "@block {:title \"\\q\"}",
        FormFamily::Tql,
        &tine_config::date::JournalFormat::default(),
    )
    .unwrap_err();
    assert_eq!(error.kind, DiagnosticKind::Syntax);
    assert!(error.message.contains("unreadable EDN"));
}

#[test]
fn begin_query_inspector_preserves_live_payload_semantics() {
    use query_edn::BeginQueryMatch::{Supported, Unsupported};
    let query = "[:find (pull ?b [*]) :where (task ?b \"TODO\")]";
    let rules = "[[(task ?b ?m) [?b :block/content ?m]]]";
    let with_rules = format!("{{:query {query} :rules {rules}}}");
    assert_eq!(
        query_edn::inspect_begin_query(&with_rules),
        Supported {
            query: with_rules,
            title: None,
            keeps_block_children: false,
        }
    );
    let payload = format!(
        r#"{{#_ :discarded :title "Line\nTwo\t\u03bb" :query {query} :inputs [:current-page]}}"#
    );
    assert_eq!(
        query_edn::inspect_begin_query(&payload),
        Supported {
            query: payload,
            title: Some("Line\nTwo\tλ".into()),
            keeps_block_children: false,
        }
    );
    let with_list_inputs = format!("{{:query {query} :inputs ; note\n (:current-page)}}");
    assert_eq!(
        query_edn::inspect_begin_query(&with_list_inputs),
        Supported {
            query: with_list_inputs,
            title: None,
            keeps_block_children: false,
        }
    );
    for (entry, reason) in [
        (":inputs nope", "expected :inputs to be a vector or list"),
        (
            ":inputs [] :inputs []",
            "expected :inputs to be a vector or list",
        ),
        (":title 1", "expected :title to be a string"),
        (
            ":title \"one\" :title \"two\"",
            "expected :title to be a string",
        ),
        (":query []", "duplicate :query entry"),
    ] {
        assert_eq!(
            query_edn::inspect_begin_query(&format!("{{:query {query} {entry}}}")),
            Unsupported { reason }
        );
    }
    let with_discard =
        format!(r#"{{#_ [:title "hidden"] :nested {{:title "nested"}} :query {query}}}"#);
    assert_eq!(
        query_edn::inspect_begin_query(&with_discard),
        Supported {
            query: with_discard,
            title: None,
            keeps_block_children: false,
        }
    );
    assert_eq!(
        query_edn::inspect_begin_query(r#"{:query [":find" ":where"]}"#),
        Unsupported {
            reason: "expected an advanced :query vector"
        }
    );
}

/// GH #651 follow-up: the inspector reports a BEGIN_QUERY map's `:remove-block-children? false`
/// (or `nil`), for the simple DSL as well as a datalog vector, so the caller can forward it.
#[test]
fn begin_query_inspector_reports_the_keep_children_option() {
    use query_edn::BeginQueryMatch::Supported;
    let vector = "[:find (pull ?b [*]) :where [?b :block/marker \"TODO\"]]";
    let keeps = |payload: &str| match query_edn::inspect_begin_query(payload) {
        Supported {
            keeps_block_children,
            ..
        } => keeps_block_children,
        other => panic!("`{payload}` is supported: {other:?}"),
    };
    for query in ["(task TODO DOING)", vector] {
        assert!(!keeps(&format!("{{:query {query}}}")));
        assert!(!keeps(&format!(
            "{{:query {query} :remove-block-children? true}}"
        )));
        assert!(keeps(&format!(
            "{{:query {query} :remove-block-children? false}}"
        )));
        assert!(keeps(&format!(
            "{{:remove-block-children? nil :query {query}}}"
        )));
        // A mention in a string or a nested map is not the option.
        assert!(!keeps(&format!(
            "{{:query {query} :title \":remove-block-children? false\"}}"
        )));
    }
}
