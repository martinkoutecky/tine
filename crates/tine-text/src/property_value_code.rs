//! Code inside a block's property values, read lazily once per value.

use crate::block_regions::{parse, BlockRegions, Range};

/// Where the code is in one block's literal regions and property values, each
/// property value read at most once.
///
/// The outline parser reads a property line as one `Properties` node and keeps
/// each value as text, which is why the block's literal regions end at the
/// node; the app shows the value as inline text (`PagePropertyValue`), so the
/// value parsed on its own says what is code there (a backtick span, an Org
/// `=…=` or `~…~` span).
pub struct PropertyValueCode<'a> {
    raw: &'a str,
    regions: &'a BlockRegions,
    is_org: bool,
    read: std::collections::HashMap<usize, Vec<Range>>,
}

impl<'a> PropertyValueCode<'a> {
    pub fn new(raw: &'a str, regions: &'a BlockRegions, is_org: bool) -> Self {
        Self {
            raw,
            regions,
            is_org,
            read: std::collections::HashMap::new(),
        }
    }

    /// Whether `at` (an offset in `raw`) is inside a literal region of `regions`
    /// or inside code written in a property's value.
    pub fn literal_at(&mut self, at: usize) -> bool {
        if self.regions.literal_at(at) {
            return true;
        }
        let properties = &self.regions.properties;
        let index = properties.partition_point(|p| p.value_range.1 <= at);
        let Some(property) = properties.get(index).filter(|p| p.value_range.contains(at)) else {
            return false;
        };
        let code = self.read.entry(index).or_insert_with(|| {
            #[cfg(any(test, feature = "test-counters"))]
            VALUE_PARSES.with(|reads| reads.set(reads.get() + 1));
            parse(property.value_range.slice(self.raw), self.is_org).literals
        });
        let at = at - property.value_range.0;
        let next = code.partition_point(|range| range.1 <= at);
        code.get(next).is_some_and(|range| range.0 <= at)
    }
}

#[cfg(any(test, feature = "test-counters"))]
thread_local! {
    static VALUE_PARSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(any(test, feature = "test-counters"))]
pub fn take_property_value_code_reads() -> usize {
    VALUE_PARSES.with(|reads| reads.replace(0))
}
