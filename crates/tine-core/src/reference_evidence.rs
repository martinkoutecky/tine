//! Canonical, source-addressed page-reference evidence.
//!
//! lsdoc decides which syntax is a reference and which source ranges are plain
//! visible text.  This module maps those parser spans back from Tine's
//! re-bulleted parse input to `DocBlock::raw`; query surfaces then select a
//! canonical page/alias set without reparsing or inventing another matcher.

use crate::model::{ReferenceKind, ReferenceOccurrence, ReferenceSpan};
use crate::refs;
use std::ops::Range;
use std::sync::OnceLock;

#[cfg(test)]
pub(crate) mod key_ref_tests;
#[cfg(test)]
mod name_slot_tests;
mod plain_match;
mod signature;
mod walk;
use crate::block_regions;
use crate::query::atom::{reference_parsing_suppressed, separated_by_commas, ParseConfig};
use crate::render::parse_inline_bounded;
pub use signature::{BlockSignature, ReferenceFilter};
use tine_query::is_query_macro_name;
use tine_text::property_keys::fold_property_key;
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

/// File-local readings shared by the writer and its input observation. Equal
/// raw blocks with the same syntax and property policy share one reading.
#[derive(Default)]
pub(crate) struct RenameReadings(
    std::cell::RefCell<std::collections::HashMap<String, Vec<BlockReading>>>,
);

struct BlockReading {
    org: bool,
    config: Option<Box<ParseConfig>>,
    source: std::rc::Rc<RenameSource>,
}

impl RenameReadings {
    pub(crate) fn read(&self, block: &crate::doc::DocBlock) -> std::rc::Rc<RenameSource> {
        let mut readings = self.0.borrow_mut();
        if let Some(reading) = readings.get(block.raw()).and_then(|entries| {
            entries
                .iter()
                .find(|r| r.org == block.is_org() && r.config == block.property_ref_config)
        }) {
            return reading.source.clone();
        }
        let source = std::rc::Rc::new(block.read_for_rename());
        readings
            .entry(block.raw().to_owned())
            .or_default()
            .push(BlockReading {
                org: block.is_org(),
                config: block.property_ref_config.clone(),
                source: source.clone(),
            });
        source
    }
}

const MAX_OCCURRENCES_PER_BLOCK: usize = 64;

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
    let regions = crate::block_regions::from_blocks(raw, is_org, &text);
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
        crate::query::atom::ParseConfig::default_ref(),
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

#[derive(Debug, Clone)]
pub struct BoundedOccurrences {
    pub occurrences: Vec<ReferenceOccurrence>,
    pub total: usize,
    pub truncated: bool,
}

/// Page candidates in accepted tags/alias/aliases values. Quoted values stay
/// literal; explicit and implicit references share the existing evidence.
/// O(properties + references), zero parses or allocation; inputs must be the
/// memoized regions and evidence of the same raw block.
pub fn linkable_property_names<'a>(
    projection: ReferenceSource<'a>,
    regions: &'a crate::block_regions::BlockRegions,
) -> impl Iterator<Item = &'a str> {
    linkable_property_references(projection, regions).map(|reference| reference.name.as_str())
}

/// Parser-owned references inside applicable tags/alias/aliases values,
/// including explicit native wrappers. Quoted values stay literal.
/// O(properties + references), zero parses or allocation.
pub fn linkable_property_references<'a>(
    projection: ReferenceSource<'a>,
    regions: &'a crate::block_regions::BlockRegions,
) -> impl Iterator<Item = &'a ProjectedPageRef> {
    linkable_property_references_in(projection.explicit.iter(), regions, |r| r).map(|(_, r)| r)
}

