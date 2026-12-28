//! The text of a query that its `{{tine-query …}}` macro cannot hold as typed:
//! how it is written, and how it is read.

use super::*;
use crate::tql_scan::{Piece, Scan};

/// The whole text of a query that its macro cannot hold: one capsule and nothing
/// else, not even the anchor every printed query begins with.
pub(crate) fn carried(text: &str) -> String {
    capsule(text, DiagnosticKind::Syntax)
}

/// The form of a `{{tine-query …}}` macro. One that is a capsule and nothing else
/// ([`carried`]) is a text its macro cannot hold: refused as a whole, whatever is
/// in it. That text is the source, for the box that shows it, and its errors are
/// the query's.
pub(crate) fn parse_tql_macro(
    form: &str,
    og_options: String,
    registry: &dyn crate::IndexRead,
) -> (Query, ViewSettings) {
    let (read, view) = parse_tql_with_options(form, og_options.clone(), registry);
    let Filter::Raw { text, .. } = &read.filter else {
        return (read, view);
    };
    if carried(text) != form {
        return (read, view);
    }
    let (mut query, view) = parse_tql_with_options(text, og_options, registry);
    if !query.is_invalid() {
        query.diagnostics.push(not_held(text));
    }
    query.filter = Filter::False;
    (query, view)
}

/// Why a macro cannot hold `text`, which has no mistake: a sign in a quoted text
/// or a page name, for which there is no other spelling.
fn not_held(text: &str) -> Diagnostic {
    let mut scan = Scan::new(text);
    let mut at = 0;
    while at < text.len() {
        let (piece, end) = scan.piece(at);
        let token = &text[at..end];
        let behind_comma = |(i, _): &(usize, &str)| token[..*i].trim_end().ends_with(',');
        let link = token.match_indices("[[").find(behind_comma);
        let sign = [
            (token.find('}'), "`}`", 1),
            (token.find("#{"), "`#{`", 2),
            (token.find(['\r', '\n']), "a line end", 1),
            (link.map(|(i, _)| i), "`[[` behind a comma", 2),
        ];
        let first = (sign.into_iter())
            .filter_map(|(found, name, len)| Some((at + found?, name, len)))
            .min_by_key(|(found, ..)| *found);
        if let (Piece::Quoted | Piece::Link | Piece::Tag, Some((from, name, len))) = (piece, first)
        {
            let message = format!("{name} cannot stand in a quoted text or a page name here, so this query does not run");
            return Diagnostic::new(DiagnosticKind::Syntax, message)
                .with_span(Some(Span::from_byte_range(text, from, from + len)));
        }
        at = end;
    }
    let message = "this text is kept in coded form and does not run: change it to save it anew";
    Diagnostic::new(DiagnosticKind::Syntax, message)
}
