use super::*;
use crate::ir::{AggFn, Field};
use crate::{parse_query_text, tql::parse_tql};
use tine_config::date::{JournalDate, JournalFormat};

fn query_print(
    query: &Query,
    view: &ViewSettings,
    dialect: PrintDialect,
    preserve_form: bool,
) -> Result<String, Diagnostic> {
    super::query_print(
        query,
        view,
        dialect,
        preserve_form,
        &JournalFormat::default(),
        tine_text::bound::parse_inline_bounded,
    )
}

fn og_expressible(query: &Query, view: &ViewSettings) -> bool {
    super::og_expressible(query, view, &JournalFormat::default())
}

fn print_og(query: &Query, view: &ViewSettings, has_options: bool) -> Result<String, Diagnostic> {
    super::print_og(query, view, has_options, &JournalFormat::default())
}

fn tql(source: &str) -> Query {
    parse_tql(source, &()).0
}

#[test]
fn k1_disabled_rejection_survives_an_unrelated_edit_byte_exactly() {
    for operand in [
        "content > 'keep-me'",
        "content  >  'café  猫'",
        "unknown_function('authored')",
        "content > [[My Page]]",
        "content\n  >  [[My Page]]",
        "content > #猫",
        "typo = [[café]]",
        "content > 123",
        "unknown_function( 'a',  '猫' )",
        "any(children, content > '猫')",
        "any( [[My Page]], true )",
    ] {
        let mut query = tql(&format!("@block and off({operand}) and task = 'TODO'"));
        assert!(
            !query.is_invalid(),
            "{operand}: disabled diagnostic must not invalidate the query: {:?}",
            query.diagnostics
        );
        let Filter::And { items } = &mut query.filter else {
            panic!("expected siblings")
        };
        items[1] = tql("task = 'DONE'").filter;
        let printed = query_print(
            &query,
            &ViewSettings::default(),
            PrintDialect::TqlMacro,
            false,
        )
        .unwrap();
        let again = tql(&printed);
        let Filter::And { items } = &again.filter else {
            panic!("expected siblings: {printed:?}")
        };
        let Filter::Off { inner } = &items[0] else {
            panic!("off lost: {printed:?}")
        };
        // The refused condition may stand inside another one.
        let (refused, inner) = match inner.as_ref() {
            Filter::Leaf {
                leaf: Leaf::Rel { pred, .. },
            } => {
                assert!(printed.contains(&format!("off({operand})")), "{printed}");
                ("content > '猫'", pred)
            }
            _ => (operand, inner),
        };
        let Filter::Raw { text, .. } = inner.as_ref() else {
            panic!("rejected authored operand lost: {printed:?}")
        };
        assert_eq!(
            text, refused,
            "I-4: rejected disabled text is authored content"
        );
        assert_eq!(items[1], tql("task = 'DONE'").filter);
        assert!(!again.is_invalid());
    }
}

#[test]
fn k1_rejected_disabled_run_uses_authored_coordinates() {
    let operand = "content  >  [[café 猫]]";
    let mut query = tql(&format!("@block\n-- {operand}\nand task = 'TODO'"));
    assert!(!query.is_invalid());
    let Filter::And { items } = &mut query.filter else {
        panic!("expected siblings")
    };
    items[1] = tql("task = 'DONE'").filter;
    let printed = query_print(
        &query,
        &ViewSettings::default(),
        PrintDialect::TqlMacro,
        false,
    )
    .unwrap();
    let again = tql(&printed);
    let Filter::And { items } = &again.filter else {
        panic!("expected siblings: {printed}")
    };
    let Filter::Off { inner } = &items[0] else {
        panic!("off lost: {printed}")
    };
    let Filter::Raw { text, .. } = inner.as_ref() else {
        panic!("authored disabled run lost: {printed}")
    };
    assert_eq!(text, operand);
    assert!(!again.is_invalid());
}

fn og(source: &str) -> (Query, ViewSettings) {
    parse_query_text(
        source,
        crate::QueryDialect::Og,
        JournalDate::from_ordinal(20260904),
    )
}

/// The complete argument of a `{{query …}}` macro, so the trailing options
/// map lands in `source.og_options()` the way a real document supplies it.
fn macro_query(source: &str) -> (Query, ViewSettings) {
    crate::parse_query_input(
        source,
        crate::QueryInput::MacroQuery,
        JournalDate::from_ordinal(20260904),
        &(),
    )
}

/// The round-trip property §4.3 defines: printing then re-parsing is the
/// identity on normalized queries.
fn round_trips(source: &str) {
    let query = tql(source);
    assert!(
        !query.is_invalid(),
        "{source} did not parse: {:?}",
        query.diagnostics
    );
    let printed = print_tql(&query);
    let again = tql(&printed);
    assert!(
        !again.is_invalid(),
        "printing {source} produced {printed:?}, which does not parse: {:?}",
        again.diagnostics
    );
    assert_eq!(
        again.normalized(),
        query.normalized(),
        "{source} printed as {printed:?}"
    );
}

/// The sheet edits group boundaries, so semantic normalization is too weak
/// for its persisted TQL. This checks the actual filter returned to the UI.
fn round_trips_exactly(source: &str) {
    let query = tql(source);
    assert!(
        !query.is_invalid(),
        "{source} did not parse: {:?}",
        query.diagnostics
    );

    let pane = print_tql(&query);
    let pane_again = tql(&pane);
    assert_eq!(
        pane_again.filter, query.filter,
        "{source} printed in the pane as {pane:?}"
    );

    let persisted = query_print(
        &query,
        &ViewSettings::default(),
        PrintDialect::TqlMacro,
        false,
    )
    .unwrap_or_else(|diagnostic| panic!("{source} was refused: {diagnostic:?}"));
    let macro_again = tql(&persisted);
    assert_eq!(
        macro_again.filter, query.filter,
        "{source} printed in the macro as {persisted:?}",
    );
}

#[test]
fn tql_preserves_flat_chains_and_explicit_group_boundaries_exactly() {
    for source in [
        "#a and #b and #c",
        "#a and #b and #c and #d",
        "#a or #b or #c",
        "#a or #b or #c or #d",
        "#a and (#b and #c) and #d",
        "#a or (#b or #c) or #d",
        "#a and (#b or #c) and #d",
        "off(#a) and (#b and #c) and not (#d or #e)",
    ] {
        round_trips_exactly(source);
    }
}

#[test]
fn repeated_off_collapses_without_flattening_its_authored_group() {
    let query = tql("off(off(#a and (#b and #c)))");
    let expected = tql("off(#a and (#b and #c))");
    assert_eq!(tql(&print_tql(&query)).filter, expected.filter);
    assert_eq!(
        tql(&print_tql_macro(&query, &|_| true)).filter,
        expected.filter
    );
}

