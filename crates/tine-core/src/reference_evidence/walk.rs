//! The reference walker: which lsdoc nodes of one block source are page
//! references, and the source span of each (moved out of
//! `reference_evidence.rs` unchanged, conceptual model step 2 batch 6).
//!
//! The window's swipe check reads the same answer through lsdoc-wasm.

use lsdoc::ast::{Block, Inline, ListItem, Span, Url};
use std::ops::Range;
use tine_outline::property_refs;
use tine_text::{BlockText, Positions, StoredRange};

mod slots;
pub use slots::NameSlot;
#[cfg(test)]
pub(super) use slots::SLOT_WORK;

/// One parser-recognized page reference and its source span.
#[deny(missing_docs)]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProjectedPageRef {
    /// Reference target spelling.
    pub name: String,
    /// Byte range in the block's raw source. Browser-facing
    /// `ReferenceSpan` values convert these offsets to UTF-16 code units.
    pub range: Range<usize>,
    /// Parser rule that recognized this reference.
    #[serde(with = "reference_rule")]
    pub rule: super::block_regions::StaticStr,
}

/// `ProjectedPageRef::rule` over serde (the launch checkpoint): the rules are a
/// closed set, so a deserialized rule maps back to its static spelling and an
/// unknown one is an error. `rules_are_a_closed_set` pins the list.
pub mod reference_rule {
    use serde::{Deserialize, Deserializer, Serializer};
    /// Every rule this module's `push_explicit*` callers name.
    pub const RULES: &[&str] = &[
        "explicit_link",
        "explicit_nested_link",
        "explicit_tag",
        "explicit_embed",
        "explicit_property_key",
        "explicit_task_marker",
        "explicit_priority",
        "implicit_linkable_property",
    ];
    pub fn serialize<S: Serializer>(value: &&'static str, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(value)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<&'static str, D::Error> {
        let value = String::deserialize(d)?;
        RULES
            .iter()
            .copied()
            .find(|rule| *rule == value)
            .ok_or_else(|| serde::de::Error::custom("unknown reference rule"))
    }
}

/// Reference spans produced by one projection build, owned. A block stores
/// them split (see [`ReferenceSource`]); this form is the build result.
#[deny(missing_docs)]
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ReferenceSourceProjection {
    /// Explicit page references recognized by the parser.
    pub explicit: Vec<ProjectedPageRef>,
    /// Byte ranges in the raw source left after explicit links and structural
    /// bookkeeping are removed; literal code, math, and HTML remain eligible.
    pub plain_ranges: Vec<Range<usize>>,
    /// Structural source ranges excluded from plain-text matching.
    pub withheld_ranges: Vec<Range<usize>>,
    /// Collected only for a rename ([`rename_targets`]); never stored.
    #[serde(skip)]
    pub(crate) rewrite_targets: Option<Vec<RewriteTarget>>,
}

/// A reference and its native name coordinates, requested only while rewriting
/// or checking a file. This result is never retained in a block or checkpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlottedPageRef {
    /// The parser's reference identity and node extent.
    pub reference: ProjectedPageRef,
    /// Native spelling and enclosure evidence from the same reader pass.
    pub slot: NameSlot,
}

impl std::ops::Deref for SlottedPageRef {
    type Target = ProjectedPageRef;
    fn deref(&self) -> &Self::Target {
        &self.reference
    }
}

struct Collector<'a> {
    source: &'a mut ReferenceSourceProjection,
    slots: Option<&'a mut Vec<SlottedPageRef>>,
}

/// A source span a rename rewrites although it is no page reference
/// (conceptual model step 2 batch 6, class RewriteTarget; D-20261031-CMQ and
/// the manager ruling Q2 of 2026-11-03).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RewriteTarget {
    /// An Org `[[file:…]]` link node: its path stem names a page.
    FileLink(Range<usize>),
    /// A `[[x]]` page link (rule `explicit_link`) or a nested link (rule
    /// `explicit_nested_link`) inside the argument of a macro other than
    /// `embed` (an embed is a reference) and the query macros (whose
    /// arguments the query parsers read): cloze, renderer, plugin macros.
    MacroLink(SlottedPageRef),
}

