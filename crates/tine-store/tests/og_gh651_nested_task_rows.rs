//! GH #651: a task nested under another task is missing from the Table.
//!
//! Not a defect: Search / List / Table / Board are presentations of ONE result membership, and that
//! membership is OG's top-level-result rule. OG removes a result only when its IMMEDIATE parent is also
//! in the unfiltered result (`frontend/modules/outliner/tree.cljs` `filter-top-level-blocks`, applied to
//! every presentation, the table included, by `frontend/components/query/result.cljs`
//! `get-query-result` unless the advanced query sets `:remove-block-children? false`; OG's own
//! `src/test/.../query/result_test.cljs` pins it for `{:table? true}`). The List shows the removed child
//! because it renders the parent's subtree, not because the child is a result. ADR 0042 records the rule.
//!
//! These tests pin the rule at the entry a `{{query}}` block takes (host `tine.*` properties merged by
//! `parse_query_pair`, then `query_ir(Run)`): every presentation answers the same blocks; a child of a
//! matching parent is absorbed; a child below a NON-matching parent (the reporter's narrowed case, a note
//! parent, a done parent) is its own row; and nesting deeper than one level behaves per immediate parent.
//! There is no fail-before: og already equals OG, so these are pins.

use tine_query::ir::ExecutionContext;

use tine_core::query::registry::Registry;
use tine_core::query::wire_parse::{parse_query_pair, QueryTextDialect};
use tine_core::query::QueryRows;
use tine_store::{IrAnswer, IrRequest, Store, WholeGraph};

/// The reporter's page, with a note parent, a done parent and a grandchild added.
const TASKS: &str = "\
- TODO Parent task A
  SCHEDULED: <2027-06-01 Tue>
\t- TODO Child task A1
\t  SCHEDULED: <2026-10-09 Fri>
- DOING Parent task B
\t- TODO Child task B1
- TODO Parent task C
\t- DOING Child task C1
- TODO Sibling task D
  SCHEDULED: <2026-10-08 Thu>
- Note parent
\t- TODO Child of a note
- DONE Done parent
\t- TODO Child of a done task
\t\t- TODO Grandchild of a done task
";

fn graph() -> (tempfile::TempDir, WholeGraph) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("pages")).unwrap();
    std::fs::create_dir(dir.path().join("journals")).unwrap();
    std::fs::write(dir.path().join("pages/Outline.md"), TASKS).unwrap();
    let store = Store::open(dir.path(), Default::default()).unwrap().0;
    let graph = store.whole_graph().unwrap();
    (dir, graph)
}

/// First line of every result block, in result order, for the query block `{{query <q>}}` whose own
/// properties are `props` (as the macro reads them).
fn rows(graph: &WholeGraph, q: &str, props: &[(&str, &str)]) -> Vec<String> {
    let props: Vec<(String, String)> = props
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    let parsed = parse_query_pair(q, QueryTextDialect::MacroQuery, &props, Registry::none());
    let IrAnswer::Result(result) = graph
        .query_ir(
            IrRequest::Run {
                query: &parsed.query,
                view: &parsed.view,
                context: &ExecutionContext::default(),
            },
            &tine_store::Cancel::default(),
        )
        .map(|answer| answer.expect("never cancelled"))
        .unwrap()
    else {
        panic!("query_ir(Run) returns a result");
    };
    let QueryRows::Block { groups } = result.rows else {
        panic!("`{q}` is block-anchored");
    };
    groups
        .into_iter()
        .flat_map(|g| {
            g.blocks
                .into_iter()
                .map(|b| b.raw.lines().next().unwrap_or("").to_string())
        })
        .collect()
}

fn sorted(mut rows: Vec<String>) -> Vec<String> {
    rows.sort();
    rows
}

fn names(list: &[&str]) -> Vec<String> {
    sorted(list.iter().map(|s| s.to_string()).collect())
}