#[test]
fn layered_tql_keeps_a_same_kind_group_beside_an_off_sibling() {
    let query = tql("off(#a) and (#b and #c) and #d");
    let printed = print_tql(&query);
    assert!(
        printed.contains("and ([[b]] and [[c]])"),
        "printed as {printed:?}"
    );
    assert_eq!(tql(&printed).filter, query.filter);
}

#[test]
fn reopened_structural_tql_accepts_an_edit_and_round_trips_again() {
    let original = tql("off(#a) and (#b or #c) and (#d and #e)");
    let first = query_print(
        &original,
        &ViewSettings::default(),
        PrintDialect::TqlMacro,
        false,
    )
    .expect("the first save is representable");
    let mut reopened = tql(&first);
    assert_eq!(reopened.filter, original.filter);

    let Filter::And { items } = &mut reopened.filter else {
        panic!("the reopened root is the authored all-of group");
    };
    items.push(Filter::page_ref("f"));
    let edited = reopened.filter.clone();
    let second = query_print(
        &reopened,
        &ViewSettings::default(),
        PrintDialect::TqlMacro,
        false,
    )
    .expect("the edited save is representable");
    assert_eq!(tql(&second).filter, edited);
}

#[test]
fn p6_tql_printer_preserves_an_explicit_same_kind_group() {
    let query = tql("#a and (#b and #c) and #d");
    let printed = print_tql(&query);
    let again = tql(&printed);
    assert_eq!(again.filter, query.filter, "printed as {printed:?}");
}

#[test]
fn every_tql_shape_round_trips() {
    for source in [
        "@block",
        "@page",
        "#x",
        "[[a b]]",
        "#x and #y",
        "#x or #y",
        "not #x",
        "#x and (#y or #z)",
        "(#x or #y) and not #z",
        "task = 'TODO'",
        "task in ('TODO', 'DOING')",
        "priority = 'A'",
        "content like '%foo%'",
        "content match 'foo'",
        "scheduled is not null",
        "deadline is null",
        "scheduled between today and '+7d'",
        "created_at between '-7d' and 'now'",
        "last_modified_at between '-3h' and '+90n'",
        "created_at is not null",
        "page.name = 'Home'",
        "page.name like 'proj/%'",
        "page.journal = true",
        "page.day between '2026-01-01' and '2026-12-31'",
        "prop('k') = 'v'",
        "prop('k') != 'v'",
        "prop('k') is null",
        "prop('k') is not null",
        "prop('k') = ''",
        "prop('k') in ('a', 'b')",
        "prop('k') > 3",
        "every(prop('k'), value > 3)",
        "none(prop('k'), value = 'x')",
        "page_prop('status') = 'public'",
        "page_tag('work')",
        "tag('x')",
        "any(children, task = 'TODO')",
        "every(children, task = 'DONE')",
        "none(children, task = 'TODO')",
        "@page and any(blocks, task = 'TODO')",
        "@page and name = 'Home'",
        "@page and journal = true",
        "off(#x)",
        "not off([[a]])",
        "any(children, off(task = 'TODO'))",
        "([[a]] or off([[b]]))",
        "#a and (#b or off(#c))",
    ] {
        round_trips(source);
    }
}

#[test]
fn adjacent_root_off_siblings_print_as_two_dash_runs() {
    let query = tql("-- #x\n--\n-- and #y");
    assert_eq!(print_tql(&query), "-- [[x]]\n--\n-- and [[y]]");
    round_trips("-- #x\n--\n-- and #y");
}

#[test]
fn an_off_below_the_root_prints_inline() {
    assert_eq!(print_tql(&tql("not off([[a]])")), "not off([[a]])");
    assert_eq!(
        print_tql(&tql("any(children, off([[a]]))")),
        "any(children, off([[a]]))"
    );
    // At the ROOT the `Off` operand takes the `-- ` line form, and the
    // connector sits inside the run exactly where the pre-pass lifts it out.
    assert_eq!(print_tql(&tql("[[a]] or off([[b]])")), "[[a]]\n-- or [[b]]");
}

#[test]
fn an_off_inside_a_group_stays_inline() {
    // The `or` group is not the root, so its `Off` operand prints inline.
    let query = tql("[[z]] and ([[a]] or off([[b]]))");
    assert_eq!(print_tql(&query), "[[z]] and ([[a]] or off([[b]]))");
}

#[test]
fn a_root_off_operand_prefixes_its_line() {
    let query = tql("#a\n-- and #b");
    assert_eq!(print_tql(&query), "[[a]]\n-- and [[b]]");
}

#[test]
fn nested_off_collapses_under_normalization() {
    let query = tql("off(off([[a]]))");
    assert_eq!(
        query.normalized().filter,
        Filter::off(Filter::page_ref("a"))
    );
}

// -- OG printer ---------------------------------------------------------

fn og_round_trips(source: &str) {
    let (query, view) = og(source);
    assert!(
        !query.is_invalid(),
        "{source} did not parse: {:?}",
        query.diagnostics
    );
    let printed = query_print(&query, &view, PrintDialect::Og, false)
        .unwrap_or_else(|d| panic!("{source} is not OG-printable: {d:?}"));
    let (again, again_view) = og(&printed);
    assert_eq!(
        again.normalized(),
        query.normalized(),
        "{source} printed as {printed:?}"
    );
    assert_eq!(again_view, view, "{source} printed as {printed:?}");
}

/// Group boundaries are authored state, so normalized equality is not a
/// sufficient save/reopen oracle for the builder's OG output.
fn og_round_trips_exactly(source: &str, expected: &str) {
    let (query, view) = og(source);
    assert!(
        !query.is_invalid(),
        "{source} did not parse: {:?}",
        query.diagnostics
    );
    let printed = query_print(&query, &view, PrintDialect::Og, false)
        .unwrap_or_else(|d| panic!("{source} is not OG-printable: {d:?}"));
    assert_eq!(printed, expected);
    let (again, again_view) = og(&printed);
    assert_eq!(
        again.anchor, query.anchor,
        "{source} printed as {printed:?}"
    );
    assert_eq!(
        again.filter, query.filter,
        "{source} printed as {printed:?}"
    );
    assert_eq!(again_view, view, "{source} printed as {printed:?}");
}

#[test]
fn og_save_reopen_preserves_authored_boolean_groups_exactly() {
    for source in [
        "(and (and \"beta\" \"alpha\") (and \"gamma\" \"delta\"))",
        "(or (or [[beta]] [[alpha]]) (or [[gamma]] [[delta]]))",
        "(not (and (and [[beta]] [[alpha]]) [[gamma]]))",
        "(and (and (page Alpha) (page Beta)) \"needle\")",
        "(and (and (namespace Alpha) (namespace Beta)) (namespace Gamma))",
    ] {
        og_round_trips_exactly(source, source);
    }
}