/// The page links of one macro's argument text, as [`RewriteTarget::MacroLink`]s.
fn collect_macro_links(
    name: &str,
    span: Option<&Span>,
    mapper: SpanMapper,
    raw: &str,
    is_org: bool,
    projection: &mut Collector<'_>,
) {
    let Some(targets) = projection.source.rewrite_targets.as_mut() else {
        return;
    };
    if name.eq_ignore_ascii_case("embed") || super::is_query_macro_name(name) {
        return;
    }
    let Some(range) = span.and_then(|span| mapper.map(span, raw.len())) else {
        return;
    };
    // `{{name argument}}`: parse the argument text in place, so its link
    // spans are offsets in `raw`.
    let node = &raw[range.clone()];
    let start = 2 + name.len();
    let Some(argument) = node
        .strip_prefix("{{")
        .and_then(|inner| inner.strip_suffix("}}"))
        .and_then(|inner| inner.get(name.len()..))
    else {
        return;
    };
    let Some(nodes) =
        super::parse_inline_bounded(argument, if is_org { "org" } else { "markdown" })
    else {
        return;
    };
    let mut inner = ReferenceSourceProjection::default();
    let mut slotted = Vec::new();
    walk_inlines(
        &nodes,
        SpanMapper::direct(range.start + start),
        raw,
        is_org,
        &mut Collector {
            source: &mut inner,
            slots: Some(&mut slotted),
        },
    );
    slots::mark_nested(&mut slotted);
    slotted.retain(|r| r.rule == "explicit_link" || r.rule == "explicit_nested_link");
    slotted.sort_by_key(|r| (r.range.start, std::cmp::Reverse(r.range.end)));
    targets.extend(slotted.into_iter().map(RewriteTarget::MacroLink));
}

/// Where a walked parse's spans sit in `raw`.
#[derive(Clone, Copy)]
enum SpanMapper {
    /// The tree of `raw`'s read: a span is the stored range an edit of it
    /// replaces ([`Positions::cut`]).
    Block(Positions),
    /// An unframed parse of text that starts at this byte of `raw`.
    Direct(usize),
}

impl SpanMapper {
    fn direct(raw_offset: usize) -> Self {
        Self::Direct(raw_offset)
    }

    fn map(self, span: &Span, raw_len: usize) -> Option<Range<usize>> {
        match self {
            Self::Block(positions) => positions.cut(*span).map(StoredRange::range),
            Self::Direct(raw_offset) => {
                let start = span.0.checked_add(raw_offset)?;
                let end = span.1.checked_add(raw_offset)?;
                (start <= end && end <= raw_len).then_some(start..end)
            }
        }
    }

    /// The bytes of `raw` a header node covers: for a block read, its stored
    /// range ([`Positions::covers`]: the first header's start, inside the
    /// head, is the content start).
    fn covers(self, span: &Span, raw_len: usize) -> Option<Range<usize>> {
        match self {
            Self::Block(positions) => Some(positions.covers(*span).range()),
            Self::Direct(_) => self.map(span, raw_len),
        }
    }
}

fn flatten_inlines(inlines: &[Inline], out: &mut String) {
    for inline in inlines {
        match inline {
            Inline::Plain { text, .. }
            | Inline::Code { text, .. }
            | Inline::Verbatim { text, .. } => out.push_str(text),
            Inline::Emphasis { children, .. }
            | Inline::Subscript { children, .. }
            | Inline::Superscript { children, .. }
            | Inline::Tag { children, .. } => flatten_inlines(children, out),
            Inline::Link { url, label, .. } => {
                if label.is_empty() {
                    match url {
                        Url::PageRef { v }
                        | Url::BlockRef { v }
                        | Url::Search { v }
                        | Url::File { v }
                        | Url::EmbedData { v } => out.push_str(v),
                        Url::Complex { link, .. } => {
                            if let Some(link) = link {
                                out.push_str(link);
                            }
                        }
                    }
                } else {
                    flatten_inlines(label, out);
                }
            }
            Inline::NestedLink { content, .. } => out.push_str(content),
            Inline::Target { text, .. } => out.push_str(text),
            Inline::Entity { unicode, .. } => out.push_str(unicode),
            Inline::Latex { body, .. } => out.push_str(body),
            Inline::Hiccup { v, .. } => out.push_str(v),
            _ => {}
        }
    }
}

use super::block_regions::unbracket;

