//! Match projected reference evidence against page names without reparsing the block.

use std::ops::Range;
use std::sync::OnceLock;
use tine_base::property_key::fold_property_key;
use tine_index::model::{ReferenceKind, ReferenceOccurrence, ReferenceSpan};
use tine_names::{page_key, refs};
use tine_text::reference_evidence::{ProjectedPageRef, ReferenceSource};

mod plain_match;
mod signature;
pub use signature::{BlockSignature, ReferenceFilter};

const MAX_OCCURRENCES_PER_BLOCK: usize = 64;

#[derive(Debug, Clone)]
pub struct BoundedOccurrences {
    pub occurrences: Vec<ReferenceOccurrence>,
    pub total: usize,
    pub truncated: bool,
}

/// Pages whose text is never a reference source: the target page itself (OG
/// excludes a page from its own references) and Tine's Favorites arrangement
/// page (`:tine/favorites-page`), whose `[[links]]` are a sidebar layout, not a
/// mention. The ONE predicate; a new exclusion belongs here, not at a call site.
#[derive(Clone, Debug, Default)]
pub struct ReferenceSourceExclusions {
    keys: Vec<tine_names::PageKey>,
}

impl ReferenceSourceExclusions {
    pub fn new(self_page: &str, favorites_page: Option<&str>) -> Self {
        let mut keys = vec![page_key(self_page)];
        if let Some(key) = favorites_page.map(page_key) {
            if !key.is_empty() && !keys.contains(&key) {
                keys.push(key);
            }
        }
        Self { keys }
    }

    pub fn excludes_name(&self, page_name: &str) -> bool {
        let key = page_key(page_name);
        self.keys.iter().any(|candidate| *candidate == key)
    }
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
    #[cfg(any(test, feature = "test-faults"))]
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

#[cfg(any(test, feature = "test-faults"))]
thread_local! {
    static OCCURRENCE_CONSTRUCTIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Reset the per-thread reference-occurrence construction counter (tests).
#[cfg(any(test, feature = "test-faults"))]
pub fn reset_occurrence_constructions() {
    OCCURRENCE_CONSTRUCTIONS.with(|count| count.set(0));
}

/// Number of `ReferenceOccurrence` values constructed on this thread (tests).
#[cfg(any(test, feature = "test-faults"))]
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
    /// A property-key fold (`tine_base::property_key::fold_property_key`) of a page name.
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
                &tine_base::property_key::fold_property_key(&reference.name),
            ));
    }
    let key = tine_names::page_key(&reference.name);
    let found = refs::namespace_refs(key.as_str()).any(|key| visit(ReferenceTarget::PageKey(key)));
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
            .any(|name| tine_base::property_key::fold_property_key(name) == folded),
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

    #[cfg(test)]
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

#[cfg(test)]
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

#[cfg(test)]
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
#[cfg(test)]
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

#[cfg(test)]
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
    use tine_text::reference_evidence::project;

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
        let parsed = tine_text::render::parse_projection(raw, false);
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
    fn explicit_property_syntax_is_not_duplicated_or_promoted_from_custom_values() {
        let raw = "tags:: [[Target]]\nalias:: #Target\ncustom:: Target\naliases:: \"Target\"";
        let parsed = tine_text::render::parse_projection(raw, false);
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
        let parsed = tine_text::render::parse_projection(&raw, false);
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
        let parsed = tine_text::render::parse_projection(&raw, false);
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
