//! The page-name arguments of a block's query macros, as the query readers
//! take them (D-20261031-CMQ): the one reading the rename writer and the model
//! check both iterate. A parser-level answer, not part of either.

use std::collections::HashMap;
use std::ops::Range;
use tine_text::block_regions;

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
/// A macro in code (in the text or in a property's value) is no macro, and a
/// macro the query readers do not take as written (over a limit, an advanced
/// query, an argument that is not where its extent says) has no names.
/// Cost: one extent scan of `raw`; each macro's form parsed once; a property
/// value read for code at most once (`PropertyValueCode`).
pub fn macro_page_names(
    raw: &str,
    regions: &block_regions::BlockRegions,
    is_org: bool,
    days: &tine_config::date::JournalFormat,
) -> Vec<MacroPageNames> {
    let mut out = Vec::new();
    if !raw.contains("{{") {
        return out;
    }
    let mut value_code = PropertyValueCode::new(raw, regions, is_org);
    for extent in query_macro_extents(raw) {
        if regions.literal_at(extent.start) || value_code.contains(extent.start) {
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

/// Where the code is in the property values of one block, each value read once.
///
/// The outline parser reads a property line as one `Properties` node and keeps
/// each value as text, which is why the block's literal regions end at the
/// node; the app shows the value as inline text (`PagePropertyValue`), so the
/// value parsed on its own, as the parser would read it as text, says what is
/// code there (a backtick span, an Org `=…=` or `~…~` span).
///
/// Lower bound: a value holding a query macro is read once, however many
/// macros it holds (O(its bytes)), and a value without one is not read; each
/// macro is then a binary search of that read's code ranges. `properties` are
/// in source order and disjoint (`block_regions`' visitors append in source
/// order), and so are a parse's `literals` (sorted and merged).
struct PropertyValueCode<'a> {
    raw: &'a str,
    regions: &'a block_regions::BlockRegions,
    is_org: bool,
    /// The code ranges of each value already read, in the value's own offsets,
    /// by its index in `regions.properties`.
    read: HashMap<usize, Vec<block_regions::Range>>,
}

impl<'a> PropertyValueCode<'a> {
    fn new(raw: &'a str, regions: &'a block_regions::BlockRegions, is_org: bool) -> Self {
        Self {
            raw,
            regions,
            is_org,
            read: HashMap::new(),
        }
    }

    /// Whether `at` (an offset in `raw`) is inside code written in a property's
    /// value.
    fn contains(&mut self, at: usize) -> bool {
        let (raw, is_org, properties) = (self.raw, self.is_org, &self.regions.properties);
        let index = properties.partition_point(|property| property.value_range.1 <= at);
        let Some(property) = properties
            .get(index)
            .filter(|property| property.value_range.contains(at))
        else {
            return false;
        };
        let code = self.read.entry(index).or_insert_with(|| {
            #[cfg(test)]
            VALUE_PARSES.with(|reads| reads.set(reads.get() + 1));
            block_regions::parse(property.value_range.slice(raw), is_org).literals
        });
        let at = at - property.value_range.0;
        let next = code.partition_point(|range| range.1 <= at);
        code.get(next).is_some_and(|range| range.0 <= at)
    }
}

#[cfg(test)]
thread_local! {
    /// Property values read for code on this thread (tests reset it first).
    static VALUE_PARSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod tests {
    use super::{macro_page_names, VALUE_PARSES};
    use tine_config::date::JournalFormat;
    use tine_text::block_regions;

    const OLD: &str = "{{tine-query @page and name = 'Old'}}";

    fn value_reads() -> usize {
        VALUE_PARSES.with(|reads| reads.replace(0))
    }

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
                value_reads();
                let found = macro_page_names(&raw, &regions, is_org, &days);
                assert_eq!(found.len(), n.div_ceil(2), "n = {n}, org = {is_org}");
                assert_eq!(value_reads(), 1, "n = {n}, org = {is_org}");
            }
        }
    }

    #[test]
    fn values_without_a_macro_are_not_read() {
        let days = JournalFormat::default();
        let raw = format!("{OLD}\na:: plain\nb:: `code`\nc:: {{{{embed [[Keep]]}}}}");
        let regions = block_regions::parse(&raw, false);
        value_reads();
        let found = macro_page_names(&raw, &regions, false, &days);
        assert_eq!(found.len(), 1);
        assert_eq!(value_reads(), 0);
    }

    #[test]
    fn each_value_holding_a_macro_is_read_once() {
        let days = JournalFormat::default();
        let pre = format!("type:: {OLD} {OLD}");
        let b1 = format!("x {OLD}\na:: {OLD} `{OLD}` {OLD}\nb:: plain `code`\nc:: `{OLD}`");
        let b2 = format!("y\nd:: {OLD}");
        value_reads();
        let r0 = block_regions::parse_document(&pre, false);
        assert_eq!(macro_page_names(&pre, &r0, false, &days).len(), 2);
        let r1 = block_regions::parse(&b1, false);
        assert_eq!(macro_page_names(&b1, &r1, false, &days).len(), 3);
        let r2 = block_regions::parse(&b2, false);
        assert_eq!(macro_page_names(&b2, &r2, false, &days).len(), 1);
        // type, a, c, d.
        assert_eq!(value_reads(), 4);
    }
}
