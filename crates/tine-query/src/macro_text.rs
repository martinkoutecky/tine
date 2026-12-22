//! The document form of a query (SPEC §4.3.1, §7.9).
//!
//! A query does not live in a text box; it lives inside a `{{query …}}` or
//! `{{tine-query …}}` macro in a Markdown or Org document. Five questions
//! follow from that:
//!
//! 1. **Where does the trailing options map begin?** [`split_trailing_map`] —
//!    the shared span reader for EDN, with a lexical TQL boundary taking the input
//!    language family so a TQL `'{'` literal and an EDN `"{"` string are both
//!    protected by the rules of their own grammar. After this wave nothing
//!    outside `query_parse` splits a query argument.
//! 2. **Where does a macro's raw extent run?** [`query_macro_extent`] — the
//!    transcription of `edn.ts::queryMacroExtent` (`:43-86`). **Raw bytes, not
//!    reconstructed AST arguments, are the query transport:** upstream
//!    `macro_args` splits on commas and the macro parser stops before the first
//!    `}`, so `{{tine-query @block and content = 'a,b'}}` comes back from the
//!    document parser as the two fragments `@block and content = 'a` and `b'`.
//!    Rejoining them is lossy by construction, so this reader never joins.
//! 3. **Can this argument survive as macro bytes?** [`macro_safe`] — the exact
//!    §4.3.1 lexical rule: no CR/LF, no `#{`, and no `}` except the final
//!    closing brace of the trailing options map, or of a query that ends in a map.
//! 4. **Does the real parser actually read it back?** [`recognizable_macro`] —
//!    because (3) is necessary and not sufficient. The already pinned `lsdoc`
//!    inline parser is run in BOTH Markdown and Org modes and must produce the
//!    intended `Macro` node at the wrapper start; then (2) must recover the
//!    complete form and options from the same bytes. This is a save-time
//!    serializer check, not a second query reader and not a parser change.
//! 5. **How is the chosen argument enclosed?** [`format_query_macro`] writes
//!    the canonical name for its family. [`format_macro_literal`] encloses an
//!    already selected name. Checked writers keep the combined refusal from
//!    [`check_macro_argument`].
//!
//! Every one of these is a LEXICAL question about bytes in a document. None of
//! them parses the query language; the grammar lives in `og.rs` and `tql.rs`.

use crate::ir::{Diagnostic, DiagnosticKind, Span};
use tine_config::date::JournalFormat;

use super::macro_extent::{page_ref_end, query_macro_extent, scan_braces, sql_quoted_end};
#[cfg(test)]
use super::macro_extent::{query_macro_extents, SCAN_WORK};
use super::{macro_dialect, FormFamily};

// ---------------------------------------------------------------------------
// C1 / W3 — the one `split_trailing_map`
// ---------------------------------------------------------------------------

/// Split a macro argument into its form and the trailing balanced `{…}` options
/// map, INCLUDING the braces and verbatim (EDN comments and all).
///
/// The transcription of `src/query/edn.ts:89`, widened per §4.3.1: the family
/// chooses the literals that protect the opening brace, and the map is only
/// split off **when a nonempty form precedes it**, so a whole advanced
/// `{:query … :inputs …}` map is the FORM and never mistaken for options
/// (§4.4, X4).
///
/// Both parts come back trimmed, exactly as the TypeScript helper trims them:
/// the map's own extent is unaffected (it starts at `{` and ends at `}`), and
/// re-emitting `form + " " + options` is then idempotent. An argument above the
/// shared 64 KiB source ceiling is returned unchanged as the form, with empty
/// options; the parser refuses it before calling this splitter. Cost is linear
/// in the admitted argument length, with no I/O or failure path.
pub fn split_trailing_map(
    argument: &str,
    family: FormFamily,
    format: &JournalFormat,
) -> (String, String) {
    // Public callers may use the lexical splitter directly. Bound its scan
    // with the same answerer the parse entry uses for the complete argument.
    if !super::query_source_within_limit(argument) {
        return (argument.to_string(), String::new());
    }
    if family == FormFamily::Edn {
        return crate::query_edn::split_trailing_map(argument, format);
    }
    let trimmed = argument.trim_end();
    if !trimmed.ends_with('}') {
        return (argument.trim().to_string(), String::new());
    }
    let last = trimmed.len() - 1;
    // ONE scan: remember where the current outermost map opened, and take it
    // only if it closes on the argument's very last byte.
    let mut opened_at = None;
    for brace in scan_braces(trimmed, family, 0) {
        if brace.open {
            if brace.depth == 1 {
                opened_at = Some(brace.at);
            }
            continue;
        }
        if brace.depth != 0 || brace.at != last {
            continue;
        }
        let Some(start) = opened_at else { break };
        let form = trimmed[..start].trim();
        // §4.3.1: split only a map that FOLLOWS a nonempty form. A form that is
        // itself one map — the advanced `{:query …}` shape — stays whole.
        if form.is_empty() {
            break;
        }
        return (form.to_string(), trimmed[start..].trim().to_string());
    }
    (argument.trim().to_string(), String::new())
}

