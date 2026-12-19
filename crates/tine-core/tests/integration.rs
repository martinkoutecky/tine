//! One integration executable; module names retain each source suite in test filters.

#[path = "asset_live.rs"]
mod asset_live;

#[path = "author_editing.rs"]
mod author_editing;

#[path = "audit_rn_b.rs"]
mod audit_rn_b;

#[path = "block_region_ratchet.rs"]
mod block_region_ratchet;

#[path = "block_regions.rs"]
mod block_regions;

#[path = "graph_config_defaults.rs"]
mod graph_config_defaults;

#[path = "bounded_projection.rs"]
mod bounded_projection;

#[path = "linkable_page_property_refs.rs"]
mod linkable_page_property_refs;

#[path = "lsdoc_parse_boundary.rs"]
mod lsdoc_parse_boundary;

#[path = "mixed_code_edit.rs"]
mod mixed_code_edit;

#[path = "no_file_io.rs"]
mod no_file_io;

#[path = "og_b_door2_reference.rs"]
mod og_b_door2_reference;

#[path = "og_b_store_integrity.rs"]
mod og_b_store_integrity;

#[path = "og_differential_pages.rs"]
mod og_differential_pages;

#[path = "og_dupd2.rs"]
mod og_dupd2;

#[path = "og_dupf05.rs"]
mod og_dupf05;

#[path = "og_gh644_property_blank_line.rs"]
mod og_gh644_property_blank_line;

#[path = "og_gh644_f2_quote_property_group.rs"]
mod og_gh644_f2_quote_property_group;

#[path = "cm_rename_retained_bytes.rs"]
mod cm_rename_retained_bytes;

#[path = "og_p10_journal_date_cost.rs"]
mod og_p10_journal_date_cost;

#[path = "og_p10_projection_cost.rs"]
mod og_p10_projection_cost;

#[path = "og_p12_parser.rs"]
mod og_p12_parser;

#[path = "og_r_facets_fixture.rs"]
mod og_r_facets_fixture;

#[path = "org_headline_refs.rs"]
mod org_headline_refs;

#[path = "page_filename_identity.rs"]
mod page_filename_identity;

#[path = "page_header_panic.rs"]
mod page_header_panic;

#[path = "query_edn_spans.rs"]
mod query_edn_spans;

#[path = "region_edit_regressions.rs"]
mod region_edit_regressions;

#[path = "roundtrip.rs"]
mod roundtrip;

#[path = "serialization_layout.rs"]
mod serialization_layout;

/// No-op `QueryMacros` for `tine-core` integration tests that exercise non-query rewrites.
pub(crate) struct NoQueries;

impl tine_names::rename::QueryMacros for NoQueries {
    fn page_names(
        &self,
        _: &str,
        _: &tine_text::block_regions::BlockRegions,
        _: bool,
        _: &tine_config::date::JournalFormat,
    ) -> Vec<tine_names::rename::QueryMacroPages> {
        Vec::new()
    }
    fn in_query_macro(&self, _: &str, _: &std::ops::Range<usize>) -> bool {
        false
    }
    fn respell_operand(&self, _: &str, token: &str, _: &str) -> String {
        token.to_owned()
    }
    fn check_argument(&self, _: &str, _: &str, _: &tine_config::date::JournalFormat) -> bool {
        false
    }
}

pub(crate) fn no_query_format(
    names: tine_config::FileNameFormat,
) -> tine_names::refs::RenameFormat<'static> {
    tine_names::refs::RenameFormat::with_names(names, &NoQueries)
}
