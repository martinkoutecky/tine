//! Canonical, source-addressed page-reference evidence.
//!
//! lsdoc decides which syntax is a reference and which source ranges are plain
//! visible text.  This module maps those parser spans back from Tine's
//! re-bulleted parse input to `DocBlock::raw`.

use std::ops::Range;
use tine_text::block_regions;

#[cfg(test)]
pub(crate) mod key_ref_tests;
#[cfg(test)]
mod name_slot_tests;
pub(crate) mod walk;
use tine_base::macro_names::is_query_macro_name;
use tine_config::ParseConfig;
use tine_text::property_keys::{reference_parsing_suppressed, separated_by_commas};
pub(crate) use walk::project_into;
#[cfg(test)]
use walk::property_key_eligible;
pub(crate) use walk::{
    header_alias_members, linkable_property_references_in, markdown_directives,
    property_references_in,
};
pub use walk::{
    project_with_config, reference_rule, ProjectedPageRef, ReferenceSourceProjection,
    RewriteTarget, SlottedPageRef,
};

/// One block's optional rename/check evidence, released with the file operation.
#[derive(Default)]
pub(crate) struct RenameSource {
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
    pub(crate) withheld_ranges: &'a [Range<usize>],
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
    #[cfg(any(test, feature = "test-faults"))]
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
pub fn project(raw: &str, is_org: bool, text: &tine_text::BlockText) -> ReferenceSourceProjection {
    project_with_config(
        raw,
        is_org,
        text,
        &block_regions::from_blocks(raw, is_org, text),
        ParseConfig::default_ref(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use tine_text::property_keys::{
        fold_property_key, is_og_built_in_property_key, HIDDEN_BUILT_IN_PROPERTY_KEYS,
    };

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

    /// REG-MD-DIRECTIVE-RENAME-WS: over the generated property and directive
    /// cases, every key evidence range holds exactly the bytes the key's name
    /// is read from (no edge whitespace); `Title\n#+ x: value` highlights `x`.
    #[test]
    fn a_property_key_reference_is_its_trimmed_key_part() {
        fn keys(block: &crate::doc::DocBlock, out: &mut Vec<(String, String)>) {
            for r in block.projection().reference_source().explicit {
                if r.rule == "explicit_property_key" {
                    out.push((r.name.clone(), block.raw()[r.range.clone()].to_owned()));
                }
            }
            block.children.iter().for_each(|c| keys(c, out));
        }
        let (mut wrong, mut seen) = (Vec::new(), 0);
        for case in key_ref_tests::cases() {
            let doc = if case.org {
                crate::org::parse_org(&case.text)
            } else {
                crate::doc::parse(&case.text)
            };
            let mut got = Vec::new();
            if let (Some(pre), false) = (&doc.pre_block, case.org) {
                keys(&crate::doc::DocBlock::new(pre.clone()), &mut got);
            }
            doc.roots.iter().for_each(|b| keys(b, &mut got));
            for (name, bytes) in got {
                seen += 1;
                if bytes.trim() != bytes || fold_property_key(&bytes) != name {
                    wrong.push((case.text.clone(), name, bytes));
                }
            }
        }
        assert!(seen > 1000, "{seen} key ranges");
        assert!(wrong.is_empty(), "{} of {seen}: {wrong:?}", wrong.len());
        // D7: a NEL-led `#+key:` line is prose; its tag covers exactly `#+key`.
        for (text, key, _) in key_ref_tests::NEL_PROSE {
            let doc = crate::doc::parse(text);
            let mut tags = Vec::new();
            let pre = doc.pre_block.clone().map(crate::doc::DocBlock::new);
            for block in pre.into_iter().chain(doc.roots.iter().cloned()) {
                for r in block.projection().reference_source().explicit {
                    if r.rule == "explicit_tag" && r.name.starts_with('+') {
                        tags.push((r.name.clone(), block.raw()[r.range.clone()].to_owned()));
                    }
                }
            }
            let want = (format!("+{key}"), format!("#+{key}"));
            assert_eq!(tags, [want], "{text:?}");
        }
        let raw = "Title\n#+ x: value";
        let (text, _) = crate::render::parse_projection(raw, false);
        let key = project(raw, false, &text)
            .explicit
            .into_iter()
            .find(|r| r.rule == "explicit_property_key")
            .unwrap();
        assert_eq!(key.range, 9..10);
    }

    /// REG-PROP-VALUE-LEAD (M2/W3): a live raw block's `#+` line that shares its LF line with
    /// other text through a bare CR has no row and no evidence; a whitespace or U+FEFF
    /// remainder keeps the row, valued without it.
    #[test]
    fn a_directive_sharing_its_line_through_a_bare_cr_has_no_row() {
        for (raw, org, rows, evidence) in key_ref_tests::BARE_CR {
            let got = (block_regions::parse(raw, org).properties.iter())
                .map(|p| format!("{}={}", p.key, p.value))
                .collect::<Vec<_>>();
            assert_eq!(got.join(";"), rows, "{raw:?}");
            let mut block = crate::doc::DocBlock::new(raw);
            block.set_org(org);
            let got = (block.projection().reference_source().explicit.iter())
                .map(|r| format!("{}@{}", r.name, &raw[r.range.clone()]))
                .collect::<Vec<_>>();
            assert_eq!(got.join(";"), evidence, "{raw:?}");
        }
    }

    #[test]
    fn a_directive_value_names_the_page_logseq_trims_it_to() {
        for raw in [
            "- Title\n  #+alias: value\u{feff}",
            "- Title\n  #+alias: \u{feff}value",
        ] {
            let doc = crate::doc::parse(raw);
            assert_eq!(doc.roots[0].projection().refs_page(), ["value"], "{raw:?}");
        }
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
                    !property_key_eligible(&tine_text::property_keys::fold_property_key(&spelling)),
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
            let key = tine_text::property_keys::fold_property_key(key);
            !key.is_empty()
                && !OTHER_BUILT_IN_SPELLINGS
                    .iter()
                    .chain(HIDDEN_BUILT_IN_PROPERTY_KEYS)
                    .any(|built_in| tine_text::property_keys::fold_property_key(built_in) == key)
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
                property_key_eligible(&tine_text::property_keys::fold_property_key(&key)),
                reference(&key),
                "{key:?}"
            );
        }
    }
}