/// Outermost linkable-property members with their native name slots and token
/// ranges in `block.raw()`. Uses the same selection as the page index and the
/// model observation and the page header's aliases ([`header_alias_members`]),
/// and wholly quoted values. A missing name run is explicit in `slot.run()`;
/// callers must not search for decoded names in source text. O(block bytes),
/// one header projection, no I/O.
pub fn linkable_property_members(block: &crate::doc::DocBlock) -> Vec<SlottedPageRef> {
    let source = block.read_for_rename();
    linkable_property_references_in(source.explicit.iter(), &block.projection().regions, |r| {
        &r.reference
    })
    .filter(|(_, r)| walk::outermost_member(r))
    .map(|(_, r)| r.clone())
    .collect()
}

/// Project parser-claimed references and the remaining plain-search spans for
/// one block source. Work and allocation are bounded by that source's spans;
/// malformed ranges are omitted, and no graph state or files are touched.
pub fn project(raw: &str, is_org: bool, text: &tine_text::BlockText) -> ReferenceSourceProjection {
    project_with_config(
        raw,
        is_org,
        text,
        &crate::block_regions::from_blocks(raw, is_org, text),
        crate::query::atom::ParseConfig::default_ref(),
    )
}

fn byte_to_utf16(raw: &str, byte: usize) -> usize {
    utf16_len(raw.get(..byte).unwrap_or(raw))
}

/// UTF-16 length of `text`: one unit per scalar value, two for those outside
/// the BMP (4 UTF-8 bytes). Counting lead bytes vectorizes where
/// `encode_utf16().count()` decodes every character (GH #623: this runs twice
/// per occurrence, over the block prefix).
fn utf16_len(text: &str) -> usize {
    let bytes = text.as_bytes();
    let scalars = bytes.iter().filter(|&&b| (b & 0xC0) != 0x80).count();
    let astral = bytes.iter().filter(|&&b| b >= 0xF0).count();
    scalars + astral
}

fn is_og_edge_alphanumeric(ch: Option<char>) -> bool {
    ch.is_some_and(|ch| ch.is_ascii_alphanumeric())
}

fn og_prefix_allows(raw: &str, start: usize) -> bool {
    let mut preceding = raw.get(..start).unwrap_or_default().chars().rev();
    match preceding.next() {
        None => true,
        Some('[') => preceding.next() != Some('['),
        Some('#') => false,
        Some(_) => true,
    }
}

fn overlaps(range: &Range<usize>, other: &Range<usize>) -> bool {
    range.start < other.end && other.start < range.end
}

fn push_unique_bounded(
    out: &mut Vec<ReferenceOccurrence>,
    matched_name: &str,
    canonical: &str,
    kind: ReferenceKind,
    span: ReferenceSpan,
    rule: &str,
) -> bool {
    if out.iter().any(|existing| {
        existing.span == span
            && existing.kind == kind
            && refs::same_page(&existing.matched_name, matched_name)
    }) {
        return true;
    }
    if out.len() >= MAX_OCCURRENCES_PER_BLOCK {
        return false;
    }
    #[cfg(any(test, feature = "test-counters"))]
    OCCURRENCE_CONSTRUCTIONS.with(|count| count.set(count.get().saturating_add(1)));
    out.push(ReferenceOccurrence {
        matched_name: matched_name.to_string(),
        canonical: canonical.to_string(),
        kind,
        span,
        rule: rule.to_string(),
    });
    true
}

#[cfg(any(test, feature = "test-counters"))]
thread_local! {
    static OCCURRENCE_CONSTRUCTIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(any(test, feature = "test-counters"))]
pub fn reset_occurrence_constructions() {
    OCCURRENCE_CONSTRUCTIONS.with(|count| count.set(0));
}

#[cfg(any(test, feature = "test-counters"))]
pub fn occurrence_constructions() -> usize {
    OCCURRENCE_CONSTRUCTIONS.with(std::cell::Cell::get)
}

