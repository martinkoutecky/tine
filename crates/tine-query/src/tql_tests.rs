use super::*;
use crate::ir::Leaf;

#[path = "refused_tests.rs"]
mod refused;

fn parse(text: &str) -> Query {
    parse_tql(text, &()).0
}

fn ok(text: &str) -> Filter {
    let query = parse(text);
    assert!(
        !query.is_invalid(),
        "{text} did not parse: {:?}",
        query.diagnostics
    );
    query.filter
}

fn rejected(text: &str) -> Vec<Diagnostic> {
    let query = parse(text);
    assert!(
        query.is_invalid(),
        "{text} was accepted as {:?}",
        query.filter
    );
    query.diagnostics
}

fn content(text: &str) -> Filter {
    Filter::attr(Attr::Content, CmpOp::Like, Value::text(text))
}

fn property(key: &str, quant: Quant, op: CmpOp, value: Value) -> Filter {
    Filter::rel(
        Rel::Props,
        quant,
        Filter::and(vec![
            Filter::attr(Attr::Key, CmpOp::Eq, Value::text(key)),
            Filter::attr(Attr::Value, op, value),
        ]),
    )
}

#[test]
fn b_query_like_prefix_uses_the_matchers_escape_semantics() {
    for (pattern, prefix) in [
        (r"\a%", "a"),
        (r"\é%", "é"),
        (r"a\_%", "a_"),
        (r"a\\%", "a\\"),
    ] {
        assert_eq!(
            ok(&format!("content like '{pattern}'")),
            Filter::attr(Attr::Content, CmpOp::StartsWith, Value::text(prefix))
        );
        assert!(crate::text::like_matches(&format!("{prefix}tail"), pattern));
    }
}

// -- §4.2.2 probe set ---------------------------------------------------

#[test]
fn quantifier_disambiguation_ignores_quoted_text_and_comments() {
    let source = "content = 'any(children, true)' and content = \"every(children, true)\" -- none(children, true)\nor any(children, true)";
    for unchanged in [
        source,
        "content like '%x%' and any /* any in a comment */ (children, true)",
        "content = 'any(children, true)'",
        "content like '%x%' and any(children, true)",
    ] {
        let pre = pre_pass(unchanged);
        assert_eq!(pre.sql, unchanged);
        assert!(pre.problems.is_empty());
        assert!(parse_expr_guarded(unchanged).is_ok(), "{unchanged}");
    }
}

#[test]
fn probe_anchor_alone_is_every_row_of_the_anchor() {
    let query = parse("@block");
    assert_eq!(query.anchor, Anchor::Block);
    assert_eq!(query.filter, Filter::True);
    let query = parse("@page");
    assert_eq!(query.anchor, Anchor::Page);
    assert_eq!(query.filter, Filter::True);
}

#[test]
fn probe_page_anchor_with_one_condition() {
    let query = parse("@page and #x");
    assert_eq!(query.anchor, Anchor::Page);
    assert_eq!(query.filter, Filter::page_ref("x"));
}

#[test]
fn probe_two_refs_conjoined() {
    assert_eq!(
        ok("#x and #y"),
        Filter::and(vec![Filter::page_ref("x"), Filter::page_ref("y")])
    );
}

#[test]
fn unparenthesized_boolean_chains_are_nary_but_parenthesized_groups_survive() {
    let alpha = || content("%alpha%");
    let beta = || content("%beta%");
    let gamma = || content("%gamma%");
    let delta = || content("%delta%");

    assert_eq!(
        ok("off(content like '%alpha%') and content like '%beta%' and content like '%gamma%' and content like '%delta%'"),
        Filter::and(vec![Filter::off(alpha()), beta(), gamma(), delta()]),
    );
    assert_eq!(
        ok("content like '%alpha%' or content like '%beta%' or content like '%gamma%' or content like '%delta%'"),
        Filter::or(vec![alpha(), beta(), gamma(), delta()]),
    );
    assert_eq!(
        ok("content like '%alpha%' and (content like '%beta%' and content like '%gamma%') and content like '%delta%'"),
        Filter::and(vec![
            alpha(),
            Filter::and(vec![beta(), gamma()]),
            delta(),
        ]),
    );
    assert_eq!(
        ok("(content like '%alpha%' or content like '%beta%') or content like '%gamma%' or content like '%delta%'"),
        Filter::or(vec![
            Filter::or(vec![alpha(), beta()]),
            gamma(),
            delta(),
        ]),
    );
}

#[test]
fn quantifier_calls_after_boolean_operators_keep_their_exact_ir() {
    for (name, quant) in [
        ("any", Quant::Any),
        ("every", Quant::Every),
        ("none", Quant::None),
    ] {
        let relation = || Filter::rel(Rel::Children, quant, Filter::page_ref("x"));
        assert_eq!(
            ok(&format!(
                "content like '%before%' and {name}(children, ref('x'))"
            )),
            Filter::and(vec![content("%before%"), relation()]),
            "{name} after and",
        );
        assert_eq!(
            ok(&format!(
                "content like '%before%' or {name}(children, ref('x'))"
            )),
            Filter::or(vec![content("%before%"), relation()]),
            "{name} after or",
        );
    }

    let query = parse(
        "@page and any(blocks, content like '%parent owns%' and any(children, ref('ParentOwn')))",
    );
    assert!(
        !query.is_invalid(),
        "valid nested PageBlocks query: {:?}",
        query.diagnostics
    );
    assert_eq!(query.anchor, Anchor::Page);
    assert_eq!(
        query.filter,
        Filter::rel(
            Rel::Blocks,
            Quant::Any,
            Filter::and(vec![
                content("%parent owns%"),
                Filter::rel(Rel::Children, Quant::Any, Filter::page_ref("ParentOwn")),
            ]),
        )
    );
}

#[test]
fn page_hops_follow_the_current_nested_scope() {
    let page_status = || property("status", Quant::Any, CmpOp::Eq, Value::text("active"));
    let page_name = || Filter::attr(Attr::Name, CmpOp::Eq, Value::text("Projects"));

    // At a page row, both the ordinary and explicit spellings name that
    // current page. Neither gains a Page(Page(...)) hop.
    assert_eq!(ok("@page and prop('status') = 'active'"), page_status());
    assert_eq!(
        ok("@page and page_prop('status') = 'active'"),
        page_status()
    );
    assert_eq!(ok("@page and name = 'Projects'"), page_name());
    assert_eq!(
        ok("@block and page_prop('status') = 'active'"),
        Filter::rel(Rel::Page, Quant::Any, page_status()),
    );
    assert_eq!(
        ok("@block and page.name = 'Projects'"),
        Filter::rel(Rel::Page, Quant::Any, page_name()),
    );

    // `blocks` switches the current row to Block even though the outer
    // anchor remains Page. Explicit page targets must hop back from there.
    assert_eq!(
        ok("@page and any(blocks, page_prop('status') = 'active')"),
        Filter::rel(
            Rel::Blocks,
            Quant::Any,
            Filter::rel(Rel::Page, Quant::Any, page_status()),
        ),
    );
    assert_eq!(
        ok("@page and any(blocks, page.name = 'Projects')"),
        Filter::rel(
            Rel::Blocks,
            Quant::Any,
            Filter::rel(Rel::Page, Quant::Any, page_name()),
        ),
    );

    // An ordinary property inside `blocks` stays on the current block.
    assert_eq!(
        ok("@page and any(blocks, prop('status') = 'active')"),
        Filter::rel(Rel::Blocks, Quant::Any, page_status()),
    );
}

#[test]
fn quantified_page_properties_and_page_tags_use_the_same_current_scope_rule() {
    for (name, quant) in [
        ("any", Quant::Any),
        ("every", Quant::Every),
        ("none", Quant::None),
    ] {
        let expected = property("status", quant, CmpOp::Eq, Value::text("active"));
        assert_eq!(
            ok(&format!(
                "@page and {name}(prop('status'), value = 'active')"
            )),
            expected,
        );
        assert_eq!(
            ok(&format!(
                "@page and any(blocks, {name}(page_prop('status'), value = 'active'))"
            )),
            Filter::rel(
                Rel::Blocks,
                Quant::Any,
                Filter::rel(Rel::Page, Quant::Any, expected),
            ),
        );
    }

    let tag = || property("tags", Quant::Any, CmpOp::Eq, Value::text("work"));
    assert_eq!(ok("@page and page_tag('work')"), tag());
    assert_eq!(
        ok("@block and page_tag('work')"),
        Filter::rel(Rel::Page, Quant::Any, tag()),
    );
    assert_eq!(
        ok("@page and any(blocks, page_tag('work'))"),
        Filter::rel(
            Rel::Blocks,
            Quant::Any,
            Filter::rel(Rel::Page, Quant::Any, tag()),
        ),
    );
}