// ---------------------------------------------------------------------------
// C7 — the Rust raw-extent reader (§4.3.1, §7.9)
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// C5 — `macro_safe` (§4.3.1)
// ---------------------------------------------------------------------------

/// The exact §4.3.1 lexical rule, shared by all three macro dialects.
///
/// The complete argument is refused when it contains CR or LF, `#{`, or a `}`
/// anywhere except the final closing brace of its trailing options map, or those of
/// an EDN query that itself ends in a map (`{:query …}`) — and that brace must be
/// the argument's last byte, so it immediately precedes the outer `}}` with no
/// inserted space. This keeps existing flat options maps
/// working while avoiding the document parser's early-close failure.
///
/// **An unmatched form `{` is not by itself a refusal** (measured: a lone `{`
/// inside a TQL literal parses as a macro in both Markdown and Org; a lone `}`
/// does not). This corrects the old three-hazard rule.
///
/// A refusal is a located diagnostic and nothing is written: the authored bytes
/// stay byte-identical (I-4). Nothing is ever silently stripped and no escape
/// syntax is invented.
pub fn macro_safe(
    argument: &str,
    family: FormFamily,
    format: &JournalFormat,
) -> Result<(), Diagnostic> {
    let refuse = |at: usize, message: &str| {
        Err(Diagnostic::new(DiagnosticKind::Syntax, message)
            .with_span(Some(Span::from_byte_range(argument, at, at + 1))))
    };
    if let Some(at) = argument.find(['\r', '\n']) {
        return refuse(
            at,
            "a query macro is one line: remove the line break before saving",
        );
    }
    if let Some(at) = argument.find("#{") {
        return refuse(at, "`#{` cannot appear inside a query macro");
    }
    let (_, options) = split_trailing_map(argument, family, format);
    if !options.is_empty() && crate::query_edn::options(&options).is_none() {
        return refuse(
            argument.len() - options.len(),
            "unreadable EDN options; the query was not changed",
        );
    }
    // The only legal `}` close the map the argument ends in.
    let inner = argument.len() - map_end(argument, &options, family, format);
    if let Some(at) = argument[..inner].find('}') {
        let message =
            "`}` cannot appear inside a query macro except as the options map's final brace";
        return refuse(at, message);
    }
    Ok(())
}

/// How many bytes at the argument's end are the closing braces of the map it ends in, which the
/// raw reader takes and the document parser leaves outside the macro. TQL options are flat.
fn map_end(argument: &str, options: &str, family: FormFamily, format: &JournalFormat) -> usize {
    let braces = argument.len() - argument.trim_end_matches('}').len();
    match family {
        FormFamily::Edn => braces * usize::from(crate::query_edn::ends_in_map(argument, format)),
        FormFamily::Tql => braces.min(usize::from(!options.is_empty())),
    }
}

// ---------------------------------------------------------------------------
// C5b — spelling a TQL form so the document parser can read it (§4.3.1)
// ---------------------------------------------------------------------------