/// What an explicit reference reaches: page keys (its own and its namespace
/// prefixes), or, for an enabled property-key page, every page one of whose
/// names folds to the same property key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReferenceTarget<'a> {
    /// A normalized page key (`tine_names::page_key`).
    PageKey(&'a str),
    /// A property-key fold (`tine_text::property_keys::fold_property_key`) of a page name.
    PropertyKey(&'a str),
}

/// Visit every target `reference` reaches until `visit` returns true; returns
/// whether it did. The ONE rule behind the Linked References panel's match
/// test and the `links` / `linked_by` link table (I-12).
pub fn visit_reference_targets(
    reference: &ProjectedPageRef,
    config: &tine_config::Config,
    mut visit: impl FnMut(ReferenceTarget<'_>) -> bool,
) -> bool {
    if reference.rule == "explicit_property_key" {
        return property_page_key_enabled(config, &reference.name)
            && visit(ReferenceTarget::PropertyKey(
                &tine_text::property_keys::fold_property_key(&reference.name),
            ));
    }
    let key = tine_names::page_key(&reference.name);
    let found = refs::namespace_refs(&key).any(|key| visit(ReferenceTarget::PageKey(key)));
    found
}

/// Whether a property key names a page: property pages are on and the key is
/// not on the exclude list (keys compared as property-key folds).
fn property_page_key_enabled(config: &tine_config::Config, key: &str) -> bool {
    config.property_pages_enabled
        && !(config.property_pages_excludelist.iter())
            .any(|excluded| fold_property_key(excluded) == fold_property_key(key))
}

fn projected_reference_matches(
    reference: &ProjectedPageRef,
    names_norm: &[String],
    config: &tine_config::Config,
) -> bool {
    visit_reference_targets(reference, config, |target| match target {
        ReferenceTarget::PropertyKey(folded) => names_norm
            .iter()
            .any(|name| tine_text::property_keys::fold_property_key(name) == folded),
        ReferenceTarget::PageKey(key) => names_norm.iter().any(|name| name == key),
    })
}

/// The page names of one query, with the plain-text matcher's per-name folding
/// done once (lazily: explicit-kind callers never pay for it) instead of once
/// per block (GH #623, I-25: no per-block work that depends only on the query).
pub struct ReferenceNeedles<'a> {
    names: &'a [String],
    needles: OnceLock<Vec<Option<plain_match::Needle>>>,
}

impl<'a> ReferenceNeedles<'a> {
    pub fn new(names: &'a [String]) -> Self {
        Self {
            names,
            needles: OnceLock::new(),
        }
    }

    pub fn names(&self) -> &'a [String] {
        self.names
    }

    fn needles(&self) -> &[Option<plain_match::Needle>] {
        self.needles.get_or_init(|| {
            self.names
                .iter()
                .map(|name| plain_match::Needle::new(name))
                .collect()
        })
    }
}

#[cfg(any(test, feature = "test-faults"))]
pub fn occurrences_of_kind_bounded(
    raw: &str,
    projection: ReferenceSource<'_>,
    canonical: &str,
    names_norm: &[String],
    kind: ReferenceKind,
    config: &tine_config::Config,
) -> BoundedOccurrences {
    occurrences_of_kind_prepared(
        raw,
        projection,
        canonical,
        &ReferenceNeedles::new(names_norm),
        kind,
        config,
    )
}