#[test]
fn p6_flat_boolean_chain_and_nested_current_scope_are_structural() {
    let flat = ok("off(content like '%alpha%') and content like '%beta%' and content like '%gamma%' and content like '%delta%'");
    let Filter::And { items } = flat else {
        panic!("expected And")
    };
    assert_eq!(items.len(), 4, "an unparenthesized chain is four siblings");
    assert!(matches!(items.first(), Some(Filter::Off { .. })));

    let nested = ok("@page and any(blocks, page_prop('status') = 'active')");
    let Filter::Leaf {
        leaf: Leaf::Rel {
            rel: Rel::Blocks,
            pred,
            ..
        },
    } = nested
    else {
        panic!("expected page Blocks relation");
    };
    assert!(matches!(
        pred.as_ref(),
        Filter::Leaf {
            leaf: Leaf::Rel { rel: Rel::Page, .. }
        }
    ));
}

#[test]
fn probe_bracket_ref_keeps_its_spaces() {
    assert_eq!(ok("[[a b]]"), Filter::page_ref("a b"));
}

#[test]
fn probe_bracket_inside_a_literal_is_not_sugar() {
    assert_eq!(
        ok("content like '[[not sugar]]'"),
        Filter::attr(Attr::Content, CmpOp::Like, Value::text("[[not sugar]]"))
    );
}

#[test]
fn probe_ref_in_value_position_compares_by_page_name() {
    assert_eq!(
        ok("prop('k') = [[x]]"),
        Filter::rel(
            Rel::Props,
            Quant::Any,
            Filter::and(vec![
                Filter::attr(Attr::Key, CmpOp::Eq, Value::text("k")),
                Filter::attr(Attr::Value, CmpOp::Eq, Value::text("x")),
            ])
        )
    );
}

#[test]
fn probe_ref_list_in_value_position_compares_by_page_name() {
    assert_eq!(
        ok("prop('k') in (#a, #b)"),
        Filter::rel(
            Rel::Props,
            Quant::Any,
            Filter::and(vec![
                Filter::attr(Attr::Key, CmpOp::Eq, Value::text("k")),
                Filter::attr(
                    Attr::Value,
                    CmpOp::In,
                    Value::List {
                        items: vec![Value::text("a"), Value::text("b")]
                    }
                ),
            ])
        )
    );
}

#[test]
fn probe_between_on_a_date_attribute() {
    assert_eq!(
        ok("scheduled between today and '+7d'"),
        Filter::attr(
            Attr::Scheduled,
            CmpOp::Between,
            Value::List {
                items: vec![Value::date("today"), Value::date("+7d")]
            }
        )
    );
}

#[test]
fn probe_unquoted_relative_date_is_rejected_with_the_quoting_suggestion() {
    let diagnostics = rejected("scheduled between today and -7d");
    assert!(diagnostics.iter().any(|d| d
        .suggestions
        .contains(&"quote relative dates: '-7d'".to_string())));
}

#[test]
fn probe_a_disabled_line_becomes_an_off_operand() {
    assert_eq!(ok("-- #x"), Filter::off(Filter::page_ref("x")));
}

#[test]
fn probe_two_runs_separated_by_a_bare_dash_line_stay_two_nodes() {
    let filter = ok("-- #x\n--\n-- and #y");
    assert_eq!(
        filter,
        Filter::and(vec![
            Filter::off(Filter::page_ref("x")),
            Filter::off(Filter::page_ref("y")),
        ])
    );
}

#[test]
fn probe_a_run_inside_a_group_is_an_operand_of_that_group() {
    let filter = ok("#a and (\n#b\n-- or #c\n)");
    assert_eq!(
        filter,
        Filter::and(vec![
            Filter::page_ref("a"),
            Filter::or(vec![
                Filter::page_ref("b"),
                Filter::off(Filter::page_ref("c")),
            ]),
        ])
    );
}

#[test]
fn probe_a_dash_line_inside_a_multiline_literal_is_not_a_run() {
    let filter = ok("content like 'a\n-- b\nc'");
    assert_eq!(
        filter,
        Filter::attr(Attr::Content, CmpOp::Like, Value::text("a\n-- b\nc"))
    );
}

#[test]
fn probe_off_written_by_hand() {
    assert_eq!(ok("off(#x)"), Filter::off(Filter::page_ref("x")));
}

#[test]
fn probe_property_presence_and_blankness() {
    assert_eq!(
        ok("prop('k') is null"),
        Filter::rel(
            Rel::Props,
            Quant::None,
            Filter::attr(Attr::Key, CmpOp::Eq, Value::text("k"))
        )
    );
    assert_eq!(
        ok("prop('k') is not null"),
        Filter::rel(
            Rel::Props,
            Quant::Any,
            Filter::attr(Attr::Key, CmpOp::Eq, Value::text("k"))
        )
    );
    assert_eq!(
        ok("prop('k') = ''"),
        Filter::rel(
            Rel::Props,
            Quant::Any,
            Filter::and(vec![
                Filter::attr(Attr::Key, CmpOp::Eq, Value::text("k")),
                Filter::attr(Attr::AtomCount, CmpOp::Eq, Value::Number { number: 0.0 }),
            ])
        )
    );
}

#[test]
fn probe_every_over_property_atoms() {
    assert_eq!(
        ok("every(prop('k'), value > 3)"),
        Filter::rel(
            Rel::Props,
            Quant::Every,
            Filter::and(vec![
                Filter::attr(Attr::Key, CmpOp::Eq, Value::text("k")),
                Filter::attr(Attr::Value, CmpOp::Gt, Value::Number { number: 3.0 }),
            ])
        )
    );
}

#[test]
fn probe_content_like_is_a_like_leaf() {
    assert_eq!(
        ok("content like '%foo%'"),
        Filter::attr(Attr::Content, CmpOp::Like, Value::text("%foo%"))
    );
}

#[test]
fn probe_trailing_percent_is_starts_with() {
    assert_eq!(
        ok("page.name like 'proj/%'"),
        Filter::rel(
            Rel::Page,
            Quant::Any,
            Filter::attr(Attr::Name, CmpOp::StartsWith, Value::text("proj/"))
        )
    );
}

#[test]
fn probe_trailing_statement_is_rejected() {
    rejected("content = 'x' DROP TABLE blocks");
}

#[test]
fn probe_subquery_is_rejected() {
    rejected("prop('k') in (select 1)");
}

// -- vocabulary ---------------------------------------------------------

#[test]
fn an_unknown_identifier_is_named_and_never_rewritten() {
    let diagnostics = rejected("frobnicate = 'x'");
    assert!(diagnostics
        .iter()
        .any(|d| d.kind == DiagnosticKind::UnknownIdent));
    // Against no registry there is nothing to suggest, and a guess is not
    // a suggestion: the list is empty rather than invented.
    assert!(diagnostics.iter().all(|d| d.suggestions.is_empty()));
    // The filter is refused either way -- a suggestion never rewrites.
    let query = parse("frobnicate = 'x'");
    assert_eq!(retained_raw(&query.filter).0, "frobnicate = 'x'");
}

#[test]
fn an_unknown_function_is_not_a_condition() {
    assert!(rejected("frobnicate('x')")
        .iter()
        .any(|d| d.kind == DiagnosticKind::UnknownIdent));
}

#[test]
fn an_anchor_in_the_middle_says_where_it_belongs() {
    let diagnostics = rejected("#x and @page");
    assert!(diagnostics
        .iter()
        .any(|d| d.message == "the anchor goes first"));
}

// -- §7.4 / §3.5: the anchor mismatch is its own diagnostic, and the
// author's leaf is RETAINED rather than dropped ------------------------

/// The one enabled `NotApplicable` diagnostic of a query, or a panic.
fn not_applicable_of(query: &Query) -> &Diagnostic {
    query
        .diagnostics
        .iter()
        .find(|d| d.kind == DiagnosticKind::NotApplicable)
        .unwrap_or_else(|| {
            panic!(
                "expected a NotApplicable diagnostic, got {:?}",
                query.diagnostics
            )
        })
}

fn retained_raw(filter: &Filter) -> (&str, DiagnosticKind, Option<Span>) {
    match filter {
        Filter::Raw { text, kind, span } => (text.as_str(), *kind, *span),
        other => panic!("expected a retained Raw leaf, got {other:?}"),
    }
}

/// K4: `like` is checked against the ATTRIBUTE's type (§4.2.3 marks it ✗
/// for dates and checkboxes), not the pattern's. Before K4 the parser
/// passed the pattern's Text type, so `scheduled like '2026%'` was
/// accepted and then silently matched nothing.
#[test]
fn like_on_a_date_or_checkbox_attribute_is_a_syntax_diagnostic() {
    for (source, what) in [
        ("scheduled like '2026%'", "`scheduled`"),
        ("deadline like '%09%'", "`deadline`"),
        ("page.day like '2026%'", "`day`"),
        ("page.journal like 't%'", "`journal`"),
    ] {
        let query = parse(source);
        assert!(
            query.diagnostics.iter().any(|diagnostic| {
                diagnostic.kind == DiagnosticKind::Syntax
                    && diagnostic.message == format!("`like` does not apply to {what}")
            }),
            "{source}: {:?}",
            query.diagnostics
        );
    }
    // The text attributes keep `like`.
    for source in [
        "task like 'DO%'",
        "page.namespace like '%x%'",
        "content like '%x%'",
    ] {
        assert!(parse(source).diagnostics.is_empty(), "{source}");
    }
}