fn link_page_name(url: &Url, label: &[Inline], is_org: bool) -> Option<String> {
    let mut text = String::new();
    flatten_inlines(label, &mut text);
    let (kind, value) = match url {
        Url::PageRef { v } => ("page_ref", v.as_str()),
        Url::Search { v } => ("search", v.as_str()),
        Url::File { v } => ("file", v.as_str()),
        _ => return None,
    };
    // Evidence names a file link by its label, never its file name, so the
    // file-name format is not consulted.
    super::block_regions::reference_target_name(kind, value, &text, is_org, false, false)
}

fn tag_name(children: &[Inline]) -> String {
    let mut value = String::new();
    flatten_inlines(children, &mut value);
    value
}

fn push_explicit(
    projection: &mut Collector<'_>,
    name: String,
    span: Option<&Span>,
    mapper: SpanMapper,
    raw_len: usize,
    rule: &'static str,
) {
    let Some(range) = span.and_then(|span| mapper.map(span, raw_len)) else {
        return;
    };
    push_explicit_range(projection, name, range, raw_len, rule);
}

fn push_explicit_range(
    projection: &mut Collector<'_>,
    name: String,
    range: Range<usize>,
    raw_len: usize,
    rule: &'static str,
) {
    if range.start > range.end || range.end > raw_len {
        return;
    }
    if !name.trim().is_empty() {
        let reference = ProjectedPageRef { name, range, rule };
        if let Some(slots) = projection.slots.as_mut() {
            slots.push(SlottedPageRef {
                slot: NameSlot::whole(reference.range.clone()),
                reference: reference.clone(),
            });
        }
        projection.source.explicit.push(reference);
    }
}

fn walk_inlines(
    inlines: &[Inline],
    mapper: SpanMapper,
    raw: &str,
    is_org: bool,
    projection: &mut Collector<'_>,
) {
    let raw_len = raw.len();
    for inline in inlines {
        match inline {
            Inline::Link {
                url, label, span, ..
            } => {
                // A block UUID link is parser-owned syntax. It does not name a
                // page and must not become a plain page mention either.
                if matches!(url, Url::BlockRef { .. }) {
                    if let Some(range) = span.as_ref().and_then(|span| mapper.map(span, raw_len)) {
                        projection.source.withheld_ranges.push(range);
                    }
                }
                if is_org && matches!(url, Url::File { .. }) {
                    if let (Some(targets), Some(range)) = (
                        projection.source.rewrite_targets.as_mut(),
                        span.as_ref().and_then(|span| mapper.map(span, raw_len)),
                    ) {
                        targets.push(RewriteTarget::FileLink(range));
                    }
                }
                if let Some(name) = link_page_name(url, label, is_org) {
                    let next = projection.source.explicit.len();
                    push_explicit(
                        projection,
                        name,
                        span.as_ref(),
                        mapper,
                        raw_len,
                        "explicit_link",
                    );
                    if let Some(reference) = projection.slots.as_mut().and_then(|s| s.get_mut(next))
                    {
                        reference.slot = slots::link(raw, reference, url, label, mapper, is_org);
                    }
                }
                walk_inlines(label, mapper, raw, is_org, projection);
            }
            Inline::NestedLink { content, span } => {
                if let Some(range) = span.as_ref().and_then(|s| mapper.map(s, raw_len)) {
                    let levels = super::block_regions::nested_reference_ranges(content);
                    if levels.is_empty() && !content.trim().is_empty() {
                        push_explicit_range(
                            projection,
                            unbracket(content).to_owned(),
                            range.clone(),
                            raw_len,
                            "explicit_nested_link",
                        );
                    }
                    for body in levels {
                        if content[body.clone()].trim().is_empty() {
                            continue;
                        }
                        let at = range.start + body.start..range.start + body.end;
                        push_explicit_range(
                            projection,
                            content[body].to_owned(),
                            range.clone(),
                            raw_len,
                            "explicit_nested_link",
                        );
                        if let Some(reference) =
                            projection.slots.as_mut().and_then(|s| s.last_mut())
                        {
                            reference.reference.range = at.start - 2..at.end + 2;
                            reference.slot = NameSlot::whole(at);
                        }
                    }
                }
            }
            Inline::Tag { children, span } => {
                let next = projection.source.explicit.len();
                push_explicit(
                    projection,
                    tag_name(children),
                    span.as_ref(),
                    mapper,
                    raw_len,
                    "explicit_tag",
                );
                if let Some(reference) = projection.slots.as_mut().and_then(|s| s.get_mut(next)) {
                    let range = &reference.range;
                    // A PageRef child drops its brackets when the reader
                    // names the tag. NestedLink content retains them, and
                    // glued text makes the complete child sequence its name.
                    let bracketed = matches!(
                        children.as_slice(),
                        [Inline::Link {
                            url: Url::PageRef { .. },
                            ..
                        }]
                    );
                    reference.slot = NameSlot::whole(if bracketed {
                        range.start + 3..range.end - 2
                    } else {
                        range.start + 1..range.end
                    });
                }
                walk_inlines(children, mapper, raw, is_org, projection);
            }
            Inline::Macro { name, span, .. } if name != "embed" => {
                collect_macro_links(name, span.as_ref(), mapper, raw, is_org, projection)
            }
            Inline::Macro { name, args, span } if name == "embed" => {
                let next = projection.source.explicit.len();
                let value = if args.len() <= 1 {
                    args.first().cloned().unwrap_or_default()
                } else {
                    args.join(", ")
                };
                push_explicit(
                    projection,
                    unbracket(&value).trim().to_string(),
                    span.as_ref(),
                    mapper,
                    raw_len,
                    "explicit_embed",
                );
                if let Some(reference) = projection.slots.as_mut().and_then(|s| s.get_mut(next)) {
                    let node = &raw[reference.range.clone()];
                    // A block embed has no page-name run. It must never be
                    // rewritten as though its complete macro were a name.
                    reference.slot = NameSlot::whole(reference.range.start..reference.range.start);
                    if let (Some(open), Some(close)) = (node.find("[["), node.rfind("]]")) {
                        reference.slot = NameSlot::whole(
                            reference.range.start + open + 2..reference.range.start + close,
                        );
                    }
                }
            }
            Inline::Emphasis { children, .. }
            | Inline::Subscript { children, .. }
            | Inline::Superscript { children, .. } => {
                walk_inlines(children, mapper, raw, is_org, projection)
            }
            // Code/verbatim and the remaining opaque inline forms are deliberately
            // not plain-reference search ranges.
            _ => {}
        }
    }
}

