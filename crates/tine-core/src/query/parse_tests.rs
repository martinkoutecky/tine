//! The parse entry points and the advanced (datalog) lowering, transcribed
//! from master `query_tests.rs` (5dfc84503): the tests that need no graph.
//! Evaluation tests over a graph belong with execution (og lane Q2).

use super::advanced_patterns::{adv_range, advanced_pred};
use super::ir::{Field, SortDir};
use super::registry::Registry;
use super::{parse_query_input, QueryInput};

#[test]
fn gh628_inputs_resolve_without_changing_numeric_dates_or_string_identity() {
    let today = tine_config::date::JournalDate::from_ordinal(20261008);
    for (input, ordinal) in [
        ("20261008", 20261008),
        (":today", 20261008),
        (":7d-after", 20261015),
        (":7d-before", 20261001),
        (":7d", 20261001),
        (":+7d", 20261015),
        (":yesterday", 20261007),
        (":tomorrow", 20261009),
        (":-1w", 20261001),
        (":+1m", 20261108),
    ] {
        let source = format!("{{:title \"ignore :where :inputs\" :query [:find (pull ?b [*]) :in $ ?day :where [?b :block/scheduled ?day]] :inputs [{input}]}}");
        let (query, _, ignored) = advanced_pred(&source, None, today);
        assert!(ignored.is_empty(), "{input}: {ignored:?}");
        assert_eq!(
            query.unwrap().filter,
            crate::query::ir::Filter::attr(
                crate::query::ir::Attr::Scheduled,
                crate::query::ir::CmpOp::Eq,
                crate::query::ir::Value::Number {
                    number: ordinal as f64
                }
            )
        );
    }
    let source = r#"{:query [:find ?name :in $ ?tag :where [?t :block/name ?tag] [?p :block/tags ?t] [?p :block/name ?name]] :inputs ["computer science"]}"#;
    let (query, _, ignored) = advanced_pred(source, None, today);
    assert!(ignored.is_empty(), "{ignored:?}");
    assert_eq!(query.unwrap().anchor, crate::query::ir::Anchor::Page);
    for input in [":Today", ":now", ":2026-10-08"] {
        let source = format!("{{:query [:find (pull ?b [*]) :in $ ?day :where [?b :block/scheduled ?day]] :inputs [{input}]}}");
        let (query, ran, ignored) = advanced_pred(&source, None, today);
        assert!(query.is_none(), "{input}");
        assert!(ran.is_empty());
        assert!(!ignored.is_empty());
    }
}

/// GH #1017: a date disjunction lowers one filter per date kind present, each
/// with the trailing predicates, so the lowered query grows with the query's
/// size, never with inner options times trailing predicates.
#[test]
fn gh1017_lowered_date_disjunction_grows_linearly_in_options_and_predicates() {
    let nodes = |n: usize| {
        let options = (0..n)
            .map(|i| match i % 2 {
                0 => "[?h :block/page ?p]",
                _ => "[?h :block/ref-pages ?p]",
            })
            .collect::<Vec<_>>()
            .join(" ");
        let predicates = (0..n)
            .map(|i| format!("[(< ?d {})]", 20261201 + i))
            .collect::<Vec<_>>()
            .join(" ");
        let source = format!(
            "[:find (pull ?h [*]) :where [?h :block/marker \"TODO\"] (or-join [?h ?d] (and (or {options}) [?p :block/journal-day ?d]) [?h :block/scheduled ?d]) {predicates}]"
        );
        let (query, _, ignored) = advanced_pred(&source, None, TODAY);
        assert!(ignored.is_empty(), "{n}: {ignored:?}");
        let filter = serde_json::to_string(&query.expect("lowered").filter).unwrap();
        filter.matches("\"kind\":").count()
    };
    let [quarter, half, full] = [256, 512, 1024].map(nodes);
    // Exactly linear: doubling the options and the predicates doubles the
    // increment (options × predicates would quadruple it).
    assert_eq!(full - half, 2 * (half - quarter), "{quarter} {half} {full}");
    // Three kinds (journal page, referenced journal, scheduled), each one
    // date binding plus the 1,024 predicates, a few nodes per leaf.
    assert!(full <= 3 * 4 * (1024 + 4), "{full}");
}

/// GH #1017: many date disjunctions on one date variable are all refused, and
/// the query does not run.
#[test]
fn gh1017_repeated_date_disjunctions_on_one_date_are_refused() {
    for n in [2, 1024] {
        let groups =
            "(or-join [?h ?d] [?h :block/scheduled ?d] [?h :block/deadline ?d]) ".repeat(n);
        let source = format!("[:find (pull ?h [*]) :where [?h :block/marker \"TODO\"] {groups}]");
        let (query, _, ignored) = advanced_pred(&source, None, TODAY);
        assert!(query.is_none(), "{n}");
        assert!(!ignored.is_empty(), "{n}");
    }
}