/// `occurrences_of_kind_bounded` with the query's folded names shared across
/// blocks.
pub fn occurrences_of_kind_prepared(
    raw: &str,
    projection: ReferenceSource<'_>,
    canonical: &str,
    names: &ReferenceNeedles<'_>,
    kind: ReferenceKind,
    config: &tine_config::Config,
) -> BoundedOccurrences {
    let mut out = Vec::new();
    let mut total = 0usize;
    if kind == ReferenceKind::Explicit {
        for reference in projection.explicit {
            if !projected_reference_matches(reference, names.names, config) {
                continue;
            }
            total = total.saturating_add(1);
            if out.len() < MAX_OCCURRENCES_PER_BLOCK {
                let _ = push_unique_bounded(
                    &mut out,
                    reference.name.trim(),
                    canonical,
                    kind,
                    ReferenceSpan {
                        start: byte_to_utf16(raw, reference.range.start),
                        end: byte_to_utf16(raw, reference.range.end),
                    },
                    reference.rule,
                );
            }
        }
        return BoundedOccurrences {
            truncated: total > out.len(),
            occurrences: out,
            total,
        };
    }

    for (name, needle) in names.names.iter().zip(names.needles()) {
        let Some(needle) = needle else {
            continue;
        };
        for eligible in projection.plain_ranges.iter() {
            plain_match::visit_plain_matches(raw, &eligible, needle, |range| {
                if projection
                    .explicit
                    .iter()
                    .any(|reference| overlaps(&range, &reference.range))
                {
                    return true;
                }
                total = total.saturating_add(1);
                if out.len() < MAX_OCCURRENCES_PER_BLOCK {
                    let _ = push_unique_bounded(
                        &mut out,
                        raw.get(range.clone()).unwrap_or(name),
                        canonical,
                        kind,
                        ReferenceSpan {
                            start: byte_to_utf16(raw, range.start),
                            end: byte_to_utf16(raw, range.end),
                        },
                        "plain_og_boundary",
                    );
                }
                true
            });
        }
    }
    out.sort_by_key(|occurrence| (occurrence.span.start, occurrence.span.end));
    BoundedOccurrences {
        truncated: total > out.len(),
        occurrences: out,
        total,
    }
}

#[cfg(any(test, feature = "test-faults"))]
pub fn occurrences_of_kind(
    raw: &str,
    projection: ReferenceSource<'_>,
    canonical: &str,
    names_norm: &[String],
    kind: ReferenceKind,
    config: &tine_config::Config,
) -> Vec<ReferenceOccurrence> {
    occurrences_of_kind_bounded(raw, projection, canonical, names_norm, kind, config).occurrences
}

/// Cheap membership path used once a result construction budget is closed.
/// It performs no occurrence/string construction and stops at the first hit.
#[cfg(any(test, feature = "test-faults"))]
pub fn has_occurrence_kind(
    raw: &str,
    projection: ReferenceSource<'_>,
    names_norm: &[String],
    kind: ReferenceKind,
    config: &tine_config::Config,
) -> bool {
    has_occurrence_prepared(
        raw,
        projection,
        &ReferenceNeedles::new(names_norm),
        kind,
        config,
    )
}

/// `has_occurrence_kind` with the query's folded names shared across blocks.
pub fn has_occurrence_prepared(
    raw: &str,
    projection: ReferenceSource<'_>,
    names: &ReferenceNeedles<'_>,
    kind: ReferenceKind,
    config: &tine_config::Config,
) -> bool {
    if kind == ReferenceKind::Explicit {
        return projection
            .explicit
            .iter()
            .any(|reference| projected_reference_matches(reference, names.names, config));
    }
    for needle in names.needles().iter().flatten() {
        for eligible in projection.plain_ranges.iter() {
            let mut found = false;
            plain_match::visit_plain_matches(raw, &eligible, needle, |range| {
                found = !projection
                    .explicit
                    .iter()
                    .any(|reference| overlaps(&range, &reference.range));
                !found
            });
            if found {
                return true;
            }
        }
    }
    false
}