#[test]
fn a_block_attribute_at_the_page_anchor_is_retained_as_not_applicable() {
    let query = parse("@page and task = 'TODO'");
    let diagnostic = not_applicable_of(&query);
    assert_eq!(diagnostic.message, "`task` does not apply to pages");
    assert!(!diagnostic.disabled);
    // These four plain inputs are pre-pass-unchanged, so the span points
    // into the text the author actually typed.
    assert!(
        diagnostic.span.is_some(),
        "a pre-pass-unchanged input is spanned"
    );
    let (text, kind, span) = retained_raw(&query.filter);
    assert_eq!(text, "task = 'TODO'");
    assert_eq!(kind, DiagnosticKind::NotApplicable);
    assert!(span.is_some());
}

#[test]
fn a_block_relation_at_the_page_anchor_is_retained_as_not_applicable() {
    let query = parse("@page and any(children, true)");
    assert_eq!(
        not_applicable_of(&query).message,
        "`children` does not apply to pages"
    );
    let (text, kind, span) = retained_raw(&query.filter);
    assert_eq!(text, "any(children, true)");
    assert_eq!(kind, DiagnosticKind::NotApplicable);
    assert!(span.is_some());
}

#[test]
fn a_page_relation_at_the_block_anchor_is_retained_as_not_applicable() {
    let query = parse("@block and any(blocks, true)");
    assert_eq!(
        not_applicable_of(&query).message,
        "`blocks` does not apply to blocks"
    );
    let (text, kind, _) = retained_raw(&query.filter);
    assert_eq!(text, "any(blocks, true)");
    assert_eq!(kind, DiagnosticKind::NotApplicable);
}

#[test]
fn a_bare_page_attribute_at_the_block_anchor_suggests_the_page_hop() {
    let query = parse("@block and journal = true");
    let diagnostic = not_applicable_of(&query);
    assert_eq!(diagnostic.message, "`journal` does not apply to blocks");
    assert_eq!(diagnostic.suggestions, vec!["page.journal".to_string()]);
    let (text, kind, _) = retained_raw(&query.filter);
    assert_eq!(text, "journal = true");
    assert_eq!(kind, DiagnosticKind::NotApplicable);
}

#[test]
fn a_not_applicable_leaf_keeps_its_place_among_its_siblings() {
    let query = parse("@page and name = 'x' and task = 'TODO'");
    let Filter::And { items } = &query.filter else {
        panic!("expected the surrounding and, got {:?}", query.filter);
    };
    assert_eq!(items.len(), 2);
    assert_eq!(
        items[0],
        Filter::attr(Attr::Name, CmpOp::Eq, Value::text("x"))
    );
    assert_eq!(retained_raw(&items[1]).0, "task = 'TODO'");
}

#[test]
fn a_genuinely_unknown_name_is_still_an_unknown_identifier() {
    let query = parse("@page and nonsense = 1");
    assert!(query
        .diagnostics
        .iter()
        .all(|d| d.kind != DiagnosticKind::NotApplicable));
    assert!(query
        .diagnostics
        .iter()
        .any(|d| d.kind == DiagnosticKind::UnknownIdent));
    assert!(query.is_invalid());
    let (text, kind, _) = retained_raw(&query.filter);
    assert_eq!((text, kind), ("nonsense = 1", DiagnosticKind::UnknownIdent));
}

#[test]
fn a_disabled_wrong_row_leaf_carries_a_disabled_diagnostic() {
    let query = parse("@page and off(task = 'TODO')");
    let diagnostic = not_applicable_of(&query);
    assert!(diagnostic.disabled);
    assert!(!query.is_invalid());
    let Filter::Off { inner } = &query.filter else {
        panic!("expected an off wrapper, got {:?}", query.filter);
    };
    assert_eq!(retained_raw(inner).0, "task = 'TODO'");
}

#[test]
fn a_retained_wrong_row_leaf_survives_print_and_reparse() {
    let query = parse("@page and task = 'TODO'");
    let printed = crate::print::print_tql(&query);
    let reparsed = parse(&printed);
    let (text, kind, _) = retained_raw(&reparsed.filter);
    assert_eq!(text, "task = 'TODO'");
    assert_eq!(kind, DiagnosticKind::NotApplicable);
    assert_eq!(
        not_applicable_of(&reparsed).message,
        "`task` does not apply to pages"
    );
}

#[test]
fn ordering_operators_do_not_apply_to_text() {
    assert!(rejected("priority < 'B'")
        .iter()
        .any(|d| d.message.contains("does not apply")));
}

#[test]
fn match_applies_only_to_content() {
    assert_eq!(
        ok("content match 'foo'"),
        Filter::attr(Attr::Content, CmpOp::Match, Value::text("foo"))
    );
    assert!(rejected("task match 'foo'")
        .iter()
        .any(|d| d.message.contains("does not apply")));
}

#[test]
fn planning_presence_is_a_presence_leaf() {
    assert_eq!(
        ok("scheduled is not null"),
        Filter::attr(Attr::Scheduled, CmpOp::IsSet, Value::None)
    );
}

#[test]
fn children_quantifiers_carry_the_element_scope() {
    assert_eq!(
        ok("any(children, task = 'TODO')"),
        Filter::rel(
            Rel::Children,
            Quant::Any,
            Filter::attr(Attr::Task, CmpOp::Eq, Value::text("TODO"))
        )
    );
    assert_eq!(
        ok("@page and any(blocks, task = 'TODO')"),
        Filter::rel(
            Rel::Blocks,
            Quant::Any,
            Filter::attr(Attr::Task, CmpOp::Eq, Value::text("TODO"))
        )
    );
}

#[test]
fn page_attributes_need_no_hop_at_the_page_anchor() {
    assert_eq!(
        ok("@page and journal = true"),
        Filter::attr(Attr::Journal, CmpOp::Eq, Value::Bool { value: true })
    );
}

#[test]
fn a_tag_leaf_is_the_blocks_own_inline_tags() {
    assert_eq!(
        ok("tag('x')"),
        Filter::rel(
            Rel::Tags,
            Quant::Any,
            Filter::attr(Attr::Name, CmpOp::Eq, Value::text("x"))
        )
    );
}

#[test]
fn a_page_tag_leaf_reads_the_pages_tags_property() {
    let filter = ok("page_tag('work')");
    let Filter::Leaf {
        leaf: Leaf::Rel { rel: Rel::Page, .. },
    } = &filter
    else {
        panic!("expected a page hop, got {filter:?}");
    };
}

#[test]
fn the_recursion_limit_refuses_a_pathological_nesting() {
    let deep = format!("{}#x{}", "(".repeat(200), ")".repeat(200));
    rejected(&deep);
}

// -- pre-pass units -----------------------------------------------------

#[test]
fn literal_spans_honour_doubled_quotes() {
    use crate::tql_scan::{Piece, Scan};
    assert_eq!(Scan::new("a 'b''c' d").piece(2), (Piece::Quoted, 8));
}

#[test]
fn a_malformed_disabled_span_is_a_disabled_diagnostic_and_does_not_invalidate() {
    let query = parse("#a\n-- and )(");
    assert!(
        !query.is_invalid(),
        "a disabled diagnostic must not invalidate: {:?}",
        query.diagnostics
    );
    assert!(query.diagnostics.iter().any(|d| d.disabled));
}

#[test]
fn a_disabled_row_never_invalidates_through_the_prepass_reporters() {
    // OG-C5-Q TQL-DISABLED: the stray-anchor and unquoted-relative-date
    // reporters ran on the whole text, so a row switched off with `-- ` still
    // produced an ENABLED diagnostic and invalidated the active query.
    for text in [
        "-- deadline > -7d\nand [[a]]",
        "-- @page\nand [[a]]",
        "[[a]]\n-- and deadline > -7d",
        "[[a]]\n-- and \u{e9}\u{e9} @block",
    ] {
        let query = parse(text);
        assert!(
            !query.is_invalid(),
            "{text:?} must stay valid, got {:?}",
            query.diagnostics
        );
    }
    // The ACTIVE equivalents are still reported.
    assert!(parse("deadline > -7d\nand [[a]]").is_invalid());
    assert!(parse("[[a]] and @page").is_invalid());
}