/// Re-spell a printed TQL form so no macro argument begins with a page
/// reference.
///
/// The document parser splits a macro's arguments on commas, and an argument
/// that begins (after spaces) with `[[` takes its page-reference alternative:
/// it must then be followed by only spaces or the next comma. So
/// `{{tine-query @block and any(children, [[a]])}}` — whose second argument is
/// `[[a]])` — is not a macro at all, although every lexical rule of
/// [`macro_safe`] passes. The operand after such a comma is wrapped in
/// parentheses, `any(children, ([[a]]))`, which TQL reads as the same filter
/// and the document parser reads as a plain argument. Only operands that would
/// be misread are touched; text inside `'…'` strings and `[[…]]` references is
/// copied verbatim. Pure and linear in the length of `form`.
pub(crate) fn guard_page_ref_arguments(form: &str) -> String {
    let bytes = form.as_bytes();
    let mut out = String::with_capacity(form.len() + 8);
    let mut depth = 0i32;
    // Paren depths at which a synthetic `(` is still open.
    let mut wraps: Vec<i32> = Vec::new();
    let mut after_comma = false;
    let mut i = 0usize;
    while i < bytes.len() {
        let byte = bytes[i];
        let close_wraps = |out: &mut String, wraps: &mut Vec<i32>, depth: i32| {
            while wraps.last() == Some(&depth) {
                out.push(')');
                wraps.pop();
            }
        };
        match byte {
            b'\'' => {
                let end = sql_quoted_end(form, i, b'\'');
                out.push_str(&form[i..end]);
                i = end;
                after_comma = false;
                continue;
            }
            b'[' if form[i..].starts_with("[[") => {
                if after_comma && depth > 0 {
                    out.push('(');
                    wraps.push(depth);
                }
                let end = page_ref_end(form, i);
                out.push_str(&form[i..end]);
                i = end;
                after_comma = false;
                continue;
            }
            b'(' => depth += 1,
            b')' => {
                close_wraps(&mut out, &mut wraps, depth);
                depth -= 1;
            }
            b',' => {
                close_wraps(&mut out, &mut wraps, depth);
                after_comma = true;
                out.push(',');
                i += 1;
                continue;
            }
            b' ' | b'\t' => {
                out.push(byte as char);
                i += 1;
                continue;
            }
            _ => {}
        }
        after_comma = false;
        // Copy one whole character so multibyte text is never split.
        let width = form[i..].chars().next().map_or(1, char::len_utf8);
        out.push_str(&form[i..i + width]);
        i += width;
    }
    while wraps.pop().is_some() {
        out.push(')');
    }
    out
}

// ---------------------------------------------------------------------------
// C6 — recognition, proved by the real parser (§4.3.1, R1)
// ---------------------------------------------------------------------------

/// Prove that the document parser reads this argument back as the intended
/// macro — the sufficiency check [`macro_safe`] cannot be.
///
/// Wrap the complete argument with its selected macro name, run the already
/// pinned `lsdoc` inline parser in **both** Markdown and Org modes, and require
/// the intended `Macro` node at the wrapper start; then require
/// [`query_macro_extent`] to recover the entire form and options from the same
/// bytes, with only the known trailing options brace outside the AST span.
///
/// This exists because the lexical rule is not enough: mldoc's macro grammar has
/// a leading-page-reference argument alternative and splits arguments on commas,
/// so `@block and content = 'a,[[b]]tail'` is NOT a macro even though every
/// lexical check passes, while `@block and content = 'a,b'` is (and its comma
/// must come back exactly, with no inserted space).
///
/// Reuse of the pinned parser is deliberate (D-14): a handwritten recognition
/// grammar would be a second answer to "is this a macro?".
/// Bounded inline document parser supplied by the caller
/// (`tine_text::bound::parse_inline_bounded`).
pub(crate) type InlineParse = fn(&str, &str) -> Option<Vec<lsdoc::ast::Inline>>;