fn walk_list_item(
    item: &ListItem,
    mapper: SpanMapper,
    raw: &str,
    is_org: bool,
    projection: &mut Collector<'_>,
) {
    walk_inlines(&item.name, mapper, raw, is_org, projection);
    walk_blocks(&item.content, mapper, raw, is_org, projection);
    for child in &item.items {
        walk_list_item(child, mapper, raw, is_org, projection);
    }
}

/// Whether a normalized property key names a page (OG: every nonempty key
/// except built-ins). Reuses the same cached union as query-table discovery.
pub(super) fn property_key_eligible(norm: &str) -> bool {
    !norm.is_empty() && !super::og_built_in::is_normalized_og_built_in_property(norm)
}

fn project_property_key(
    projection: &mut Collector<'_>,
    key: &str,
    key_range: Range<usize>,
    raw_len: usize,
) {
    let norm = super::property_key_norm(key);
    if property_key_eligible(&norm) {
        push_explicit_range(
            projection,
            norm,
            key_range,
            raw_len,
            "explicit_property_key",
        );
    }
}

pub(super) fn quoted_linkable_value(value: &str) -> bool {
    let whole = value.trim();
    whole.len() >= 2 && whole.starts_with('"') && whole.ends_with('"')
}

/// The references inside applicable `tags`/`alias`/`aliases` values that are
/// not wholly quoted, each with its property: the ONE selection of property
/// members, read by the page index, the model observation, the merge and the
/// page header's aliases. `references` and `regions` are the same block's, in
/// source order. O(properties + references), no parse or allocation.
pub(crate) fn linkable_property_references_in<'a, R: 'a>(
    references: impl Iterator<Item = &'a R>,
    regions: &'a super::block_regions::BlockRegions,
    reference: impl Fn(&R) -> &ProjectedPageRef,
) -> impl Iterator<Item = (&'a super::block_regions::Property, &'a R)> {
    property_references_in(
        references,
        regions.properties.iter().filter(|p| {
            p.applicable
                && (p.key.eq_ignore_ascii_case("tags")
                    || p.key.eq_ignore_ascii_case("alias")
                    || p.key.eq_ignore_ascii_case("aliases"))
                && !quoted_linkable_value(&p.value)
        }),
        reference,
    )
}

