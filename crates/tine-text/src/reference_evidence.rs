//! Canonical, source-addressed page-reference evidence.
//!
//! lsdoc decides which syntax is a reference and which source ranges are plain
//! visible text.  This module maps those parser spans back from Tine's
//! re-bulleted parse input to `DocBlock::raw`.

use crate::block_regions;
use std::ops::Range;

mod walk;
use crate::property_keys::{reference_parsing_suppressed, separated_by_commas};
use tine_base::macro_names::is_query_macro_name;
use tine_config::ParseConfig;
#[cfg(test)]
use walk::property_key_eligible;
#[cfg(feature = "test-counters")]
#[doc(hidden)]
pub use walk::slots::SLOT_WORK;
pub use walk::{
    header_alias_members, linkable_property_references_in, outermost_member, project_with_config,
    reference_rule, ProjectedPageRef, ReferenceSourceProjection, RewriteTarget, SlottedPageRef,
};

pub(crate) use walk::{markdown_directives, project_into, property_references_in};

/// One block's optional rename/check evidence, released with the file operation.
#[derive(Default)]
pub struct RenameSource {
    pub explicit: Vec<SlottedPageRef>,
    pub targets: Vec<RewriteTarget>,
}

mod og_built_in;
pub use og_built_in::{hidden_from_all_pages, is_og_built_in_page};

/// Borrowed view of the reference spans retained with a block projection.
/// The stored form is split (sparse vectors live behind the projection's
/// optional box); every reader works through this one view.
#[deny(missing_docs)]
#[derive(Debug, Clone, Copy)]
pub struct ReferenceSource<'a> {
    /// Explicit page references recognized by the parser.
    pub explicit: &'a [ProjectedPageRef],
    /// Byte ranges in the raw source eligible for plain-text matching.
    pub plain_ranges: PlainRangeList<'a>,
    /// Structural source ranges excluded from plain-text matching.
    pub withheld_ranges: &'a [Range<usize>],
}

/// The rewrite targets of one block source (see [`RewriteTarget`]), found by
/// the same walk as its references, over a fresh lsdoc parse. O(raw bytes)
/// plus one inline parse per macro argument.
pub fn rename_targets(raw: &str, is_org: bool) -> Vec<RewriteTarget> {
    let (text, _) = crate::render::parse_projection(raw, is_org);
    let regions = block_regions::from_blocks(raw, is_org, &text);
    let mut projection = ReferenceSourceProjection {
        rewrite_targets: Some(Vec::new()),
        ..Default::default()
    };
    project_into(
        &mut projection,
        raw,
        is_org,
        &text,
        &regions,
        ParseConfig::default_ref(),
        None,
    );
    projection.rewrite_targets.unwrap_or_default()
}

/// A view of a block's plain-search ranges: the stored form keeps one range
/// inline, and a build result or a longer list is a slice.
#[derive(Debug, Clone, Copy)]
pub enum PlainRangeList<'a> {
    /// The usual single range.
    One(u32, u32),
    /// Any number of ranges.
    Many(&'a [Range<usize>]),
}

impl<'a> PlainRangeList<'a> {
    /// The ranges, in source order.
    pub fn iter(self) -> impl Iterator<Item = Range<usize>> + 'a {
        let one = match self {
            Self::One(start, end) => Some(start as usize..end as usize),
            Self::Many(_) => None,
        };
        let many = match self {
            Self::One(..) => &[],
            Self::Many(ranges) => ranges,
        };
        one.into_iter().chain(many.iter().cloned())
    }
}

impl ReferenceSourceProjection {
    /// Borrow this build result as a [`ReferenceSource`].
    #[cfg(any(test, feature = "test-counters"))]
    #[doc(hidden)]
    pub fn as_source(&self) -> ReferenceSource<'_> {
        ReferenceSource {
            explicit: &self.explicit,
            plain_ranges: PlainRangeList::Many(&self.plain_ranges),
            withheld_ranges: &self.withheld_ranges,
        }
    }
}