pub fn recognizable_macro(
    name: &str,
    argument: &str,
    format: &JournalFormat,
    parse_inline: InlineParse,
) -> Result<(), Diagnostic> {
    let wrapped = format_macro_literal(name, Some(argument));
    let refuse = |message: String| {
        Err(Diagnostic::new(DiagnosticKind::Syntax, message)
            .with_span(Some(Span::from_byte_range(argument, 0, argument.len()))))
    };
    let family = macro_dialect(name);
    let (_, options) = split_trailing_map(argument, family, format);
    // A final map's closing braces are consumed by the outer `}}`, so the AST
    // span stops that many bytes short of the wrapper. They are the ONLY bytes
    // allowed outside it (measured on lsdoc and on mldoc 1.5.7).
    let expected_end = wrapped.len() - map_end(argument, &options, family, format);

    for format in ["md", "org"] {
        let Some(nodes) = parse_inline(&wrapped, format) else {
            return refuse(format!(
                "the `{{{{{name}}}}}` macro is nested too deeply to read"
            ));
        };
        let recognized = matches!(
            nodes.first(),
            Some(lsdoc::ast::Inline::Macro {
                name: parsed,
                span: Some(lsdoc::ast::Span(0, end)),
                ..
            }) if parsed.eq_ignore_ascii_case(name) && *end == expected_end
        );
        if !recognized {
            let reader = if format == "org" { "Org" } else { "Markdown" };
            return refuse(format!(
                "the {reader} reader does not read this back as one `{{{{{name}}}}}` macro"
            ));
        }
    }

    // The AST argument is lossy by construction; the raw reader is the transport,
    // so it must recover the complete form and options from the same bytes.
    match query_macro_extent(&wrapped) {
        Some(extent)
            if extent.start == 0
                && extent.end == wrapped.len()
                && extent.name.eq_ignore_ascii_case(name)
                && extent.argument == argument => {}
        _ => {
            return refuse(
                "the raw query reader cannot recover this macro's argument unchanged".to_string(),
            )
        }
    }
    Ok(())
}

/// Format an existing macro name and optional argument as literal text.
/// Copies the supplied spelling verbatim in linear time, with no reads or I/O.
pub fn format_macro_literal(name: &str, argument: Option<&str>) -> String {
    let (separator, argument) = argument.map_or(("", ""), |arg| (" ", arg));
    format!("{{{{{name}{separator}{argument}}}}}")
}

/// Enclose an argument in its family's query macro. Copies the supplied bytes
/// verbatim. It does not interpret or validate their contents.
pub fn format_query_macro(argument: &str, family: FormFamily) -> String {
    format_macro_literal(super::macro_names::macro_name(family), Some(argument))
}

/// Check the lexical gate and confirm both document readers recover the macro.
/// Keeps the printer's located refusal. Pure, linear in the argument size.
pub fn check_macro_argument(
    argument: &str,
    family: FormFamily,
    format: &JournalFormat,
    parse_inline: InlineParse,
) -> Result<(), Diagnostic> {
    macro_safe(argument, family, format)?;
    let name = super::macro_names::macro_name(family);
    recognizable_macro(name, argument, format, parse_inline)
}

#[cfg(test)]
#[path = "macro_write_tests.rs"]
mod macro_write_tests;

#[cfg(test)]
mod tests {
    use super::*;

    fn split_trailing_map(argument: &str, family: FormFamily) -> (String, String) {
        super::split_trailing_map(argument, family, &JournalFormat::default())
    }

    fn macro_safe(argument: &str, family: FormFamily) -> Result<(), Diagnostic> {
        super::macro_safe(argument, family, &JournalFormat::default())
    }

    fn recognizable_macro(name: &str, argument: &str) -> Result<(), Diagnostic> {
        super::recognizable_macro(
            name,
            argument,
            &JournalFormat::default(),
            tine_text::bound::parse_inline_bounded,
        )
    }

    #[test]
    fn b_query_extent_work_is_one_pass_for_hostile_and_benign_extremes() {
        for (raw, expected) in [
            ("{{query x ".repeat(500), 0),
            ("{{query (task TODO)}} ".repeat(2_000), 2_000),
        ] {
            SCAN_WORK.with(|w| w.set(0));
            assert_eq!(query_macro_extents(&raw).len(), expected);
            let work = SCAN_WORK.with(std::cell::Cell::get);
            assert!(
                work <= 2 * raw.len(),
                "I-22: query macro extent scanning must visit bytes once; {work} work for {} bytes",
                raw.len()
            );
        }
    }

    // --- C5b: page-reference operands after a comma ------------------------