/// The references inside the values of `properties`, each with its property.
/// Both are one block's, in source order. O(properties + references).
pub(crate) fn property_references_in<'a, R: 'a>(
    references: impl Iterator<Item = &'a R>,
    properties: impl Iterator<Item = &'a super::block_regions::Property>,
    reference: impl Fn(&R) -> &ProjectedPageRef,
) -> impl Iterator<Item = (&'a super::block_regions::Property, &'a R)> {
    let mut properties = properties.peekable();
    references.filter_map(move |item| {
        let reference = reference(item);
        while properties
            .peek()
            .is_some_and(|p| p.value_range.1 <= reference.range.start)
        {
            properties.next();
        }
        properties
            .peek()
            .filter(|p| {
                p.value_range.0 <= reference.range.start && reference.range.end <= p.value_range.1
            })
            .map(|p| (*p, item))
    })
}

/// A selected reference that is a member itself: not nested in another
/// reference and not the link a tag encodes.
pub(crate) fn outermost_member(reference: &SlottedPageRef) -> bool {
    !reference.slot.encoding && !reference.slot.nested
}

/// The alias members one page header declares, in source order: the members
/// [`linkable_property_references_in`] selects in its page-property `alias` /
/// `aliases` lines, read from the header's own block parse exactly as the
/// model observation and the merge read it. The page header and the frontend
/// (`lsdoc-wasm`) ask this. Only the header's page properties count (the
/// parser's document answer, `BlockRegions::page_properties`): the prose is
/// no header. O(header bytes): one document parse; only with an alias page
/// property, one block parse of the text before its prose, one
/// inline parse and, for a linkable value, one document parse per property.
pub(crate) fn header_alias_members(raw: &str, is_org: bool) -> Vec<String> {
    let page = tine_outline::block_regions::parse_document(raw, is_org);
    let mut aliases = (page.page_properties())
        .filter(|p| crate::page_header::is_alias_key(&p.key))
        .map(|p| p.line.0)
        .peekable();
    if aliases.peek().is_none() {
        return Vec::new();
    }
    // The bytes before the prose (an Org drawer's `:END:` included), so the
    // block parse's offsets are the document's.
    let prose = tine_outline::page_preamble::preamble_content_range_in(raw, is_org, &page);
    // An Org page property after the prose (REG-CM-ORG-TEXT-BETWEEN-DIRECTIVES)
    // is read from the header without the prose, as the model observation reads it.
    if let Some(p) = prose.filter(|p| !raw[p.1..].trim().is_empty()) {
        return header_alias_members(&format!("{}{}", &raw[..p.0], &raw[p.1..]), is_org);
    }
    let raw = &raw[..prose.map_or(raw.len(), |p| p.0)];
    let (text, _) = BlockText::projected(raw, tine_outline::block_text::text_format(is_org));
    let (blocks, positions) = (text.tree(), text.positions());
    let regions = super::block_regions::from_blocks(raw, is_org, blocks, positions);
    let mut projection = ReferenceSourceProjection::default();
    let mut slots = Vec::new();
    project_into(
        &mut projection,
        raw,
        is_org,
        blocks,
        positions,
        &regions,
        super::ParseConfig::default_ref(),
        Some(&mut slots),
    );
    // Both are in source order: each alias line is passed once.
    linkable_property_references_in(slots.iter(), &regions, |r| &r.reference)
        .filter(|(p, r)| {
            while aliases.next_if(|&at| at < p.line.0).is_some() {}
            aliases.peek() == Some(&p.line.0) && outermost_member(r)
        })
        .map(|(_, r)| r.reference.name.clone())
        .collect()
}

/// How OG reads the value of `key` (`text.cljs` `parse-property`).
fn property_grammar(key: &str, config: &super::ParseConfig) -> property_refs::Grammar {
    let key = super::property_key_norm(key);
    if super::reference_parsing_suppressed(&key, config) {
        property_refs::Grammar::Literal
    } else if super::separated_by_commas(&key, config) {
        property_refs::Grammar::Linkable
    } else {
        property_refs::Grammar::Parsed
    }
}

