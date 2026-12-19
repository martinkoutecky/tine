//! Concrete `tine_names::rename::QueryMacros` adapter backed by `tine_query`.

use std::ops::Range;
use tine_config::date::JournalFormat as Days;
use tine_names::rename::{tag_for, QueryMacroPages, QueryMacros};
use tine_query::{
    macro_dialect, macro_text::check_macro_argument, page_names::macro_page_names,
    print::respell_page_operand, query_macro_extents,
};
use tine_text::block_regions::BlockRegions;
use tine_text::bound::parse_inline_bounded;
use tine_text::property_value_code::PropertyValueCode;

pub(super) struct QueryRenameMacros;

impl QueryMacros for QueryRenameMacros {
    fn page_names(&self, raw: &str, r: &BlockRegions, org: bool, d: &Days) -> Vec<QueryMacroPages> {
        let mut code = PropertyValueCode::new(raw, r, org);
        macro_page_names(raw, d, |at| code.literal_at(at))
            .into_iter()
            .map(|q| QueryMacroPages {
                name: q.name,
                argument: q.argument,
                argument_start: q.argument_start,
                names: q.names,
            })
            .collect()
    }

    fn in_query_macro(&self, raw: &str, range: &Range<usize>) -> bool {
        query_macro_extents(raw)
            .iter()
            .any(|e| e.start <= range.start && range.end <= e.end)
    }

    fn respell_operand(&self, macro_name: &str, token: &str, to: &str) -> String {
        respell_page_operand(macro_dialect(macro_name), token, to, tag_for)
    }

    fn check_argument(&self, macro_name: &str, argument: &str, days: &Days) -> bool {
        check_macro_argument(
            argument,
            macro_dialect(macro_name),
            days,
            parse_inline_bounded,
        )
        .is_ok()
    }
}
