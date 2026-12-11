//! The query macro spellings shared by document readers and the query parser.

/// The supported query macro names. The order follows the query grammar:
/// EDN first for the authoring scaffold, then TQL. Macro extent scans match
/// the longest name.
pub const QUERY_MACRO_NAMES: [&str; 2] = ["query", "tine-query"];

/// Whether `name` is one of [`QUERY_MACRO_NAMES`], case-insensitively and as a
/// WHOLE name (§7.9).
///
/// The ONE recognizer for "is this macro a query", so a neighbour cannot answer
/// it with its own `name == "query"` and thereby publish `{{tine-query …}}` as
/// literal text (Y1). Callers hold a name the document parser already tokenized;
/// callers holding raw bytes want `query_macro_extent` instead.
pub fn is_query_macro_name(name: &str) -> bool {
    QUERY_MACRO_NAMES
        .iter()
        .any(|candidate| name.eq_ignore_ascii_case(candidate))
}