/// One property value's references: exactly the owner's
/// ([`property_refs::read`]: its members, or a string value's references),
/// each with the native slot the owner reports. A member in `{{embed …}}` is the embed site, as in a body;
/// one in another macro names its page here and is rewritten as that macro's
/// argument. Rename targets (Org file links, macro arguments) are what the
/// body walk reports for the same nodes, collected only for a rename.
fn project_property_value(
    projection: &mut Collector<'_>,
    key: &str,
    offset: usize,
    value: &str,
    raw: &str,
    is_org: bool,
    config: &super::ParseConfig,
) {
    use property_refs::{Kind, Within};
    let raw_len = raw.len();
    let at = |r: &Range<usize>| offset + r.start..offset + r.end;
    let reading = property_refs::read(value, is_org, property_grammar(key, config));
    for member in reading.members {
        let (rule, range) = match (&member.within, member.kind) {
            (Within::Embed(whole), _) => ("explicit_embed", at(whole)),
            (_, Kind::Link) => ("explicit_link", at(&member.token)),
            (_, Kind::NestedLink) => ("explicit_nested_link", at(&member.token)),
            (_, Kind::Tag) => ("explicit_tag", at(&member.token)),
            (_, Kind::Plain) => ("implicit_linkable_property", at(&member.token)),
        };
        let next = projection.slots.as_ref().map_or(0, |s| s.len());
        push_explicit_range(projection, member.name, range.clone(), raw_len, rule);
        if let Some(reference) = projection.slots.as_mut().and_then(|s| s.get_mut(next)) {
            let run = member.run.as_ref().map_or(range.start..range.start, at);
            reference.slot = NameSlot::whole(run);
            reference.slot.in_macro = matches!(member.within, Within::Macro(_));
        }
    }
    if projection.source.rewrite_targets.is_none() {
        return;
    }
    // The body walk over the owner's parse of the value, on a scratch
    // projection, keeping only its targets. A non-page link's label is not
    // walked (`ast-link?`); an Org file link stays a rewrite target.
    let (nodes, offset) = (reading.nodes, offset + reading.lead);
    let mut scratch = ReferenceSourceProjection {
        rewrite_targets: projection.source.rewrite_targets.take(),
        ..Default::default()
    };
    let collector = &mut Collector {
        source: &mut scratch,
        slots: None,
    };
    for node in &nodes {
        match node {
            Inline::Link { url, span, .. }
                if !matches!(url, Url::PageRef { .. } | Url::BlockRef { .. }) =>
            {
                if let (true, Url::File { .. }, Some(targets), Some(range)) = (
                    is_org,
                    url,
                    collector.source.rewrite_targets.as_mut(),
                    span.as_ref()
                        .and_then(|span| SpanMapper::direct(offset).map(span, raw_len)),
                ) {
                    targets.push(RewriteTarget::FileLink(range));
                }
            }
            node => walk_inlines(
                std::slice::from_ref(node),
                SpanMapper::direct(offset),
                raw,
                is_org,
                collector,
            ),
        }
    }
    projection.source.rewrite_targets = scratch.rewrite_targets;
}

/// The `#+key: value` lines of a Markdown block that stand on their own (a
/// top-level directive node; one folded into a property node is an
/// applicable property of `block_regions`). OG hoists every such line into
/// the page's properties (graph-parser `mldoc.cljc collect-page-properties`),
/// so its key and value are references as a property's are; Tine keeps the
/// line where it is written, shown as text and no property, and reads those
/// references there (REG-CM-MD-DIRECTIVE-LINK). Ranges in `raw`; O(blocks).
pub(crate) fn markdown_directives(
    raw: &str,
    is_org: bool,
    blocks: &[Block],
    positions: Positions,
) -> Vec<super::block_regions::Property> {
    let mapper = SpanMapper::Block(positions);
    let lines = blocks.iter().filter(|_| !is_org).filter_map(|b| match b {
        Block::Directive {
            name,
            value,
            span: Some(span),
            ..
        } => Some((name, value, mapper.map(span, raw.len())?)),
        _ => None,
    });
    let mut out = Vec::new();
    for (name, value, span) in lines {
        let start = span.start + (raw[span.clone()].len() - raw[span.clone()].trim_start().len());
        let text = raw[start..span.end].trim_end();
        let (Some(rest), Some(colon)) = (text.strip_prefix("#+"), text.find(':')) else {
            continue;
        };
        let lead = rest.len() - rest.trim_start().len();
        let after = &text[colon + 1..];
        let value_start = start + colon + 1 + (after.len() - after.trim_start().len());
        let range = |a: usize, b: usize| super::block_regions::Range(a, b);
        out.push(super::block_regions::Property {
            key: name.clone(),
            value: value.clone(),
            line: range(start, start + text.len()),
            key_range: range(start + 2 + lead, start + colon),
            value_range: range(value_start.min(start + text.len()), start + text.len()),
            region: usize::MAX,
            primary: false,
            directive: false,
            applicable: true,
        });
    }
    out
}