#[test]
fn og_group_roundtrip_keeps_directives_and_opaque_options_once() {
    let source = "(and (and (page Alpha) (page Beta)) (page Gamma)) (sort-by page asc) {:title \"Grouped\" :collapsed? true}";
    og_round_trips_exactly(source, source);
}

#[test]
fn og_expressible_queries_round_trip_through_the_og_printer() {
    for source in [
        "[[Alpha]]",
        "(and [[Alpha]] [[Beta]])",
        "(or [[Alpha]] [[Beta]])",
        "(not [[Alpha]])",
        "(task TODO DOING)",
        "(priority A)",
        "(property status active)",
        "(page-property category work)",
        "(page Home)",
        "(namespace Project)",
        "(journal)",
        "(page-tags public private)",
        // GH #619: the builder's "In a journal page" condition (OG's `between`
        // over a range wider than any journal date; OG's rule needs a journal).
        "(between -2000y +2000y)",
        "(between created-at -7d now)",
        "(between last-modified-at -3h +90n)",
        "(between created-at [[Jan 1st, 2024]] [[Jan 2nd, 2024]])",
        "(and (task TODO) (page Home))",
    ] {
        og_round_trips(source);
    }
}

#[test]
fn the_og_printer_refuses_what_og_cannot_say() {
    for source in [
        "off(#x)",
        "tag('x')",
        "any(children, task = 'TODO')",
        "every(prop('k'), value > 3)",
        "prop('k') > 3",
        // Tine-only heads the OG-syntax parser reads but the printer must
        // never write back (§3.3 B4).
        "content match 'foo'",
        "scheduled is not null",
    ] {
        let query = tql(source);
        let view = ViewSettings::default();
        assert!(
            !og_expressible(&query, &view),
            "{source} must not be OG-expressible"
        );
        let printed = query_print(&query, &view, PrintDialect::Og, false);
        assert!(
            matches!(&printed, Err(d) if d.kind == DiagnosticKind::NotApplicable),
            "{source} printed as {printed:?}"
        );
    }
}

/// mldoc's macro grammar has a leading-page-reference argument alternative:
/// an argument that STARTS with `[[` and carries anything after it is read
/// back as plain text, not a macro. Measured on mldoc 1.5.7 and lsdoc, in
/// Markdown and Org: `{{query [[a]]}}` is a macro, `{{query [[a]] X}}` is
/// not, for a view directive and an options map alike.
///
/// So the printer wraps such a form in a single-child `and`, which OG's own
/// `simplify-query` collapses — the same query, and readable. Refusing here
/// instead would take away a form the author can legitimately write.
#[test]
fn a_page_ref_form_stays_readable_when_anything_follows_it() {
    for (source, expected) in [
        ("[[a]] (sort-by page asc)", "(and [[a]]) (sort-by page asc)"),
        ("[[a]] {:title \"T\"}", "(and [[a]]) {:title \"T\"}"),
        (
            "[[a]] (sort-by page asc) {:title \"T\"}",
            "(and [[a]]) (sort-by page asc) {:title \"T\"}",
        ),
    ] {
        let (query, view) = macro_query(source);
        let printed = query_print(&query, &view, PrintDialect::Og, false)
            .unwrap_or_else(|d| panic!("{source} refused: {d:?}"));
        assert_eq!(printed, expected);
        let (again, _) = macro_query(&printed);
        assert_eq!(again.normalized(), query.normalized(), "{source}");
    }
}

/// The wrap is NOT applied when nothing follows the reference: a bare
/// `{{query [[a]]}}` is already a macro, and widening the rewrite would
/// churn every such block on its next save.
#[test]
fn a_bare_page_ref_form_is_left_exactly_as_og_writes_it() {
    let (query, view) = macro_query("[[a]]");
    let printed = query_print(&query, &view, PrintDialect::Og, false).expect("printable");
    assert_eq!(printed, "[[a]]");
}

#[test]
fn the_og_printer_re_emits_the_view_and_the_options_map_verbatim() {
    let (query, view) = og("(task TODO) (sort-by page asc) {:title \"T\"}");
    let printed = query_print(&query, &view, PrintDialect::Og, false).expect("printable");
    assert_eq!(printed, "(task TODO) (sort-by page asc) {:title \"T\"}");
}

/// **Directive migration (§4.3, Q15, P2).** `aggregate` and `group-by` have
/// no OG reader worth preserving — Logseq ignores both — and Tine now keeps
/// them in `tine.col-aggregates::` / `tine.group-by::`, which the reader's
/// precedence merge already consumes. So the OG printer must NOT re-emit
/// them: a block that stays `{{query}}` would otherwise carry the same view
/// twice, and the copy in the text would silently outlive a removal made in
/// the builder. `sort-by` and `sample` stay in the text (Q15).
#[test]
fn the_og_printer_leaves_aggregates_and_group_by_out_of_the_text() {
    let (query, mut view) = og("(task TODO) (sort-by page asc) (sample 5)");
    view.aggregates = vec![
        (Field::new(""), AggFn::Count),
        (Field::new("hours"), AggFn::Sum),
    ];
    view.group_by = Some(Field::new("status"));
    assert!(
        og_expressible(&query, &view),
        "aggregates and a group-by do not make a query inexpressible"
    );
    let printed = query_print(&query, &view, PrintDialect::Og, false).expect("printable");
    assert_eq!(printed, "(task TODO) (sort-by page asc) (sample 5)");
    assert!(!printed.contains("aggregate"), "printed as {printed}");
    assert!(!printed.contains("group-by"), "printed as {printed}");
}