#[test]
fn every_presentation_answers_one_membership_and_one_count() {
    let _integration_guard = crate::integration_lock();
    let (_dir, graph) = graph();
    // The reporter's query: all four parents match, so A1/B1/C1 sit under a matching parent and are not
    // results. The note's child and the done task's child have a non-matching parent: own rows.
    let expected = names(&[
        "TODO Parent task A",
        "DOING Parent task B",
        "TODO Parent task C",
        "TODO Sibling task D",
        "TODO Child of a note",
        "TODO Child of a done task",
    ]);
    let list = rows(&graph, "(task TODO DOING)", &[]);
    assert_eq!(sorted(list.clone()), expected, "{list:?}");
    for view in ["list", "table", "board", "search"] {
        let shown = rows(
            &graph,
            "(task TODO DOING)",
            &[
                ("tine.view", view),
                ("tine.columns", "state;scheduled;deadline;page"),
                ("tine.sort", "scheduled asc"),
            ],
        );
        assert_eq!(
            sorted(shown.clone()),
            expected,
            "{view} answered a different membership: {shown:?}"
        );
        assert_eq!(
            shown.len(),
            list.len(),
            "{view} counts a different number of results"
        );
    }
}

#[test]
fn a_child_below_a_non_matching_parent_is_its_own_row() {
    let _integration_guard = crate::integration_lock();
    let (_dir, graph) = graph();
    let table = [("tine.view", "table")];
    // The reporter's narrowed case: B (DOING) no longer matches, so B1 is a result of its own. C1 is
    // DOING and does not match; A1's parent A still matches and absorbs it.
    assert_eq!(
        sorted(rows(&graph, "(task TODO)", &table)),
        names(&[
            "TODO Parent task A",
            "TODO Child task B1",
            "TODO Parent task C",
            "TODO Sibling task D",
            "TODO Child of a note",
            "TODO Child of a done task",
        ])
    );
    // The mirror: C (TODO) does not match (task DOING), so C1 is a row; B matches but has no DOING child.
    assert_eq!(
        sorted(rows(&graph, "(task DOING)", &table)),
        names(&["DOING Parent task B", "DOING Child task C1"])
    );
}

#[test]
fn suppression_is_per_immediate_parent_at_every_depth() {
    let _integration_guard = crate::integration_lock();
    let (_dir, graph) = graph();
    let table = [("tine.view", "table")];
    // The grandchild's parent (a TODO child) matches, so it is absorbed; the child's parent (DONE) does not
    // match, so the child is a row. Removing the middle match surfaces the grandchild instead.
    let shown = rows(&graph, "(task TODO)", &table);
    assert!(
        shown.contains(&"TODO Child of a done task".to_string()),
        "{shown:?}"
    );
    assert!(!shown.iter().any(|r| r.contains("Grandchild")), "{shown:?}");
    let gap = rows(&graph, "(and (task TODO) \"Grandchild\")", &table);
    assert_eq!(gap, vec!["TODO Grandchild of a done task".to_string()]);
}

/// An advanced query over the TODO blocks, with `option` (possibly empty) in its map.
fn advanced(option: &str) -> String {
    format!("{{:query [:find (pull ?b [*]) :where [?b :block/marker \"TODO\"]] {option}}}")
}

