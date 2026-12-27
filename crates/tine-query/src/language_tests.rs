//! Language tests that read tine-index: the wire parse, the registry's
//! suggestions, and the marker and key-fold answers the text model owns. The
//! language itself is tested in `tine_query`.

use crate::ir::{
    Attr, CmpOp, DiagnosticKind, ExecutionContext, Filter, Query, Value, ViewSettings,
};
use crate::print::{og_expressible, query_print, PrintDialect};
use crate::registry::Registry;
use crate::wire_parse::{parse_query_pair, QueryTextDialect};
use crate::{
    parse_query_text, parse_query_text_with_registry, resolve_for_execution, QueryDialect,
};
use tine_config::date::JournalDate;

// Fixed "today" so relative-date tests are deterministic: 2026-06-16.
const TODAY: JournalDate = JournalDate {
    year: 2026,
    month: 6,
    day: 16,
};

fn og(source: &str) -> (Query, ViewSettings) {
    parse_query_text(
        source,
        QueryDialect::Og,
        JournalDate::from_ordinal(20260904),
    )
}

fn parse_tql(source: &str, registry: &Registry) -> (Query, ViewSettings) {
    parse_query_text_with_registry(source, QueryDialect::Tql, TODAY, registry)
}

fn tql(source: &str) -> Query {
    parse_tql(source, Registry::none()).0
}

/// GH #422, D-18: an explicit `(task <marker>)` is the marker filter, never
/// OG's dropped clause, for every marker the document model knows.
#[test]
fn explicit_task_forms_are_not_ogs_dropped_clause() {
    for marker in tine_base::MARKERS {
        let filter = og(&format!("(task {marker})")).0.filter;
        assert_eq!(
            filter,
            Filter::attr(
                Attr::Task,
                CmpOp::In,
                Value::List {
                    items: vec![Value::text(*marker)],
                },
            )
        );
        assert!(!filter.is_dropped_clause());
    }
}

#[test]
fn declaration_reads_are_shared_by_each_entry_path() {
    let vector = r#"[:find ?b :in $ ?p :where [?page :block/name ?p] [?b :block/page ?page]]"#;
    let transform = "(fn [rows] (sort-by (fn [row] (get row :block/content)) rows))";
    let map = format!("{{:query {vector} :inputs [:current-page] :result-transform {transform}}}");
    let stream = format!("{vector} :inputs [:current-page] :result-transform {transform}");
    let once = |label, operation: &mut dyn FnMut()| {
        tine_base::edn::STREAM_READS.set(0);
        operation();
        assert_eq!(tine_base::edn::STREAM_READS.get(), 1, "{label}");
    };
    for (source, dialect) in [
        (map.as_str(), QueryTextDialect::Advanced),
        (map.as_str(), QueryTextDialect::MacroQuery),
        (stream.as_str(), QueryTextDialect::MacroQuery),
    ] {
        once(
            "wire parse, current-page classification and display sort",
            &mut || {
                let answer = parse_query_pair(source, dialect, &[], Registry::none());
                assert!(answer.current_page_input);
                assert_eq!(answer.view.sort.len(), 1);
            },
        );
        let parsed = parse_query_pair(source, dialect, &[], Registry::none());
        once("execution lowering, child policy and sort", &mut || {
            let context = ExecutionContext {
                current_page: Some("Focus".into()),
                day: None,
            };
            let resolved = resolve_for_execution(
                &parsed.query,
                &context,
                TODAY,
                &tine_config::date::JournalFormat::default(),
            );
            assert!(resolved.is_executable());
            assert!(resolved.advanced_sort().is_some());
            assert!(!resolved.keeps_block_children());
        });
    }
    once("BEGIN_QUERY inspection", &mut || {
        assert!(matches!(crate::query_edn::inspect_begin_query(&map),
            crate::query_edn::BeginQueryMatch::Supported { query, .. } if query == map));
    });
}

/// I-12: `tine_base::property_key::fold_property_key` is the one property-key normaliser; the
/// frontend's `propertyKeyNorm` and the legacy table's `columnKey` read this
/// same golden (`src/query/legacyQueryTable.test.ts`), so a column named
/// in `query-properties::` matches the key the engine stored.
#[test]
fn the_shared_property_key_golden_normalises_as_recorded() {
    let golden: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/i12-property-key-norm-golden.json"
    ))
    .expect("golden parses");
    for case in golden["cases"].as_array().expect("cases") {
        let (key, want) = (case[0].as_str().unwrap(), case[1].as_str().unwrap());
        assert_eq!(
            tine_base::property_key::fold_property_key(key),
            want,
            "{key:?}"
        );
    }
}

