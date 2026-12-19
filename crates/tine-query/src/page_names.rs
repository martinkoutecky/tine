//! The page-name arguments of a block's query macros, as the query readers
//! take them (D-20261031-CMQ): the one reading the rename writer and the model
//! check both iterate. A parser-level answer, not part of either.

use std::ops::Range;

use crate::macro_text::split_trailing_map;
use crate::{macro_dialect, query_macro_extents, FormFamily};

/// One query macro read for its page names.
pub struct MacroPageNames {
    /// The macro's name (`query`, `tine-query`).
    pub name: String,
    /// The macro's whole argument text.
    pub argument: String,
    /// The query dialect of [`Self::name`].
    pub family: FormFamily,
    /// Where [`Self::argument`] starts in the block's raw text.
    pub argument_start: usize,
    /// Each page-name token (its range in the raw text) and the name it reads.
    pub names: Vec<(Range<usize>, String)>,
}

/// The query macros of a block's `raw` text with their page-name arguments:
/// what the OG DSL parse reads as a page name, and each TQL page-name literal.
/// `is_literal(at)` reports whether byte offset `at` lies inside code (in the
/// text or in a property's value); a macro there is no macro, and a macro the
/// query readers do not take as written (over a limit, an advanced query, an
/// argument that is not where its extent says) has no names.
/// Cost: one extent scan of `raw`; each macro's form parsed once.
pub fn macro_page_names(
    raw: &str,
    days: &tine_config::date::JournalFormat,
    mut is_literal: impl FnMut(usize) -> bool,
) -> Vec<MacroPageNames> {
    let mut out = Vec::new();
    if !raw.contains("{{") {
        return out;
    }
    for extent in query_macro_extents(raw) {
        if is_literal(extent.start) {
            continue;
        }
        let family = macro_dialect(&extent.name);
        let argument_end = extent.end - 2;
        let argument_start = argument_end - extent.argument.len();
        let (form, _) = split_trailing_map(&extent.argument, family, days);
        let form_start =
            argument_start + extent.argument.len() - extent.argument.trim_start().len();
        if raw.get(argument_start..argument_end) != Some(extent.argument.as_str())
            || !raw[form_start..].starts_with(form.as_str())
            || !crate::query_source_within_limit(&form)
            || !crate::query_nesting_within_limit(&form)
        {
            continue;
        }
        let names = match family {
            FormFamily::Tql => crate::tql::page_name_literals(&form),
            FormFamily::Edn if crate::is_advanced(&form) => Vec::new(),
            FormFamily::Edn => crate::og::page_name_arguments(&form, days),
        };
        out.push(MacroPageNames {
            name: extent.name,
            argument: extent.argument,
            family,
            argument_start,
            names: (names.into_iter())
                .map(|(range, name)| (form_start + range.start..form_start + range.end, name))
                .collect(),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::macro_page_names;
    use tine_config::date::JournalFormat;
    use tine_text::block_regions;
    use tine_text::property_value_code::{take_property_value_code_reads, PropertyValueCode};

    const OLD: &str = "{{tine-query @page and name = 'Old'}}";

    fn value_of(n: usize, mark: &str) -> String {
        (0..n)
            .map(|i| {
                if i % 2 == 1 {
                    format!("{mark}{OLD}{mark}")
                } else {
                    OLD.to_owned()
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn read_names(
        raw: &str,
        regions: &block_regions::BlockRegions,
        is_org: bool,
        days: &JournalFormat,
    ) -> usize {
        let mut code = PropertyValueCode::new(raw, regions, is_org);
        macro_page_names(raw, days, |at| code.literal_at(at)).len()
    }

    #[test]
    fn a_value_with_many_macros_is_read_once() {
        let days = JournalFormat::default();
        for n in [1, 2, 10, 400] {
            let md = value_of(n, "`");
            let org = value_of(n, "~");
            for (raw, is_org) in [
                (format!("x\nq:: {md}"), false),
                (format!("x\n:PROPERTIES:\n:Q: {org}\n:END:"), true),
            ] {
                let regions = block_regions::parse(&raw, is_org);
                take_property_value_code_reads();
                let found = read_names(&raw, &regions, is_org, &days);
                assert_eq!(found, n.div_ceil(2), "n = {n}, org = {is_org}");
                assert_eq!(
                    take_property_value_code_reads(),
                    1,
                    "n = {n}, org = {is_org}"
                );
            }
        }
    }

    #[test]
    fn values_without_a_macro_are_not_read() {
        let days = JournalFormat::default();
        let raw = format!("{OLD}\na:: plain\nb:: `code`\nc:: {{{{embed [[Keep]]}}}}");
        let regions = block_regions::parse(&raw, false);
        take_property_value_code_reads();
        assert_eq!(read_names(&raw, &regions, false, &days), 1);
        assert_eq!(take_property_value_code_reads(), 0);
    }

    #[test]
    fn each_value_holding_a_macro_is_read_once() {
        let days = JournalFormat::default();
        let pre = format!("type:: {OLD} {OLD}");
        let b1 = format!("x {OLD}\na:: {OLD} `{OLD}` {OLD}\nb:: plain `code`\nc:: `{OLD}`");
        let b2 = format!("y\nd:: {OLD}");
        take_property_value_code_reads();
        let r0 = block_regions::parse_document(&pre, false);
        assert_eq!(read_names(&pre, &r0, false, &days), 2);
        let r1 = block_regions::parse(&b1, false);
        assert_eq!(read_names(&b1, &r1, false, &days), 3);
        let r2 = block_regions::parse(&b2, false);
        assert_eq!(read_names(&b2, &r2, false, &days), 1);
        // type, a, c, d.
        assert_eq!(take_property_value_code_reads(), 4);
    }
}