#[test]
fn a_like_escape_clause_is_honoured_not_ignored() {
    // OG-C5-Q B7: `ESCAPE 'c'` was parsed and dropped, so `!%` kept `!` as a
    // literal and `%` as a wildcard. The clause now re-encodes into the one
    // backslash convention (and so prints back without it).
    assert_eq!(
        ok("content like '100!%' escape '!'"),
        ok("content like '100\\%'")
    );
    assert_eq!(
        ok("content like '%a!_b%' escape '!'"),
        ok("content like '%a\\_b%'")
    );
    // With another escape character a backslash is an ordinary character.
    assert_eq!(
        ok("content like 'a\\b!!' escape '!'"),
        ok("content like 'a\\\\b!'")
    );
    // A one-character quoted string is required.
    let refused = rejected("content like 'x' escape 'ab'");
    assert!(refused.iter().any(|d| d.message.contains("escape")));
}

#[test]
fn the_props_reader_answers_only_for_a_direct_key_shape() {
    // OG-C5-Q B5: `props_key` recursed into nested `And`s and took the first of
    // several keys, so a second key or a buried atom test was dropped silently
    // by every printer and by the evaluator.
    let key = |k: &str| Filter::attr(Attr::Key, CmpOp::Eq, Value::text(k));
    let value = |n: f64| Filter::attr(Attr::Value, CmpOp::Gt, Value::Number { number: n });
    // The §3.3 shapes still read.
    assert_eq!(key("k").props_key().as_deref(), Some("k"));
    assert_eq!(key("k").props_atom_test(), None);
    let one = Filter::and(vec![key("k"), value(1.0)]);
    assert_eq!(one.props_key().as_deref(), Some("k"));
    assert_eq!(one.props_atom_test(), Some(value(1.0)));
    let two = Filter::and(vec![value(1.0), key("k"), value(2.0)]);
    assert_eq!(two.props_key().as_deref(), Some("k"));
    assert_eq!(
        two.props_atom_test(),
        Some(Filter::and(vec![value(1.0), value(2.0)]))
    );
    // Shapes §3.3 does not write are no property predicate.
    assert_eq!(Filter::and(vec![key("a"), key("b")]).props_key(), None);
    let nested = Filter::and(vec![Filter::and(vec![key("k"), value(1.0)]), value(2.0)]);
    assert_eq!(nested.props_key(), None);
}

#[test]
fn the_shared_props_reader_golden_reads_as_recorded() {
    // `src/query/queryBuilder.test.ts` reads the same file for `propsParts`.
    let golden: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/i12-props-reader-golden.json"
    ))
    .expect("golden parses");
    for case in golden["cases"].as_array().expect("cases") {
        let pred: Filter = serde_json::from_value(case["pred"].clone()).expect("pred");
        let name = case["name"].as_str().unwrap();
        assert_eq!(pred.props_key().as_deref(), case["key"].as_str(), "{name}");
        if case["key"].is_string() {
            let atom = pred.props_atom_test();
            let want = (!case["atom"].is_null())
                .then(|| serde_json::from_value::<Filter>(case["atom"].clone()).expect("atom"));
            assert_eq!(atom, want, "{name}");
        }
    }
}

#[test]
fn starts_with_recognises_only_a_single_trailing_wildcard() {
    assert_eq!(
        crate::text::LikePattern::compile("%").starts_with_prefix(),
        Some(String::new())
    );
    assert_eq!(
        crate::text::LikePattern::compile("proj/%%").starts_with_prefix(),
        None
    );
    assert_eq!(
        crate::text::LikePattern::compile("proj/%").starts_with_prefix(),
        Some("proj/".to_string())
    );
    assert_eq!(
        crate::text::LikePattern::compile("%proj%").starts_with_prefix(),
        None
    );
    assert_eq!(
        crate::text::LikePattern::compile("pro_j%").starts_with_prefix(),
        None
    );
    assert_eq!(
        crate::text::LikePattern::compile("proj").starts_with_prefix(),
        None
    );
    assert_eq!(
        crate::text::LikePattern::compile("50\\%%").starts_with_prefix(),
        Some("50%".to_string())
    );
}