    #[test]
    fn a_page_reference_after_a_comma_is_parenthesized_and_nothing_else_moves() {
        assert_eq!(
            guard_page_ref_arguments("@block and any(children, [[a]])"),
            "@block and any(children, ([[a]]))"
        );
        assert_eq!(
            guard_page_ref_arguments("@block and none(children, [[a]] or [[b]], x)"),
            "@block and none(children, ([[a]] or [[b]]), x)"
        );
        // Not after a comma, inside a string, or already parenthesized.
        for untouched in [
            "@block and [[a]] and tag('t')",
            "@block and content like '%x, [[a]]%'",
            "@block and any(children, ([[a]]))",
            "@block and any(children, 中文 and [[a]])",
        ] {
            assert_eq!(guard_page_ref_arguments(untouched), untouched);
        }
        let once = guard_page_ref_arguments("@block and any(children, [[a]])");
        assert_eq!(guard_page_ref_arguments(&once), once, "idempotent");
    }

    // --- C1: the one splitter ---------------------------------------------

    #[test]
    fn split_takes_the_trailing_map_off_an_og_form() {
        assert_eq!(
            split_trailing_map("(task TODO) {:title \"T\"}", FormFamily::Edn),
            ("(task TODO)".to_string(), "{:title \"T\"}".to_string())
        );
    }

    #[test]
    fn split_takes_the_trailing_map_off_a_tql_form() {
        assert_eq!(
            split_trailing_map("@block and [[a]] {:title \"T\"}", FormFamily::Tql),
            ("@block and [[a]]".to_string(), "{:title \"T\"}".to_string())
        );
    }

    /// X4: a whole advanced `{:query …}` map is the FORM. Splitting it would
    /// leave an empty query and an "options map" that is the entire datalog.
    #[test]
    fn split_never_mistakes_a_whole_advanced_map_for_options() {
        let advanced = "{:query [:find (pull ?b [*]) :where [?b :block/marker \"TODO\"]]}";
        assert_eq!(
            split_trailing_map(advanced, FormFamily::Edn),
            (advanced.to_string(), String::new())
        );
    }

    #[test]
    fn split_takes_a_map_that_follows_a_whole_advanced_map() {
        let form = "{:query [:find ?b :where [?b :block/marker \"TODO\"]]}";
        let arg = format!("{form} {{:title \"T\"}}");
        assert_eq!(
            split_trailing_map(&arg, FormFamily::Edn),
            (form.to_string(), "{:title \"T\"}".to_string())
        );
    }

    /// §4.3.1's named fixtures: `{`, `}` and `;` inside a TQL literal.
    #[test]
    fn split_protects_braces_and_semicolons_inside_a_tql_literal() {
        for form in [
            "content = '{'",
            "content = '}'",
            "content = '; not a comment'",
        ] {
            let arg = format!("{form} {{:title \"T\"}}");
            assert_eq!(
                split_trailing_map(&arg, FormFamily::Tql),
                (form.to_string(), "{:title \"T\"}".to_string()),
                "TQL literal in {form} must not be scanned as EDN"
            );
        }
    }

    /// The same characters inside an OG double-quoted string.
    #[test]
    fn split_protects_braces_and_semicolons_inside_an_og_string() {
        for form in [
            "(property k \"{\")",
            "(property k \"}\")",
            "(property k \"; not a comment\")",
        ] {
            let arg = format!("{form} {{:title \"T\"}}");
            assert_eq!(
                split_trailing_map(&arg, FormFamily::Edn),
                (form.to_string(), "{:title \"T\"}".to_string()),
                "OG string in {form} must protect its delimiters"
            );
        }
    }

    #[test]
    fn split_ignores_an_unbalanced_brace_inside_a_literal_before_a_real_map() {
        assert_eq!(
            split_trailing_map("content = '}' {:title \"T\"}", FormFamily::Tql),
            ("content = '}'".to_string(), "{:title \"T\"}".to_string())
        );
        assert_eq!(
            split_trailing_map("(property k \"}\") {:title \"T\"}", FormFamily::Edn),
            (
                "(property k \"}\")".to_string(),
                "{:title \"T\"}".to_string()
            )
        );
    }