fn structural_property(key: &str, raw: &str, is_org: bool) -> bool {
    (key.eq_ignore_ascii_case("id") && super::block_regions::parse(raw, is_org).id.is_some())
        || key.eq_ignore_ascii_case("collapsed")
        || key.to_ascii_lowercase().starts_with("logseq.")
}

// lsdoc has already recognized and removed these tags from the inline title.
// Locate only that accepted suffix inside its header span; this does not
// recognize tag syntax in arbitrary content or reparse the document.
fn project_headline_tags(
    tags: &[String],
    span: Option<&Span>,
    mapper: SpanMapper,
    raw: &str,
    projection: &mut Collector<'_>,
) {
    if tags.is_empty() {
        return;
    }
    let Some(span) = span else { return };
    // The first header starts inside the read's head: its stored range
    // starts at the content start.
    let Some(range) = mapper.covers(span, raw.len()) else {
        return;
    };
    let header = raw[range.clone()]
        .lines()
        .next()
        .unwrap_or_default()
        .trim_end();
    let suffix = format!(":{}:", tags.join(":"));
    let Some(before) = header.strip_suffix(&suffix) else {
        return;
    };
    let mut start = range.start + before.len() + 1;
    for tag in tags {
        let end = start + tag.len();
        push_explicit_range(
            projection,
            tag.clone(),
            start..end,
            raw.len(),
            "explicit_tag",
        );
        start = end + 1;
    }
}

fn walk_blocks(
    blocks: &[Block],
    mapper: SpanMapper,
    raw: &str,
    is_org: bool,
    projection: &mut Collector<'_>,
) {
    for block in blocks {
        match block {
            Block::Heading {
                inline,
                htags,
                span,
                ..
            }
            | Block::Bullet {
                inline,
                htags,
                span,
                ..
            } => {
                walk_inlines(inline, mapper, raw, is_org, projection);
                project_headline_tags(htags, span.as_ref(), mapper, raw, projection);
            }
            Block::Paragraph { inline, .. } | Block::FootnoteDef { inline, .. } => {
                walk_inlines(inline, mapper, raw, is_org, projection)
            }
            Block::Quote { children, .. } | Block::Custom { children, .. } => {
                walk_blocks(children, mapper, raw, is_org, projection)
            }
            Block::List { items, .. } => {
                for item in items {
                    walk_list_item(item, mapper, raw, is_org, projection);
                }
            }
            Block::Table { header, rows, .. } => {
                if let Some(header) = header {
                    for cell in header {
                        walk_inlines(cell, mapper, raw, is_org, projection);
                    }
                }
                for row in rows {
                    for cell in row {
                        walk_inlines(cell, mapper, raw, is_org, projection);
                    }
                }
            }
            Block::Drawer {
                name,
                span: Some(span),
                ..
            } if name.eq_ignore_ascii_case("logbook") => {
                if let Some(range) = mapper.map(span, raw.len()) {
                    projection.source.withheld_ranges.push(range);
                }
            }
            _ => {}
        }
    }
}

fn plain_search_ranges(
    raw_len: usize,
    projection: &ReferenceSourceProjection,
) -> Vec<Range<usize>> {
    let mut claimed: Vec<_> = projection
        .explicit
        .iter()
        .map(|reference| reference.range.clone())
        .chain(projection.withheld_ranges.iter().cloned())
        .filter(|range| range.start < range.end && range.end <= raw_len)
        .collect();
    claimed.sort_by_key(|range| (range.start, range.end));
    let mut out = Vec::new();
    let mut cursor = 0;
    for range in claimed {
        if range.start > cursor {
            out.push(cursor..range.start);
        }
        cursor = cursor.max(range.end);
    }
    if cursor < raw_len {
        out.push(cursor..raw_len);
    }
    out
}