/// Reader B (og 14 Q2): an out-of-range relative date is a diagnostic, not a
/// query that silently matches a garbage day.
#[test]
fn an_out_of_range_relative_date_is_a_diagnostic() {
    let diagnostics = rejected("scheduled between '-9223372036854775807d' and today");
    assert!(
        diagnostics
            .iter()
            .any(|d| d.message.contains("out of range")),
        "{diagnostics:?}"
    );
}
#[test]
fn door2_flat_boolean_chains_are_shallow_even_on_a_small_stack() {
    std::thread::Builder::new()
        .stack_size(512 * 1024)
        .spawn(|| {
            for joint in [" and ", " or "] {
                let chain = vec!["true"; 7_000].join(joint);
                let query = parse(&chain);
                assert!(!query.is_invalid(), "{:?}", query.diagnostics);
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn door2_nested_sql_is_bounded_while_wide_lists_and_long_literals_remain_valid() {
    let deep = format!("{}true{}", "off(".repeat(200), ")".repeat(200));
    assert!(parse(&deep).is_invalid());
    let arithmetic = vec!["content"; 2_000].join(" + ");
    assert!(rejected(&arithmetic)
        .iter()
        .any(|d| d.message.contains("nested too deeply")));
    let list = vec!["'TODO'"; 4_000].join(",");
    assert!(!parse(&format!("task in ({list})")).is_invalid());
    assert!(!parse(&format!("content = '{}'", "x".repeat(50_000))).is_invalid());
}

#[test]
fn hierarchy_relations_bind_block_predicates_and_refuse_page_scope() {
    for relation in ["parent", "ancestors", "descendants"] {
        for quant in ["any", "none", "every"] {
            let source = format!("{quant}({relation}, task = 'TODO')");
            let query = parse(&source);
            assert!(!query.is_invalid(), "{:?}", query.diagnostics);
            let page = parse(&format!("@page and {source}"));
            assert!(page.is_invalid());
            assert!(page
                .diagnostics
                .iter()
                .any(|d| d.kind == DiagnosticKind::NotApplicable));
        }
    }
}

// -- links, linked_by, near (docs/contracts/tql-links-near.md) -------------

fn name_is(name: &str) -> Filter {
    Filter::attr(Attr::Name, CmpOp::Eq, Value::text(name))
}

fn journal_is(value: bool) -> Filter {
    Filter::attr(Attr::Journal, CmpOp::Eq, Value::Bool { value })
}

#[test]
fn links_near_relations_bind_page_predicates() {
    for (relation, rel) in [("links", Rel::Links), ("linked_by", Rel::LinkedBy)] {
        for (word, quant) in [
            ("any", Quant::Any),
            ("none", Quant::None),
            ("every", Quant::Every),
        ] {
            assert_eq!(
                ok(&format!("@page and {word}({relation}, name = 'A')")),
                Filter::rel(rel, quant, name_is("A"))
            );
        }
        // At @block the relation exists on the other row: kept and reported.
        let block = parse(&format!("any({relation}, name = 'A')"));
        assert!(block.is_invalid());
        assert!(block
            .diagnostics
            .iter()
            .any(|d| d.kind == DiagnosticKind::NotApplicable));
    }
    // The element is a page row, so a page relation nests inside it.
    assert_eq!(
        ok("@page and any(links, any(linked_by, journal = true))"),
        Filter::rel(
            Rel::Links,
            Quant::Any,
            Filter::rel(Rel::LinkedBy, Quant::Any, journal_is(true))
        )
    );
}

#[test]
fn links_near_every_spelling_and_its_canonical_print() {
    use crate::ir::NearDir;
    let cases: &[(&str, Filter, &str)] = &[
        (
            "@page and near(name = 'A', 1)",
            Filter::near(name_is("A"), 1, NearDir::Both),
            "@page and near(name = 'A', 1)",
        ),
        (
            "@page and near(name = 'A', 2, 'both')",
            Filter::near(name_is("A"), 2, NearDir::Both),
            "@page and near(name = 'A', 2)",
        ),
        (
            "@page and near(name = 'A', 0, 'out')",
            Filter::near(name_is("A"), 0, NearDir::Out),
            "@page and near(name = 'A', 0, 'out')",
        ),
        (
            "@page and near(name = 'A', 3, 'IN')",
            Filter::near(name_is("A"), 3, NearDir::In),
            "@page and near(name = 'A', 3, 'in')",
        ),
        (
            "@page and near(name in ('A', 'B'), 2, 'out')",
            Filter::near(
                Filter::attr(
                    Attr::Name,
                    CmpOp::In,
                    Value::List {
                        items: vec![Value::text("A"), Value::text("B")],
                    },
                ),
                2,
                NearDir::Out,
            ),
            "@page and near(name in ('A', 'B'), 2, 'out')",
        ),
        (
            "@page and near(name = 'A' or name = 'B', 1) and not name = 'C'",
            Filter::and(vec![
                Filter::near(
                    Filter::or(vec![name_is("A"), name_is("B")]),
                    1,
                    NearDir::Both,
                ),
                Filter::not(name_is("C")),
            ]),
            "@page and near(name = 'A' or name = 'B', 1) and not name = 'C'",
        ),
    ];
    for (source, filter, printed) in cases {
        let query = parse(source);
        assert!(!query.is_invalid(), "{source}: {:?}", query.diagnostics);
        assert_eq!(&query.filter, filter, "{source}");
        let text = crate::print::print_tql(&query);
        assert_eq!(text, *printed, "{source}");
        // The printed form reads back as the same query.
        assert_eq!(&parse(&text).filter, filter, "{text}");
    }
}

#[test]
fn links_near_malformed_calls_are_diagnostics_not_other_searches() {
    for source in [
        "@page and near(name = 'A')",
        "@page and near(name = 'A', -1)",
        "@page and near(name = 'A', 1.5)",
        "@page and near(name = 'A', '2')",
        "@page and near(name = 'A', 2, 'sideways')",
        "@page and near(name = 'A', 2, out)",
        "@page and near(name = 'A', 2, 'out', 'in')",
        "@page and near(name = 'A', through => journal = false, 2)",
        "@page and near(name = 'A', 2, via => journal = false)",
        "@page and near(name = 'A', 2, through => journal = false, through => journal = true)",
        "@page and near(name = 'A', k => 2)",
        "@page and near(task = 'TODO', 1)",
        "@page and near(name = 'A', 1, through => task = 'TODO')",
    ] {
        let diagnostics = rejected(source);
        assert!(!diagnostics.is_empty(), "{source}");
    }
    // Hub control is deferred (D-20261018-T1): a fourth argument, and any
    // named argument such as the prototype's `through => …`, is refused with a
    // message that says the slot is reserved, never read as another search.
    for source in [
        "@page and near(name = 'A', 2, 'out', 'in')",
        "@page and near(name = 'A', 2, 'out', journal = false)",
        "@page and near(name = 'A', 2, through => journal = false)",
        "@page and near(name = 'A', 2, 'both', through => journal = false)",
        "@page and near(name = 'A', through => journal = false, 2)",
        "@page and near(name = 'A', 2, via => journal = false)",
    ] {
        let diagnostics = rejected(source);
        assert!(
            diagnostics
                .iter()
                .any(|d| d.kind == DiagnosticKind::Syntax && d.message.contains("reserved")),
            "{source}: {diagnostics:?}"
        );
    }
    // At @block, `near` is a page condition: kept, reported, never false.
    let block = parse("near(name = 'A', 1)");
    assert!(block.is_invalid());
    assert!(block
        .diagnostics
        .iter()
        .any(|d| d.kind == DiagnosticKind::NotApplicable));
    assert!(matches!(block.filter, Filter::Raw { .. }));
}

#[test]
fn links_near_seed_names_are_the_rename_literals() {
    let source = "@page and near(name in ('Alpha', 'Beta'), 2, 'out') and not name = 'Gamma' and any(links, name = 'Delta')";
    let found: Vec<String> = page_name_literals(source)
        .into_iter()
        .map(|(range, name)| {
            assert_eq!(&source[range.clone()], format!("'{name}'"));
            name
        })
        .collect();
    assert_eq!(found, ["Alpha", "Beta", "Gamma", "Delta"]);
    // A disabled row is not active, so it is not rewritten.
    assert!(
        page_name_literals("@page and near(name = 'A', 1)\n-- and near(name = 'B', 1)")
            .iter()
            .all(|(_, name)| name == "A")
    );
}

#[test]
fn links_near_inside_off_and_omission() {
    use crate::ir::NearDir;
    let query = parse("@page and near(name = 'A' or off(journal = false), 1)");
    assert!(!query.is_invalid(), "{:?}", query.diagnostics);
    // A disabled seed alternative is left out; disabled seeds remove the leaf.
    assert_eq!(
        query.evaluable_filter(),
        Filter::near(
            Filter::Or {
                items: vec![name_is("A")]
            },
            1,
            NearDir::Both
        )
    );
    let query = parse("@page and journal = false and near(off(name = 'A'), 1)");
    assert_eq!(
        query.evaluable_filter(),
        Filter::And {
            items: vec![journal_is(false)]
        }
    );
}

/// Review r1: the SQL grammar accepts `FILTER`, `OVER`, `WITHIN GROUP` and
/// the other function modifiers on any call. The query language gives them no
/// meaning, so every function refuses them as a syntax error instead of
/// dropping them and running the bare call.
#[test]
fn every_function_refuses_sql_function_modifiers() {
    let calls = [
        "near(name = 'a', 2)",
        "near(name = 'a', 2, 'both')",
        "any(links, name = 'b')",
        "every(linked_by, journal = false)",
        "none(blocks, task = 'TODO')",
        "ref('a')",
        "page_tag('a')",
        "off(name = 'a')",
        "any(prop('k'), value = 'v')",
    ];
    for call in calls {
        for modifier in [
            " FILTER (WHERE false)",
            " FILTER (WHERE name = 'x')",
            " OVER ()",
            " OVER (PARTITION BY name)",
            " WITHIN GROUP (ORDER BY name)",
        ] {
            let source = format!("@page and {call}{modifier}");
            let diagnostics = rejected(&source);
            assert!(
                diagnostics.iter().any(|d| d.kind == DiagnosticKind::Syntax
                    && d.message.contains("no SQL function modifiers")),
                "{source}: {diagnostics:?}"
            );
        }
    }
    // Modifiers inside the argument list, and a function in a comparison
    // target or a quantifier's range, are refused the same way.
    for source in [
        "@page and ref(DISTINCT 'a')",
        "@page and ref(ALL 'a')",
        "@page and any(links, name = 'b' ORDER BY name)",
        "@page and near(name = 'a', 2 LIMIT 1)",
        "@page and prop('k') FILTER (WHERE false) = 'v'",
        "@page and prop('k') OVER () = 'v'",
        "@page and any(prop('k') FILTER (WHERE false), value = 'v')",
        "@page and any(prop('k') OVER (), value = 'v')",
    ] {
        let diagnostics = rejected(source);
        assert!(
            diagnostics.iter().any(|d| d.kind == DiagnosticKind::Syntax),
            "{source}: {diagnostics:?}"
        );
    }
    // Named and wildcard arguments: `near` reserves its slot (above); every
    // other function takes positional arguments only.
    for source in [
        "@page and ref(page => 'a')",
        "@page and any(links, name = 'b', through => journal = false)",
        "@page and prop(key => 'k') = 'v'",
        "@page and ref(*)",
    ] {
        let diagnostics = rejected(source);
        assert!(
            diagnostics.iter().any(|d| d.kind == DiagnosticKind::Syntax),
            "{source}: {diagnostics:?}"
        );
    }
    // The bare calls still parse.
    for call in calls {
        ok(&format!("@page and {call}"));
    }
}

/// Card BhkrU: "blocks mentioning a day after today" is the reference element's
/// `day`, quantified over the block's own references (OG `:block/ref-pages` +
/// `:block/journal-day`, the NEXT query's join). The printer already spells the
/// IR this way for an advanced NEXT query; the parser must read it back.
#[test]
fn direct_refs_quantifier_reads_the_reference_elements_day() {
    let day_after_today = Filter::rel(
        Rel::DirectRefs,
        Quant::Any,
        Filter::attr(Attr::Day, CmpOp::Gt, Value::date("today")),
    );
    let window = Filter::rel(
        Rel::DirectRefs,
        Quant::Any,
        Filter::attr(
            Attr::Day,
            CmpOp::Between,
            Value::List {
                items: vec![Value::date("tomorrow"), Value::date("+7d")],
            },
        ),
    );
    let cases: &[(&str, Filter, &str)] = &[
        (
            "any(direct_refs, day > today)",
            day_after_today.clone(),
            "any(direct_refs, day > today)",
        ),
        (
            "task = 'TODO' and any(direct_refs, day > today)",
            Filter::and(vec![
                Filter::attr(Attr::Task, CmpOp::Eq, Value::text("TODO")),
                day_after_today.clone(),
            ]),
            "task = 'TODO' and any(direct_refs, day > today)",
        ),
        (
            "any(direct_refs, day between 'tomorrow' and '+7d')",
            window,
            "any(direct_refs, day between 'tomorrow' and '+7d')",
        ),
        (
            "none(direct_refs, journal = true)",
            Filter::rel(
                Rel::DirectRefs,
                Quant::None,
                Filter::attr(Attr::Journal, CmpOp::Eq, Value::Bool { value: true }),
            ),
            "none(direct_refs, journal = true)",
        ),
        (
            "any(direct_refs, name = 'Project' or day = today)",
            Filter::rel(
                Rel::DirectRefs,
                Quant::Any,
                Filter::or(vec![
                    Filter::attr(Attr::Name, CmpOp::Eq, Value::text("Project")),
                    Filter::attr(Attr::Day, CmpOp::Eq, Value::date("today")),
                ]),
            ),
            "any(direct_refs, name = 'Project' or day = today)",
        ),
    ];
    for (source, filter, printed) in cases {
        assert_eq!(&ok(source), filter, "{source}");
        let text = crate::print::print_tql(&parse(source));
        assert_eq!(text, *printed, "{source}");
        assert_eq!(&ok(&text), filter, "{text}");
    }
}

/// The element vocabulary is exactly what the evaluator answers for a
/// reference (`name =`, `journal`, `day`); anything else is a diagnostic,
/// never a leaf that silently matches nothing (I-22).
#[test]
fn direct_refs_element_rejects_what_a_reference_does_not_have() {
    for source in [
        "any(direct_refs, task = 'TODO')",
        "any(direct_refs, content like '%x%')",
        "any(direct_refs, name like 'Pro%')",
        "any(direct_refs, name != 'Project')",
        "any(direct_refs, name in ('a', 'b'))",
        "any(direct_refs, page.name = 'x')",
        "any(direct_refs, prop('k') = 'v')",
        "any(direct_refs, any(children, true))",
        "any(direct_refs, [[x]])",
        "any(direct_refs, day like '2026%')",
        "@page and any(direct_refs, day > today)",
    ] {
        let diagnostics = rejected(source);
        assert!(!diagnostics.is_empty(), "{source}");
    }
}

/// The Guide's spelling, `{{tine-query any(direct_refs, day > today)}}`, is a
/// complete macro argument: block anchor by default, no options.
#[test]
fn direct_refs_condition_is_a_complete_tine_query_macro_argument() {
    for text in [
        "any(direct_refs, day > today)",
        "@block and any(direct_refs, day > today)",
        "task = 'TODO' and any(direct_refs, day between today and '+7d')",
    ] {
        let (query, _) = crate::parse_query_input(
            text,
            crate::QueryInput::MacroTql,
            tine_config::date::JournalDate::today(),
            &(),
        );
        assert!(!query.is_invalid(), "{text}: {:?}", query.diagnostics);
        assert_eq!(query.anchor, Anchor::Block, "{text}");
    }
}

/// Sibling path (card BhkrU): Logseq's older NEXT query (`:block/ref-pages` +
/// `:block/journal-day`, gh690) lowers to `any(direct_refs, …)`. Its query
/// text, as the text pane prints it, must read back as the same condition;
/// before this card the printed text was a TQL diagnostic.
#[test]
fn advanced_next_query_prints_query_text_that_reads_back() {
    let today = tine_config::date::JournalDate {
        year: 2026,
        month: 10,
        day: 19,
    };
    let (advanced, _) = crate::parse_query_input(
        r#"{:query [:find (pull ?h [*]) :in $ ?start ?next :where
        [?h :block/ref-pages ?p] [?p :block/journal? true] [?p :block/journal-day ?d]
        [(> ?d ?start)] [(< ?d ?next)]] :inputs [:today :14d-after]}"#,
        crate::QueryInput::MacroQuery,
        today,
        &(),
    );
    // An advanced source lowers against the execution's day.
    let resolved = crate::resolve_for_execution(
        &advanced,
        &crate::ir::ExecutionContext::none(),
        today,
        &tine_config::date::JournalFormat::default(),
    );
    let advanced = resolved.query();
    assert!(!advanced.is_invalid(), "{:?}", advanced.diagnostics);
    let printed = crate::print::print_tql(advanced);
    assert!(printed.contains("any(direct_refs, "), "{printed}");
    // It reads back. The day bounds come back as date literals ('20261019')
    // rather than the advanced input's numbers, which `compare_day` resolves
    // to the same day; from there the text is a fixed point.
    let reread = parse(&printed);
    assert!(!reread.is_invalid(), "{printed}: {:?}", reread.diagnostics);
    let canonical = crate::print::print_tql(&reread);
    assert_eq!(
        canonical,
        "any(direct_refs, journal = true and day is not null and day > '20261019' and day < '20261102')"
    );
    assert_eq!(crate::print::print_tql(&parse(&canonical)), canonical);
}

/// Item 2 of qs-leftovers-1109: in TQL a double-quoted word is an identifier
/// (SQLite's rule, the dialect this grammar uses), not a string. A comparison
/// against `"Old"` is a diagnosed, invalid query that shares nothing, so there
/// is no page name in it for a rename to follow; only the single-quoted
/// spelling is a name. If the language ever reads `"…"` as text, this test
/// is the place that says `page_name_literals` must report it too.
#[test]
fn a_double_quoted_operand_is_no_page_name_literal() {
    for source in [
        "@page and name = \"Old\"",
        "@page and name in (\"Old\", \"Keep\")",
    ] {
        let query = parse(source);
        assert!(query.is_invalid(), "{source}");
        assert!(
            query
                .diagnostics
                .iter()
                .any(|d| d.kind == DiagnosticKind::Syntax
                    && d.message
                        .contains("is not a value the query language compares against")),
            "{source}: {:?}",
            query.diagnostics
        );
        assert!(page_name_literals(source).is_empty(), "{source}");
    }
}

// -- one reading of the text ----------------------------------------------

fn message_free(text: &str) -> Filter {
    let query = parse(text);
    assert!(
        query.diagnostics.iter().all(|d| d.disabled),
        "{text:?}: {:?}",
        query.diagnostics
    );
    query.filter
}

#[test]
fn a_name_or_a_comment_hides_nothing_and_is_no_code() {
    let done = || Filter::attr(Attr::Task, CmpOp::Eq, Value::text("DONE"));
    let off = || Filter::off(done());
    for (text, expected) in [
        (
            "[[Martin's notes]]\n-- and task = 'DONE'",
            Filter::and(vec![Filter::page_ref("Martin's notes"), off()]),
        ),
        (
            "[[a]] -- don't show done\n-- or task = 'DONE'",
            Filter::or(vec![Filter::page_ref("a"), off()]),
        ),
        ("[[@John]]", Filter::page_ref("@John")),
        ("@block and #@John", Filter::page_ref("@John")),
        ("[[John]] -- ask @bob, since -7d", Filter::page_ref("John")),
        ("#report-7d", Filter::page_ref("report-7d")),
        ("[[Plan +3m]]", Filter::page_ref("Plan +3m")),
        ("#a--b", Filter::page_ref("a--b")),
    ] {
        assert_eq!(message_free(text), expected, "{text:?}");
    }
}

/// A tag is `#` and a link, or a word the block parser reads whole as one tag,
/// up to a bracket that closes something around it.
#[test]
fn a_tag_is_read_whole_as_one_tag() {
    let page = |name| Filter::page_ref(name);
    for (text, expected) in [
        ("#foo.bar", page("foo.bar")),
        ("#a/b", page("a/b")),
        ("#foo)", page("foo)")),
        ("#a[b", page("a[b")),
        ("#a/\u{e9}\u{4e2d}", page("a/\u{e9}\u{4e2d}")),
        ("#[[a b]]", page("a b")),
        ("#[[it's]]", page("it's")),
        ("(#a or #b)", Filter::or(vec![page("a"), page("b")])),
        ("(#a(1) or #b)", Filter::or(vec![page("a(1)"), page("b")])),
        (
            "any(children, #foo)",
            Filter::rel(Rel::Children, Quant::Any, page("foo")),
        ),
        ("#foo -- it's", page("foo")),
    ] {
        assert_eq!(message_free(text), expected, "{text:?}");
    }
}

/// Anything else is one error that says what is left over and how to write it;
/// the text stays as typed and what stands behind it is read as usual.
#[test]
fn a_tag_with_something_left_over_is_an_error_that_keeps_the_text() {
    let left = |rest: &str, tag: &str, ways: &str| {
        format!("`{rest}` is left over after the tag `{tag}`: write {ways}`{tag}`")
    };
    for (tag, message) in [
        ("#it's", left("'s", "#it", "`#[[it's]]` or ")),
        ("#foo.", left(".", "#foo", "`#[[foo.]]` or ")),
        ("#foo?!", left("?!", "#foo", "`#[[foo?!]]` or ")),
        ("#ns:b", left(":b", "#ns", "`#[[ns:b]]` or ")),
        ("#a#b", left("#b", "#a", "`#[[a#b]]` or ")),
        ("#C#", left("#", "#C", "`#[[C#]]` or ")),
        ("#[[a b]].", left(".", "#[[a b]]", "`#[[a b.]]` or ")),
        ("#[[a]]]", left("]", "#[[a]]", "")),
        (
            "#work[plan](private)",
            left("[plan](private)", "#work", "`#[[work[plan](private)]]` or "),
        ),
        ("#work:[[draft", left(":[[draft", "#work", "")),
        ("#a[[b", left("[[b", "#a", "")),
        ("#'a'", "`#'a'` names no page: write `#[['a']]`".into()),
        ("#", "`#` names no page".into()),
        ("#[[ ]]", "`#[[ ]]` names no page".into()),
        ("[[]]", "`[[]]` names no page".into()),
        ("[[ ]]", "`[[ ]]` names no page".into()),
        ("[[a\nb]]", "`[[a\nb]]` names no page".into()),
        (
            "#[[",
            "a page reference opened with `[[` is never closed".into(),
        ),
    ] {
        let raw = |text: &str, span| Filter::Raw {
            text: text.into(),
            kind: DiagnosticKind::Syntax,
            span,
        };
        let long = u32::try_from(tag.encode_utf16().count()).unwrap();
        let at = |start| {
            Some(Span {
                start,
                end: start + long,
            })
        };
        let query = parse(&format!("#x and {tag} and #b"));
        let messages: Vec<_> = query
            .diagnostics
            .iter()
            .map(|d| (&d.message, d.span))
            .collect();
        assert_eq!(messages, [(&message, at(7))], "{tag}");
        let around =
            |middle| Filter::and(vec![Filter::page_ref("x"), middle, Filter::page_ref("b")]);
        assert_eq!(query.filter, around(raw(tag, at(7))), "{tag}");
        let saved = parse(&crate::print::print_tql(&query));
        assert!(saved.is_invalid());
        let again = saved.normalized().filter;
        assert_eq!(again, around(raw(tag, None)), "{tag}, saved");

        let off = parse(&format!("#x\n-- and {}\nand #b", tag.replace('\n', " ")));
        assert!(!off.is_invalid(), "{tag}: {:?}", off.diagnostics);
        if !tag.contains('\n') {
            assert!(!off.diagnostics.is_empty(), "{tag}, off");
            assert_eq!(
                off.normalized().filter,
                around(Filter::off(raw(tag, None))),
                "{tag}, off"
            );
        }
    }
    // The smallest condition around it is kept, whatever place it has there.
    for whole in [
        "@page and name = #it's",
        "@page and name in ('a', #it's)",
        "@page and day between #ns:b and today",
        "content like #foo.",
        "prop('k') = #a#b",
        "tag(#it's)",
        "any(prop(#it's), value = 'a')",
        "any(#it's, #b)",
        "#it's = 'a'",
        "near(#it's, 2)",
    ] {
        let query = parse(&format!("{whole} and #b"));
        // `near` is about pages: that is an error of its own.
        assert_eq!(
            query.diagnostics.len(),
            1 + usize::from(whole.starts_with("near")),
            "{whole}: {:?}",
            query.diagnostics
        );
        let Filter::And { items } = &query.filter else {
            panic!("{whole}: {:?}", query.filter);
        };
        assert!(
            matches!(&items[0], Filter::Raw { text, .. } if *text == whole.trim_start_matches("@page and ")),
            "{whole}: {items:?}"
        );
    }
    let pattern = parse("content regexp #foo.");
    assert!(
        matches!(&pattern.filter, Filter::Raw { text, .. } if text == "content regexp #foo."),
        "{pattern:?}"
    );
    let nested = parse("any(children, #it's and #b)");
    assert_eq!(nested.diagnostics.len(), 1);
    assert_eq!(
        crate::print::print_tql(&nested),
        "any(children, #it's and [[b]])"
    );
}

/// Every text typed is in the tree after a save, whatever is glued to a tag.
#[test]
fn text_glued_to_a_tag_is_never_lost() {
    for (text, row) in [
        (
            "#work:[[draft and task = 'TODO' and content = ']]'",
            "#work:[[draft",
        ),
        ("#work:[[draft and task = 'TODO' and [[b]]", "#work:[[draft"),
        ("#[[draft and task = 'TODO' and [[b]]", "#[[draft"),
    ] {
        let mut query = parse(text);
        let Filter::And { items } = &mut query.filter else {
            panic!("{text}");
        };
        assert_eq!(items.len(), 3, "{text}: {items:?}");
        assert!(matches!(&items[0], Filter::Raw { text, .. } if text == row));
        assert_eq!(items[1], ok("task = 'TODO'"));
        // Another part is changed in the builder and the query is saved.
        items[1] = ok("task = 'DONE'");
        let saved = parse(&crate::print::print_tql(&query)).filter;
        assert_eq!(texts(&saved), texts(&query.filter), "{text}, saved");
        let off = parse(&format!("#x\n-- and {text}"));
        assert!(!off.is_invalid(), "{text}: {:?}", off.diagnostics);
        assert_eq!(off.diagnostics.len(), 1, "{text}");
        let printed = crate::print::print_tql(&off);
        assert!(
            printed.contains("#work:[[draft") || printed.contains("#[[draft"),
            "{printed}"
        );
        assert_eq!(texts(&parse(&printed).filter), texts(&off.filter), "{text}");
    }
    const GLUE: [&str; 20] = [
        "#a", "#", "[[b c]]", "[[", "]]", "[", "]", "'", "'q'", "\"", ".", ":", "(", ")", "!",
        "-7d", "--", "@", "\u{e9}", "d",
    ];
    let mut seed = 0x1234_5678_u64;
    let mut pick = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let (mut kept, mut read) = (0, 0);
    for round in 0..20_000 {
        let glued: String = (0..1 + pick(5)).map(|_| GLUE[pick(GLUE.len())]).collect();
        let head = ["#w", "#[[w x]]", "content = #w"][pick(3)];
        let off = ["", "\n-- "][round % 2];
        let text = format!("#x{off} and {head}{glued}\nand #last");
        let query = parse(&text);
        // Not a query at all: there are no parts to change, the text stands.
        if query.filter == Filter::False {
            continue;
        }
        let printed = crate::print::print_tql(&query);
        let again = parse(&printed);
        assert_eq!(
            texts(&again.filter),
            texts(&query.filter),
            "{text}\n=>\n{printed}"
        );
        let all = texts(&query.filter);
        // A typed character is a letter of a name or a string, or the marks of
        // a canonical spelling: without a message nothing but those may go.
        let marks = |c: char| c.is_whitespace() || "#[]'\"()".contains(c);
        let typed: String = format!("{head}{glued}")
            .chars()
            .filter(|c| !marks(*c))
            .collect();
        let found: String = all.chars().filter(|c| !marks(*c)).collect();
        let note = format!("{head}{glued}").contains("--");
        if query.diagnostics.is_empty() {
            read += 1;
        } else {
            kept += 1;
        }
        let typed = typed.replace("content=", "");
        assert!(
            note || found.replace("content=", "").contains(&typed),
            "{text}\n{all}"
        );
    }
    assert!(kept > 2_000 && read > 500, "{kept} {read}");
}

/// The names, strings and kept texts of a filter, one after the other.
fn texts(filter: &Filter) -> String {
    fn walk(value: &serde_json::Value, out: &mut String) {
        match value {
            serde_json::Value::Object(map) => {
                for (key, value) in map {
                    match value {
                        serde_json::Value::String(text) if key == "text" => out.push_str(text),
                        _ => walk(value, out),
                    }
                }
            }
            serde_json::Value::Array(items) => items.iter().for_each(|item| walk(item, out)),
            _ => {}
        }
    }
    let mut out = String::new();
    walk(&serde_json::to_value(filter).unwrap(), &mut out);
    out
}

/// A link left open ends at the next switched-off line, so it takes no `]]`
/// from there; it is the one thing that is reported.
#[test]
fn an_open_link_does_not_take_its_end_from_a_switched_off_line() {
    let open = || Filter::raw("[[open", DiagnosticKind::Syntax);
    let (page, off) = (Filter::page_ref, || Filter::off(Filter::page_ref("b")));
    for (text, expected) in [
        ("[[open\n-- and [[b]]", vec![open(), off()]),
        (
            "#a and [[open\n  -- [[b]]\nand #c",
            vec![page("a"), open(), off(), page("c")],
        ),
    ] {
        let query = parse(text);
        assert!(
            query.diagnostics[0].message.contains("never closed"),
            "{text}: {:?}",
            query.diagnostics
        );
        assert_eq!(query.normalized().filter, Filter::and(expected), "{text}");
    }
}

/// A capsule and a named call take a string, not a page reference; the call
/// that does not is kept as it stands when it is switched off.
#[test]
fn a_name_is_no_argument_of_a_call_that_takes_a_string() {
    for text in ["tag(#A)", "prop(#my) = 'x'", "raw_hex('syntax', #4142)"] {
        assert!(parse(text).is_invalid(), "{text}");
        let off = parse(&format!("#work and off({text})"));
        assert!(!off.is_invalid(), "{text}");
        let printed = crate::print::print_tql(&off);
        assert_eq!(crate::print::print_tql(&parse(&printed)), printed, "{text}");
    }
}

#[test]
fn a_name_is_a_value_where_the_tree_has_a_value() {
    for (names, strings) in [
        (
            "@page and day between [[2026-01-01]] and #2026-01-31",
            "@page and day between '2026-01-01' and '2026-01-31'",
        ),
        ("@page and name = ([[A]])", "@page and name = ('A')"),
        (
            "@page and name not in ([[A]], #B)",
            "@page and name not in ('A', 'B')",
        ),
        ("content regexp [[A]]", "content regexp 'A'"),
        ("content like [[A%]]", "content like 'A%'"),
        ("prop('k') = [[2026-01-01]]", "prop('k') = '2026-01-01'"),
    ] {
        assert_eq!(message_free(names), message_free(strings), "{names}");
    }
    assert!(page_name_literals("@page and name = [[A]]").is_empty());
    // A quoted name is found inside a written-out `ref(…)` too.
    let quoted = page_name_literals("@page and name = ref('A')");
    assert_eq!(quoted, [(21..24, "A".to_string())]);
    assert!(parse("[[A]] = 'x'").is_invalid());
}

/// `filter` without its switched-off conditions.
fn active(filter: &Filter) -> Filter {
    let kept = |items: &[Filter]| -> Vec<Filter> {
        items
            .iter()
            .filter(|item| !matches!(item, Filter::Off { .. }))
            .map(active)
            .filter(|item| !matches!(item, Filter::And { items } | Filter::Or { items } if items.is_empty()))
            .collect()
    };
    let one = |mut items: Vec<Filter>, join: fn(Vec<Filter>) -> Filter| match items.len() {
        1 => items.remove(0),
        _ => join(items),
    };
    match filter {
        Filter::And { items } => one(kept(items), Filter::and),
        Filter::Or { items } => one(kept(items), Filter::or),
        other => other.clone(),
    }
}

fn offs(filter: &Filter) -> usize {
    match filter {
        Filter::And { items } | Filter::Or { items } => items.iter().map(offs).sum(),
        Filter::Off { .. } => 1,
        _ => 0,
    }
}

/// Whatever a switched-off line or a comment holds, and wherever it stands
/// between conditions, the active query means what it means without it, every
/// line is still there, and the printed text says the same.
#[test]
fn switched_off_lines_and_comments_never_touch_the_active_query() {
    const JUNK: [&str; 16] = [
        "don't care",
        "task = '",
        "[[open",
        "#[[open",
        "(",
        ")(",
        "@bob",
        "day > -7d",
        "/* x",
        "*/",
        "#it's",
        "-- twice",
        "[[a]] -- it's",
        "content = \"",
        "note",
        "[[\u{e9} b]] and #c",
    ];
    const CODE: [&str; 5] = [
        "[[Martin's]]",
        "#b/x",
        "task = 'it''s -- x'",
        "(#c or [[d]])",
        "not #e",
    ];
    let mut seed = 0x9E37_79B9_u64;
    let mut pick = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    for _ in 0..3000 {
        let (mut text, mut plain, mut rows, mut after_off) =
            (String::new(), String::new(), 0, false);
        let trailing = pick(2) == 0;
        let count = 1 + pick(4);
        for n in 0..count {
            for _ in 0..pick(3) {
                if after_off {
                    text.push_str("--\n");
                }
                text.push_str(&format!("  -- {}\n", JUNK[pick(JUNK.len())]));
                (rows, after_off) = (rows + 1, true);
            }
            let join = ["and", "or"][pick(2)];
            let code = CODE[pick(CODE.len())];
            let line = match (trailing, n) {
                (true, n) if n + 1 < count => format!("{code} {join}"),
                (false, n) if n > 0 => format!("{join} {code}"),
                _ => code.to_string(),
            };
            plain.push_str(&line);
            plain.push('\n');
            text.push_str(&line);
            if pick(3) == 0 {
                text.push_str(&format!(" -- {}", JUNK[pick(JUNK.len())]));
            }
            text.push('\n');
            after_off = false;
        }
        let filter = message_free(&text);
        assert_eq!(active(&filter), message_free(&plain), "{text}");
        assert_eq!(offs(&filter), rows, "{text}");
        let printed = crate::print::print_tql(&parse(&text));
        assert_eq!(
            active(&message_free(&printed)),
            active(&filter),
            "{text}\n=>\n{printed}"
        );
        assert_eq!(offs(&message_free(&printed)), rows, "{text}\n=>\n{printed}");
    }
}

/// `filter` with every switched-off condition switched on.
fn switched_on(filter: Filter) -> Filter {
    let all = |items: Vec<Filter>| items.into_iter().map(switched_on).collect();
    match filter {
        Filter::And { items } => Filter::and(all(items)),
        Filter::Or { items } => Filter::or(all(items)),
        Filter::Not { inner } => Filter::not(switched_on(*inner)),
        Filter::Off { inner } => switched_on(*inner),
        other => other,
    }
}

#[test]
fn a_switched_off_line_keeps_the_connector_written_on_it() {
    let grouped = "-- #a\n--\n-- or #b\n--\n-- and #c\nor #d";
    for (text, on) in [
        (grouped.to_string(), "#a or (#b and #c) or #d"),
        (
            format!("#x and (\n{grouped}\n)"),
            "#x and (#a or (#b and #c) or #d)",
        ),
        // Without a connector of its own the condition takes the line's.
        ("-- #a\n--\n-- or #b\n#d".into(), "#a or #b or #d"),
        // Nothing stands before the first line for its connector to join.
        ("-- or #a\n#d".into(), "#a or #d"),
        // The active query needs its `and`.
        (
            "#x and\n-- #a\n--\n-- or #b\n#d".into(),
            "#x and #a and #b and #d",
        ),
        (
            "#x and\n-- #a\n--\n-- or #b\nand #d".into(),
            "#x and #a or #b and #d",
        ),
        ("not\n-- #a\nand #d".into(), "not #a and #d"),
    ] {
        let query = parse(&text);
        assert!(!query.is_invalid(), "{text}: {:?}", query.diagnostics);
        assert_eq!(
            switched_on(query.filter.clone()),
            message_free(on),
            "{text}"
        );
        let saved = message_free(&crate::print::print_tql(&query));
        assert_eq!(switched_on(saved), message_free(on), "{text}, saved");
    }
    // The line does not take the place of what `not` stands before.
    assert!(parse("not\n-- #a\n#d").is_invalid());
}

#[test]
fn a_name_ends_at_any_white_space_and_parts_the_word_before_it() {
    let both = Filter::and(vec![Filter::page_ref("work"), Filter::page_ref("urgent")]);
    for space in ['\u{a0}', '\u{3000}', '\u{2028}', '\t'] {
        assert_eq!(message_free(&format!("#work{space}and #urgent")), both);
    }
    for (glued, apart) in [
        ("content like[[Project%]]", "content like 'Project%'"),
        ("content like#Project", "content like 'Project'"),
        ("#work and[[urgent]]", "#work and #urgent"),
    ] {
        assert_eq!(message_free(glued), message_free(apart), "{glued}");
    }
}

/// A query has no place for a note in a switched-off line, so the line is kept
/// as it was typed, with a message, through a save from the builder.
#[test]
fn a_switched_off_line_with_a_note_is_kept_as_typed() {
    for note in [
        "/* keep this unfinished note",
        "/* a note */",
        "-- ask Bob",
        "--",
        "\n-- -- until the release",
    ] {
        let mut query = parse(&format!("#a\n-- and #b {note}"));
        for _ in 0..2 {
            assert!(!query.is_invalid(), "{note}: {:?}", query.diagnostics);
            assert!(query.diagnostics.iter().any(|d| d.disabled), "{note}");
            let words = note.trim_start_matches("\n-- ");
            let json = serde_json::to_string(&query.filter).unwrap();
            assert!(json.contains("#b") && json.contains(words), "{json}");
            query = parse(&crate::print::print_tql(&query));
        }
    }
}

/// Eight times the text takes about eight times as long to read, not 64: no
/// place in a query is found by counting from the start of the text. The two
/// take turns and the best time of each counts, so a busy machine only adds turns.
#[test]
fn reading_a_query_takes_time_in_proportion_to_its_length() {
    let time = |text: &str| {
        let start = std::time::Instant::now();
        let names = page_name_literals(text).len();
        assert!(names > 0 || !parse(text).diagnostics.is_empty());
        start.elapsed()
    };
    for (line, join) in [
        // Switched-off lines only, each a run of its own.
        ("-- nope = 1", "\n--\n"),
        // Retained with the place it stands at.
        ("journal = true", " or "),
        // A page name an export definition may rename.
        ("page.name = 'é'", " or "),
        // A place the pre-pass complains about.
        ("day > -7d", " and "),
        // Links that never close, each before a switched-off line.
        ("[[b\n-- x", "\n"),
        // Braces that never close, each in a tag of its own.
        ("#{", ""),
        // Tags whose punctuation the block parser reads.
        ("#a.#'", ""),
        // Tags with something left over, and links that never close.
        ("#it's[[b", " and "),
        ("name = #[[b", " and "),
    ] {
        let text = |bytes: usize| vec![line; bytes / (line.len() + join.len())].join(join);
        let (short, long) = (text(4_000), text(32_000));
        let mut best = (time(&short), time(&long));
        for _ in 0..10 {
            if best.1 < best.0 * 16 {
                break;
            }
            best = (best.0.min(time(&short)), best.1.min(time(&long)));
        }
        assert!(best.1 < best.0 * 16, "{line}: {best:?}");
    }
}