#[test]
fn gh628_arbitrary_joins_rules_projections_and_transforms_refuse_whole() {
    let today = tine_config::date::JournalDate::from_ordinal(20261008);
    for source in [
        r#"[:find ?b ?m :where [?b :block/marker ?m]]"#,
        r#"[:find (pull ?b [:block/content]) :where [?b :block/marker "TODO"]]"#,
        r#"[:find (pull ?b [*]) :where []]"#,
        r#"[:find ?name :where [?p :block/name ?name]]"#,
        r#"[:find (pull ?b [*]) :where [?b :block/page ?p] [?p :block/journal? _]]"#,
        r#"{:query [:find (pull ?b [*]) :in $ ?tag :where [?b :block/marker "TODO"] (page-ref ?other ?tag)] :inputs ["project"]}"#,
        r#"{:query [:find (pull ?b [*]) :where (task ?b #{"TODO"})] :rules [[(task ?b ?m) [?b :block/content ?m]]]}"#,
        r#"{:query [:find (pull ?b [*]) :in $ % :where (task ?b #{"TODO"})] :inputs [[[(task ?b ?m) [?b :block/content ?m]]]]}"#,
        r#"[:find (pull ?b [*]) :where (or [?b :block/scheduled ?d] [?b :block/deadline ?d]) [(> ?d 20261008)] [?other :block/scheduled ?d]]"#,
    ] {
        let (query, ran, ignored) = advanced_pred(source, None, today);
        assert!(query.is_none(), "{source}");
        assert!(ran.is_empty());
        assert!(!ignored.is_empty(), "{source}");
    }
    let source = r#"{:query [:find (pull ?b [*]) :where [?b :block/marker "TODO"]] :result-transform (fn [xs] (take 1 xs))}"#;
    let (query, _) = super::parse_query_input(
        source,
        super::QueryInput::Advanced,
        today,
        super::registry::Registry::none(),
    );
    let resolved =
        super::resolve_for_execution(&query, &super::ir::ExecutionContext::none(), today);
    assert!(!resolved.is_executable());
    assert!(resolved.report().ran.is_empty());
    assert!(resolved.query().diagnostics.iter().any(|d| d
        .message
        .contains("without :result-transform, use TQL:")
        && d.message.contains("TODO")));
}
use super::ir::{
    Anchor, Attr, CmpOp, DiagnosticKind, ExecutionContext, Filter, Quant, Rel, Source, Value,
};
use super::parse::{parse_query_source, ADVANCED_UNRESOLVED_MESSAGE, ADVANCED_UNSUPPORTED_MESSAGE};
use super::{
    is_advanced, og, query_nesting_within_limit, query_source_within_limit, resolve_for_execution,
    QUERY_NESTING_MAX, QUERY_SOURCE_MAX_BYTES,
};
use tine_config::date::JournalDate;

// Fixed "today" so relative-date tests are deterministic: 2026-06-16.
const TODAY: JournalDate = JournalDate {
    year: 2026,
    month: 6,
    day: 16,
};

/// The block-anchored evaluable filter of an OG `{{query}}` source.
fn pred(src: &str) -> Filter {
    let (query, _view) = parse_query_source(src, TODAY);
    assert!(
        !query.is_invalid(),
        "{src} parsed with diagnostics: {:?}",
        query.diagnostics
    );
    match query.anchor {
        Anchor::Block => query.evaluable_filter(),
        Anchor::Page => og::rebase_to_block(&query.evaluable_filter()),
    }
}

fn e_page_ref(name: &str) -> Filter {
    Filter::page_ref(name)
}
fn e_task(markers: &[&str]) -> Filter {
    Filter::attr(
        Attr::Task,
        CmpOp::In,
        Value::List {
            items: markers.iter().map(|m| Value::text(*m)).collect(),
        },
    )
}
fn e_property(key: &str, value: Option<&str>) -> Filter {
    og::property_leaf(key.to_string(), value.map(str::to_string))
}
fn e_page_property(key: &str, value: Option<&str>) -> Filter {
    Filter::rel(Rel::Page, Quant::Any, e_property(key, value))
}

fn nested_boolean(head: &str, depth: usize, leaf: &str) -> String {
    format!(
        "{}{}{}",
        format!("({head} ").repeat(depth),
        leaf,
        ")".repeat(depth)
    )
}

#[test]
fn query_parsers_fail_closed_past_the_shared_depth_and_size_limits() {
    let simple_at_limit = nested_boolean("and", QUERY_NESTING_MAX - 1, "(task TODO)");
    assert!(!parse_query_source(&simple_at_limit, TODAY).0.is_invalid());
    let simple_too_deep = nested_boolean("and", QUERY_NESTING_MAX, "(task TODO)");
    assert!(parse_query_source(&simple_too_deep, TODAY).0.is_invalid());

    let advanced_at_limit = format!(
        "[:find (pull ?b [*]) :where {}]",
        nested_boolean("and", QUERY_NESTING_MAX - 1, "(task ?b #{\"TODO\"})")
    );
    let (accepted, _, rejected) = advanced_pred(&advanced_at_limit, None, TODAY);
    assert!(
        accepted.is_some(),
        "unexpected ignored clauses: {rejected:?}"
    );
    let advanced_too_deep = format!(
        "[:find (pull ?b [*]) :where {}]",
        nested_boolean("and", QUERY_NESTING_MAX, "(task ?b #{\"TODO\"})")
    );
    let (rejected, ran, ignored) = advanced_pred(&advanced_too_deep, None, TODAY);
    assert!(rejected.is_none());
    assert!(ran.is_empty());
    assert!(ignored.iter().any(|item| item == "query-nesting-too-deep"));

    let oversized = "x".repeat(QUERY_SOURCE_MAX_BYTES + 1);
    assert!(!query_source_within_limit(&oversized));
    assert!(parse_query_source(&oversized, TODAY).0.is_invalid());

    // The advanced parser must fail closed on size too, at `advanced_pred`
    // itself. `page_affects_advanced_query` calls it directly, so a ceiling
    // enforced only at the `run_advanced_*` entry points is not the shared
    // ceiling this module's doc comment promises.
    let oversized_advanced = format!(
        "[:find (pull ?b [*]) :where (property ?b :note \"{}\")]",
        "y".repeat(QUERY_SOURCE_MAX_BYTES)
    );
    assert!(!query_source_within_limit(&oversized_advanced));
    let (rejected, ran, ignored) = advanced_pred(&oversized_advanced, None, TODAY);
    assert!(rejected.is_none());
    assert!(ran.is_empty());
    assert!(ignored.iter().any(|item| item == "query-too-large"));

    let harmless = format!("(and (content \"{}\"))", "(".repeat(QUERY_NESTING_MAX + 10));
    assert!(query_nesting_within_limit(&harmless));

    let simple_semicolon = format!(";{}", "(".repeat(QUERY_NESTING_MAX + 1));
    assert!(
        !query_nesting_within_limit(&simple_semicolon),
        "semicolon is ordinary text, not a comment, in the simple DSL"
    );
    let advanced_comment = format!(
        "[:find ?b :where ;; {}\n(task ?b #{{\"TODO\"}})]",
        "(".repeat(QUERY_NESTING_MAX + 1)
    );
    assert!(
        query_nesting_within_limit(&advanced_comment),
        "advanced EDN comments must not count delimiter text"
    );
}