    #[test]
    fn a_form_ending_in_a_literal_that_ends_with_a_brace_has_no_map() {
        assert_eq!(
            split_trailing_map("content = 'a}'", FormFamily::Tql),
            ("content = 'a}'".to_string(), String::new())
        );
        assert_eq!(
            split_trailing_map("(property k \"a}\")", FormFamily::Edn),
            ("(property k \"a}\")".to_string(), String::new())
        );
    }

    /// An EDN symbol's apostrophe is not a SQL string: the `'` in `#'foo` must
    /// not swallow the rest of an OG/advanced form.
    #[test]
    fn an_edn_apostrophe_is_not_a_sql_string() {
        assert_eq!(
            split_trailing_map("(property k #'sym) {:title \"T\"}", FormFamily::Edn),
            (
                "(property k #'sym)".to_string(),
                "{:title \"T\"}".to_string()
            )
        );
    }

    /// A semicolon in TQL form text is data, not a comment, so it may not hide
    /// the options map from the split.
    #[test]
    fn a_semicolon_in_tql_form_text_is_not_a_comment() {
        assert_eq!(
            split_trailing_map("content = 'a;b' {:title \"T\"}", FormFamily::Tql),
            ("content = 'a;b'".to_string(), "{:title \"T\"}".to_string())
        );
    }

    /// Inside the map, semicolon comments and strings protect delimiters
    /// whatever the form family was — the map is EDN either way.
    #[test]
    fn the_options_map_is_edn_even_under_a_tql_form() {
        let arg = "@block {:title \"a}b\" :note \"x\"}";
        assert_eq!(
            split_trailing_map(arg, FormFamily::Tql),
            (
                "@block".to_string(),
                "{:title \"a}b\" :note \"x\"}".to_string()
            )
        );
    }

    #[test]
    fn a_page_ref_holding_braces_is_opaque_to_the_split() {
        assert_eq!(
            split_trailing_map("[[a{b}c]] {:title \"T\"}", FormFamily::Tql),
            ("[[a{b}c]]".to_string(), "{:title \"T\"}".to_string())
        );
    }

    // --- C7: the raw extent reader ----------------------------------------

    #[test]
    fn extent_covers_a_nested_options_map_not_the_first_double_brace() {
        let raw = "before {{query (task TODO) {:title \"T\"}}} after";
        let found = query_macro_extent(raw).expect("a macro");
        assert_eq!(
            &raw[found.start..found.end],
            "{{query (task TODO) {:title \"T\"}}}"
        );
        assert_eq!(found.name, "query");
        assert_eq!(found.argument, "(task TODO) {:title \"T\"}");
    }

    /// The reason this reader exists: the document parser's AST argument for
    /// this text is the two fragments `@block and content = 'a` / `b'`, and
    /// rejoining them inserts a separator the author never wrote.
    #[test]
    fn extent_recovers_a_comma_exactly_where_the_ast_argument_splits_it() {
        let raw = "{{tine-query @block and content = 'a,b'}}";
        let found = query_macro_extent(raw).expect("a macro");
        assert_eq!(found.argument, "@block and content = 'a,b'");
        assert_eq!(found.end, raw.len());
    }

    #[test]
    fn extent_is_not_ended_early_by_braces_inside_a_literal_or_a_page_ref() {
        for raw in [
            "{{tine-query content = '}}'}}",
            "{{query (property k \"}}\")}}",
            "{{tine-query [[a}}b]]}}",
        ] {
            let found = query_macro_extent(raw).unwrap_or_else(|| panic!("a macro in {raw}"));
            assert_eq!(found.end, raw.len(), "{raw} must consume its full extent");
        }
    }

    #[test]
    fn extent_reads_both_macro_names_and_no_lookalike() {
        assert_eq!(
            query_macro_extent("{{tine-query @block}}").map(|e| e.name),
            Some("tine-query".to_string())
        );
        assert_eq!(
            query_macro_extent("{{query (task TODO)}}").map(|e| e.name),
            Some("query".to_string())
        );
        assert_eq!(query_macro_extent("{{embed ((abc))}}"), None);
        assert_eq!(query_macro_extent("{{query-table x}}"), None);
    }