pub fn occurrences(
    raw: &str,
    projection: ReferenceSource<'_>,
    canonical: &str,
    names_norm: &[String],
    config: &tine_config::Config,
) -> Vec<ReferenceOccurrence> {
    let names = ReferenceNeedles::new(names_norm);
    let mut out = occurrences_of_kind_prepared(
        raw,
        projection,
        canonical,
        &names,
        ReferenceKind::Explicit,
        config,
    )
    .occurrences;
    out.extend(
        occurrences_of_kind_prepared(
            raw,
            projection,
            canonical,
            &names,
            ReferenceKind::Plain,
            config,
        )
        .occurrences,
    );
    out.sort_by(|a, b| {
        a.span
            .start
            .cmp(&b.span.start)
            .then_with(|| a.span.end.cmp(&b.span.end))
            .then_with(|| a.kind.cmp(&b.kind))
            .then_with(|| a.matched_name.cmp(&b.matched_name))
    });
    out.truncate(MAX_OCCURRENCES_PER_BLOCK);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use tine_text::property_keys::{is_og_built_in_property_key, HIDDEN_BUILT_IN_PROPERTY_KEYS};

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
    fn property_page_keys_follow_the_og_controls() {
        let defaults = tine_config::Config::parse("{}");
        assert!(property_page_key_enabled(&defaults, "url"));
        let configured = tine_config::Config::parse(
            "{:property-pages/enabled? true
              :property-pages/excludelist #{:private_key :duration}}",
        );
        assert!(!property_page_key_enabled(&configured, "private-key"));
        assert!(!property_page_key_enabled(&configured, "duration"));
        assert!(property_page_key_enabled(&configured, "url"));
        let disabled = tine_config::Config::parse("{:property-pages/enabled? false}");
        assert!(!property_page_key_enabled(&disabled, "url"));
    }

    #[test]
    fn utf16_len_agrees_with_encode_utf16() {
        for text in [
            "",
            "plain ascii",
            "caf\u{e9} \u{4e2d}\u{6587}",
            "astral \u{1f600}\u{10348} end",
            "e\u{301}\u{1f1e8}\u{1f1ff}",
        ] {
            assert_eq!(utf16_len(text), text.encode_utf16().count(), "{text:?}");
            for (cut, _) in text.char_indices() {
                assert_eq!(byte_to_utf16(text, cut), text[..cut].encode_utf16().count());
            }
        }
        // A cut that is not a char boundary falls back to the whole text.
        assert_eq!(byte_to_utf16("\u{e9}", 1), 1);
    }

    fn evidence(raw: &str, names: &[&str]) -> Vec<ReferenceOccurrence> {
        let parsed = crate::render::parse_projection(raw, false);
        let projected = project(raw, false, &parsed.0);
        occurrences(
            raw,
            projected.as_source(),
            "Target",
            &names
                .iter()
                .map(|name| refs::normalize(name))
                .collect::<Vec<_>>(),
            &tine_config::Config::default(),
        )
    }

    #[test]
    fn mixed_explicit_and_plain_occurrences_stay_independent() {
        let raw = "[[Target]] then Target and `Target`";
        let got = evidence(raw, &["Target"]);
        assert_eq!(
            got.iter()
                .filter(|hit| hit.kind == ReferenceKind::Explicit)
                .count(),
            1
        );
        let plains = got
            .iter()
            .filter(|hit| hit.kind == ReferenceKind::Plain)
            .collect::<Vec<_>>();
        assert_eq!(plains.len(), 2);
        assert!(plains
            .iter()
            .all(|hit| &raw[hit.span.start..hit.span.end] == "Target"));
    }

    #[test]
    fn task_reference_belongs_to_the_blocks_own_header() {
        let own = evidence("TODO call Alice", &["TODO"]);
        assert!(own.iter().any(|hit| hit.kind == ReferenceKind::Explicit));
        let body = evidence("ordinary body\n# TODO a secondary heading", &["TODO"]);
        assert!(body.iter().all(|hit| hit.kind != ReferenceKind::Explicit));
    }

    #[test]
    fn priority_reference_belongs_to_the_blocks_own_header() {
        // OG graph-parser `with-page-refs`: `[marker priority]` join the refs.
        for raw in ["[#A] call Alice", "TODO [#A] call Alice", "## [#A] heading"] {
            let own = evidence(raw, &["A"]);
            let hit = own
                .iter()
                .find(|hit| hit.kind == ReferenceKind::Explicit)
                .unwrap_or_else(|| panic!("{raw}: no explicit hit"));
            assert_eq!(hit.rule, "explicit_priority");
            let start = raw.find("[#A]").unwrap();
            assert_eq!((hit.span.start, hit.span.end), (start, start + 4));
        }
        // Page identity folds case: a lowercase `[#a]` (accepted by the parser,
        // like OG's mldoc) names the same page "A".
        assert!(evidence("TODO [#a] x", &["A"])
            .iter()
            .any(|hit| hit.kind == ReferenceKind::Explicit));
        // Not a priority: mid-text, inline code, a nested heading, after the title.
        for raw in [
            "see [#A] later",
            "`[#A] code`",
            "ordinary body\n# [#A] secondary heading",
            "TODO task [#A] later",
        ] {
            let got = evidence(raw, &["A"]);
            assert!(
                got.iter().all(|hit| hit.kind != ReferenceKind::Explicit),
                "{raw}: {got:?}"
            );
        }
    }

    #[test]
    fn an_indexed_read_places_the_header_tokens() {
        let raw = "TODO [#A] call Alice";
        let (text, _) = crate::render::parse_projection(raw, false);
        let header = crate::block_regions::from_blocks(raw, false, &text).header;
        let range = |r: Option<crate::block_regions::Range>| r.map(|r| r.0..r.1);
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

    /// REG-PROP-VALUE-LEAD: in every form, block and page, a property's row holds the parser's
    /// value trimmed as Logseq trims it, and a page's title reads the same value.
    #[test]
    fn a_property_value_is_the_parsed_value_logseq_trims() {
        let mut wrong = Vec::new();
        for v in key_ref_tests::value_cases() {
            let (text, org) = (&v.case.text, v.case.org);
            let doc = if org {
                crate::org::parse_org(text)
            } else {
                crate::doc::parse(text)
            };
            let rows = if v.page {
                let pre = doc.pre_block.as_deref().unwrap();
                let regions = block_regions::parse_document(pre, org);
                let rows = regions.page_properties().filter(|p| p.key == v.key);
                rows.map(|p| p.value.clone()).collect::<Vec<_>>()
            } else {
                let regions = block_regions::parse(doc.roots[0].raw(), org);
                let rows = regions.properties.into_iter().filter(|p| p.key == v.key);
                rows.map(|p| p.value).collect()
            };
            if rows != Vec::from_iter(v.value.clone()) {
                wrong.push((text.clone(), rows));
            }
            if v.key == "title" {
                let format = if org {
                    crate::model::Format::Org
                } else {
                    crate::model::Format::Md
                };
                let title = crate::model::page_title_from_header(text, format);
                if title != v.value.clone().filter(|_| v.page) {
                    wrong.push((text.clone(), Vec::from_iter(title)));
                }
            }
        }
        assert!(wrong.is_empty(), "{} wrong: {wrong:?}", wrong.len());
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
    fn unicode_boundaries_and_properties_use_parser_ranges() {
        let got = evidence("note:: Target\nŽTargetX Target", &["Target"]);
        let plains = got
            .iter()
            .filter(|hit| hit.kind == ReferenceKind::Plain)
            .collect::<Vec<_>>();
        assert_eq!(plains.len(), 2);
    }

    #[test]
    fn escaped_link_is_not_plain_but_code_mentions_are() {
        let got = evidence("\\[[Target]] and `Target`\n```\nTarget\n```", &["Target"]);
        assert_eq!(got.len(), 2, "{got:?}");
        assert!(got.iter().all(|hit| hit.kind == ReferenceKind::Plain));
    }

    #[test]
    fn bare_linkable_property_values_project_exact_explicit_evidence() {
        for raw in [
            "tags:: Target",
            "alias:: Target",
            "aliases:: Other, Target, Third",
            "tags:: Other，Target，Third",
        ] {
            let got = evidence(raw, &["Target"]);
            let explicit = got
                .iter()
                .filter(|hit| hit.kind == ReferenceKind::Explicit)
                .collect::<Vec<_>>();
            assert_eq!(explicit.len(), 1, "{raw}: {got:?}");
            assert_eq!(explicit[0].rule, "implicit_linkable_property");
            let start = raw.find("Target").unwrap();
            assert_eq!(explicit[0].span.start, byte_to_utf16(raw, start));
            assert_eq!(explicit[0].span.end, byte_to_utf16(raw, start + 6));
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

    #[test]
    fn explicit_property_syntax_is_not_duplicated_or_promoted_from_custom_values() {
        let raw = "tags:: [[Target]]\nalias:: #Target\ncustom:: Target\naliases:: \"Target\"";
        let parsed = crate::render::parse_projection(raw, false);
        let projected = project(raw, false, &parsed.0);
        let target = projected
            .explicit
            .iter()
            .filter(|reference| refs::same_page(&reference.name, "Target"))
            .collect::<Vec<_>>();
        assert_eq!(target.len(), 2, "{target:?}");
        assert!(target
            .iter()
            .all(|reference| reference.rule != "implicit_linkable_property"));
    }

    #[test]
    fn occurrence_construction_is_capped_while_scanning_many_matches() {
        let raw = "Target ".repeat(50_000);
        let parsed = crate::render::parse_projection(&raw, false);
        let projected = project(&raw, false, &parsed.0);
        reset_occurrence_constructions();
        let got = occurrences_of_kind(
            &raw,
            projected.as_source(),
            "Target",
            &[refs::normalize("Target")],
            ReferenceKind::Plain,
            &tine_config::Config::default(),
        );
        assert_eq!(got.len(), MAX_OCCURRENCES_PER_BLOCK);
        assert_eq!(occurrence_constructions(), MAX_OCCURRENCES_PER_BLOCK);
        assert!(got.capacity() <= MAX_OCCURRENCES_PER_BLOCK);
    }

    #[test]
    fn occurrence_cap_reports_total_and_truncation() {
        let raw = "Target ".repeat(70);
        let parsed = crate::render::parse_projection(&raw, false);
        let projected = project(&raw, false, &parsed.0);
        let got = occurrences_of_kind_bounded(
            &raw,
            projected.as_source(),
            "Target",
            &[refs::normalize("Target")],
            ReferenceKind::Plain,
            &tine_config::Config::default(),
        );
        assert_eq!(got.occurrences.len(), MAX_OCCURRENCES_PER_BLOCK);
        assert_eq!(got.total, 70);
        assert!(got.truncated);
    }

    #[test]
    fn structural_id_property_is_not_plain_reference_text() {
        let got = evidence("id:: 6a55b643-1234-5678-9abc-def012345678", &["6a55b643"]);
        assert!(
            got.is_empty(),
            "structural id leaked into evidence: {got:?}"
        );
    }

    #[test]
    fn block_reference_uuid_is_not_a_plain_page_mention() {
        let got = evidence(
            "((11111111-1111-4111-8111-111111111111))",
            &["11111111-1111-4111-8111-111111111111"],
        );
        assert!(
            got.is_empty(),
            "block link leaked into page evidence: {got:?}"
        );
    }

    #[test]
    fn unlinked_mentions_include_literal_regions_without_counting_link_syntax() {
        for raw in [
            "`Target`",
            "```\nTarget\n```",
            "$$\nTarget\n$$",
            "<div>Target</div>",
        ] {
            let got = evidence(raw, &["Target"]);
            assert_eq!(
                got.iter()
                    .filter(|hit| hit.kind == ReferenceKind::Plain)
                    .count(),
                1,
                "{raw}: {got:?}"
            );
        }
        for raw in ["```\n[[Target]]\n```", "`#Target`", "\\[[Target]]"] {
            assert!(evidence(raw, &["Target"]).is_empty(), "{raw}");
        }
    }

    #[test]
    fn plain_boundaries_match_logseq_ascii_edge_rules() {
        let got = evidence("北京Target北京 foo_Target_bar aTargetz", &["Target"]);
        let plains = got
            .iter()
            .filter(|hit| hit.kind == ReferenceKind::Plain)
            .collect::<Vec<_>>();
        assert_eq!(plains.len(), 2);
        assert!(plains.iter().all(|hit| hit.matched_name == "Target"));
    }
}