/// **The builder's typed operators are IR the engine already reads back
/// (SPEC §7.4, §9 P2 "typed operators"; T2).**
///
/// `operatorsFor` in `src/query/queryBuilder.ts` maps a registry type to a
/// comparison family and constructs the matching `Value`. It chooses among
/// `CmpOp`s that already exist — but "already exists in the enum" is not the
/// same as "prints and parses back". This pins the second: every
/// `(op, operand)` pair that helper can emit, on the property-value shape it
/// emits it in, survives `query_print(tql_macro)` + a re-parse unchanged.
/// A pair that did not would be a builder writing chips the next open
/// silently rereads as something else.
#[test]
fn every_typed_property_operator_the_builder_offers_round_trips() {
    let key = || {
        Filter::leaf(Leaf::Attr {
            attr: Attr::Key,
            op: CmpOp::Eq,
            value: Value::text("cost"),
        })
    };
    let cases: Vec<(CmpOp, Value)> = vec![
        // number
        (CmpOp::Eq, Value::Number { number: 100.0 }),
        (CmpOp::NotEq, Value::Number { number: 100.0 }),
        (CmpOp::Lt, Value::Number { number: 100.0 }),
        (CmpOp::Le, Value::Number { number: 100.0 }),
        (CmpOp::Gt, Value::Number { number: 100.0 }),
        (CmpOp::Ge, Value::Number { number: 100.0 }),
        // date (the operand is the unresolved literal, A6)
        (
            CmpOp::Eq,
            Value::Date {
                literal: "today".to_string(),
            },
        ),
        (
            CmpOp::Lt,
            Value::Date {
                literal: "2026-01-01".to_string(),
            },
        ),
        (
            CmpOp::Gt,
            Value::Date {
                literal: "-30d".to_string(),
            },
        ),
        (
            CmpOp::Between,
            Value::List {
                items: vec![
                    Value::Date {
                        literal: "today".to_string(),
                    },
                    Value::Date {
                        literal: "+7d".to_string(),
                    },
                ],
            },
        ),
        // checkbox
        (CmpOp::Eq, Value::Bool { value: true }),
        (CmpOp::NotEq, Value::Bool { value: false }),
        // text and ref
        (CmpOp::Eq, Value::text("book")),
        (CmpOp::NotEq, Value::text("book")),
        (CmpOp::Like, Value::text("%50\\%%")),
        (CmpOp::StartsWith, Value::text("Proj")),
    ];
    for (op, value) in cases {
        let filter = Filter::leaf(Leaf::Rel {
            rel: Rel::Props,
            quant: Quant::Any,
            pred: Box::new(Filter::And {
                items: vec![
                    key(),
                    Filter::leaf(Leaf::Attr {
                        attr: Attr::Value,
                        op,
                        value: value.clone(),
                    }),
                ],
            }),
        });
        let query = Query {
            anchor: Anchor::Block,
            filter,
            diagnostics: Vec::new(),
            source: Source::Builder,
        };
        let view = ViewSettings::default();
        let printed = query_print(&query, &view, PrintDialect::TqlMacro, false)
            .unwrap_or_else(|d| panic!("{op:?} {value:?} refused: {d:?}"));
        let (again, _) = crate::parse_query_input(
            &printed,
            crate::QueryInput::MacroTql,
            JournalDate::from_ordinal(20260904),
            &(),
        );
        assert!(
            !again.is_invalid(),
            "{printed} did not parse: {:?}",
            again.diagnostics
        );
        assert_eq!(
            again.normalized().filter,
            query.normalized().filter,
            "{op:?} {value:?} printed as {printed}"
        );
    }
}

#[test]
fn a_quoted_value_survives_the_og_escaping() {
    let (query, view) = og("(property note \"a \\\"b\\\" c\")");
    let printed = query_print(&query, &view, PrintDialect::Og, false).expect("printable");
    let (again, _) = og(&printed);
    assert_eq!(again.normalized(), query.normalized());
}

/// Rule 3 (og 14 Q2 Reader B): the printer's bare-or-`[[ ]]` choice is the
/// resolver's grammar. `-7D` (uppercase unit) does not resolve, so it is not
/// printed as a bare date; a `yyyy_MM_dd` stem resolves, so it is.
#[test]
fn the_og_printer_writes_bare_exactly_the_tokens_the_resolver_reads() {
    let today = JournalDate::from_ordinal(20260904);
    for (source, expected) in [
        ("(between 2026_01_05 today)", "(between 2026_01_05 today)"),
        ("(between [[-7D]] today)", "(between [[-7D]] today)"),
        ("(between -7d NOW)", "(between -7d NOW)"),
    ] {
        let (query, view) = og(source);
        assert!(!query.is_invalid(), "{source}: {:?}", query.diagnostics);
        let printed = print_og(&query, &view, false).expect(source);
        assert_eq!(printed, expected, "{source}");
        let Some(literal) = printed.split_whitespace().nth(1) else {
            panic!("{printed}")
        };
        let bare = !literal.starts_with("[[");
        assert_eq!(
            bare,
            crate::resolve_date_token(
                literal.trim_matches(['[', ']']),
                today,
                &JournalFormat::default()
            )
            .is_some(),
            "{literal}: printed bare iff it resolves"
        );
    }
}

/// A small deterministic generator over the TQL grammar (xorshift, fixed
/// seed), so the round-trip property is checked over COMPOSITIONS — compound
/// atom tests under every quantifier, `not`/`and`/`or` at every depth, page
/// hops — not over a hand-picked list. A printer that drops a quantifier or a
/// parenthesis rewrites a saved query to a different meaning when the sheet
/// reprints it (I-4); this is the class check for that.
struct TqlGen(u64);

impl TqlGen {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn pick<'a>(&mut self, options: &[&'a str]) -> &'a str {
        options[(self.next() % options.len() as u64) as usize]
    }
    fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }
    fn combine(&mut self, depth: u32, leaf: &mut dyn FnMut(&mut Self, u32) -> String) -> String {
        if depth == 0 || self.chance(35) {
            return leaf(self, depth);
        }
        match self.next() % 5 {
            0 => format!("not {}", self.combine(depth - 1, leaf)),
            1 => format!(
                "{} and {}",
                self.combine(depth - 1, leaf),
                self.combine(depth - 1, leaf)
            ),
            2 => format!(
                "{} or {}",
                self.combine(depth - 1, leaf),
                self.combine(depth - 1, leaf)
            ),
            3 => format!("({})", self.combine(depth - 1, leaf)),
            _ => format!(
                "not ({} and {})",
                self.combine(depth - 1, leaf),
                self.combine(depth - 1, leaf)
            ),
        }
    }
    fn atom_test(&mut self, depth: u32) -> String {
        self.combine(depth, &mut |g, _| {
            g.pick(&[
                "value > 1",
                "value < 5",
                "value = 'a'",
                "value != 'b'",
                "value in ('a', 'b')",
                "value not in ('c')",
                "value between 1 and 5",
                "value like 'a%'",
                "value = ''",
                "true",
            ])
            .to_string()
        })
    }
    fn block(&mut self, depth: u32) -> String {
        self.combine(depth, &mut |g, depth| match g.next() % 6 {
            0 | 1 => g
                .pick(&[
                    "#x",
                    "[[a]]",
                    "task = 'TODO'",
                    "priority = 'A'",
                    "content like '%foo%'",
                    "scheduled is not null",
                    "page.name = 'Home'",
                    "page.journal = true",
                    "tag('t')",
                    "page_tag('w')",
                    "prop('k') = 'v'",
                    "prop('k') > 3",
                    "prop('k') in ('a', 'b')",
                    "prop('k') is null",
                    "prop('k') is not null",
                    "prop('k') = ''",
                    "prop('k') between 1 and 5",
                    "page_prop('s') = 'p'",
                    "page_prop('s') is null",
                ])
                .to_string(),
            2 | 3 => {
                let quant = g.pick(&["any", "every", "none"]);
                let over = g.pick(&["prop('k')", "page_prop('s')"]);
                let test = g.atom_test(depth.min(3));
                format!("{quant}({over}, {test})")
            }
            4 => {
                let quant = g.pick(&["any", "every", "none"]);
                format!(
                    "{quant}(children, {})",
                    g.block(depth.saturating_sub(1).min(2))
                )
            }
            _ => format!("off({})", g.block(depth.saturating_sub(1).min(2))),
        })
    }
}

