use super::FormFamily;

const TQL_MACRO_NAME: &str = "tine-query";

/// The supported query macro names. The legacy spelling comes first for the
/// window's authoring scaffold. Macro extent scans match the longest name.
pub const QUERY_MACRO_NAMES: [&str; 2] = ["query", TQL_MACRO_NAME];

pub(super) fn macro_name(family: FormFamily) -> &'static str {
    QUERY_MACRO_NAMES[usize::from(family == FormFamily::Tql)]
}

/// The literal grammar a whole macro name implies, using ASCII case folding.
/// The TQL spelling selects TQL. All other names use the EDN grammar, including
/// the legacy OG or advanced query spelling. No allocation or I/O.
pub fn macro_dialect(name: &str) -> FormFamily {
    if name.eq_ignore_ascii_case(TQL_MACRO_NAME) {
        FormFamily::Tql
    } else {
        FormFamily::Edn
    }
}