#[test]
fn parse_pageref_and_tag() {
    assert_eq!(pred("[[Foo]]"), e_page_ref("Foo"));
    assert_eq!(pred("#bar"), e_page_ref("bar"));
    assert_eq!(pred("(tag Foo)"), e_page_ref("Foo"));
}

#[test]
fn parse_boolean() {
    assert_eq!(
        pred("(and [[A]] [[B]])"),
        Filter::and(vec![e_page_ref("A"), e_page_ref("B")])
    );
    assert_eq!(pred("(not [[A]])"), Filter::not(e_page_ref("A")));
}

#[test]
fn parse_task_and_property() {
    assert_eq!(pred("(task TODO DOING)"), e_task(&["TODO", "DOING"]));
    assert_eq!(
        pred("(property type book)"),
        e_property("type", Some("book"))
    );
    assert_eq!(pred("(property public)"), e_property("public", None));
}

#[test]
fn property_key_and_ref_value_match_logseq() {
    // Leading `:` on the key is stripped (keyword form == symbol form).
    assert_eq!(
        pred("(property :type book)"),
        e_property("type", Some("book"))
    );
    // `_` → `-` (Logseq stores `my_key` as `my-key`).
    assert_eq!(pred("(property my_key v)"), e_property("my-key", Some("v")));
    // A `[[page]]` value is captured (was dropped, leaking a stray page-ref).
    assert_eq!(
        pred("(property :fach [[Foo Bar]])"),
        e_property("fach", Some("Foo Bar"))
    );
    // A `#tag` value is captured.
    assert_eq!(
        pred("(property :type #assignment)"),
        e_property("type", Some("assignment"))
    );
    // page-property mirrors the same normalization + value capture.
    assert_eq!(
        pred("(page-property :fach [[Foo]])"),
        e_page_property("fach", Some("Foo"))
    );
}

#[test]
fn reported_and_of_colon_properties_parses_both_clauses() {
    // GH: `(and (property :fach [[X]]) (property :type "#assignment"))` used to
    // parse to And[Property(":fach", None), PageRef(X)] — the colon key never
    // matched, the ref leaked, and the second clause was dropped → "No results".
    let p = pred(
        r##"(and (property :fach [[Management der digitalen Transformation]]) (property :type "#assignment"))"##,
    );
    assert_eq!(
        p,
        Filter::and(vec![
            e_property("fach", Some("Management der digitalen Transformation")),
            // OG's `parse-property-value` strips the leading `#` of a tag
            // spelling, quoted or not.
            e_property("type", Some("assignment")),
        ])
    );
}

#[test]
fn advanced_datalog_is_unsupported() {
    assert!(is_advanced(
        "[:find (pull ?b [*]) :where [?b :block/marker]]"
    ));
    assert!(parse_query_source("[:find ?b :where ...]", TODAY)
        .0
        .is_invalid());
}

#[test]
fn advanced_query_reads_unused_edn_literals() {
    let clause = r#"[:find (pull ?b [*]) :where [?b :block/marker "TODO"]]"#;
    let expected = advanced_pred(clause, None, TODAY).0.unwrap().filter;
    let mut failures = Vec::new();
    for option in [
        r":note \o1",
        r":note \o12",
        r":note \o101",
        r"#_ \o101",
        ":note 0x12",
        ":note 0X12",
        ":note 022",
        ":note 2r10",
        ":note 2R10",
        ":note 1/2",
        ":note 01.5",
        ":note 01e2",
        ":note 01M",
        ":note 0x12N",
        r#":note #inst "2026-11-23""#,
        r#":note #inst "2026-11-23T01:02:03.456+01:00""#,
        r#":note #uuid "d9af1396-8889-4e6f-8995-023cf4bc11d2""#,
        ":note #queue [1 2]",
        ":note #js [1 2]",
        r#":note #js {"x" 1 :tag 2}"#,
        ":note #:ns{:value 1}",
        r#":note "\uD800""#,
        r#":note "\uDC00""#,
        r#":note "\uD83D\uDE00""#,
        r#":note #uuid "\uD800""#,
        r#":note #js {"\uD800" "\uDC00"}"#,
    ] {
        let map = format!("{{:query {clause} {option}}}");
        let stream = format!("{clause} {option}");
        let begin = match crate::query_edn::inspect_begin_query(&map) {
            crate::query_edn::BeginQueryMatch::Supported { query, .. } => Some(query),
            _ => None,
        };
        for (kind, source) in [
            ("map", Some(map)),
            ("stream", Some(stream)),
            ("BEGIN_QUERY", begin),
        ] {
            let filter = source.map(|source| {
                let (query, _) =
                    parse_query_input(&source, QueryInput::MacroQuery, TODAY, Registry::none());
                resolve_for_execution(&query, &ExecutionContext::default(), TODAY)
                    .query()
                    .filter
                    .clone()
            });
            if filter.as_ref() != Some(&expected) {
                failures.push((kind, option));
            }
        }
    }
    assert!(failures.is_empty(), "TODO row refused: {failures:?}");
    for tag in [
        r#"#inst "2026-11-23""#,
        r#"#uuid "ABC""#,
        "#queue []",
        "#js []",
        "#js {:a 1}",
    ] {
        let map = format!("{{:query {clause} #_ {tag}}}");
        let stream = format!("{clause} #_ {tag}");
        assert!(advanced_pred(&map, None, TODAY).0.is_none(), "{map}");
        assert!(advanced_pred(&stream, None, TODAY).0.is_none(), "{stream}");
        assert!(matches!(
            crate::query_edn::inspect_begin_query(&map),
            crate::query_edn::BeginQueryMatch::Unsupported { .. }
        ));
    }
}