/// OG `components/query/result.cljs` `get-query-result`:
/// `(get query-m :remove-block-children? true)` gates `tree/filter-top-level-blocks`, so an advanced
/// query that sets it false lists every matching block, children of matching parents included. OG's
/// own `result_test.cljs` `get-query-result-with-remove-block-children-option` pins both values.
/// Fail-before: og ignored the key, so the `false` case answered the top-level rows (no `Child task A1`).
#[test]
fn remove_block_children_false_keeps_children_of_matching_parents() {
    let _integration_guard = crate::integration_lock();
    let (_dir, graph) = graph();
    let top_level = names(&[
        "TODO Parent task A",
        "TODO Child task B1",
        "TODO Parent task C",
        "TODO Sibling task D",
        "TODO Child of a note",
        "TODO Child of a done task",
    ]);
    // The default, and an explicit `true`, are OG's top-level rule.
    for option in ["", ":remove-block-children? true"] {
        let shown = rows(&graph, &advanced(option), &[]);
        assert_eq!(sorted(shown.clone()), top_level, "`{option}`: {shown:?}");
    }
    // `false` (and `nil`, which `get` returns as stored and `cond->` reads as false) keeps every match.
    let every_match = names(&[
        "TODO Parent task A",
        "TODO Child task A1",
        "TODO Child task B1",
        "TODO Parent task C",
        "TODO Sibling task D",
        "TODO Child of a note",
        "TODO Child of a done task",
        "TODO Grandchild of a done task",
    ]);
    for option in [
        ":remove-block-children? false",
        ":remove-block-children? nil",
    ] {
        for props in [&[][..], &[("tine.view", "table")][..]] {
            let shown = rows(&graph, &advanced(option), props);
            assert_eq!(
                sorted(shown.clone()),
                every_match,
                "`{option}` {props:?}: {shown:?}"
            );
        }
    }
    // The option belongs to advanced queries: the simple DSL keeps its rule.
    assert_eq!(sorted(rows(&graph, "(task TODO)", &[])), top_level);
}

/// GH #651 follow-up (evanmeyer, 0.8.2): the reporter's own advanced query is a BEGIN_QUERY whose map embeds
/// the SIMPLE DSL, `{:query (task TODO DOING) :remove-block-children? false}`, not a datalog vector. OG runs
/// `:query` forms through the same `get-query-result`, so the option applies; Tine accepted it and dropped it
/// (the table showed the four parents, no A1/C1). The live view and the export turn the payload into the macro
/// `query <inspected query> {:table-view? true :remove-block-children? false}` (BeginQuery.tsx); this builds the
/// same text from the inspector's answer.
#[test]
fn remove_block_children_false_applies_to_a_begin_query_map_with_a_dsl_form() {
    let _integration_guard = crate::integration_lock();
    let (_dir, graph) = graph();
    let every_match = names(&[
        "TODO Parent task A",
        "TODO Child task A1",
        "DOING Parent task B",
        "TODO Child task B1",
        "TODO Parent task C",
        "DOING Child task C1",
        "TODO Sibling task D",
        "TODO Child of a note",
        "TODO Child of a done task",
        "TODO Grandchild of a done task",
    ]);
    let top_level = names(&[
        "TODO Parent task A",
        "DOING Parent task B",
        "TODO Parent task C",
        "TODO Sibling task D",
        "TODO Child of a note",
        "TODO Child of a done task",
    ]);
    let shown = |payload: &str| {
        let tine_query::query_edn::BeginQueryMatch::Supported {
            query,
            keeps_block_children,
            ..
        } = tine_query::query_edn::inspect_begin_query(payload)
        else {
            panic!("`{payload}` is a supported BEGIN_QUERY");
        };
        let options = if keeps_block_children {
            "{:table-view? true :remove-block-children? false}"
        } else {
            "{:table-view? true}"
        };
        sorted(rows(&graph, &format!("{query} {options}"), &[]))
    };
    assert_eq!(
        shown("{:query (task TODO DOING) :remove-block-children? false}"),
        every_match
    );
    assert_eq!(shown("{:query (task TODO DOING)}"), top_level);
    assert_eq!(
        shown("{:query (task TODO DOING) :remove-block-children? true}"),
        top_level
    );
    // A datalog vector in the same BEGIN_QUERY map takes the same route (TODO blocks only).
    let vector = r#"[:find (pull ?b [*]) :where [?b :block/marker "TODO"]]"#;
    let todo_only = |names: Vec<String>| -> Vec<String> {
        names
            .into_iter()
            .filter(|n| n.starts_with("TODO"))
            .collect()
    };
    assert_eq!(
        shown(&format!(
            "{{:query {vector} :remove-block-children? false}}"
        )),
        todo_only(every_match)
    );
    assert_eq!(
        shown(&format!("{{:query {vector}}}")),
        names(&[
            "TODO Parent task A",
            "TODO Child task B1",
            "TODO Parent task C",
            "TODO Sibling task D",
            "TODO Child of a note",
            "TODO Child of a done task",
        ])
    );
}