#[test]
fn scheduled_deadline_windows_are_saved_only_in_tine_query() {
    for field in ["scheduled", "deadline"] {
        let window = format!("(between {field} today +7d)");
        for source in [
            window.clone(),
            format!("(and {window} (task TODO))"),
            format!("(or {window} (task TODO))"),
            format!("(not {window})"),
            format!("(and (task TODO) (or {window} (priority A)))"),
        ] {
            let (refused, view) = og(&source);
            assert!(refused.is_invalid());
            let hint = crate::wire_parse::og_query_hint(&refused).unwrap();
            let query = hint.rewrites[0].query.clone();
            let fmt = tine_config::date::JournalFormat::default();
            assert!(!og_expressible(&query, &view, &fmt), "{source}");
            assert!(
                matches!(
                    query_print(
                        &query,
                        &view,
                        PrintDialect::Og,
                        false,
                        &fmt,
                        tine_text::bound::parse_inline_bounded,
                    ),
                    Err(d) if d.kind == DiagnosticKind::NotApplicable
                ),
                "{source}"
            );
            let printed = query_print(
                &query,
                &view,
                PrintDialect::TqlMacro,
                false,
                &fmt,
                tine_text::bound::parse_inline_bounded,
            )
            .unwrap();
            assert!(printed.contains(field), "{printed}");
            assert_eq!(tql(&printed).normalized().filter, query.normalized().filter);
        }
    }
}

/// A registry holding exactly these property keys and nothing else, so a
/// suggestion test asserts on the keys it named rather than on a fixture
/// graph's incidental vocabulary.
fn registry_with(keys: &[&str]) -> Registry {
    use crate::atom::AtomFormat;
    use crate::registry::{build_registry, OwnerRow, OwnerType, PageMeta};
    let config = tine_config::ParseConfig::default();
    let rows = keys.iter().enumerate().map(|(index, key)| OwnerRow {
        owner_type: OwnerType::Block,
        owner_id: format!("block-{index}"),
        page_id: "page".to_string(),
        source_name: (*key).to_string(),
        normalized_name: tine_base::property_key::fold_property_key(key),
        ordinal: 0,
        value: "v".to_string(),
    });
    build_registry(
        rows,
        &|_| {
            Some(PageMeta {
                format: AtomFormat::Markdown,
                name: "page".to_string(),
            })
        },
        &config,
        tine_text::property_refs::property_members,
    )
    .expect("every row names the one page")
}

#[test]
fn an_unknown_identifier_suggests_the_registrys_nearest_keys() {
    let registry = registry_with(&["status", "statuses", "author", "unrelated"]);
    let (query, _) = parse_tql("statuss = 'done'", &registry);
    let diagnostic = query
        .diagnostics
        .iter()
        .find(|d| d.kind == DiagnosticKind::UnknownIdent)
        .expect("an unknown identifier is named");
    // Best first: `statuses` shares one more leading character with
    // `statuss` than `status` does, so Jaro-Winkler ranks it above.
    assert_eq!(
        diagnostic.suggestions,
        vec!["prop('statuses')".to_string(), "prop('status')".to_string()],
    );
    // Suggesting is not rewriting (I-22): the query is still refused.
    assert!(query.is_invalid());
    assert!(matches!(&query.filter, Filter::Raw { text, .. } if text == "statuss = 'done'"));
}

#[test]
fn a_registry_key_that_is_nothing_like_the_identifier_is_not_suggested() {
    let registry = registry_with(&["author", "unrelated"]);
    let (query, _) = parse_tql("statuss = 'done'", &registry);
    assert!(query.diagnostics.iter().all(|d| d.suggestions.is_empty()));
}

#[test]
fn an_unknown_function_and_an_unknown_relation_suggest_keys_too() {
    let registry = registry_with(&["status"]);
    let (function, _) = parse_tql("statuss('done')", &registry);
    assert_eq!(
        function
            .diagnostics
            .iter()
            .find(|d| d.kind == DiagnosticKind::UnknownIdent)
            .map(|d| d.suggestions.clone()),
        Some(vec!["prop('status')".to_string()]),
    );
    let (relation, _) = parse_tql("any(statuss, content = 'x')", &registry);
    assert_eq!(
        relation
            .diagnostics
            .iter()
            .find(|d| d.kind == DiagnosticKind::UnknownIdent)
            .map(|d| d.suggestions.clone()),
        Some(vec!["prop('status')".to_string()]),
    );
}