#[test]
fn advanced_rules_use_decoded_clauses_and_inputs() {
    assert!(advanced_pred(
        r#"[:find ?b :where (or (task ?b #{"TODO"}) (priority ?b #{:not-a-string}))]"#,
        None,
        TODAY,
    )
    .0
    .is_none());
    let expected = advanced_pred(r#"[:find ?b :where (task ?b #{"TODO"})]"#, None, TODAY)
        .0
        .unwrap()
        .filter;
    for source in [
        r#"[:find ?b :where (task ?b #{"T\u004fDO" #_ "DONE"})]"#,
        r#"[:find ?b :where (task ?b #{"TODO" ; "DONE"
        })]"#,
    ] {
        assert_eq!(
            advanced_pred(source, None, TODAY).0.unwrap().filter,
            expected
        );
    }
    let scheduled =
        |arg| format!(r#"[:find ?b :in $ ?d :where [?b :block/scheduled ?d]] :inputs [{arg}]"#);
    for arg in ["0x12", "022", "36/2", "18N"] {
        assert_eq!(
            advanced_pred(&scheduled(arg), None, TODAY)
                .0
                .unwrap()
                .filter,
            advanced_pred(&scheduled("18"), None, TODAY)
                .0
                .unwrap()
                .filter,
            "{arg}"
        );
    }
}

#[test]
fn advanced_lowering_reads_one_edn_tree() {
    let clause = r#"[:find (pull ?b [*]) :where [?b :block/marker "TODO"]]"#;
    for (options, expected) in [
        ("", None),
        (
            ":result-transform (fn [xs] (sort-by (fn [row] (get row :block/scheduled 1)) xs))",
            None,
        ),
        (":rules []", Some("rules")),
        (
            ":result-transform (fn [rows] (take 2 rows))",
            Some("result-transform"),
        ),
        (
            ":result-transform nil :result-transform nil",
            Some("result-transform"),
        ),
    ] {
        let source = format!("{clause} {options}");
        tine_base::edn::STREAM_READS.set(0);
        let (lowered, _, ignored) = advanced_pred(&source, None, TODAY);
        assert_eq!(lowered.is_some(), expected.is_none(), "{ignored:?}");
        assert_eq!(ignored, expected.into_iter().collect::<Vec<_>>());
        assert_eq!(tine_base::edn::STREAM_READS.get(), 1, "{source}");
    }
    tine_base::edn::STREAM_READS.set(0);
    let (_, _, ignored) =
        advanced_pred(&format!(r#"{clause} :result-transform #"x""#), None, TODAY);
    assert_eq!(ignored, ["result-transform"]);
    assert_eq!(tine_base::edn::STREAM_READS.get(), 2);
}

#[test]
fn declaration_reads_are_shared_by_each_entry_path() {
    use super::wire_parse::{parse_query_pair, QueryTextDialect};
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
            let resolved =
                resolve_for_execution(&parsed.query, &ExecutionContext::on_page("Focus"), TODAY);
            assert!(resolved.is_executable());
            assert!(resolved.advanced_sort().is_some());
            assert!(!resolved.keeps_block_children());
        });
    }
    once("standalone result sort", &mut || {
        assert!(super::advanced_sort::advanced_result_sort(&map).is_some());
    });
    once("BEGIN_QUERY inspection", &mut || {
        assert!(matches!(crate::query_edn::inspect_begin_query(&map),
            crate::query_edn::BeginQueryMatch::Supported { query, .. } if query == map));
    });
}

#[test]
fn advanced_entity_property_pair_refuses_instead_of_inventing_a_page_hop() {
    let source = r#"[:find (pull ?p [*])
                         :where
                         [?p :block/properties ?props]
                         [(get ?props :class)]]"#;
    let (lowered, ran, ignored) = advanced_pred(source, None, TODAY);

    assert!(lowered.is_none());
    assert!(ran.is_empty());
    assert!(!ignored.is_empty());
}

#[test]
fn advanced_current_page_input_lowers_the_standard_page_relationship() {
    // Logseq graph-parser revision 6e7afa8eb040686ff057156ee877193b581dd369
    // resolves the typed :current-page keyword positionally through
    // current-page-fn and lowercases it before DataScript execution.
    let refs = r#"{:query [:find (pull ?b [*])
                              :in $ ?current-page
                              :where
                              [?p :block/name ?current-page]
                              [?b :block/refs ?p]]
                      :inputs [:current-page]}"#;
    let (lowered, ran, ignored) = advanced_pred(refs, Some("Focus A"), TODAY);

    assert_eq!(
        lowered.map(|query| query.filter),
        Some(Filter::rel(
            Rel::DirectRefs,
            Quant::Any,
            Filter::attr(Attr::Name, CmpOp::Eq, Value::text("focus a"))
        ))
    );
    assert_eq!(ran, vec!["current-page-ref"]);
    assert!(ignored.is_empty());

    let physical = refs.replace(":block/refs", ":block/page");
    let (lowered, ran, ignored) = advanced_pred(&physical, Some("Focus A"), TODAY);
    assert_eq!(
        lowered.map(|query| query.filter),
        Some(Filter::rel(
            Rel::Page,
            Quant::Any,
            Filter::attr(Attr::Name, CmpOp::Eq, Value::text("focus a"))
        ))
    );
    assert_eq!(ran, vec!["current-page"]);
    assert!(ignored.is_empty());
}

#[test]
fn advanced_typed_inputs_keep_date_bounds_numeric() {
    let source = r#"[:find (pull ?b [*])
                         :in $ ?start ?end
                         :where (between ?b ?start ?end)]
                        :inputs [20260601 20260630]"#;
    let (lowered, ran, ignored) = advanced_pred(source, Some("Not a date"), TODAY);

    assert_eq!(
        lowered.map(|query| query.filter),
        Some(Filter::rel(
            Rel::Page,
            Quant::Any,
            adv_range(Attr::Day, Some(20260601), Some(20260630))
        ))
    );
    assert_eq!(ran, vec!["between"]);
    assert!(ignored.is_empty());
    let invalid = source.replace("20260601", "2026-06-01");
    assert!(advanced_pred(&invalid, None, TODAY).0.is_none());
}