    #[test]
    fn extents_find_every_macro_in_source_order_without_overlapping() {
        let raw = "a {{query (task TODO)}} b {{tine-query @block and [[x]]}} c";
        let found = query_macro_extents(raw);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].argument, "(task TODO)");
        assert_eq!(found[1].argument, "@block and [[x]]");
        assert!(
            found[0].end <= found[1].start,
            "extents consumed exactly once"
        );
    }

    #[test]
    fn an_unterminated_macro_is_not_an_extent() {
        assert_eq!(query_macro_extent("{{tine-query @block and [[x]]"), None);
    }

    // --- C5: macro safety --------------------------------------------------

    #[test]
    fn macro_safe_accepts_a_flat_options_map_at_the_very_end() {
        assert!(macro_safe("@block and [[a]] {:title \"T\"}", FormFamily::Tql).is_ok());
        assert!(macro_safe("(task TODO) {:title \"T\"}", FormFamily::Edn).is_ok());
    }

    /// The correction R1 makes to the old three-hazard rule: a lone `{` is not
    /// a refusal, a lone `}` is.
    #[test]
    fn a_lone_open_brace_is_safe_and_a_lone_close_brace_is_not() {
        assert!(macro_safe("content = '{'", FormFamily::Tql).is_ok());
        assert!(macro_safe("content = '}'", FormFamily::Tql).is_err());
    }

    #[test]
    fn macro_safe_refuses_line_breaks_and_set_literals() {
        assert!(macro_safe("@block\nand [[a]]", FormFamily::Tql).is_err());
        assert!(macro_safe("@block\r\nand [[a]]", FormFamily::Tql).is_err());
        assert!(macro_safe("content = '#{a}'", FormFamily::Tql).is_err());
    }

    #[test]
    fn macro_safe_refuses_a_space_between_the_options_brace_and_the_wrapper() {
        assert!(macro_safe("@block {:title \"T\"} ", FormFamily::Tql).is_err());
    }

    #[test]
    fn macro_safe_refuses_a_nested_map_inside_the_options() {
        assert!(macro_safe("@block {:title {:a 1}}", FormFamily::Tql).is_err());
    }

    #[test]
    fn a_macro_safety_refusal_is_located() {
        let diagnostic = macro_safe("content = '}'", FormFamily::Tql).expect_err("refused");
        assert_eq!(diagnostic.kind, DiagnosticKind::Syntax);
        assert!(diagnostic.span.is_some(), "a refusal points at the byte");
    }

    // --- C6: recognition ---------------------------------------------------

    #[test]
    fn recognition_accepts_the_canonical_macro_forms() {
        for (name, argument) in [
            ("tine-query", "@block and off([[a]]) and off([[b]])"),
            ("tine-query", "@block and not off([[a]])"),
            ("tine-query", "@block and [[a]] {:title \"T\"}"),
            ("query", "(task TODO) {:title \"T\"}"),
        ] {
            assert!(
                recognizable_macro(name, argument).is_ok(),
                "{name} / {argument} must be recognized"
            );
        }
    }

    /// §4.3.1's two pinned examples. Both pass every lexical check; only the
    /// real parser separates them.
    #[test]
    fn recognition_rejects_a_comma_that_exposes_a_reference_and_keeps_the_plain_one() {
        assert!(macro_safe("@block and content = 'a,[[b]]tail'", FormFamily::Tql).is_ok());
        assert!(
            recognizable_macro("tine-query", "@block and content = 'a,[[b]]tail'").is_err(),
            "a later-argument page reference is not a macro"
        );
        assert!(recognizable_macro("tine-query", "@block and content = 'a,b'").is_ok());
    }

    /// X1's consequence: a leading page reference takes the document parser's
    /// other argument alternative, which is why canonical macro output always
    /// starts with an explicit anchor.
    #[test]
    fn recognition_rejects_a_leading_page_reference_and_accepts_the_anchored_form() {
        assert!(recognizable_macro("tine-query", "[[b]] and task = 'TODO'").is_err());
        assert!(recognizable_macro("tine-query", "@block and [[b]] and task = 'TODO'").is_ok());
    }

    #[test]
    fn recognition_rejects_what_the_document_parser_turns_into_plain_text() {
        assert!(recognizable_macro("tine-query", "content = 'x}'").is_err());
        assert!(recognizable_macro("tine-query", "@block\nand [[a]]").is_err());
    }
}
