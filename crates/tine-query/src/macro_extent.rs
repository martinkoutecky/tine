//! Native and wasm raw query macro extents, compiled from this one source.
//! O(raw bytes) time and space, no query IR, render context or I/O. Offsets are
//! UTF-8 bytes; the frontend converts them to UTF-16 at its boundary. Malformed
//! or unterminated candidates are omitted; arguments remain authored bytes.
use super::macro_names::macro_dialect;
use super::macro_text::cut_short;
use tine_base::macro_names::QUERY_MACRO_NAMES;

/// Which grammar's literals protect a delimiter while splitting an argument.
///
/// This is a property of the text being scanned, not of the query: an OG or
/// advanced form is EDN-shaped (`"…"` strings, `;` comments), a TQL form is
/// SQL-shaped (`'…'` strings with `''` doubling). Inside an options map the
/// EDN rules always apply, whichever family the form was — the map is EDN
/// either way (§4.3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormFamily {
    /// `{{query …}}`: the OG DSL and the advanced `{:query …}` map.
    Edn,
    /// `{{tine-query …}}`: TQL.
    Tql,
}

#[cfg(test)]
thread_local! {
    pub(super) static SCAN_WORK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[inline(always)]
fn scan_work(_bytes: usize) {
    #[cfg(test)]
    SCAN_WORK.with(|w| w.set(w.get() + _bytes));
}

/// Index just past an EDN double-quoted string opening at `at`; end of input if
/// unterminated. Only `\` escapes the next byte.
pub(super) fn edn_string_end(text: &str, at: usize) -> usize {
    tine_base::edn::string_end(text, at).unwrap_or(text.len())
}

/// Index just past an SQL quoted token (`'…'` literal or `"…"` identifier)
/// opening at `at`; end of input if unterminated. SQL doubles the quote rather
/// than backslash-escaping it.
pub(super) fn sql_quoted_end(text: &str, at: usize, quote: u8) -> usize {
    let bytes = text.as_bytes();
    let mut j = at + 1;
    while j < bytes.len() {
        if bytes[j] == quote {
            if bytes.get(j + 1) == Some(&quote) {
                j += 2;
                continue;
            }
            return j + 1;
        }
        j += 1;
    }
    text.len()
}

/// Index just past a `[[page ref]]` opening at `at`; end of input if
/// unterminated. Page refs do not nest, so the first `]]` closes it.
pub(super) fn page_ref_end(text: &str, at: usize) -> usize {
    past(text, at + 2, "]]")
}

/// Index just past the next `mark` from `at` on; end of input without one.
pub(super) fn past(text: &str, at: usize, mark: &str) -> usize {
    text[at..]
        .find(mark)
        .map_or(text.len(), |n| at + n + mark.len())
}

/// The end of the line `at` is in, before its line break.
pub(super) fn line_end(text: &str, at: usize) -> usize {
    text[at..].find('\n').map_or(text.len(), |n| at + n)
}

/// One query macro as it sits in the ORIGINAL raw source.
///
/// `argument` is the exact byte slice between the macro name and the closing
/// braces — never a rejoin of the document parser's comma-split arguments, and
/// never missing the options map's closing brace the way the AST's argument is
/// (§4.3.1, measured on installed mldoc 1.5.7 and on the pinned `lsdoc`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct MacroExtent {
    /// Byte offset of the opening `{{`.
    pub start: usize,
    /// Byte offset just past the closing `}}`.
    pub end: usize,
    /// Canonical query macro name.
    pub name: String,
    /// Verbatim argument, with the wrapper's single leading space removed.
    pub argument: String,
    /// Why the argument cannot be read: a `}}` inside it cut it short.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cut: Option<String>,
}

/// The first query macro in `raw`, or `None`. O(raw bytes).
pub fn query_macro_extent(raw: &str) -> Option<MacroExtent> {
    macro_extents(raw).next()
}

/// Every query macro in source order, with no overlapping extents.
/// O(raw bytes) time and space.
pub fn query_macro_extents(raw: &str) -> Vec<MacroExtent> {
    macro_extents(raw).collect()
}

fn macro_name_at(raw: &str, start: usize) -> Option<&'static str> {
    let rest = raw.get(start + 2..)?;
    QUERY_MACRO_NAMES
        .iter()
        .copied()
        .filter(|candidate| {
            rest.get(..candidate.len())
                .is_some_and(|head| head.eq_ignore_ascii_case(candidate))
                && matches!(
                    rest.as_bytes().get(candidate.len()),
                    None | Some(b' ' | b'\t' | b'}')
                )
        })
        .max_by_key(|candidate| candidate.len())
}

/// A macro ends at the first `}}` after its start, as for the document parser.
/// Nothing in the argument hides one: no string, link, comment or map. Only
/// braces the argument leaves open are closed by the `}` that follow directly,
/// which the parser leaves outside (`{:title "T"}}}`). The parser reads no
/// macro past a lone `}` or a line break: one that begins behind it is not part
/// of this one.
fn macro_extents(raw: &str) -> impl Iterator<Item = MacroExtent> + '_ {
    let mut at = 0usize;
    std::iter::from_fn(move || loop {
        let start = at + raw[at..].find("{{")?;
        let Some(name) = macro_name_at(raw, start) else {
            at = start + 2;
            continue;
        };
        let argument = start + 2 + name.len();
        let mut drawn = true;
        let mut marks = raw[argument..].match_indices(['{', '}', '\n', '\r']);
        let close = marks.find_map(|(offset, mark)| {
            let here = argument + offset;
            let ends = raw[here..].starts_with("}}");
            drawn &= mark == "{" || ends;
            let begins = !drawn && raw[here..].starts_with("{{");
            (ends || begins && macro_name_at(raw, here).is_some()).then_some(here)
        })?;
        scan_work(close - start);
        at = close;
        if raw[close..].starts_with('{') {
            continue;
        }
        let closed = raw[argument..close].matches('}').count();
        let open = raw[argument..close].matches('{').count();
        let after = raw[close + 2..].bytes().take(open.saturating_sub(closed));
        at = close + 2 + after.take_while(|byte| *byte == b'}').count();
        let argument = &raw[argument..at - 2];
        let argument = argument.strip_prefix(' ').unwrap_or(argument);
        return Some(MacroExtent {
            start,
            end: at,
            name: name.to_string(),
            argument: argument.to_string(),
            cut: cut_short(argument, macro_dialect(name)).map(|refusal| refusal.message),
        });
    })
}

#[cfg(test)]
mod sql_quoted_end_tests {
    use super::sql_quoted_end;

    #[test]
    fn one_scanner_closes_both_sql_quote_kinds_and_doubles_through_escapes() {
        for quote in [b'\'', b'"'] {
            let q = quote as char;
            let closed = format!("{q}a{q}{q}b{q} tail");
            assert_eq!(
                sql_quoted_end(&closed, 0, quote),
                6,
                "doubled quote stays inside"
            );
            let plain = format!("x {q}ab{q}c");
            assert_eq!(sql_quoted_end(&plain, 2, quote), 6);
            let open = format!("{q}never closed");
            assert_eq!(
                sql_quoted_end(&open, 0, quote),
                open.len(),
                "unterminated runs to the end"
            );
            let trailing_double = format!("{q}a{q}{q}");
            assert_eq!(
                sql_quoted_end(&trailing_double, 0, quote),
                trailing_double.len()
            );
        }
        // The other quote kind is ordinary text inside a literal.
        assert_eq!(sql_quoted_end("'a\"b'", 0, b'\''), 5);
    }
}