#[test]
fn advanced_unrelated_bracket_pattern_stays_unsupported() {
    let source = r#"[:find (pull ?p [*])
                         :where
                         [?p :block/name ?name]
                         [(get ?name :class)]]"#;
    let (lowered, ran, ignored) = advanced_pred(source, None, TODAY);

    assert!(lowered.is_none());
    assert!(ran.is_empty());
    assert_eq!(ignored, vec!["pattern", "pattern"]);
}

/// GH #542: an attribute pattern lowers only when it is a filter on the
/// returned block alone.
#[test]
fn gh542_attribute_patterns_lower_only_block_local_meaning() {
    let lower = |src: &str| advanced_pred(src, None, TODAY);

    // A flipped comparison is the same bound.
    let (a, _, ignored_a) =
        lower("[:find (pull ?b [*]) :where [?b :block/scheduled ?d] [(<= ?d 20260630)]]");
    let (b, _, ignored_b) =
        lower("[:find (pull ?b [*]) :where [?b :block/scheduled ?d] [(>= 20260630 ?d)]]");
    assert!(ignored_a.is_empty() && ignored_b.is_empty());
    assert_eq!(a.unwrap().filter, b.unwrap().filter);

    // A value variable shared by two patterns is a join (scheduled == deadline):
    // neither pattern may lower to "has a schedule".
    let (_, ran, ignored) =
        lower("[:find (pull ?b [*]) :where [?b :block/scheduled ?d] [?b :block/deadline ?d]]");
    assert!(ran.is_empty(), "{ran:?}");
    assert_eq!(ignored, vec!["pattern", "pattern"]);

    // A `not` correlated with an outer binding is not "no deadline", and the
    // query holding it is refused whole (nothing runs, the `not` is named).
    let (lowered, ran, ignored) = lower(
        "[:find (pull ?b [*]) :where (task ?b #{\"TODO\"}) [?b :block/scheduled ?d] (not [?b :block/deadline ?d])]",
    );
    assert!(lowered.is_none());
    assert!(ran.is_empty(), "{ran:?}");
    assert!(ignored.contains(&"not".to_string()), "{ignored:?}");

    // A literal of the wrong type never matches in Logseq; it is not guessed.
    let (lowered, _, ignored) = lower("[:find (pull ?b [*]) :where [?b :block/marker 3]]");
    assert!(lowered.is_none());
    assert_eq!(ignored, vec!["pattern"]);

    // The pulled variable must be the one the clauses constrain.
    let (lowered, _, _) = lower("[:find (pull ?x [*]) :where [?b :block/marker \"TODO\"]]");
    assert!(lowered.is_none());
}

/// GH #542 (og lane Q1): a marker variable narrowed by `contains?` lowers to a
/// task leaf. og's pre-port engine answered this query with an empty result.
/// The same query WITH OG's shipped NOW transform (a priority sort) lowers to
/// the same filter and carries the sort (Martin 2026-10-11); other transforms
/// still refuse whole (Martin 2026-10-03), see the next test.
#[test]
fn gh542_contains_narrowed_marker_lowers_to_a_task_leaf() {
    let query = r#"[:find (pull ?h [*])
                :where
                [?h :block/marker ?marker]
                [(contains? #{"NOW" "DOING"} ?marker)]]"#;
    let (lowered, ran, ignored) = advanced_pred(query, None, TODAY);
    let filter = lowered
        .expect("the contains? pattern is in the subset")
        .filter;
    // Master's lowering: the pattern binds a marker, the predicate narrows it.
    assert_eq!(
        filter,
        Filter::and(vec![
            Filter::attr(Attr::Task, CmpOp::IsSet, Value::None),
            Filter::attr(
                Attr::Task,
                CmpOp::In,
                Value::List {
                    items: vec![Value::text("NOW"), Value::text("DOING")],
                },
            ),
        ])
    );
    assert!(!ran.is_empty());
    assert!(ignored.is_empty());

    let with_transform = format!(
        r#"{{:title "NOW" :query {query}
        :result-transform (fn [result] (sort-by (fn [h] (get h :block/priority "Z")) result))}}"#
    );
    let (lowered, ran, ignored) = advanced_pred(&with_transform, None, TODAY);
    assert_eq!(
        lowered
            .expect("OG's NOW transform is a sort, not a refusal")
            .filter,
        filter
    );
    assert!(!ran.is_empty());
    assert!(ignored.is_empty(), "{ignored:?}");
    let (_, view) = parse_query_input(
        &with_transform,
        QueryInput::Advanced,
        TODAY,
        Registry::none(),
    );
    assert_eq!(view.sort, vec![(Field::new("priority"), SortDir::Asc)]);
}

