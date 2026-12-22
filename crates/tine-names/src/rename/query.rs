//! Query-macro dialect hooks invoked by rename and `cm_check` without
//! making `tine-names` depend on `tine-query`.
//!
//! `tine-query` owns macro extent recognition, page-name argument extraction,
//! operand respelling, and round-trip argument checks. Every production caller
//! passes `tine_store::query_rename_macros()` through a required
//! `&dyn QueryMacros` on `RenameFormat` and `cm_check` so no call site can
//! silently skip stored query operands.

use std::ops::Range;
use tine_config::date::JournalFormat as Days;
use tine_text::block_regions::BlockRegions;

/// One query macro's page-name arguments, in the block's raw text offsets.
pub struct QueryMacroPages {
    /// Macro name (`query`, `tine-query`).
    pub name: String,
    /// Whole macro argument text.
    pub argument: String,
    /// Byte offset where [`Self::argument`] starts in the block's raw text.
    pub argument_start: usize,
    /// Each page-name token range (in raw text offsets) and decoded name.
    pub names: Vec<(Range<usize>, String)>,
}

/// Narrow query-macro dialect interface injected into rename and `cm_check`.
pub trait QueryMacros: Sync + std::panic::RefUnwindSafe {
    /// Page-name arguments of every active query macro in `raw`.
    fn page_names(&self, raw: &str, r: &BlockRegions, org: bool, d: &Days) -> Vec<QueryMacroPages>;
    /// Whether `range` lies inside a query macro extent in `raw`.
    fn in_query_macro(&self, raw: &str, range: &Range<usize>) -> bool;
    /// Respell one page-name operand `token` of a `macro_name` query for `to`, whose tag is written `tag`.
    fn respell_operand(&self, macro_name: &str, token: &str, to: &str, tag: &str) -> String;
    /// Whether a rewritten `argument` for `macro_name` still parses legally.
    fn check_argument(&self, macro_name: &str, argument: &str, days: &Days) -> bool;
}

#[cfg(test)]
pub(crate) mod test_query_macros {
    use super::{QueryMacroPages, QueryMacros};
    use std::ops::Range;
    use tine_config::date::JournalFormat;
    use tine_text::block_regions::BlockRegions;
    use tine_text::bound::parse_inline_bounded;
    use tine_text::property_value_code::PropertyValueCode;

    pub(crate) struct TestQueryMacros;

    impl QueryMacros for TestQueryMacros {
        fn page_names(
            &self,
            raw: &str,
            regions: &BlockRegions,
            is_org: bool,
            days: &JournalFormat,
        ) -> Vec<QueryMacroPages> {
            let mut code = PropertyValueCode::new(raw, regions, is_org);
            tine_query::page_names::macro_page_names(raw, days, |at| code.literal_at(at))
                .into_iter()
                .map(|query| QueryMacroPages {
                    name: query.name,
                    argument: query.argument,
                    argument_start: query.argument_start,
                    names: query.names,
                })
                .collect()
        }

        fn in_query_macro(&self, raw: &str, range: &Range<usize>) -> bool {
            tine_query::query_macro_extents(raw)
                .iter()
                .any(|extent| extent.start <= range.start && range.end <= extent.end)
        }

        fn respell_operand(&self, macro_name: &str, token: &str, to: &str, tag: &str) -> String {
            let family = tine_query::macro_dialect(macro_name);
            tine_query::print::respell_page_operand(family, token, to, tag)
        }

        fn check_argument(&self, macro_name: &str, argument: &str, days: &JournalFormat) -> bool {
            let family = tine_query::macro_dialect(macro_name);
            tine_query::macro_text::check_macro_argument(
                argument,
                family,
                days,
                parse_inline_bounded,
            )
            .is_ok()
        }
    }
}
