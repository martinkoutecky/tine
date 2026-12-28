//! Master's execution conformance tests (`tine-query/tests/conformance.rs`
//! at the 0.6.983 line, §3.4 truth table and §4.4 binding) that Q1 deferred,
//! run end to end through og's engine: `Store::open` → `WholeGraph::query_ir`
//! for the IR route and `WholeGraph::query` for the `{{query}}` bridge.
//!
//! Omitted, with reasons: the §8.1 counterfactual-mode matrix (master
//! 717–930: `CompareMode` is master's gate-1 attribution tool, not an
//! execution path og has); the export
//! agreement half of `run_explain_and_export_agree` (og's export path is the
//! bridge, covered in `model.rs`).

use std::path::Path;

use tine_config::date::JournalDate;
use tine_index::model::RefGroup;
use tine_index::query::{QueryResult, QueryRows};
use tine_names::PageKind;
use tine_query::ir::{Anchor, ExecutionContext, ExplainEmptyResult, Query, Source, ViewSettings};
use tine_query::{parse_query_input, parse_query_text, QueryDialect, QueryInput};
use tine_store::{IrAnswer, IrRequest, OpenOptions, Store, WholeGraph};

/// A per-test graph directory, removed on drop.
struct TempDir(std::path::PathBuf);

impl TempDir {
    fn new() -> TempDir {
        let path = crate::test_support::fresh_dir("tine-query-conformance-");
        std::fs::create_dir_all(&path).expect("temp dir");
        TempDir(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Fixture {
    _dir: TempDir,
    graph: WholeGraph,
}

fn open(pages: &[(&str, &str)]) -> Fixture {
    let dir = TempDir::new();
    std::fs::create_dir_all(dir.path().join("pages")).expect("pages");
    std::fs::create_dir_all(dir.path().join("journals")).expect("journals");
    for (path, text) in pages {
        write(dir.path(), path, text);
    }
    let (store, _, _) = Store::open(dir.path(), OpenOptions::default()).expect("open");
    let graph = store.whole_graph().expect("load");
    Fixture { _dir: dir, graph }
}

fn write(root: &Path, path: &str, text: &str) {
    std::fs::write(root.join(path), text).expect("page");
}

/// The §3.4 truth-table graph (master `PAGES` + `JOURNAL`, verbatim).
fn truth_graph() -> Fixture {
    open(&[
        (
            "pages/Rows.md",
            "\
- TODO plain marker
- [#A] priority without a marker
- SCHEDULED: <2026-07-29 Wed>
- DEADLINE: <2026-08-01 Sat>
- TODO marked and scheduled
  SCHEDULED: <2026-07-30 Thu>
- bare SCHEDULED: with no date
- `SCHEDULED: <2026-07-29 Wed>` inside inline code
- malformed planning
  SCHEDULED: <2026-13-45 Xxx>
",
        ),
        (
            "pages/Children.md",
            "\
- leaf parent
- all children done
\t- DONE one
\t- DONE two
- mixed children
\t- DONE one
\t- TODO two
- TODO root that violates the child predicate
",
        ),
        (
            "pages/Props.md",
            "\
- absent property
- blank property
  size::
- numeric property
  size:: 5
- text property
  size:: large
- mixed numeric and text
  size:: 5
  size:: large
",
        ),
        ("pages/Names.md", "- a block on a named page\n"),
        (
            "pages/Tagged.md",
            "tags:: alpha, beta\n\n- a block on a tagged page\n",
        ),
        ("pages/Proj%2FSub.md", "- a block under the namespace\n"),
        ("journals/2026_07_29.md", "- a journal block\n"),
    ])
}

fn first_lines(groups: &[RefGroup]) -> Vec<String> {
    let mut out: Vec<String> = groups
        .iter()
        .flat_map(|group| group.blocks.iter())
        .map(|block| {
            block
                .raw
                .lines()
                .next()
                .unwrap_or_default()
                .trim()
                .to_string()
        })
        .collect();
    out.sort();
    out
}

/// The `{{query}}` bridge's rows, sorted.
fn rows(graph: &WholeGraph, query: &str) -> Vec<String> {
    match graph
        .query(query, tine_store::QueryDialect::Simple)
        .expect("query")
    {
        tine_store::QueryResult::Simple(groups) => first_lines(&groups),
        tine_store::QueryResult::Advanced(_) => unreachable!(),
    }
}

fn case(graph: &WholeGraph, query: &str, expected: &[&str]) {
    let mut expected: Vec<String> = expected.iter().map(|text| text.to_string()).collect();
    expected.sort();
    assert_eq!(rows(graph, query), expected, "{query}");
}

fn context_on_page(page: &str) -> ExecutionContext {
    ExecutionContext {
        current_page: Some(page.into()),
        day: None,
    }
}

fn run_ir(
    graph: &WholeGraph,
    query: &Query,
    view: &ViewSettings,
    context: &ExecutionContext,
) -> QueryResult {
    match graph
        .query_ir(
            IrRequest::Run {
                query,
                view,
                context,
            },
            &tine_store::Cancel::default(),
        )
        .map(|answer| answer.expect("never cancelled"))
    {
        Ok(IrAnswer::Result(result)) => *result,
        other => panic!("{other:?}"),
    }
}

fn explain(graph: &WholeGraph, query: &Query, context: &ExecutionContext) -> ExplainEmptyResult {
    match graph
        .query_ir(
            IrRequest::ExplainEmpty { query, context },
            &tine_store::Cancel::default(),
        )
        .map(|answer| answer.expect("never cancelled"))
    {
        Ok(IrAnswer::ExplainEmpty(explained)) => explained,
        other => panic!("{other:?}"),
    }
}

/// `source` in `dialect`, run through the IR route with no current page.
fn run_text(graph: &WholeGraph, source: &str, dialect: QueryDialect) -> QueryResult {
    let (query, view) = parse_query_text(source, dialect, JournalDate::today());
    assert!(!query.is_invalid(), "{source}: {:?}", query.diagnostics);
    run_ir(graph, &query, &view, &ExecutionContext::none())
}

fn block_lines(result: &QueryResult) -> Vec<String> {
    let QueryRows::Block { groups } = &result.rows else {
        panic!(
            "a block-anchored query returns block rows: {:?}",
            result.rows
        );
    };
    first_lines(groups)
}

fn page_names(result: &QueryResult) -> Vec<String> {
    let QueryRows::Page { pages } = &result.rows else {
        panic!("a page-anchored query returns page rows: {:?}", result.rows);
    };
    pages.iter().map(|page| page.name.clone()).collect()
}

// GH #628 / docs Advanced Queries examples 1, 3, 6, 14. OG provenance:
// graph-parser/util/db.cljs::resolve-input, db/rules.cljc::query-dsl-rules,
// frontend/db/query-react.cljs::get-query-result (DataScript evaluates triples
// and predicates together, then returns distinct find values).
#[test]
fn gh628_tagged_pages_are_page_rows_and_string_inputs_keep_og_case_semantics() {
    let _integration_guard = crate::integration_lock();
    let fixture = open(&[
        (
            "pages/Flutter.md",
            "tags:: Programming\n\n- body\n- another block\n",
        ),
        ("pages/Rust.md", "tags:: programming, systems\n\n- body\n"),
        ("pages/Other.md", "- #programming is only a block tag\n"),
    ]);
    for (input, expected) in [
        (r#""programming""#, vec!["Flutter", "Rust"]),
        (r#""Programming""#, vec![]), // ordinary strings are NOT lowercased by OG
        (r#""[[Programming]]""#, vec!["Flutter", "Rust"]),
        (r#""missing""#, vec![]),
    ] {
        let source = format!(
            r#"{{:query [:find ?name :in $ ?tag :where
            [?t :block/name ?tag] [?p :block/tags ?t] [?p :block/name ?name]]
            :inputs [{input}] :view (fn [rows] (throw "never execute"))}}"#
        );
        let result = run_ir(
            &fixture.graph,
            &advanced_query(&source),
            &ViewSettings::default(),
            &ExecutionContext::none(),
        );
        assert!(result.report.supported, "{input}: {:?}", result.report);
        let mut names = page_names(&result);
        names.sort();
        assert_eq!(names, expected, "{input}");
    }
}

#[test]
fn gh628_date_windows_keep_strict_inclusive_and_disjunctive_semantics() {
    let _integration_guard = crate::integration_lock();
    let today = JournalDate::today();
    let date = |offset| today.add_days(offset).file_stem().replace('_', "-");
    let tasks = format!("- TODO lower\n  SCHEDULED: <{}>\n- TODO inside\n  SCHEDULED: <{}>\n- TODO upper\n  SCHEDULED: <{}>\n- TODO deadline only\n  DEADLINE: <{}>\n- TODO both outside and inside\n  SCHEDULED: <{}>\n  DEADLINE: <{}>\n- TODO absent\n", date(0), date(1), date(7), date(2), date(9), date(3));
    let fixture = open(&[("pages/Tasks.md", &tasks)]);
    for (attribute, lower, upper, inputs, expected) in [
        (
            "[?b :block/scheduled ?d]",
            ">",
            "<",
            ":today :7d-after",
            vec!["TODO inside"],
        ),
        (
            "[?b :block/scheduled ?d]",
            ">=",
            "<=",
            ":today :+7d",
            vec!["TODO inside", "TODO lower", "TODO upper"],
        ),
        (
            "(or [?b :block/scheduled ?d] [?b :block/deadline ?d])",
            ">",
            "<",
            ":today :7d-after",
            vec![
                "TODO both outside and inside",
                "TODO deadline only",
                "TODO inside",
            ],
        ),
        (
            "[?b :block/deadline ?d]",
            ">",
            "<",
            ":1d-before :7d-after",
            vec!["TODO both outside and inside", "TODO deadline only"],
        ),
    ] {
        let source = format!("{{:query [:find (pull ?b [*]) :in $ ?lo ?hi :where {attribute} [({lower} ?d ?lo)] [({upper} ?d ?hi)]] :inputs [{inputs}]}}");
        let result = run_ir(
            &fixture.graph,
            &advanced_query(&source),
            &ViewSettings::default(),
            &ExecutionContext::none(),
        );
        assert!(result.report.supported, "{source}: {:?}", result.report);
        assert_eq!(block_lines(&result), expected, "{source}");
    }
    let numeric = format!("{{:query [:find (pull ?b [*]) :in $ ?lo ?hi :where [?b :block/scheduled ?d] [(> ?d ?lo)] [(< ?d ?hi)]] :inputs [{} {}]}}", today.ordinal_key(), today.add_days(7).ordinal_key());
    let result = run_ir(
        &fixture.graph,
        &advanced_query(&numeric),
        &ViewSettings::default(),
        &ExecutionContext::none(),
    );
    assert_eq!(block_lines(&result), vec!["TODO inside"]);
    let unscheduled = r#"[:find (pull ?b [*]) :where [?b :block/marker ?m] (not [(contains? #{"DONE" "CANCELED"} ?m)]) [(missing? $ ?b :block/scheduled)] [(missing? $ ?b :block/deadline)]]"#;
    let result = run_ir(
        &fixture.graph,
        &advanced_query(unscheduled),
        &ViewSettings::default(),
        &ExecutionContext::none(),
    );
    assert!(result.report.supported, "{:?}", result.report);
    assert_eq!(block_lines(&result), vec!["TODO absent"]);
}

#[test]
fn gh628_docs_wildcard_marker_and_page_ref_input_rules_answer_exactly() {
    let _integration_guard = crate::integration_lock();
    let today = JournalDate::today();
    let journal_path = format!("journals/{}.md", today.file_stem());
    let fixture = open(&[(
        journal_path.as_str(),
        "- TODO [[datalog]]\n- DONE finished\n- plain\n",
    )]);
    for (source, expected) in [
        (
            r#"[:find (pull ?b [*]) :where [?b :block/marker _]]"#,
            vec!["DONE finished", "TODO [[datalog]]"],
        ),
        (
            r#"{:query [:find (pull ?b [*]) :in $ ?start ?today ?tag :where (between ?b ?start ?today) (page-ref ?b ?tag)] :inputs [:-7d :today "datalog"]}"#,
            vec!["TODO [[datalog]]"],
        ),
        (
            r#"{:query [:find (pull ?b [*]) :in $ ?start ?end :where (between ?b ?start ?end)] :inputs [:tomorrow :today]}"#,
            vec![],
        ),
    ] {
        let result = run_ir(
            &fixture.graph,
            &advanced_query(source),
            &ViewSettings::default(),
            &ExecutionContext::none(),
        );
        assert!(result.report.supported, "{source}: {:?}", result.report);
        assert_eq!(block_lines(&result), expected);
    }
}

#[test]
fn gh628_direct_reference_identity_joins_do_not_inherit_ancestors_or_owning_page() {
    let _integration_guard = crate::integration_lock();
    let fixture = open(&[
        ("pages/Project.md", "- no explicit ref on the owning page\n"),
        (
            "pages/Links.md",
            "- parent [[Project]]\n  - child without reference\n- direct [[Project]]\n- other\n",
        ),
    ]);
    for source in [
        r#"[:find (pull ?b [*]) :where [?p :block/name "project"] [?b :block/refs ?p]]"#,
        r#"{:query [:find (pull ?b [*]) :in $ ?name :where [?p :block/name ?name] [?b :block/refs ?p]] :inputs ["project"]}"#,
        CURRENT_PAGE_QUERY,
    ] {
        let result = run_ir(
            &fixture.graph,
            &advanced_query(source),
            &ViewSettings::default(),
            &context_on_page("Project"),
        );
        assert!(result.report.supported, "{source}: {:?}", result.report);
        assert_eq!(
            block_lines(&result),
            vec!["direct [[Project]]", "parent [[Project]]"]
        );
    }
    let physical = r#"{:query [:find (pull ?b [*]) :in $ ?name :where [?p :block/name ?name] [?b :block/page ?p]] :inputs ["[[Project]]"]}"#;
    let result = run_ir(
        &fixture.graph,
        &advanced_query(physical),
        &ViewSettings::default(),
        &ExecutionContext::none(),
    );
    assert_eq!(
        block_lines(&result),
        vec!["no explicit ref on the owning page"]
    );
    // The direct relation prints to an executable TQL filter with the same rows.
    assert_eq!(
        block_lines(&run_text(
            &fixture.graph,
            "direct_ref('project')",
            QueryDialect::Tql
        )),
        vec!["direct [[Project]]", "parent [[Project]]"]
    );
    let upper = physical
        .replace(":block/page", ":block/refs")
        .replace("[[Project]]", "Project");
    let result = run_ir(
        &fixture.graph,
        &advanced_query(&upper),
        &ViewSettings::default(),
        &ExecutionContext::none(),
    );
    assert!(result.report.supported);
    assert!(
        block_lines(&result).is_empty(),
        "ordinary input strings retain case in OG"
    );
}

#[test]
fn gh628_direct_refs_include_og_marker_priority_and_namespace_prefixes() {
    let _integration_guard = crate::integration_lock();
    let fixture = open(&[("pages/Refs.md", "- TODO [#A] [[project/sub]]\n- plain\n")]);
    for page in ["todo", "a", "project", "project/sub"] {
        let source = format!(
            r#"[:find (pull ?b [*]) :where [?p :block/name "{page}"] [?b :block/refs ?p]]"#
        );
        let result = run_ir(
            &fixture.graph,
            &advanced_query(&source),
            &ViewSettings::default(),
            &ExecutionContext::none(),
        );
        assert!(result.report.supported, "{page}: {:?}", result.report);
        assert_eq!(
            block_lines(&result),
            vec!["TODO [#A] [[project/sub]]"],
            "{page}"
        );
    }
}

#[test]
fn gh628_docs_simple_query_map_uses_the_existing_simple_engine() {
    let _integration_guard = crate::integration_lock();
    let fixture = open(&[(
        "pages/Tasks.md",
        "- DOING [#A] chosen\n- DOING [#B] other priority\n- TODO [#A] other marker\n",
    )]);
    let tine_query::query_edn::BeginQueryMatch::Supported { query, .. } =
        tine_query::query_edn::inspect_begin_query(
            r#"{:title "Tasks" :query (and (todo DOING) (priority A))}"#,
        )
    else {
        panic!("simple map supported");
    };
    assert_eq!(
        block_lines(&run_text(&fixture.graph, &query, QueryDialect::Og)),
        vec!["DOING [#A] chosen"]
    );
}

#[test]
fn optional_block_attributes_are_two_valued() {
    let _integration_guard = crate::integration_lock();
    let fixture = truth_graph();
    let graph = &fixture.graph;
    case(
        graph,
        "(task TODO)",
        &[
            "TODO plain marker",
            "TODO marked and scheduled",
            "TODO root that violates the child predicate",
            "TODO two",
        ],
    );
    case(graph, "(priority A)", &["[#A] priority without a marker"]);
    // og deviation (Martin's inline-planning model, f5f514878): a `SCHEDULED:
    // <date>` anywhere in the block counts, so the one inside inline code is
    // a row here; master excludes it. The bare `SCHEDULED:` has no date and
    // is not a row in either.
    case(
        graph,
        "(scheduled)",
        &[
            "TODO marked and scheduled",
            "`SCHEDULED: <2026-07-29 Wed>` inside inline code",
            "malformed planning",
        ],
    );
    // GH #1012: a first line that holds only a date is title text, as in Logseq.
    case(graph, "(deadline)", &[]);
    case(graph, "(between scheduled 2026-07-29 2026-07-31)", &[]);
}

#[test]
fn d18_conversion_and_agenda_keep_the_previous_answers() {
    let _integration_guard = crate::integration_lock();
    use tine_query::print::{query_print, PrintDialect};
    use tine_query::registry::Registry;
    use tine_query::wire_parse::{parse_query_pair, QueryTextDialect};
    let today = JournalDate::today();
    let date = |n| today.add_days(n).file_stem().replace('_', "-");
    let mut text = String::new();
    for n in [-8, -7, -2, -1, 0, 1, 2, 7, 8] {
        for (marker, fields) in [
            ("TODO", vec!["SCHEDULED"]),
            ("DOING", vec!["DEADLINE"]),
            ("", vec!["SCHEDULED"]),
            ("TODO", vec!["SCHEDULED", "DEADLINE"]),
            ("DONE", vec!["SCHEDULED"]),
            ("CANCELED", vec!["DEADLINE"]),
            ("CANCELLED", vec!["SCHEDULED"]),
        ] {
            text.push_str(&format!("- {marker} item {n} {}\n", fields.join("+")));
            for field in fields {
                text.push_str(&format!("  {field}: <{}>\n", date(n)));
            }
        }
    }
    text.push_str("- TODO unscheduled\n- [#A] unmarked\n");
    for format in ["md", "org"] {
        let content = if format == "org" {
            text.lines()
                .map(|l| {
                    if let Some(body) = l.strip_prefix("- ") {
                        format!("* {body}")
                    } else {
                        l.trim_start().to_string()
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
        } else {
            text.clone()
        };
        let fixture = open(&[(&format!("pages/Windows.{format}"), &content)]);
        for field in ["scheduled", "deadline"] {
            let w = format!("(between {field} today +7d)");
            for source in [
                w.clone(),
                format!("(and {w} (task TODO))"),
                format!("(or {w} (task TODO))"),
                format!("(not {w})"),
                format!("(and (task TODO) (or (not {w}) (priority A)))"),
                format!("(and (task) {w})"),
            ] {
                let parsed =
                    parse_query_pair(&source, QueryTextDialect::MacroQuery, &[], Registry::none());
                let refused = run_ir(
                    &fixture.graph,
                    &parsed.query,
                    &parsed.view,
                    &ExecutionContext::none(),
                );
                assert!(block_lines(&refused).is_empty());
                assert!(!refused.diagnostics.is_empty());
                // Baseline behavior: the original tree without the new refusal.
                let mut old = parsed.query.clone();
                old.diagnostics.clear();
                let before = block_lines(&run_ir(
                    &fixture.graph,
                    &old,
                    &parsed.view,
                    &ExecutionContext::none(),
                ));
                let converted = &parsed.og_hint.unwrap().rewrites[0].query;
                let printed = query_print(
                    converted,
                    &parsed.view,
                    PrintDialect::Tql,
                    false,
                    &tine_config::date::JournalFormat::default(),
                    tine_text::bound::parse_inline_bounded,
                )
                .unwrap();
                assert_eq!(
                    before,
                    block_lines(&run_text(&fixture.graph, &printed, QueryDialect::Tql)),
                    "{format}: {source}"
                );
            }
        }
        for ahead in [-2, 0, 2] {
            let hi = format!("{}{ahead}d", if ahead < 0 { "" } else { "+" });
            let old_source = format!("(and (or (between scheduled -7d {hi}) (between deadline -7d {hi})) (not (task DONE CANCELED CANCELLED)))");
            let (mut old, view) = parse_query_text(&old_source, QueryDialect::Og, today);
            old.diagnostics.clear();
            let before = block_lines(&run_ir(
                &fixture.graph,
                &old,
                &view,
                &ExecutionContext::none(),
            ));
            let tql = format!("@block and (scheduled between '-7d' and '{hi}' or deadline between '-7d' and '{hi}') and not (task in ('DONE', 'CANCELED', 'CANCELLED'))");
            let after = block_lines(&run_text(&fixture.graph, &tql, QueryDialect::Tql));
            assert_eq!(before, after, "agenda {format} ahead={ahead}");
            assert!(!after.is_empty());
            assert!(after.iter().all(|s| !s.starts_with("DONE")
                && !s.starts_with("CANCELED")
                && !s.starts_with("CANCELLED")));
        }
    }
}

#[test]
fn property_leaves_are_two_valued_over_atoms() {
    let _integration_guard = crate::integration_lock();
    let fixture = truth_graph();
    let graph = &fixture.graph;
    case(
        graph,
        "(property size)",
        &[
            "blank property",
            "numeric property",
            "text property",
            "mixed numeric and text",
        ],
    );
    case(
        graph,
        "(property size 5)",
        // The mixed block's last `size::` line is its value: `large`.
        &["numeric property"],
    );
    case(
        graph,
        "(property size large)",
        &["text property", "mixed numeric and text"],
    );
    case(graph, "(property missing anything)", &[]);
}

#[test]
fn a_leaf_block_satisfies_every_over_its_empty_children() {
    let _integration_guard = crate::integration_lock();
    let fixture = truth_graph();
    let (query, _) = parse_query_text(
        "every(children, task = 'DONE')",
        QueryDialect::Tql,
        JournalDate::today(),
    );
    assert!(!query.is_invalid(), "{:?}", query.diagnostics);
    // Printed and re-parsed on purpose: the case is the round trip.
    let printed = tine_query::print::print_tql(&query);
    let matched = block_lines(&run_text(&fixture.graph, &printed, QueryDialect::Tql));
    assert!(matched.contains(&"leaf parent".to_string()), "{matched:?}");
    assert!(
        matched.contains(&"all children done".to_string()),
        "{matched:?}"
    );
    assert!(
        !matched.contains(&"mixed children".to_string()),
        "{matched:?}"
    );
}

#[test]
fn any_over_children_is_false_on_a_leaf_block() {
    let _integration_guard = crate::integration_lock();
    let fixture = truth_graph();
    let result = run_text(
        &fixture.graph,
        "any(children, task = 'TODO')",
        QueryDialect::Tql,
    );
    assert_eq!(block_lines(&result), vec!["mixed children".to_string()]);
}

#[test]
fn the_page_anchor_returns_page_rows() {
    let _integration_guard = crate::integration_lock();
    let fixture = truth_graph();
    let (query, _) = parse_query_text(
        "@page and name like 'proj/%'",
        QueryDialect::Tql,
        JournalDate::today(),
    );
    assert_eq!(query.anchor, Anchor::Page);
    let result = run_text(
        &fixture.graph,
        "@page and name like 'proj/%'",
        QueryDialect::Tql,
    );
    assert_eq!(page_names(&result), vec!["Proj/Sub"]);
    let result = run_text(
        &fixture.graph,
        "@page and name like 'proj%'",
        QueryDialect::Tql,
    );
    // `Proj` is the namespace parent of `Proj/Sub`: a page (conceptual model
    // rule 1, CM3-3; OG creates its page entity), so page queries see it
    // (CM step 2 batch 10, CM-REFONLY).
    let mut names = page_names(&result);
    names.sort();
    assert_eq!(names, vec!["Proj", "Proj/Sub"], "{:?}", result.rows);
}

/// GH #619 c6: a `page` hop read from a page row is that row (the OG parser's
/// `rebase_to_page`). The builder's page conditions (On page, In namespace,
/// In a journal page) carry the hop at either anchor, and the Pages twin of a
/// block query keeps it until printed, so the live run, the saved text and
/// the printed twin must agree on the same pages.
#[test]
fn a_page_hop_from_a_page_row_is_the_row_itself() {
    let _integration_guard = crate::integration_lock();
    let fixture = truth_graph();
    let (block, view) = parse_query_text(
        "page.name like 'proj/%'",
        QueryDialect::Tql,
        JournalDate::today(),
    );
    assert!(!block.is_invalid(), "{:?}", block.diagnostics);
    let at_page = Query {
        anchor: Anchor::Page,
        ..block
    };
    let live = run_ir(&fixture.graph, &at_page, &view, &ExecutionContext::none());
    assert_eq!(page_names(&live), vec!["Proj/Sub"]);
    let printed = tine_query::print::print_tql(&at_page);
    let saved = run_text(&fixture.graph, &printed, QueryDialect::Tql);
    assert_eq!(page_names(&saved), page_names(&live), "{printed}");
}

#[test]
fn the_journal_page_attribute_is_a_page_row_leaf() {
    let _integration_guard = crate::integration_lock();
    let fixture = truth_graph();
    let result = run_text(
        &fixture.graph,
        "@page and journal = true",
        QueryDialect::Tql,
    );
    assert_eq!(page_names(&result), vec!["Jul 29th, 2026"]);
}

/// I-12 as a test: the OG and TQL spellings of one filter return the same rows.
#[test]
fn the_two_dialects_agree_row_for_row() {
    let _integration_guard = crate::integration_lock();
    let fixture = truth_graph();
    let graph = &fixture.graph;
    for (og, tql) in [
        ("(task TODO)", "task = 'TODO'"),
        ("(priority A)", "priority = 'A'"),
        ("(property size 5)", "prop('size') = '5'"),
        ("(page Names)", "page.name = 'Names'"),
        ("(namespace Proj)", "page.namespace = 'Proj'"),
        ("(scheduled)", "scheduled is not null"),
        ("(deadline)", "deadline is not null"),
    ] {
        let tql_rows = block_lines(&run_text(graph, tql, QueryDialect::Tql));
        assert_eq!(rows(graph, og), tql_rows, "{og} vs {tql}");
    }
}

/// REG-P0-QUERY-ALL-PAGE-TAGS-001, corrected by og lane qfix #2a: OG
/// `rules.cljc:96-98` (`[_ :block/tags ?p]`) answers the pages some page USES
/// AS A TAG, not the pages that carry a `tags::` of their own. `Alpha` carries
/// the tag and is NOT an answer; `Target` is named by it and has no tags itself.
#[test]
fn all_page_tags_selects_every_page_some_page_uses_as_a_tag() {
    let _integration_guard = crate::integration_lock();
    let fixture = open(&[
        ("pages/Alpha.md", "tags:: Target\n\n- a block on Alpha\n"),
        ("pages/Target.md", "- a block on the tag page\n"),
        ("pages/Other.md", "- a block on an unrelated page\n"),
        // Tag identity is the page key: case and `[[ ]]` do not matter.
        ("pages/Beta.md", "tags:: [[other]]\n\n- a block on Beta\n"),
    ]);
    let result = run_text(&fixture.graph, "(all-page-tags)", QueryDialect::Og);
    let mut names = page_names(&result);
    names.sort();
    assert_eq!(names, vec!["Other", "Target"]);
    // The block-group bridge answers with those pages' blocks.
    case(
        &fixture.graph,
        "(all-page-tags)",
        &["a block on the tag page", "a block on an unrelated page"],
    );
}

/// An edit to ANY page's `tags::` can change which OTHER pages are answers, so
/// the memo may not carry a plan that reads the graph's tag targets across it
/// (the one graph-wide read; every other leaf is page-local).
#[test]
fn all_page_tags_answer_follows_an_edit_of_another_pages_tags() {
    let _integration_guard = crate::integration_lock();
    let dir = TempDir::new();
    std::fs::create_dir_all(dir.path().join("pages")).unwrap();
    write(
        dir.path(),
        "pages/Alpha.md",
        "tags:: Target\n\n- a block on Alpha\n",
    );
    write(dir.path(), "pages/Target.md", "- a block on the tag page\n");
    write(
        dir.path(),
        "pages/Other.md",
        "- a block on an unrelated page\n",
    );
    let (store, _, _) = Store::open(dir.path(), OpenOptions::default()).expect("open");
    let store = std::sync::Arc::new(store);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    let names = |store: &Store| {
        let (query, view) =
            parse_query_text("(all-page-tags)", QueryDialect::Og, JournalDate::today());
        let mut names = page_names(&run_ir(
            &store.whole_graph().unwrap(),
            &query,
            &view,
            &ExecutionContext::none(),
        ));
        names.sort();
        names
    };
    assert_eq!(names(&store), vec!["Target"]);
    assert_eq!(
        names(&store),
        vec!["Target"],
        "second run is the memoized one"
    );
    let id = tine_names::PageId::from("pages/Alpha.md".to_string());
    let read = store.page(&id).unwrap();
    let mut doc = read.doc;
    doc.pre_block = Some("tags:: Other".to_string());
    assert!(matches!(
        host_writer.save(
            tine_store::EditKind::ReplacePage,
            &id,
            tine_store::SaveBase::Existing(read.rev),
            &doc
        ),
        Ok(_)
    ));
    assert_eq!(
        names(&store),
        vec!["Other"],
        "the memoized answer must not survive another page's tag edit"
    );
}

/// `(all-page-tags)` keeps its page scope and its incoming-tag meaning when the
/// editing pane and the persisted macro spell it in TQL, and every spelling
/// answers the same pages (`not` included: a page nobody tags, with or
/// without a `tags::` of its own).
#[test]
fn all_page_tags_round_trips_through_tql() {
    let _integration_guard = crate::integration_lock();
    use std::collections::BTreeSet;
    use tine_query::print::{query_print, PrintDialect};

    let fixture = open(&[
        (
            "pages/absent.md",
            "- TODO absent page tags\n  tags:: block-only\n",
        ),
        ("pages/blank.md", "tags::\n\n- TODO blank page tags\n"),
        (
            "pages/tagged.md",
            "tags:: alpha, beta\n\n- TODO tagged task\n",
        ),
        ("pages/alpha.md", "- TODO a tag page\n"),
    ]);
    let graph = &fixture.graph;
    let pages = |result: &QueryResult| page_names(result).into_iter().collect::<BTreeSet<_>>();
    let set = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<BTreeSet<_>>();
    let today = JournalDate::today();

    for (source, expected) in [
        // `beta` has no file: a reference-only page (D-20261102-CM4
        // CM-REFONLY), and OG's `:all-page-tags` rule (deps/db rules.cljc,
        // `[_ :block/tags ?p]`) lists it too.
        ("(all-page-tags)", set(&["alpha", "beta"])),
        // The reference-only pages `TODO` (a task marker) and `block-only`
        // (a block's tag) are pages that are no page's tag; OG has both as
        // page entities, so `(not (all-page-tags))` lists them too.
        (
            "(not (all-page-tags))",
            set(&["TODO", "absent", "blank", "block-only", "tagged"]),
        ),
    ] {
        let (query, view) = parse_query_text(source, QueryDialect::Og, today);
        assert!(!query.is_invalid(), "{source}: {:?}", query.diagnostics);
        assert_eq!(
            pages(&run_ir(graph, &query, &view, &ExecutionContext::none())),
            expected,
            "{source}"
        );
        for dialect in [PrintDialect::Tql, PrintDialect::TqlMacro] {
            let printed = query_print(
                &query,
                &view,
                dialect,
                false,
                &tine_config::date::JournalFormat::default(),
                tine_text::bound::parse_inline_bounded,
            )
            .expect("printable");
            let (again, _) = parse_query_text(&printed, QueryDialect::Tql, today);
            assert!(!again.is_invalid(), "{printed}: {:?}", again.diagnostics);
            assert_eq!(again.anchor, query.anchor, "{printed}");
            assert_eq!(
                again.normalized().filter,
                query.normalized().filter,
                "{printed}"
            );
            assert_eq!(
                pages(&run_ir(graph, &again, &view, &ExecutionContext::none())),
                expected,
                "{printed}"
            );
        }
    }
    // Composed with a block filter, the tag test still reads the block's page.
    case(
        graph,
        "(and (task TODO) (all-page-tags))",
        &["TODO a tag page"],
    );
}

/// REG-P0-QUERY-UNKNOWN-HEAD-001.
#[test]
fn an_unknown_head_returns_nothing_rather_than_a_shorter_query() {
    let _integration_guard = crate::integration_lock();
    let fixture = truth_graph();
    assert_eq!(rows(&fixture.graph, "(task TODO)").len(), 4);
    case(&fixture.graph, "(and (task TODO) (frobnicate x))", &[]);
}

/// A property atom is coerced by its key's effective type (§6.3), not by how
/// the query spells its literal.
#[test]
fn property_atoms_compare_by_their_keys_effective_type() {
    let _integration_guard = crate::integration_lock();
    let fixture = open(&[(
        "pages/Typed.md",
        "\
- score ten
  score:: 10
- score nine
  score:: 9
- score is a word
  score:: high
- due in august
  due:: 2026-08-05
- due in september
  due:: 2026-09-01
- due someday
  due:: someday
",
    )]);
    let typed = |query: &str| block_lines(&run_text(&fixture.graph, query, QueryDialect::Tql));
    assert_eq!(typed("prop('score') > 9"), vec!["score ten"]);
    assert_eq!(typed("prop('score') != 9"), vec!["score ten"]);
    // og deviation (OG `(property k v)` compares text): a text literal equals
    // an atom's exact text even on a number key; `high` is such an atom.
    assert_eq!(typed("prop('score') = 'high'"), vec!["score is a word"]);
    assert_eq!(
        typed("prop('score') is not null"),
        vec!["score is a word", "score nine", "score ten"]
    );
    assert_eq!(
        typed("every(prop('score'), value > 3)"),
        vec!["score nine", "score ten"]
    );
    assert_eq!(typed("prop('due') < '2026-08-15'"), vec!["due in august"]);
    assert_eq!(
        typed("prop('due') between '2026-08-01' and '2026-09-30'"),
        vec!["due in august", "due in september"]
    );
    assert_eq!(
        typed("prop('due') is not null"),
        vec!["due in august", "due in september", "due someday"]
    );
}

/// R13 OWN2/G1, under CM-ORDER (D-20261110-CM): the one active claimant
/// alone supplies query blocks when two files claim a day, and the journals
/// file is that claimant. (Superseded: the ordinary file won before CM step
/// 2; a date-named page file is now the day, CM-DAYFILE.)
#[test]
fn a_cross_kind_name_has_only_its_active_journal_query_group() {
    let _integration_guard = crate::integration_lock();
    let fixture = open(&[
        ("journals/2026_07_29.md", "- TODO from the journal\n"),
        ("pages/Jul 29th, 2026.md", "- TODO from the named page\n"),
    ]);
    let tine_store::QueryResult::Simple(groups) = fixture
        .graph
        .query("(task TODO)", tine_store::QueryDialect::Simple)
        .unwrap()
    else {
        unreachable!()
    };
    assert_eq!(
        groups
            .iter()
            .map(|group| (
                group.page.as_str(),
                group.kind,
                group
                    .blocks
                    .iter()
                    .map(|b| b.raw.as_str())
                    .collect::<Vec<_>>()
            ))
            .collect::<Vec<_>>(),
        vec![(
            "Jul 29th, 2026",
            PageKind::Journal,
            vec!["TODO from the journal"]
        )]
    );
}

/// SPEC §3.2's measured planning fixture: OG stores no planning day for a
/// `SCHEDULED:` on the marker's own line.
#[test]
fn planning_on_the_markers_own_line() {
    let _integration_guard = crate::integration_lock();
    let fixture = open(&[(
        "pages/Planning.md",
        "- TODO SCHEDULED: <2026-08-05 Wed>\n- TODO on its own\n  SCHEDULED: <2026-08-06 Thu>\n",
    )]);
    // og deviation (f5f514878, Martin's inline-planning model): og counts the
    // inline timestamp, so both blocks are scheduled rows; master (and OG's
    // measured `:block/scheduled 0`) answer only the second.
    assert_eq!(
        rows(&fixture.graph, "(scheduled)"),
        vec!["TODO SCHEDULED: <2026-08-05 Wed>", "TODO on its own"]
    );
}

// --- §4.4 binding ---------------------------------------------------------

const CURRENT_PAGE_QUERY: &str = "{:query [:find (pull ?b [*]) \
:in $ ?p :where [?page :block/name ?p] [?b :block/refs ?page]] \
:inputs [:current-page]}";

fn binding_graph() -> Fixture {
    open(&[
        ("pages/Alpha.md", "- alpha body\n"),
        ("pages/Beta.md", "- beta body\n"),
        (
            "pages/Links.md",
            "- links to [[Alpha]]\n- links to [[Beta]] and more\n",
        ),
    ])
}

fn advanced_query(source: &str) -> Query {
    parse_query_input(
        source,
        QueryInput::Advanced,
        JournalDate::today(),
        tine_query::registry::Registry::none(),
    )
    .0
}

#[test]
fn advanced_page_property_returns_the_bound_entity() {
    let _integration_guard = crate::integration_lock();
    let fixture = open(&[
        (
            "pages/Alpha.md",
            "type:: Program\nstatus:: active\n\n- TODO alpha body\n- other body\n",
        ),
        (
            "pages/Beta.org",
            "#+type: Program\n#+status: archived\n\n* TODO beta body\n",
        ),
        ("pages/Other.md", "type:: Book\n\n- TODO unrelated\n"),
    ]);
    for (clauses, expected) in [
        ("(page-property ?entity :type \"Program\")", vec!["Alpha", "Beta"]),
        ("(and (page-property ?entity :type \"Program\") (page-property ?entity :status \"active\"))", vec!["Alpha"]),
        ("(or (page-property ?entity :status \"active\") (page-property ?entity :status \"archived\"))", vec!["Alpha", "Beta"]),
        ("(page-property ?entity :type \"Program\") (not (page-property ?entity :status \"archived\"))", vec!["Alpha"]),
    ] {
        for projection in ["?entity", "(pull ?entity [*])"] {
            let source = format!("[:find {projection} :where {clauses}]");
            let result = run_ir(&fixture.graph, &advanced_query(&source), &ViewSettings::default(), &ExecutionContext::none());
            assert!(result.report.supported, "{source}: {:?}", result.report);
            assert_eq!(page_names(&result), expected, "{source}");
        }
    }
    for clauses in [
        "[?b :block/page ?p] (page-property ?p :type \"Program\") (task ?b \"TODO\")",
        "(task ?b \"TODO\") (page-property ?p :type \"Program\") [?b :block/page ?p]",
    ] {
        let source = format!("[:find (pull ?b [*]) :where {clauses}]");
        let result = run_ir(
            &fixture.graph,
            &advanced_query(&source),
            &ViewSettings::default(),
            &ExecutionContext::none(),
        );
        assert!(result.report.supported, "{source}: {:?}", result.report);
        assert_eq!(
            block_lines(&result),
            vec!["TODO alpha body", "TODO beta body"]
        );
    }
    for clauses in [
        "(page-property ?p :type \"Program\") (task ?p \"TODO\")",
        "(page-property ?other :type \"Program\")",
        "(not (page-property ?p :type \"Program\"))",
    ] {
        let source = format!("[:find (pull ?p [*]) :where {clauses}]");
        let result = run_ir(
            &fixture.graph,
            &advanced_query(&source),
            &ViewSettings::default(),
            &ExecutionContext::none(),
        );
        assert!(!result.report.supported, "{source}");
    }
}

#[test]
fn advanced_page_property_refreshes_after_save_and_reopen() {
    let _integration_guard = crate::integration_lock();
    let dir = TempDir::new();
    std::fs::create_dir_all(dir.path().join("pages")).unwrap();
    write(
        dir.path(),
        "pages/Alpha.md",
        "type:: Program\n\n- alpha body\n",
    );
    let (store, _, _) = Store::open(dir.path(), OpenOptions::default()).unwrap();
    let store = std::sync::Arc::new(store);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    let query = advanced_query("[:find (pull ?p [*]) :where (page-property ?p :type \"Program\")]");
    let answer = |store: &Store| {
        run_ir(
            &store.whole_graph().unwrap(),
            &query,
            &ViewSettings::default(),
            &ExecutionContext::none(),
        )
    };
    assert_eq!(page_names(&answer(&store)), vec!["Alpha"]);
    let id = tine_names::PageId::from("pages/Alpha.md");
    let read = store.page(&id).unwrap();
    let mut doc = read.doc;
    doc.pre_block = Some("type:: Book".into());
    assert!(matches!(
        host_writer.save(
            tine_store::EditKind::SaveBlock,
            &id,
            tine_store::SaveBase::Existing(read.rev),
            &doc
        ),
        Ok(_)
    ));
    assert!(page_names(&answer(&store)).is_empty());
    drop(store);
    let (reopened, _, _) = Store::open(dir.path(), OpenOptions::default()).unwrap();
    assert!(page_names(&answer(&reopened)).is_empty());
}

#[test]
fn one_parse_answers_differently_on_two_current_pages() {
    let _integration_guard = crate::integration_lock();
    let fixture = binding_graph();
    let graph = &fixture.graph;
    let query = advanced_query(CURRENT_PAGE_QUERY);
    let Source::Advanced { original, .. } = &query.source else {
        panic!("{:?}", query.source);
    };
    assert_eq!(original, CURRENT_PAGE_QUERY);
    let view = ViewSettings::default();
    let on_alpha = run_ir(graph, &query, &view, &context_on_page("Alpha"));
    let on_beta = run_ir(graph, &query, &view, &context_on_page("Beta"));
    assert_eq!(block_lines(&on_beta), vec!["links to [[Beta]] and more"]);
    assert_eq!(block_lines(&on_alpha), vec!["links to [[Alpha]]"]);
    assert!(on_alpha.report.supported && on_beta.report.supported);
    assert!(on_alpha
        .report
        .ran
        .contains(&"current-page-ref".to_string()));
    let again = run_ir(graph, &query, &view, &context_on_page("Alpha"));
    assert_eq!(block_lines(&again), block_lines(&on_alpha));
}

#[test]
fn a_missing_runtime_input_is_strict_no_results_with_a_report() {
    let _integration_guard = crate::integration_lock();
    let fixture = binding_graph();
    let query = advanced_query(CURRENT_PAGE_QUERY);
    let result = run_ir(
        &fixture.graph,
        &query,
        &ViewSettings::default(),
        &ExecutionContext::none(),
    );
    assert!(block_lines(&result).is_empty(), "{:?}", result.rows);
    assert!(!result.report.supported, "{:?}", result.report);
    assert_eq!(result.total, 0);
}

#[test]
fn a_relative_date_query_answers_for_the_execution_day_across_a_rollover() {
    let _integration_guard = crate::integration_lock();
    let query = advanced_query("[:find (pull ?b [*]) :where (between ?b :-7d :today)]");
    let context = ExecutionContext::none();
    let thursday = JournalDate {
        year: 2026,
        month: 9,
        day: 4,
    };
    let friday = JournalDate {
        year: 2026,
        month: 9,
        day: 5,
    };
    let fmt = tine_config::date::JournalFormat::default();
    let before = tine_query::resolve_for_execution(&query, &context, thursday, &fmt);
    let after = tine_query::resolve_for_execution(&query, &context, friday, &fmt);
    assert_eq!(before.today(), thursday);
    assert_eq!(after.today(), friday);
    assert_ne!(before.query().filter, after.query().filter);
}

#[test]
fn run_and_explain_agree_on_results_and_report() {
    let _integration_guard = crate::integration_lock();
    let fixture = binding_graph();
    let query = advanced_query(CURRENT_PAGE_QUERY);
    let context = context_on_page("Beta");
    let run = run_ir(&fixture.graph, &query, &ViewSettings::default(), &context);
    let explained = explain(&fixture.graph, &query, &context);
    assert_eq!(run.report, explained.report);
    assert_eq!(run.total, 1, "{:?}", run.rows);
    assert_eq!(block_lines(&run), vec!["links to [[Beta]] and more"]);
    // The explanation counts the BOUND tree, not the advanced placeholder.
    assert_eq!(explained.rows.len(), 1, "{:?}", explained.rows);
    assert_eq!(explained.rows[0].alone, run.total);
}

#[test]
fn explain_empty_reports_a_failed_resolution_without_misleading_counts() {
    let _integration_guard = crate::integration_lock();
    let fixture = binding_graph();
    let query = advanced_query(CURRENT_PAGE_QUERY);
    let explained = explain(&fixture.graph, &query, &ExecutionContext::none());
    assert!(explained.rows.is_empty(), "{:?}", explained.rows);
    assert!(!explained.report.supported);
    assert!(
        !explained.diagnostics.is_empty(),
        "a refused binding still says why"
    );
}

/// I-20 at the store: an answer never survives an edit that changes it, and
/// an unrelated edit keeps it (memoized, scoped invalidation).
#[test]
fn an_edit_moves_the_answer_and_an_unrelated_edit_keeps_it() {
    let _integration_guard = crate::integration_lock();
    let dir = TempDir::new();
    std::fs::create_dir_all(dir.path().join("pages")).unwrap();
    write(dir.path(), "pages/A.md", "- TODO first\n");
    write(dir.path(), "pages/B.md", "- unrelated\n");
    let (store, _, _) = Store::open(dir.path(), OpenOptions::default()).expect("open");
    let store = std::sync::Arc::new(store);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    let (query, view) = parse_query_text("(task TODO)", QueryDialect::Og, JournalDate::today());
    let answer = |store: &Store| {
        block_lines(&run_ir(
            &store.whole_graph().unwrap(),
            &query,
            &view,
            &ExecutionContext::none(),
        ))
    };
    assert_eq!(answer(&store), vec!["TODO first"]);
    // Replace the first block's text through the ordinary save path.
    let save = |path: &str, raw: &str| {
        let id = tine_names::PageId::from(path);
        let read = store.page(&id).unwrap();
        let mut doc = read.doc;
        doc.blocks[0].raw = raw.to_string();
        assert!(matches!(
            host_writer.save(
                tine_store::EditKind::SaveBlock,
                &id,
                tine_store::SaveBase::Existing(read.rev),
                &doc
            ),
            Ok(_)
        ));
    };
    save("pages/B.md", "still unrelated");
    assert_eq!(answer(&store), vec!["TODO first"]);
    save("pages/A.md", "DONE first");
    assert!(answer(&store).is_empty());
}

/// G3 (og 14 Q2) I-22/I-25: a `LIKE` pattern at the admitted source limit
/// over long blocks answers through the real entry point within a bound. The
/// old per-comparison matcher cost O(block × pattern) (~8e9 steps per block
/// here) and did not answer.
#[test]
fn an_admitted_limit_like_pattern_over_long_blocks_answers_within_a_bound() {
    let _integration_guard = crate::integration_lock();
    let block = format!("{}c", "a".repeat(128 * 1024));
    let page: String = (0..8).map(|_| format!("- {block}\n")).collect();
    let fixture = open(&[
        ("pages/Long.md", &page),
        ("pages/Short.md", "- a short c\n"),
    ]);
    let run = "a".repeat(65_000);
    let source = format!("content like '%{run}b'");
    assert!(source.len() <= tine_query::QUERY_SOURCE_MAX_BYTES);
    let (tx, rx) = std::sync::mpsc::channel();
    let graph = fixture.graph.clone();
    std::thread::spawn(move || {
        let miss = block_lines(&run_text(&graph, &source, QueryDialect::Tql));
        let hit = block_lines(&run_text(
            &graph,
            &format!("content like '%{}c'", "a".repeat(65_000)),
            QueryDialect::Tql,
        ));
        let _ = tx.send((miss, hit));
    });
    let (miss, hit) = rx
        .recv_timeout(std::time::Duration::from_secs(20))
        .expect("an admitted LIKE pattern must answer within its bound (I-22)");
    assert!(miss.is_empty());
    assert_eq!(hit.len(), 8);
}

/// Reader B (og 14 Q2): a sampled `@page` query whose full match set exceeds
/// the 20,000-row bridge bound is answered with its sample, as a sampled block
/// query is — not refused with advice ("add a sample") that cannot help. The
/// unsampled query still reports the bound.
#[test]
fn a_sampled_page_query_over_the_row_bound_returns_its_sample() {
    let _integration_guard = crate::integration_lock();
    let dir = TempDir::new();
    std::fs::create_dir_all(dir.path().join("pages")).expect("pages");
    std::fs::create_dir_all(dir.path().join("journals")).expect("journals");
    for n in 0..20_001 {
        write(dir.path(), &format!("pages/p{n:05}.md"), "- x\n");
    }
    let (store, _, _) = Store::open(dir.path(), OpenOptions::default()).expect("open");
    let graph = store.whole_graph().expect("load");
    let (query, mut view) = parse_query_text(
        "@page and name like 'p%'",
        QueryDialect::Tql,
        JournalDate::today(),
    );
    assert!(!query.is_invalid(), "{:?}", query.diagnostics);
    let whole = run_ir(&graph, &query, &view, &ExecutionContext::none());
    assert!(whole.exceeded, "the unsampled query is over the bound");
    view.sample = Some(5);
    let sampled = run_ir(&graph, &query, &view, &ExecutionContext::none());
    assert!(!sampled.exceeded, "a sample of 5 is within the bound");
    assert_eq!(page_names(&sampled).len(), 5);
    assert_eq!(sampled.matched_total, Some(20_001));
}

#[test]
fn hierarchy_relations_select_anchors_through_tql() {
    let _integration_guard = crate::integration_lock();
    let fixture = open(&[(
        "pages/Outline.md",
        "- project [[RootRef]]\n\t- middle\n\t\t- TODO needle\n\t\t- DONE other\n- outside\n",
    )]);
    for (source, expected) in [
        ("content match 'needle' and any(parent, content match 'middle')", vec!["TODO needle"]),
        ("content match 'needle' and any(ancestors, content match 'project')", vec!["TODO needle"]),
        ("content match 'project' and any(descendants, content match 'needle')", vec!["project [[RootRef]]"]),
        ("content match 'project' and any(children, content match 'needle')", vec![]),
        ("content match 'outside' and none(parent, true) and every(ancestors, false) and none(descendants, true)", vec!["outside"]),
        ("content match 'needle' and any(parent, any(parent, content match 'project'))", vec!["TODO needle"]),
        ("content match 'project' and any(descendants, any(parent, content match 'middle'))", vec!["project [[RootRef]]"]),
        ("content match 'needle' and any(ancestors, any(descendants, task = 'DONE'))", vec!["TODO needle"]),
        ("content match 'project' and every(descendants, [[RootRef]])", vec!["project [[RootRef]]"]),
        ("content match 'needle' and none(parent, content match 'project')", vec!["TODO needle"]),
    ] {
        let (query, _) = parse_query_text(source, QueryDialect::Tql, JournalDate::today());
        assert!(!query.is_invalid(), "{source}: {:?}", query.diagnostics);
        assert_eq!(block_lines(&run_text(&fixture.graph, source, QueryDialect::Tql)), expected, "{source}");
        let printed = tine_query::print::print_tql(&query);
        assert_eq!(block_lines(&run_text(&fixture.graph, &printed, QueryDialect::Tql)), expected, "printed {printed}");
    }
}

#[test]
fn hierarchy_quantifiers_agree_with_strict_tree_sets() {
    let _integration_guard = crate::integration_lock();
    let fixture = open(&[(
        "pages/Tree.md",
        "- root\n\t- TODO branch\n\t\t- DONE leaf\n\t- DONE sibling\n- TODO outside\n",
    )]);
    let names = [
        "root",
        "TODO branch",
        "DONE leaf",
        "DONE sibling",
        "TODO outside",
    ];
    let parents = [None, Some(0), Some(1), Some(0), None];
    for at in 0..names.len() {
        let ancestors = |mut node: usize| {
            let mut out = Vec::new();
            while let Some(parent) = parents[node] {
                out.push(parent);
                node = parent;
            }
            out
        };
        for relation in ["parent", "ancestors", "children", "descendants"] {
            let related: Vec<usize> = match relation {
                "parent" => parents[at].into_iter().collect(),
                "ancestors" => ancestors(at),
                "children" => (0..names.len())
                    .filter(|&node| parents[node] == Some(at))
                    .collect(),
                _ => (0..names.len())
                    .filter(|&node| ancestors(node).contains(&at))
                    .collect(),
            };
            for quant in ["any", "none", "every"] {
                let hits = related.iter().map(|&node| names[node].starts_with("TODO"));
                let expected = match quant {
                    "any" => hits.clone().any(|hit| hit),
                    "none" => !hits.clone().any(|hit| hit),
                    _ => hits.clone().all(|hit| hit),
                };
                let source = format!(
                    "content = '{}' and {quant}({relation}, task = 'TODO')",
                    names[at]
                );
                let result = run_text(&fixture.graph, &source, QueryDialect::Tql);
                assert_eq!(
                    block_lines(&result),
                    if expected {
                        vec![names[at].to_string()]
                    } else {
                        vec![]
                    },
                    "{source}"
                );
            }
        }
    }
}

#[test]
fn hierarchy_rows_use_their_own_refs_and_refresh_after_an_edit() {
    let _integration_guard = crate::integration_lock();
    let dir = TempDir::new();
    std::fs::create_dir_all(dir.path().join("pages")).unwrap();
    write(
        dir.path(),
        "pages/Outline.md",
        "title:: Outline\n- project [[Top]]\n\t- middle [[Middle]]\n\t\t- needle\n",
    );
    let (store, _, _) = Store::open(dir.path(), OpenOptions::default()).unwrap();
    let store = std::sync::Arc::new(store);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    let source = "content match 'needle' and any(parent, [[Middle]] and [[Top]]) and none(ancestors, [[Middle]] and content match 'project')";
    assert_eq!(
        block_lines(&run_text(
            &store.whole_graph().unwrap(),
            source,
            QueryDialect::Tql
        )),
        vec!["needle"]
    );
    let old_source = "content match 'needle' and any(parent, content match 'middle')";
    assert_eq!(
        block_lines(&run_text(
            &store.whole_graph().unwrap(),
            old_source,
            QueryDialect::Tql
        )),
        vec!["needle"]
    );
    let id = tine_names::PageId::from("pages/Outline.md");
    let read = store.page(&id).unwrap();
    let mut doc = read.doc;
    doc.blocks[0].children[0].raw = "changed [[Middle]]".into();
    assert!(matches!(
        host_writer.save(
            tine_store::EditKind::SaveBlock,
            &id,
            tine_store::SaveBase::Existing(read.rev),
            &doc
        ),
        Ok(_)
    ));
    assert_eq!(
        block_lines(&run_text(
            &store.whole_graph().unwrap(),
            "content match 'needle' and any(parent, content match 'changed')",
            QueryDialect::Tql
        )),
        vec!["needle"]
    );
    assert!(block_lines(&run_text(
        &store.whole_graph().unwrap(),
        "content match 'needle' and any(parent, content match 'middle')",
        QueryDialect::Tql
    ))
    .is_empty());
}

#[test]
fn hierarchy_queries_work_in_org_and_crlf_markdown() {
    let _integration_guard = crate::integration_lock();
    for (path, text) in [
        (
            "pages/Outline.org",
            "title:: Outline\n* project\n** middle\n*** TODO needle\n",
        ),
        (
            "pages/Outline.md",
            "title:: Outline\r\n- project\r\n\t- middle\r\n\t\t- TODO needle\r\n",
        ),
    ] {
        let fixture = open(&[(path, text)]);
        assert_eq!(block_lines(&run_text(&fixture.graph, "task = 'TODO' and any(parent, content match 'middle') and any(ancestors, content match 'project')", QueryDialect::Tql)), vec!["TODO needle"]);
        assert_eq!(
            block_lines(&run_text(
                &fixture.graph,
                "content match 'project' and any(descendants, task = 'TODO')",
                QueryDialect::Tql
            )),
            vec!["project"]
        );
    }
}

#[test]
fn hierarchy_guide_example_runs_with_search_syntax_inside_relations() {
    let _integration_guard = crate::integration_lock();
    let fixture = open(&[(
        "pages/Project.md",
        "- project\n\t- branch\n\t\t- budget action\n\t\t- approved\n\t\t- budget draft\n",
    )]);
    assert_eq!(block_lines(&run_text(&fixture.graph, "@block and content match 'budget -draft' and any(ancestors, content match 'project') and any(parent, any(descendants, content match 'approved'))", QueryDialect::Tql)), vec!["budget action"]);
    for search in [
        "budget action",
        "budget OR irrelevant",
        "\"budget action\"",
        "/budget action/",
    ] {
        let source =
            format!("content match 'branch' and any(descendants, content match '{search}')");
        assert_eq!(
            block_lines(&run_text(&fixture.graph, &source, QueryDialect::Tql)),
            vec!["branch"],
            "{source}"
        );
    }
}

/// One block per case, as its raw text; Markdown and Org files hold the same raws.
fn block_file(raws: &[&str], org: bool) -> String {
    let (bullet, indent) = if org { ("*", "") } else { ("-", "  ") };
    let block = |raw: &&str| {
        let mut lines = raw.split('\n');
        let title = lines.next().unwrap();
        let rest: String = lines.map(|line| format!("{indent}{line}\n")).collect();
        format!("{bullet} {title}\n{rest}")
    };
    raws.iter().map(block).collect()
}

/// GH #1012: a first line that holds only dates is title text, as in Logseq, whatever
/// follows below. The three places every reader asks give one answer: the block's
/// date, its planning list, and the query's own scan.
#[test]
fn a_first_line_of_dates_alone_dates_no_block() {
    let _integration_guard = crate::integration_lock();
    const S: &str = "SCHEDULED: <2026-12-25 Fri>";
    const D: &str = "DEADLINE: <2026-12-26 Sat>";
    const LB: &str = ":LOGBOOK:\nCLOCK: [2026-10-01 Thu 10:00]\n:END:";
    let undated = [
        S.to_string(),
        D.to_string(),
        format!("{S} {D}"),
        format!("{S}\nmore text"),
        format!("{S}\n{LB}"),
        format!("{S}  "),
        "SCHEDULED: <2026-12-25 Fri 09:30 .+1w>\nid:: 1".to_string(),
        "SCHEDULED: <2026-12-25>".to_string(),
        "SCHEDULED: <2026-12-25> DEADLINE: <2026-12-26 Sat>".to_string(),
        "SCHEDULED: <2026-12-25 09:00-10:00>".to_string(),
        "SCHEDULED: <2026-12-25 Fri 09:00-10:00>".to_string(),
        "SCHEDULED: <2026-12-25 Fri 09:00 - 10:00>\nmore".to_string(),
        "SCHEDULED: <2026-12-25 call Bob about it>".to_string(),
        "SCHEDULED: <2026-12-25".to_string(),
        "SCHEDULED: <2026-12-25 Fri\nmore text>".to_string(),
        "SCHEDULED: <2026-12-25 DEADLINE: <2026-12-26 Sat>".to_string(),
        "SCHEDULED: <2026-1-5 Mon>".to_string(),
        "SCHEDULED:<2026-12-25>".to_string(),
        "SCHEDULED: <2026-12-25> deadline: <2026-12-26>".to_string(),
        "deadline: <2026-12-26> SCHEDULED: <2026-12-25>".to_string(),
        "SCHEDULED: <2026-12-25> CLOSED: [2026-11-21]".to_string(),
        "CLOSED: [2026-11-21] SCHEDULED: <2026-12-25 Fri>".to_string(),
        "scheduled: <2026-12-25 Fri>".to_string(),
        "SCHEDULED: [2026-12-25 Fri]".to_string(),
        format!("CLOSED: [2026-12-24 Thu] {S}"),
        format!("{S} CLOSED: [2026-12-24 Thu]"),
    ];
    // (raw, the block's date, its planning kinds, a row of `(scheduled)`): as before.
    let kept = [
        (format!("TODO x\n{S}"), true, vec!["Scheduled"], true),
        (format!("\n{S}"), true, vec!["Scheduled"], true),
        (format!("{S} words"), true, vec!["Scheduled"], true),
        (format!("{S}\n{S}"), true, vec!["Scheduled"], true),
        (
            format!("<2026-12-24 Thu>\n{S}"),
            true,
            vec!["Scheduled"],
            true,
        ),
        (format!("<2026-12-24 Thu> {S}"), false, vec![], true),
        (format!("TODO {S} inline"), false, vec![], true),
        (format!("TODO {S}"), false, vec![], true),
        ("SCHEDULED: <2026-12-25> words".into(), false, vec![], true),
        (
            "SCHEDULED: <ask Alice about the release>".into(),
            false,
            vec![],
            true,
        ),
        ("x\nSCHEDULED: <2026-12-25>".into(), false, vec![], true),
    ];
    let undated = undated.map(|raw| (raw, false, vec![], false));
    for org in [false, true] {
        for (raw, date, planning, row) in undated.iter().chain(&kept) {
            let mut block = tine_text::doc::DocBlock::new(raw);
            block.set_org(org);
            let facet = block.scheduled().or(block.deadline());
            assert_eq!(facet.is_some(), *date, "facet, org={org} {raw:?}");
            let regions = tine_text::block_regions::parse(raw, org);
            let kinds: Vec<_> = regions.planning.iter().map(|p| p.kind.as_str()).collect();
            assert_eq!(kinds, *planning, "planning, org={org} {raw:?}");
            let path = if org { "pages/P.org" } else { "pages/P.md" };
            let fixture = open(&[(path, &block_file(&[raw], org))]);
            let hits = rows(&fixture.graph, "(or (scheduled) (deadline))");
            assert_eq!(!hits.is_empty(), *row, "query, org={org} {raw:?}");
        }
    }
}

/// GH #1012, the reporter's file: the date typed as a child of the task, or as the
/// next block, is no row of the agenda or of any dated query; the open task with
/// its date on its second line is.
#[test]
fn a_date_line_beside_its_task_is_not_on_the_agenda() {
    let _integration_guard = crate::integration_lock();
    for org in [false, true] {
        for key in ["SCHEDULED", "DEADLINE"] {
            let date = format!("{key}: <2026-11-21 Sat>");
            let (path, text) = if org {
                let text = format!(
                    "* DONE Test task\n** {date}\n* DONE Other\n* {date}\n* TODO open\n{date}\n"
                );
                ("pages/Day.org", text)
            } else {
                let text = format!(
                    "- DONE Test task\n\t- {date}\n- DONE Other\n- {date}\n- TODO open\n  {date}\n"
                );
                ("pages/Day.md", text)
            };
            let fixture = open(&[(path, &text)]);
            let field = key.to_lowercase();
            case(&fixture.graph, &format!("({field})"), &["TODO open"]);
            let agenda = format!("@block and {field} between '2026-11-20' and '2026-11-22' and not (task in ('DONE'))");
            let found = block_lines(&run_text(&fixture.graph, &agenda, QueryDialect::Tql));
            assert_eq!(found, ["TODO open"], "org={org} {agenda}");
            let advanced = format!(
                "{{:query [:find (pull ?b [*]) :where [?b :block/{field} ?d] [(>= ?d 20261101)]]}}"
            );
            let found = run_ir(
                &fixture.graph,
                &advanced_query(&advanced),
                &ViewSettings::default(),
                &ExecutionContext::none(),
            );
            assert_eq!(block_lines(&found), ["TODO open"], "org={org} {advanced}");
        }
    }
}