#[test]
fn gh690_next_lowers_one_direct_journal_reference() {
    let source = r#"{:query [:find (pull ?h [*]) :in $ ?start ?next :where
        [?h :block/marker ?marker] [?h :block/ref-pages ?p]
        [?p :block/journal? true] [?p :block/journal-day ?d]
        [(> ?d ?start)] [(< ?d ?next)]
        [(contains? #{"NOW" "LATER" "TODO"} ?marker)]] :inputs [:today :14d-after]}"#;
    let (query, _, ignored) = advanced_pred(source, None, TODAY);
    assert!(ignored.is_empty(), "{ignored:?}");
    assert!(query.unwrap().filter.any_leaf(&mut |leaf| matches!(
        leaf,
        crate::query::ir::Leaf::Rel {
            rel: Rel::DirectRefs,
            ..
        }
    )));
    for extra in [
        "[?p :block/name ?name]",
        "[?other :block/ref-pages ?p]",
        "[?h :block/scheduled ?d]",
        "[(unknown ?p)]",
        "[(unknown ?d)]",
    ] {
        let variant = source.replace("[(> ?d ?start)]", &format!("{extra} [(> ?d ?start)]"));
        let (_, _, ignored) = advanced_pred(&variant, None, TODAY);
        assert!(!ignored.is_empty(), "must refuse {extra}");
    }
}

/// The default NOW priority sort remains supported as the recognised subset
/// grows (GH #852). Code outside that subset still refuses the whole query.
#[test]
fn only_ogs_priority_sort_transform_runs() {
    let vector = r#"[:find (pull ?h [*]) :where [?h :block/marker "TODO"]]"#;
    let with = |transform: &str| format!("{{:query {vector} :result-transform {transform}}}");
    for transform in [
        r#"(fn [result] (sort-by (fn [h] (get h :block/priority "Z")) result))"#,
        r#"(fn [xs]
             (sort-by (fn [row] (get row :block/priority "Z")) xs))"#,
    ] {
        let src = with(transform);
        let (lowered, _, ignored) = advanced_pred(&src, None, TODAY);
        assert!(
            lowered.is_some() && ignored.is_empty(),
            "{transform}: {ignored:?}"
        );
        let (_, view) = parse_query_input(&src, QueryInput::Advanced, TODAY, Registry::none());
        assert_eq!(
            view.sort,
            vec![(Field::new("priority"), SortDir::Asc)],
            "{transform}"
        );
    }
    for transform in [
        r#"(fn [result] (take 1 (sort-by (fn [h] (get h :block/priority "Z")) result)))"#,
        r#"(fn [result] (reverse (sort-by (fn [h] (get h :block/priority "Z")) result)))"#,
        r#"(fn [result] (sort-by (fn [h] (get h :block/scheduled "Z")) result))"#,
        r#"(fn [result] (sort-by (fn [h] (get h :block/priority "Z")) other))"#,
        r#"(fn [result] (filter (fn [h] (get h :block/priority "Z")) result))"#,
        r#"#(sort-by (fn [h] (get h :block/priority "Z")) %)"#,
        ":sort-by-priority",
    ] {
        let src = with(transform);
        let (lowered, ran, ignored) = advanced_pred(&src, None, TODAY);
        assert!(lowered.is_none() && ran.is_empty(), "{transform}");
        assert_eq!(ignored, vec!["result-transform"], "{transform}");
    }
    let (_, view) = parse_query_input(vector, QueryInput::Advanced, TODAY, Registry::none());
    assert!(view.sort.is_empty());
}

/// Checkpoint-5 Q (REG-OG-C5-Q-RESULT-TRANSFORM): the refusal fires on a
/// *declared* `:result-transform` option, not on the substring. The text may
/// appear in a title, a string, a comment or a discarded form without the query
/// carrying any transform, and a BEGIN_QUERY payload's transform must reach the
/// lowerer instead of being dropped by the payload inspector.
#[test]
fn result_transform_refusal_follows_the_declared_option_not_the_substring() {
    let vector = r#"[:find (pull ?h [*]) :where [?h :block/marker "TODO"]]"#;
    for (label, src) in [
        (
            "title",
            format!(r#"{{:title "see :result-transform docs" :query {vector}}}"#),
        ),
        (
            "comment",
            format!("{{:query {vector}\n ;; :result-transform is not used here\n}}"),
        ),
        (
            "discard",
            format!("{{:query {vector} #_ :result-transform}}"),
        ),
        (
            "string in the query",
            r#"[:find (pull ?h [*]) :where [?h :block/content ":result-transform"]]"#.to_string(),
        ),
    ] {
        let (_, _, ignored) = advanced_pred(&src, None, TODAY);
        assert!(
            !ignored.iter().any(|item| item == "result-transform"),
            "{label}: {ignored:?}"
        );
    }
    let (lowered, _, ignored) = advanced_pred(
        &format!(r#"{{:query {vector} :result-transform #(take 1 %)}}"#),
        None,
        TODAY,
    );
    assert!(lowered.is_none());
    assert_eq!(ignored, vec!["result-transform"]);

    // The BEGIN_QUERY payload inspector keeps the declared transform.
    let payload = format!(r#"{{:query {vector} :result-transform (fn [xs] (take 1 xs))}}"#);
    let crate::query_edn::BeginQueryMatch::Supported { query, .. } =
        crate::query_edn::inspect_begin_query(&payload)
    else {
        panic!("the payload is a supported advanced query");
    };
    let (lowered, ran, ignored) = advanced_pred(&query, None, TODAY);
    assert!(lowered.is_none(), "{query}");
    assert!(ran.is_empty());
    assert_eq!(ignored, vec!["result-transform"]);
}

/// §4.4: the binding boundary lowers an advanced source, replaces the
/// provisional inspection diagnostic, and carries the clause report verbatim;
/// an unsupported source resolves to `False` with the unsupported diagnostic.
#[test]
fn resolve_for_execution_binds_advanced_sources_once() {
    let (parsed, _) = super::parse_query_input(
        "[:find (pull ?b [*]) :where (task ?b #{\"TODO\"})]",
        super::QueryInput::Advanced,
        TODAY,
        super::registry::Registry::none(),
    );
    assert!(matches!(parsed.source, Source::Advanced { .. }));
    assert!(parsed
        .diagnostics
        .iter()
        .any(|d| d.message == ADVANCED_UNRESOLVED_MESSAGE));
    let resolved = resolve_for_execution(&parsed, &ExecutionContext::default(), TODAY);
    assert!(resolved.is_executable());
    assert_eq!(resolved.report().ran, vec!["task"]);
    assert!(resolved.query().diagnostics.is_empty());
    assert_eq!(resolved.today(), TODAY);

    let (unsupported, _) = super::parse_query_input(
        "[:find (pull ?b [*]) :where [?b :block/name ?n] [(get ?n :x)]]",
        super::QueryInput::Advanced,
        TODAY,
        super::registry::Registry::none(),
    );
    let resolved = resolve_for_execution(&unsupported, &ExecutionContext::default(), TODAY);
    assert!(!resolved.is_executable());
    assert_eq!(resolved.query().filter, Filter::False);
    assert!(resolved
        .query()
        .diagnostics
        .iter()
        .any(|d| d.kind == DiagnosticKind::Syntax
            && d.message.starts_with(ADVANCED_UNSUPPORTED_MESSAGE)));
}

/// I-22 benign extreme paired with the TQL size refusal: sources right AT the
/// 64 KiB ceiling parse cleanly (a long literal, and a wide flat boolean
/// chain), and one byte more is refused with a size diagnostic.
#[test]
fn tql_at_the_source_ceiling_is_accepted_and_one_byte_over_is_refused() {
    use super::{parse_query_text, QueryDialect};

    let frame = "content like '%%'";
    let literal = format!(
        "content like '%{}%'",
        "y".repeat(QUERY_SOURCE_MAX_BYTES - frame.len())
    );
    assert_eq!(literal.len(), QUERY_SOURCE_MAX_BYTES);
    let (query, _) = parse_query_text(&literal, QueryDialect::Tql, TODAY);
    assert!(!query.is_invalid(), "{:?}", query.diagnostics);
    assert!(
        matches!(
            &query.filter,
            Filter::Leaf {
                leaf: super::ir::Leaf::Attr {
                    attr: Attr::Content,
                    ..
                }
            }
        ),
        "expected one content leaf, got {:?}",
        query.filter
    );

    let term = "content like '%alpha%'";
    let joint = " and ";
    let count = (QUERY_SOURCE_MAX_BYTES + joint.len()) / (term.len() + joint.len());
    let chain = vec![term; count].join(joint);
    assert!(chain.len() <= QUERY_SOURCE_MAX_BYTES);
    assert!(chain.len() + term.len() + joint.len() > QUERY_SOURCE_MAX_BYTES);
    let (query, _) = parse_query_text(&chain, QueryDialect::Tql, TODAY);
    assert!(!query.is_invalid(), "{:?}", query.diagnostics.first());
    let Filter::And { items } = &query.filter else {
        panic!("expected a flat conjunction");
    };
    assert_eq!(items.len(), count);

    let over = format!("{literal} ");
    let (query, _) = parse_query_text(&over, QueryDialect::Tql, TODAY);
    assert!(query.is_invalid());
    assert!(query
        .diagnostics
        .iter()
        .any(|d| d.kind == DiagnosticKind::Size));
}

#[test]
fn macro_argument_limit_applies_before_splitting_an_options_map() {
    use super::{parse_query_input, QueryInput};
    use crate::query::registry::Registry;

    let oversized = format!(
        "(task TODO) {{:title \"{}\"}}",
        "x".repeat(QUERY_SOURCE_MAX_BYTES)
    );
    for input in [QueryInput::MacroQuery, QueryInput::MacroTql] {
        let (query, _) = parse_query_input(&oversized, input, TODAY, Registry::none());
        assert!(query
            .diagnostics
            .iter()
            .any(|d| d.kind == DiagnosticKind::Size));
    }
}

/// I-12 (og C3 L02): one answerer for "is this `{{query}}` datalog". A
/// `:where`/`:find` inside an OG string or a page ref is text, so the macro
/// discriminator says simple — and the simple parser must not then refuse it
/// as advanced through a second, substring-matching answerer.
#[test]
fn a_datalog_keyword_inside_text_is_a_simple_query_at_every_answerer() {
    for form in [
        r#""meeting :where""#,
        "(page [[a:find]])",
        r#"(and "x :find" (task TODO))"#,
    ] {
        let (query, _) = super::parse_query_input(
            form,
            super::QueryInput::MacroQuery,
            TODAY,
            super::registry::Registry::none(),
        );
        assert!(
            !matches!(query.source, Source::Advanced { .. }) && !query.is_invalid(),
            "{form}: {:?}",
            query.diagnostics
        );
        assert!(!parse_query_source(form, TODAY).0.is_invalid(), "{form}");
        assert!(!is_advanced(form), "{form}");
    }
    assert!(is_advanced("[:find ?b :where [?b :block/marker]]"));
    assert!(is_advanced("[ :find ?b ]"));
}

/// I-12: `doc::property_key_norm` is the one property-key normaliser; the
/// frontend's `propertyKeyNorm` and the legacy table's `columnKey` read this
/// same golden (`src/components/legacyQueryTable.test.ts`), so a column named
/// in `query-properties::` matches the key the engine stored.
#[test]
fn the_shared_property_key_golden_normalises_as_recorded() {
    let golden: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/i12-property-key-norm-golden.json"
    ))
    .expect("golden parses");
    for case in golden["cases"].as_array().expect("cases") {
        let (key, want) = (case[0].as_str().unwrap(), case[1].as_str().unwrap());
        assert_eq!(crate::doc::property_key_norm(key), want, "{key:?}");
    }
}

/// I-12: the saved `(search "…")` form the frontend writes
/// (`friendlySearchToSavedDsl`) reads back here as one content-match filter
/// over exactly the trimmed friendly source, backslashes and quotes included;
/// `src/editor/searchQuery.test.ts` reads the same golden for the TS side.
#[test]
fn the_shared_search_dsl_golden_reads_back_the_friendly_source() {
    let golden: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/i12-search-dsl-golden.json"
    ))
    .expect("golden parses");
    for case in golden["cases"].as_array().expect("cases") {
        let (friendly, dsl) = (case[0].as_str().unwrap(), case[1].as_str().unwrap());
        assert_eq!(
            pred(dsl),
            Filter::attr(Attr::Content, CmpOp::Match, Value::text(friendly.trim())),
            "{dsl:?}"
        );
    }
}