/// Repeated disabling has one persisted representation (see
/// `repeated_off_collapses_without_flattening_its_authored_group`); every
/// other difference between the parsed and the reprinted tree is a defect.
fn collapse_repeated_off(filter: &Filter) -> Filter {
    match filter {
        Filter::Off { inner } => {
            let mut inner = inner.as_ref();
            while let Filter::Off { inner: deeper } = inner {
                inner = deeper;
            }
            Filter::off(collapse_repeated_off(inner))
        }
        Filter::Not { inner } => Filter::not(collapse_repeated_off(inner)),
        Filter::And { items } => Filter::and(items.iter().map(collapse_repeated_off).collect()),
        Filter::Or { items } => Filter::or(items.iter().map(collapse_repeated_off).collect()),
        Filter::Leaf {
            leaf: Leaf::Rel { rel, quant, pred },
        } => Filter::rel(*rel, *quant, collapse_repeated_off(pred)),
        // Where a refused condition stood is no part of the query.
        Filter::Raw { text, kind, .. } => Filter::raw(text, *kind),
        other => other.clone(),
    }
}

#[test]
fn generated_tql_round_trips_exactly_through_both_printers() {
    let mut generator = TqlGen(0x9E37_79B9_7F4A_7C15);
    let mut checked = 0usize;
    let mut failures = Vec::new();
    for _ in 0..4000 {
        let source = generator.block(4);
        let query = tql(&source);
        if query.is_invalid() {
            continue;
        }
        checked += 1;
        let expected = collapse_repeated_off(&query.filter);
        let pane = print_tql(&query);
        let again = tql(&pane);
        if collapse_repeated_off(&again.filter) != expected {
            failures.push(format!("pane: {source:?} → {pane:?}"));
        }
        match query_print(
            &query,
            &ViewSettings::default(),
            PrintDialect::TqlMacro,
            false,
        ) {
            Ok(persisted) => {
                if collapse_repeated_off(&tql(&persisted).filter) != expected {
                    failures.push(format!("macro: {source:?} → {persisted:?}"));
                }
            }
            // The macro form is re-spelled until the document parser reads it
            // back (`guard_page_ref_arguments`), so no generated query may be
            // refused: a refusal here is a shape the printer cannot say.
            Err(refusal) => {
                failures.push(format!("refused: {source:?} → {}", refusal.message));
            }
        }
    }
    assert!(
        checked > 2000,
        "the generator produced too few valid queries: {checked}"
    );
    assert!(
        failures.is_empty(),
        "{} of {checked} generated queries changed on reprint; first few:\n{}",
        failures.len(),
        failures
            .iter()
            .take(12)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

#[test]
fn a_compound_property_test_keeps_its_quantifier_and_grouping() {
    for source in [
        "any(prop('k'), value > 1 and value < 5)",
        "any(prop('k'), not value = 'a')",
        "any(prop('k'), value = 'a' or value = 'b')",
        "every(prop('k'), not value > 1 and value < 5)",
        "every(prop('k'), not (value > 1 and value < 5))",
        "none(page_prop('s'), (value = 'a' or value = 'b') and value != 'c')",
        "every(prop('k'), not (value between 1 and 5))",
        "any(prop('k'), not (value in ('a', 'b')))",
        "any(prop('k'), value = '')",
        "any(prop('k'), value is not null)",
        "every(children, any(page_prop('s'), true))",
    ] {
        round_trips_exactly(source);
    }
}

/// GH-less og follow-up (C3T): a page-reference operand right after a comma
/// made the persisted macro unreadable (`[[a]])` is not a macro argument), so
/// saving the query was refused. The macro form now spells the operand in
/// parentheses; the pane and the filter are unchanged.
#[test]
fn a_page_reference_operand_prints_into_a_macro_the_parser_reads_back() {
    for source in [
        "any(children, [[a]])",
        "none(children, [[a]] or prop('k') = 'v')",
        "every(children, not any(children, [[a]]))",
        "any(children, [[a]] and any(children, [[b]]))",
        "not (any(children, [[x y]]) and tag('t'))",
    ] {
        let query = tql(source);
        assert!(!query.is_invalid(), "{source}");
        let persisted = query_print(
            &query,
            &ViewSettings::default(),
            PrintDialect::TqlMacro,
            false,
        )
        .unwrap_or_else(|d| panic!("{source} was refused: {}", d.message));
        assert!(persisted.starts_with("@block and "), "{persisted}");
        assert_eq!(
            tql(&persisted).filter,
            query.filter,
            "{source} → {persisted}"
        );
        assert!(
            !print_tql(&query).contains("([["),
            "the pane text keeps the plain spelling: {}",
            print_tql(&query)
        );
    }
    // Text inside a string literal is the user's value: it is copied verbatim,
    // never re-spelled, so a literal `, [[` stays a refusal — loud, and the
    // only shape left that the macro form cannot say.
    let query = tql("content like '%a, [[b]]%'");
    let refused = query_print(
        &query,
        &ViewSettings::default(),
        PrintDialect::TqlMacro,
        false,
    )
    .expect_err("a `, [[` inside a string cannot be a macro argument");
    assert!(
        refused.message.contains("does not read this back"),
        "{}",
        refused.message
    );
    let query = tql("content like '%a b%' and any(children, [[c]])");
    let persisted = query_print(
        &query,
        &ViewSettings::default(),
        PrintDialect::TqlMacro,
        false,
    )
    .expect("a string without a comma is untouched");
    assert!(
        persisted.contains("'%a b%'") && persisted.contains("([[c]])"),
        "{persisted}"
    );
}

/// #615 / #619: the builder's "Find: blocks" on an empty query. The OG dialect
/// prints `{{query }}`, which OG's `blocks?` rule reads back as PAGES, so the
/// choice vanished. An anchor the OG form cannot carry is not OG-expressible
/// (it is saved as `{{tine-query}}`, which does carry it).
#[test]
fn an_anchor_the_og_form_would_lose_is_not_og_expressible() {
    let view = ViewSettings::default();
    let blocks = tql("@block");
    assert_eq!(blocks.anchor, Anchor::Block);
    assert!(
        !og_expressible(&blocks, &view),
        "empty block-anchored query reads back as pages in OG"
    );
    let tine = query_print(&blocks, &view, PrintDialect::TqlMacro, false).unwrap();
    let (reread, _) = parse_query_text(&tine, crate::QueryDialect::Tql, JournalDate::today());
    assert_eq!(reread.anchor, Anchor::Block, "{tine:?}");
    // The empty PAGE query and every ordinary form stay OG-expressible.
    assert!(og_expressible(&tql("@page"), &view));
    let todo = parse_query_text("(task TODO)", crate::QueryDialect::Og, JournalDate::today()).0;
    assert!(og_expressible(&todo, &view));
}

/// The 19 OG leaf forms the generated print/parse probe combines (audit
/// 2026-10-02, finding 2): every OG simple-query head plus the view directives.
const GENERATED_LEAVES: [&str; 19] = [
    "[[Alpha]]",
    "\"needle\"",
    "(property status Target)",
    "(property rank)",
    "(task TODO)",
    "(task TODO DOING)",
    "(priority A)",
    "(page Home)",
    "(page-property status Target)",
    "(page-property status)",
    "(page-tags Target)",
    "(all-page-tags)",
    "(namespace Project)",
    "(between -7d today)",
    "(between scheduled today +7d)",
    "(between deadline today +7d)",
    "(journal)",
    "(sort-by rank desc)",
    "(sample 5)",
];

/// What printing then re-parsing a generated form did.
#[derive(Debug, PartialEq, Eq)]
enum GeneratedOutcome {
    /// The source does not parse as a valid query (not a print question).
    Invalid,
    /// The printer refused: safe, the builder saves it in TQL instead.
    Refused,
    /// Printed and read back as the same normalized query and view.
    Same,
    /// Printed and read back as a DIFFERENT query or view: a meaning change.
    Changed(String),
}

fn generated_outcome(source: &str) -> GeneratedOutcome {
    let (query, view) = og(source);
    if query.is_invalid() {
        return GeneratedOutcome::Invalid;
    }
    let Ok(printed) = query_print(&query, &view, PrintDialect::Og, false) else {
        return GeneratedOutcome::Refused;
    };
    let (again, again_view) = og(&printed);
    if again.normalized() == query.normalized() && again_view == view {
        GeneratedOutcome::Same
    } else {
        GeneratedOutcome::Changed(printed)
    }
}

/// **The permanent form of the audit's 760-input probe (og lane qfix #2).** The
/// 19 leaves, every ordered pair joined by `and` and by `or`, and `not` of each
/// leaf. For every input the OG printer either REFUSES (safe: the builder saves
/// the query in TQL) or prints a form that reads back as the identical
/// normalized query and view. A meaning change on save is the harm: a
/// `page-property` filter that came back as a block `property` filter returned
/// no rows for the same graph.
#[test]
fn generated_og_forms_never_change_meaning_through_print_and_parse() {
    let mut inputs: Vec<String> = GENERATED_LEAVES.iter().map(|s| s.to_string()).collect();
    for left in GENERATED_LEAVES {
        for right in GENERATED_LEAVES {
            for head in ["and", "or"] {
                inputs.push(format!("({head} {left} {right})"));
            }
        }
    }
    for leaf in GENERATED_LEAVES {
        inputs.push(format!("(not {leaf})"));
    }
    assert_eq!(inputs.len(), 760);

    let mut changed = Vec::new();
    let (mut same, mut refused, mut invalid) = (0usize, 0usize, 0usize);
    for source in &inputs {
        match generated_outcome(source) {
            GeneratedOutcome::Same => same += 1,
            GeneratedOutcome::Refused => refused += 1,
            GeneratedOutcome::Invalid => invalid += 1,
            GeneratedOutcome::Changed(printed) => changed.push(format!("{source}  =>  {printed}")),
        }
    }
    assert!(
        changed.is_empty(),
        "{} of 760 generated forms changed meaning on print/parse:\n{}",
        changed.len(),
        changed.join("\n")
    );
    // The probe must exercise printing, not refuse its way to green.
    assert!(
        same >= 500,
        "same={same} refused={refused} invalid={invalid}"
    );
}

/// The audit's repro, pinned by name: under a block anchor a `page-property`
/// leaf prints as `page-property`, never as the block `property` head.
#[test]
fn a_page_property_under_a_block_anchor_prints_as_page_property() {
    for (source, printed) in [
        (
            "(and (task TODO) (page-property status Target))",
            "(and (task TODO) (page-property status Target))",
        ),
        (
            "(and (task TODO) (page-property status))",
            "(and (task TODO) (page-property status))",
        ),
    ] {
        let (query, view) = og(source);
        assert_eq!(
            query_print(&query, &view, PrintDialect::Og, false).as_deref(),
            Ok(printed)
        );
    }
}

/// GH #619 item 3: the wide journal range the builder writes for "In a journal
/// page" parses to the journal-day `between` through the page, resolves to a
/// range that contains every journal date, and prints back as the same OG text.
#[test]
fn the_wide_journal_range_resolves_around_every_journal_date() {
    use crate::resolve_date_token;
    let today = JournalDate::from_ordinal(20261003);
    let fmt = JournalFormat::default();
    let low = resolve_date_token("-2000y", today, &fmt).expect("low bound resolves");
    let high = resolve_date_token("+2000y", today, &fmt).expect("high bound resolves");
    assert!(low < 10_000_000, "before year 1000: {low}");
    assert!(high > 40_000_000, "after year 4000: {high}");
    let (query, _) = og("(between -2000y +2000y)");
    assert!(!query.is_invalid(), "{:?}", query.diagnostics);
    assert_eq!(
        query.filter,
        Filter::Leaf {
            leaf: Leaf::Rel {
                rel: Rel::Page,
                quant: Quant::Any,
                pred: Box::new(Filter::Leaf {
                    leaf: Leaf::Attr {
                        attr: Attr::Day,
                        op: CmpOp::Between,
                        value: Value::List {
                            items: vec![
                                Value::Date {
                                    literal: "-2000y".into()
                                },
                                Value::Date {
                                    literal: "+2000y".into()
                                },
                            ],
                        },
                    },
                }),
            },
        }
    );
}

#[test]
fn the_printer_spells_every_attribute_with_the_one_ir_spelling() {
    let page_rows = [
        Attr::Name,
        Attr::Journal,
        Attr::Day,
        Attr::Namespace,
        Attr::UsedAsTag,
    ];
    for attr in [
        Attr::Content,
        Attr::Task,
        Attr::Priority,
        Attr::Scheduled,
        Attr::Deadline,
        Attr::CreatedAt,
        Attr::LastModifiedAt,
        Attr::Name,
        Attr::Journal,
        Attr::Day,
        Attr::Namespace,
        Attr::UsedAsTag,
        Attr::Key,
        Attr::Value,
        Attr::AtomCount,
    ] {
        assert_eq!(tql_attr_name(attr, false), attr.tql_name());
        let through_page = tql_attr_name(attr, true);
        if page_rows.contains(&attr) {
            assert_eq!(through_page, format!("page.{}", attr.tql_name()));
        } else {
            assert_eq!(through_page, attr.tql_name());
        }
    }
}

#[test]
fn the_print_dialect_wire_names_are_the_query_print_command_values() {
    for (dialect, wire) in [
        (PrintDialect::Og, "og"),
        (PrintDialect::Tql, "tql"),
        (PrintDialect::TqlMacro, "tql_macro"),
        (PrintDialect::AdvancedMacro, "advanced_macro"),
    ] {
        assert_eq!(
            serde_json::to_string(&dialect).unwrap(),
            format!("\"{wire}\"")
        );
        assert_eq!(
            serde_json::from_str::<PrintDialect>(&format!("\"{wire}\"")).unwrap(),
            dialect
        );
    }
}

/// GH #422, D-18: a bare `(task)` / `(priority)` prints back to OG exactly as
/// written (it is kept in the tree), while a crossing to Tine's dialect leaves
/// it out — TQL reads `task in ()` literally as an empty set, so printing it
/// would turn "no condition" into "nothing". Disabled subtrees stay (I-4).
/// A TQL source's own `task in ()` is Tine's and prints unchanged.
#[test]
fn a_dropped_bare_clause_round_trips_in_og_and_is_left_out_of_tql() {
    for (form, tql_text) in [
        ("(task)", "@block"),
        ("(and (task) [[x]])", "@block and [[x]]"),
        ("(or (priority) [[x]])", "@block and [[x]]"),
        ("(and [[x]] (not (task)))", "@block and [[x]]"),
    ] {
        let (query, view) = og(form);
        assert!(og_expressible(&query, &view), "{form}");
        assert_eq!(
            query_print(&query, &view, PrintDialect::Og, false).unwrap(),
            form,
            "the OG text is kept as written"
        );
        assert_eq!(
            query_print(&query, &view, PrintDialect::TqlMacro, false).unwrap(),
            tql_text,
            "{form}"
        );
        let pane = query_print(&query, &view, PrintDialect::Tql, false).unwrap();
        assert!(!pane.contains("in ()"), "{form}: {pane}");
    }
    let mut disabled = og("(and (task) [[x]])").0;
    let Filter::And { items } = &mut disabled.filter else {
        panic!("expected siblings")
    };
    items[1] = Filter::off(items[1].clone());
    let printed = query_print(
        &disabled,
        &ViewSettings::default(),
        PrintDialect::TqlMacro,
        false,
    )
    .unwrap();
    assert!(printed.contains("off("), "{printed}");
    assert!(!printed.contains("in ()"), "{printed}");
    let own = tql("@block and task in ()");
    assert!(own.filter.is_dropped_clause());
    assert_eq!(
        query_print(
            &own,
            &ViewSettings::default(),
            PrintDialect::TqlMacro,
            false
        )
        .unwrap(),
        "@block and task in ()"
    );
    assert_eq!(
        own.evaluable_filter(),
        own.filter,
        "Tine's dialect reads it literally"
    );
}

/// GH #619 c6: Pages and blocks reads the other family by printing the block
/// query under `@page`. A `page.` hop from a block row is the page row itself
/// there (`og::rebase_to_page`), so it prints as the bare page attribute:
/// `@page` accepts `name`, never `page.name` (SPEC §5 attribute table).
#[test]
fn a_page_hop_prints_as_the_page_row_itself_at_page() {
    for (block, page) in [
        (
            "prop('task') is not null and page.name = 'QueriesPagesAndBlock'",
            "@page and prop('task') is not null and name = 'QueriesPagesAndBlock'",
        ),
        (
            "page.name like 'proj/%' or page.journal = true",
            "@page and name like 'proj/%' or journal = true",
        ),
        (
            "page_prop('type') = 'book'",
            "@page and prop('type') = 'book'",
        ),
    ] {
        let mut query = tql(block);
        assert!(!query.is_invalid(), "{block}: {:?}", query.diagnostics);
        query.anchor = Anchor::Page;
        let printed = print_tql(&query);
        assert_eq!(printed, page, "{block}");
        let again = tql(&printed);
        assert!(!again.is_invalid(), "{printed}: {:?}", again.diagnostics);
        let mut macro_form = query.clone();
        macro_form.source = Source::Builder;
        let saved = query_print(
            &macro_form,
            &ViewSettings::default(),
            PrintDialect::TqlMacro,
            false,
        )
        .unwrap();
        assert!(saved.contains(page), "{block} (macro): {saved}");
    }
}

/// A part of a `{{query}}` Tine cannot read is kept as written when another
/// part changes, whatever the part is, and never reads as an empty list.
#[test]
fn a_part_that_cannot_be_read_survives_an_edit_of_another_part_byte_for_byte() {
    let mut parts: Vec<String> = Vec::new();
    for list in [
        "[2026Plan Old]",
        "[2024-01-01  Old]",
        "#{Old Old}",
        "[a (b)]",
        "[1.2.3, \"x y\"]",
    ] {
        parts.extend(["task", "priority", "page-tags"].map(|head| format!("({head} {list})")));
    }
    parts.extend(
        [
            "(unknown-head  \"a  b\" [[C]])",
            "(between -7d)",
            "(property)",
            "(namespace)",
            "(page)",
            "(page-property)",
            "(not (task [2026Plan]))",
            "(all-page-tags x)",
            "(sample oops)",
            "(sample)",
            "(sample -3)",
            "(sample 1.5)",
            "(sample 99999999999)",
        ]
        .map(String::from),
    );
    let format = JournalFormat::default();
    let day = JournalDate::from_ordinal(20261224);
    let (mut lost, mut driven) = (Vec::new(), 0);
    for part in &parts {
        for (written, edited) in [
            (
                format!("(and {part} (task TODO))"),
                format!("(and {part} (task DOING))"),
            ),
            (
                format!("(and (task TODO) {part})"),
                format!("(and (task DOING) {part})"),
            ),
            (
                format!("(or (task TODO) (and {part} [[P]]))"),
                format!("(or (task DOING) (and {part} [[P]]))"),
            ),
        ] {
            let (mut query, view) = crate::og::parse_og(&written, day, &format);
            if !format!("{:?}", query.filter).contains("Raw") {
                assert!(!part.starts_with("(sample"), "{written}: dropped");
                continue; // Read whole: the ordinary printer's tests cover it.
            }
            driven += 1;
            let doing = crate::og::parse_og("(task DOING)", day, &format).0.filter;
            let (Filter::And { items } | Filter::Or { items }) = &mut query.filter else {
                panic!("{written}: {:?}", query.filter);
            };
            let task = |f: &Filter| crate::og::parse_og("(task TODO)", day, &format).0.filter == *f;
            let at = items
                .iter()
                .position(task)
                .unwrap_or_else(|| panic!("{written}: {items:?}"));
            items[at] = doing;
            let printed = super::print_og(&query, &view, false, &format);
            if printed.as_deref().ok() != Some(edited.as_str()) {
                lost.push(format!("{written} -> {printed:?}"));
            }
        }
    }
    assert!(driven > 40, "{driven} unread parts");
    assert!(lost.is_empty(), "{}", lost.join("\n"));
}

/// A sample Tine cannot read limits nothing, as in Logseq: the rest still runs.
#[test]
fn an_unreadable_sample_does_not_stop_the_query() {
    let format = JournalFormat::default();
    let day = JournalDate::from_ordinal(20261224);
    let read = |text: &str| crate::og::parse_og(text, day, &format);
    let task = read("(task TODO)").0.evaluable_filter();
    for written in [
        "(and (task TODO) (sample oops))",
        "(task TODO) (sample oops)",
        "(and (task TODO) (SAMPLE oops))",
        "(task TODO) (Sample)",
        "(task TODO) (sample oops",
    ] {
        let (query, view) = read(written);
        assert!(!query.is_invalid(), "{written}: {:?}", query.diagnostics);
        assert_eq!(view.sample, None);
        let found = query.evaluable_filter();
        assert!(
            found == task || found == Filter::and(vec![task.clone()]),
            "{found:?}"
        );
    }
    assert_eq!(read("(sample oops)").0.evaluable_filter(), Filter::False);
    for count in [
        "(and (task TODO) (sample 3))",
        "(and (task TODO) (SAMPLE 3))",
    ] {
        assert_eq!(read(count).1.sample, Some(3));
    }
    // Anything else is no count: the query says what does not parse, and does not run.
    for broken in [
        "(sample 2 extra)",
        "(Sample 2 extra)",
        "(sample oops extra)",
        "(sample (task DONE))",
        "(sample ())",
        ") sample",
        ") (sample oops)",
    ] {
        for written in [
            format!("(task TODO) {broken}"),
            format!("{broken} (task TODO)"),
        ] {
            assert!(read(&written).0.is_invalid(), "{written}");
        }
    }
    for open in [
        "(sample 2 extra",
        "(SAMPLE 2 extra",
        "(sample oops extra",
        "(sample \"2\" \"extra\"",
    ] {
        assert!(
            read(&format!("(task TODO) {open}")).0.is_invalid(),
            "{open}"
        );
    }
}

/// A form that is refused sets nothing: the view keeps what the readable ones said.
#[test]
fn a_refused_directive_leaves_the_view_as_it_was() {
    let format = JournalFormat::default();
    let day = JournalDate::from_ordinal(20261224);
    let view = |text: &str| crate::og::parse_og(text, day, &format).1;
    let kept = "(sample 5) (sort-by page asc) (group-by page) (aggregate sum cost)";
    for refused in [
        "(sample 2 extra)",
        "(sort-by name desc extra)",
        "(group-by name extra)",
        "(aggregate avg name extra)",
    ] {
        assert_eq!(view(&format!("{kept} {refused}")), view(kept), "{refused}");
    }
}

/// Whatever a page or a string is called, the printed query is read back as
/// the same query, from the text pane and from a saved macro.
#[test]
fn any_name_and_any_string_read_back_as_the_same_query() {
    const PARTS: [&str; 24] = [
        "a",
        "Martin's",
        "\"q\"",
        "@John",
        "@",
        "-7d",
        " +3m",
        " -- ",
        "--",
        "[",
        "]",
        "[[",
        "]]",
        "(",
        ")",
        "{",
        ",",
        "#",
        "/*",
        "\\",
        " ",
        "\u{e9}\u{4e2d}",
        ".",
        "'",
    ];
    let mut seed = 0x2545_F491_u64;
    let mut pick = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let mut saved = 0;
    for round in 0..4000 {
        let mut word = |breaks: bool| {
            let mut word: String = (0..1 + pick(4)).map(|_| PARTS[pick(PARTS.len())]).collect();
            if breaks && pick(12) == 0 {
                word.push_str("\n-- x");
            }
            word + "z"
        };
        let filter = Filter::or(vec![
            Filter::page_ref(word(false)),
            Filter::off(Filter::attr(
                Attr::Content,
                CmpOp::Eq,
                Value::text(word(true)),
            )),
            Filter::rel(Rel::Children, Quant::Any, Filter::page_ref(word(false))),
            Filter::off(Filter::page_ref(word(false))),
            Filter::attr(Attr::Content, CmpOp::Eq, Value::text(word(true))),
        ]);
        let query = Query {
            anchor: Anchor::Block,
            filter,
            diagnostics: Vec::new(),
            source: Source::Builder,
        };
        let pane = print_tql(&query);
        let again = tql(&pane);
        assert!(
            again.diagnostics.is_empty(),
            "{pane}: {:?}",
            again.diagnostics
        );
        assert_eq!(again.filter, query.filter, "{pane}");
        // Some text cannot stand in a macro; that is refused, never misread.
        let view = ViewSettings::default();
        let Ok(argument) = query_print(&query, &view, PrintDialect::TqlMacro, false) else {
            continue;
        };
        saved += 1;
        let raw = format!("x {{{{tine-query {argument} {{:limit 5}}}}}} it's");
        let extent = crate::query_macro_extent(&raw).unwrap_or_else(|| panic!("{raw}"));
        assert_eq!(extent.end, raw.len() - 5, "{raw}");
        let (again, _) = crate::parse_query_input(
            &extent.argument,
            crate::QueryInput::MacroTql,
            JournalDate::from_ordinal(20260904),
            &(),
        );
        assert_eq!(again.filter, query.filter, "round {round}: {raw}");
        assert_eq!(again.source.og_options(), "{:limit 5}", "{raw}");
    }
    assert!(saved > 400, "only {saved} queries could be saved");
}