/// Page candidates in accepted tags/alias/aliases values. Quoted values stay
/// literal; explicit and implicit references share the existing evidence.
/// O(properties + references), zero parses or allocation; inputs must be the
/// memoized regions and evidence of the same raw block.
pub fn linkable_property_names<'a>(
    projection: ReferenceSource<'a>,
    regions: &'a block_regions::BlockRegions,
) -> impl Iterator<Item = &'a str> {
    linkable_property_references(projection, regions).map(|reference| reference.name.as_str())
}

/// Parser-owned references inside applicable tags/alias/aliases values,
/// including explicit native wrappers. Quoted values stay literal.
/// O(properties + references), zero parses or allocation.
pub fn linkable_property_references<'a>(
    projection: ReferenceSource<'a>,
    regions: &'a block_regions::BlockRegions,
) -> impl Iterator<Item = &'a ProjectedPageRef> {
    linkable_property_references_in(projection.explicit.iter(), regions, |r| r).map(|(_, r)| r)
}

/// Project parser-claimed references and the remaining plain-search spans for
/// one block source. Work and allocation are bounded by that source's spans;
/// malformed ranges are omitted, and no graph state or files are touched.
pub fn project(raw: &str, is_org: bool, text: &crate::BlockText) -> ReferenceSourceProjection {
    project_with_config(
        raw,
        is_org,
        text,
        &block_regions::from_blocks(raw, is_org, text),
        ParseConfig::default_ref(),
    )
}

#[cfg(test)]
mod doc_tests;
// The same fixtures supply expected rename and publishing results in other crates.
#[cfg(test)]
#[allow(dead_code)]
mod key_ref_tests;
#[cfg(test)]
mod tests {
    use super::*;
    use crate::property_keys::{is_og_built_in_property_key, HIDDEN_BUILT_IN_PROPERTY_KEYS};

    const OTHER_BUILT_IN_SPELLINGS: &[&str] = &[
        "title",
        "icon",
        "template",
        "template-including-parent",
        "public",
        "filters",
        "exclude-from-graph-view",
        "logseq.query/nlp-date",
        "macro",
        "filetags",
        "alias",
        "aliases",
        "tags",
        "logseq.color",
        "logseq.table.version",
        "logseq.table.compact",
        "logseq.table.headers",
        "logseq.table.hover",
        "logseq.table.borders",
        "logseq.table.stripes",
        "logseq.table.max-width",
        "background_color",
        "created_at",
        "last_modified_at",
    ];

    #[test]
    fn an_indexed_read_places_the_header_tokens() {
        let raw = "TODO [#A] call Alice";
        let (text, _) = crate::render::parse_projection(raw, false);
        let header = block_regions::from_blocks(raw, false, &text).header;
        let range = |r: Option<block_regions::Range>| r.map(|r| r.0..r.1);
        assert_eq!(range(header.marker_range), Some(0..4));
        assert_eq!(range(header.priority_range), Some(5..9));
    }

    #[test]
    fn markdown_directive_rows_are_the_parse_parts() {
        let rows = |raw: &str| {
            let (text, _) = crate::render::parse_projection(raw, false);
            markdown_directives(raw, false, &text)
                .iter()
                .map(|p| {
                    let (k, v) = (p.key_range, p.value_range);
                    format!("{}|{}", &raw[k.0..k.1], &raw[v.0..v.1])
                })
                .collect::<Vec<_>>()
                .join(";")
        };
        // The key is the parser's part, whitespace included; the evidence
        // walk trims it (`a_property_key_reference_is_its_trimmed_key_part`).
        assert_eq!(rows("Title\n#+ x: value"), " x|value");
        assert_eq!(
            rows("Title\n#+\t\u{a0}\u{85}x : value"),
            "\t\u{a0}\u{85}x |value"
        );
        // The value is trimmed as Logseq trims it: U+FEFF goes, U+0085 stays.
        assert_eq!(rows("Title\n#+x: value\u{feff}"), "x|value");
        assert_eq!(rows("Title\n#+x: \u{85}value\u{85}"), "x|\u{85}value\u{85}");
        assert_eq!(rows("Title\r\n#+x: value \r\nafter"), "x|value");
    }