/// I-12: the LIKE-literal encoder and its inverse, pinned against the
/// frontend builder's `escapeLike` / `plainLikeSubstring` by one golden.
#[test]
fn the_shared_like_escape_golden_encodes_and_decodes_as_recorded() {
    let golden: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/i12-like-escape-golden.json"
    ))
    .expect("golden parses");
    for case in golden["escape"].as_array().expect("escape") {
        let (text, want) = (case[0].as_str().unwrap(), case[1].as_str().unwrap());
        assert_eq!(
            crate::query::text::escape_like_literal(text),
            want,
            "{text:?}"
        );
    }
    for case in golden["plain"].as_array().expect("plain") {
        let pattern = case[0].as_str().unwrap();
        assert_eq!(
            crate::query::og::plain_like_substring(pattern).as_deref(),
            case[1].as_str(),
            "{pattern:?}"
        );
    }
}

/// I-22: the empty-result explanation holds two probes per conjunct and the
/// second carries every OTHER conjunct, so a 64 KB source of a few thousand
/// conjuncts built tens of millions of filter clones. Past
/// `EXPLAIN_MAX_CONJUNCTS` the query is one whole probe.
#[test]
fn explaining_an_empty_result_is_linear_in_a_hostile_conjunct_count() {
    use crate::query::view::{explain_empty_plan, EXPLAIN_MAX_CONJUNCTS};
    let count_leaves = |plan: &crate::query::view::ExplainPlan| {
        let mut leaves = 0usize;
        for probe in &plan.probes {
            probe.filter.for_each_leaf(&mut |_| leaves += 1);
        }
        leaves
    };
    let explain = |conjuncts: usize| {
        let source = (0..conjuncts)
            .map(|n| format!("content like '%x{n}%'"))
            .collect::<Vec<_>>()
            .join(" and ");
        assert!(
            source.len() <= QUERY_SOURCE_MAX_BYTES,
            "fixture fits the ceiling"
        );
        let (query, _) = super::parse_query_input(
            &source,
            super::QueryInput::Tql,
            TODAY,
            super::registry::Registry::none(),
        );
        let resolved = resolve_for_execution(&query, &ExecutionContext::default(), TODAY);
        assert!(
            resolved.is_executable(),
            "{:?}",
            resolved.query().diagnostics
        );
        explain_empty_plan(&resolved)
    };
    // Small queries still explain every conjunct: two probes each.
    let small = explain(5);
    assert_eq!(small.probes.len(), 10);
    // The bound is inclusive; one past it falls back to the whole filter.
    assert_eq!(
        explain(EXPLAIN_MAX_CONJUNCTS).probes.len(),
        2 * EXPLAIN_MAX_CONJUNCTS
    );
    let hostile = explain(2_000);
    assert_eq!(hostile.probes.len(), 1);
    assert_eq!(count_leaves(&hostile), 2_000, "one probe, every leaf once");
}