/// Shared evidence projection using the graph's linkable-property policy.
/// `blocks` is the tree of `raw`'s read, placed by `positions`; `regions` is
/// `block_regions::from_blocks(raw, is_org, blocks, positions)`, which the
/// caller has already computed for the same block (GJ5 S3: not twice).
pub fn project_with_config(
    raw: &str,
    is_org: bool,
    blocks: &[Block],
    positions: Positions,
    regions: &super::block_regions::BlockRegions,
    config: &super::ParseConfig,
) -> ReferenceSourceProjection {
    let mut projection = ReferenceSourceProjection::default();
    project_into(
        &mut projection,
        raw,
        is_org,
        blocks,
        positions,
        regions,
        config,
        None,
    );
    projection
}

/// One evidence walk; only rename/check callers request native name slots.
pub(crate) fn project_into(
    projection: &mut ReferenceSourceProjection,
    raw: &str,
    is_org: bool,
    blocks: &[Block],
    positions: Positions,
    regions: &super::block_regions::BlockRegions,
    config: &super::ParseConfig,
    slots: Option<&mut Vec<SlottedPageRef>>,
) {
    let projection = &mut Collector {
        source: projection,
        slots,
    };
    let mapper = SpanMapper::Block(positions);
    walk_blocks(blocks, mapper, raw, is_org, projection);
    // OG graph-parser/block.cljs `with-page-refs` (0.10.9 and 1.0.0) concatenates
    // `[marker priority]` into the BLOCK's refs, not task-looking headings
    // nested in its body. The first parser header owns both, just as it owns the
    // DTO's task and priority facets. A priority `[#A]` references the page "A"
    // (OG lowercases to `:block/name "a"`), as TODO references the page "todo".
    if let Some(
        Block::Heading {
            marker,
            priority,
            span: Some(span),
            ..
        }
        | Block::Bullet {
            marker,
            priority,
            span: Some(span),
            ..
        },
    ) = blocks.first()
    {
        if marker.is_some() || priority.is_some() {
            if let Some(range) = mapper.covers(span, raw.len()) {
                let header = raw[range.clone()].lines().next().unwrap_or_default();
                let mut after_marker = 0;
                if let Some(marker) = marker {
                    if let Some(offset) = header.find(marker.as_str()) {
                        let start = range.start + offset;
                        push_explicit_range(
                            projection,
                            marker.to_owned(),
                            start..start + marker.len(),
                            raw.len(),
                            "explicit_task_marker",
                        );
                        after_marker = offset + marker.len();
                    }
                }
                if let Some(priority) = priority {
                    // The parser's accepted header token is `[#P]`; it follows
                    // the marker, so search from there.
                    let token = format!("[#{priority}]");
                    if let Some(offset) = header[after_marker..].find(&token) {
                        let start = range.start + after_marker + offset;
                        push_explicit_range(
                            projection,
                            priority.to_owned(),
                            start..start + token.len(),
                            raw.len(),
                            "explicit_priority",
                        );
                    }
                }
            }
        }
    }
    let directives = markdown_directives(raw, is_org, blocks, positions);
    for property in regions
        .properties
        .iter()
        .filter(|p| p.applicable)
        .chain(&directives)
    {
        let key = &property.key;
        let key_range = property.key_range.0..property.key_range.1;
        let offset = property.value_range.0;
        let value = property.value_range.slice(raw);
        project_property_key(projection, key, key_range.clone(), raw.len());
        if structural_property(key, raw, is_org) {
            projection
                .source
                .withheld_ranges
                .push(key_range.start..property.value_range.1);
            continue;
        }
        project_property_value(projection, key, offset, value, raw, is_org, config);
    }

    projection.source.explicit.sort_by(|a, b| {
        a.range
            .start
            .cmp(&b.range.start)
            .then_with(|| a.range.end.cmp(&b.range.end))
            .then_with(|| a.name.cmp(&b.name))
    });
    projection.source.explicit.dedup();
    if let Some(slots) = projection.slots.as_mut() {
        slots.sort_by(|a, b| {
            a.range
                .start
                .cmp(&b.range.start)
                .then_with(|| a.range.end.cmp(&b.range.end))
                .then_with(|| a.name.cmp(&b.name))
        });
        slots.dedup();
        slots::mark_nested(slots);
    }
    projection.source.plain_ranges = plain_search_ranges(raw.len(), projection.source);
}
