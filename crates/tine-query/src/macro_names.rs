use super::FormFamily;

use tine_base::macro_names::QUERY_MACRO_NAMES;

const TQL_MACRO_NAME: &str = QUERY_MACRO_NAMES[1];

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