    #[test]
    fn property_key_projection_uses_canonical_span_and_exact_og_built_ins() {
        let raw = "  Done_At:: today";
        let parsed = crate::render::parse_projection(raw, false);
        let projected = project(raw, false, &parsed.0);
        let key = projected
            .explicit
            .iter()
            .find(|reference| reference.rule == "explicit_property_key")
            .unwrap();
        assert_eq!(key.name, "done-at");
        assert_eq!(&raw[key.range.clone()], "Done_At");

        for built_in in OTHER_BUILT_IN_SPELLINGS
            .iter()
            .chain(HIDDEN_BUILT_IN_PROPERTY_KEYS)
        {
            let raw = format!("{built_in}:: value");
            let parsed = crate::render::parse_projection(&raw, false);
            let projected = project(&raw, false, &parsed.0);
            assert!(
                projected
                    .explicit
                    .iter()
                    .all(|reference| reference.rule != "explicit_property_key"),
                "built-in key projected: {built_in}: {:?}",
                projected.explicit
            );
        }
    }

    #[test]
    fn og_built_in_predicate_normalizes_and_includes_registered_srs_keys() {
        for key in OTHER_BUILT_IN_SPELLINGS
            .iter()
            .chain(HIDDEN_BUILT_IN_PROPERTY_KEYS)
        {
            for spelling in [
                key.to_string(),
                format!(" {} ", key.to_uppercase()),
                key.replace('-', "_"),
            ] {
                assert!(is_og_built_in_property_key(&spelling), "{spelling:?}");
                assert_eq!(
                    is_og_built_in_property_key(&spelling),
                    !property_key_eligible(&crate::property_keys::fold_property_key(&spelling)),
                );
            }
        }
        assert!(is_og_built_in_property_key(" Card Ease_Factor "));
        for key in ["", " ", "owner", "card-ease-factor-custom", "tine.custom"] {
            assert!(!is_og_built_in_property_key(key), "{key:?}");
        }
    }

    #[test]
    fn property_key_eligibility_matches_normalizing_every_built_in_per_call() {
        // GJ5 S2: the once-normalized built-in set answers exactly what the
        // former per-call normalization of every built-in answered.
        let reference = |key: &str| {
            let key = crate::property_keys::fold_property_key(key);
            !key.is_empty()
                && !OTHER_BUILT_IN_SPELLINGS
                    .iter()
                    .chain(HIDDEN_BUILT_IN_PROPERTY_KEYS)
                    .any(|built_in| crate::property_keys::fold_property_key(built_in) == key)
        };
        let mut keys: Vec<String> = [
            "",
            " ",
            "status",
            "Status",
            "done_at",
            "TITLE",
            " Template_Including_Parent ",
            "background color",
            "Background_Color",
            "logseq.table.version",
            "card_last_score",
            "custom",
            "ÜBER",
            "a b_c",
            "id",
            "ID",
            "created_at",
            "heading ",
        ]
        .iter()
        .map(|key| key.to_string())
        .collect();
        for built_in in OTHER_BUILT_IN_SPELLINGS
            .iter()
            .chain(HIDDEN_BUILT_IN_PROPERTY_KEYS)
        {
            keys.push(built_in.to_string());
            keys.push(built_in.to_uppercase());
            keys.push(built_in.replace('-', "_"));
            keys.push(format!("{built_in}x"));
        }
        for key in keys {
            assert_eq!(
                property_key_eligible(&crate::property_keys::fold_property_key(&key)),
                reference(&key),
                "{key:?}"
            );
        }
    }
}