/// OG `result.cljs` `(get query-m :remove-block-children? true)`: only the literals `false` and `nil`
/// turn the top-level rule off, and only an advanced source can carry the key.
#[test]
fn remove_block_children_is_off_only_for_a_false_or_nil_advanced_option() {
    let vector = r#"[:find (pull ?b [*]) :where [?b :block/marker "TODO"]]"#;
    let removes = |source: &str, input| {
        let (query, _) =
            super::parse_query_input(source, input, TODAY, super::registry::Registry::none());
        query.removes_block_children()
    };
    let advanced = |option: &str| {
        removes(
            &format!("{{:query {vector} {option}}}"),
            super::QueryInput::Advanced,
        )
    };
    assert!(advanced(""));
    assert!(advanced(":remove-block-children? true"));
    assert!(advanced(":remove-block-children? 1"));
    assert!(
        advanced(r#":title ":remove-block-children? false""#),
        "a string is not an option"
    );
    assert!(
        advanced(":remove-block-children? false :remove-block-children? true"),
        "duplicates are unreadable"
    );
    assert!(!advanced(":remove-block-children? false"));
    assert!(!advanced(":remove-block-children? nil"));
    assert!(removes("(task TODO)", super::QueryInput::Og));
    // GH #651: a BEGIN_QUERY map that embeds the simple DSL reaches the engine as the DSL plus the trailing
    // options map, so that map carries the option (for a datalog vector as well).
    let macro_text = |text: &str| removes(text, super::QueryInput::MacroQuery);
    assert!(macro_text("(task TODO) {:table-view? true}"));
    assert!(macro_text(
        "(task TODO) {:table-view? true :remove-block-children? true}"
    ));
    assert!(!macro_text(
        "(task TODO) {:table-view? true :remove-block-children? false}"
    ));
    assert!(!macro_text(&format!(
        "{vector} {{:remove-block-children? nil}}"
    )));
}

/// Card hB3Lv8: the binding says whether its answer depends on the execution
/// day, so a window left open overnight re-asks exactly the day-relative
/// queries. A relative token (OG, TQL, advanced bound or `:inputs` keyword, a
/// timestamp bound) reads the day; fixed dates and date-free queries do not.
#[test]
fn resolve_for_execution_says_whether_the_answer_reads_today() {
    let reads = |text: &str, input: super::QueryInput| {
        let (parsed, _) = super::parse_query_input(text, input, TODAY, Registry::none());
        resolve_for_execution(&parsed, &ExecutionContext::default(), TODAY).reads_today()
    };
    use super::QueryInput::{Advanced, Og, Tql};
    assert!(reads("(between -7d today)", Og));
    assert!(reads("(and (task TODO) (between journal -30d +7d))", Og));
    assert!(reads("any(direct_refs, day > today)", Tql));
    assert!(reads(
        "task = 'TODO' and any(direct_refs, day between today and '+7d')",
        Tql
    ));
    assert!(reads("scheduled between '-30d' and today", Tql));
    assert!(reads("(between created_at -2h now)", Og));
    assert!(reads(
        "{:query [:find (pull ?b [*]) :in $ ?start ?end :where [?b :block/page ?p] [?p :block/journal-day ?d] [(>= ?d ?start)] [(<= ?d ?end)]] :inputs [:-7d :today]}",
        Advanced,
    ));
    assert!(reads(
        "[:find (pull ?b [*]) :where (between ?b :-7d :today)]",
        Advanced,
    ));

    assert!(!reads("(task TODO)", Og));
    assert!(!reads("(between 2026-01-01 2026-02-01)", Og));
    assert!(!reads(
        "scheduled between '2026-01-01' and '2026-02-01'",
        Tql
    ));
    assert!(!reads("tags = 'project'", Tql));
    assert!(!reads(
        "[:find (pull ?b [*]) :where (task ?b #{\"TODO\"})]",
        Advanced,
    ));
    assert!(!reads(
        "{:query [:find (pull ?b [*]) :in $ ?start ?end :where [?b :block/page ?p] [?p :block/journal-day ?d] [(>= ?d ?start)] [(<= ?d ?end)]] :inputs [20260101 20260201]}",
        Advanced,
    ));
}
