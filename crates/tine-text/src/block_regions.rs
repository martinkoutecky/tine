//! Parser-owned regions and source edits for ONE raw outline block (I-4/I-12).
//!
//! `parse` answers header, literal, property, planning, drawer and identity ownership
//! in raw UTF-8 byte coordinates. `from_blocks` answers the same questions from an
//! existing single-block AST, without parsing. Both cost O(bytes in this block +
//! AST nodes), never O(page/graph). `BlockRegions` can be retained while raw is
//! unchanged; callers must not know parser preparation, wrapper syntax or placement.
//!
//! `edit` / `apply` set/remove properties and planning, strip copy metadata, project
//! the visible body, normalize planning, and insert drawer rows. Only parser-owned
//! ranges can be replaced; new metadata is placed outside literals. No file I/O.
//! An invalid request returns an error; a quarantined parse refuses edits. Callers
//! must surface that refusal. Debug builds reparse and verify literal preservation.
//! Sub-token scans below are confined to regions lsdoc has ALREADY accepted.
//! Org properties are primary only in the canonical head drawer; `Visible`
//! removes that same region, retaining property-shaped drawers in the body.
//! `parse_document` answers literal and page-property ownership in whole-file
//! coordinates, O(file bytes + AST nodes). Org directives are readable page
//! properties, but never primary block properties for structural editing.

use crate::property_keys::same_field;
use lsdoc::ast::{Block, HeadParts, Span};
use serde::{Deserialize, Serialize};
use tine_base::property_key::fold_property_key;

mod fold;
mod page;
mod preservation;
mod property_drawers;
mod scan;
pub use fold::FoldState;
pub use page::{parse_document, set_page_properties};
pub use scan::{top_level_render_planning, RenderPlanning};
use scan::{visit_blocks, PlanningScan};

/// Keep ties in encounter order. Ordered rows need no allocation. Otherwise
/// all row types share the sort of (start, original index) pairs in wasm.
pub(crate) fn sort_by_start<T>(rows: &mut [T], key: impl Fn(&T) -> usize) {
    if !rows.is_sorted_by_key(&key) {
        rows.sort_by_cached_key(key);
    }
}

pub(crate) use property_drawers::drawer_layout;

/// OG linkable-property member separator, shared by native references and wasm.
/// `graph_parser/text.cljs::sep-by-comma` at Logseq c67b8b5fa splits both commas.
pub fn is_linkable_property_separator(ch: char) -> bool {
    ch == ',' || ch == '，'
}

use crate::block_text::{headline_end, line_end_after, text_format, Coords};
pub use crate::swallowed_rows::strip_swallowed_rows;
use crate::{BlockText, Positions};

/// Interpret an already accepted link target. File links use their labels.
pub fn reference_target_name(kind: &str, value: &str, label: &str, org: bool) -> Option<String> {
    let local_asset = || local_asset_target(value.strip_prefix("file:").unwrap_or(value));
    match kind {
        "page_ref" if !local_asset() => Some(value.to_owned()),
        "search" if value.trim().starts_with("[[") && value.trim().ends_with("]]") => {
            Some(unbracket(value).to_owned())
        }
        "search" if org && !local_asset() => Some(value.to_owned()),
        "file" if !label.trim().is_empty() && label != value => Some(label.to_owned()),
        _ => None,
    }
}

/// A link target naming a local asset or a drawing, never a page: OG
/// `config.cljs` `local-asset?` (`^[./]*assets`) and `draw?` (`draws` prefix),
/// which `mldoc.cljc` `ast-link?` excludes. O(1).
pub fn local_asset_target(path: &str) -> bool {
    path.trim_start_matches(['.', '/']).starts_with("assets") || path.starts_with("draws")
}

fn bracket_body(arg: &str) -> Option<&str> {
    arg.strip_prefix("[[")?.strip_suffix("]]")
}

pub fn unbracket(value: &str) -> &str {
    bracket_body(value.trim()).unwrap_or(value)
}

/// The page an already outer-trimmed embed argument names: the trimmed body of
/// one `[[…]]` pair, `Some("")` for `[[]]`, `None` when it is not bracketed.
pub fn embed_page(arg: &str) -> Option<&str> {
    bracket_body(arg).map(str::trim)
}

/// The byte range of each name a nested link's source `content` holds (each
/// balanced `[[…]]` body, inner first), in closing order: the one scan shared
/// by rename, reference evidence, and editor link navigation.
pub fn nested_reference_ranges(content: &str) -> Vec<std::ops::Range<usize>> {
    let mut starts = Vec::new();
    let mut out = Vec::new();
    let bytes = content.as_bytes();
    let mut index = 0;
    while index + 1 < bytes.len() {
        if bytes[index] == b'[' && bytes[index + 1] == b'[' {
            starts.push(index + 2);
            index += 2;
        } else if bytes[index] == b']' && bytes[index + 1] == b']' {
            if let Some(start) = starts.pop() {
                if start <= index {
                    out.push(start..index);
                }
            }
            index += 2;
        } else {
            index += content[index..].chars().next().map_or(1, char::len_utf8);
        }
    }
    out
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Range(pub usize, pub usize);
impl Range {
    pub fn slice<'a>(&self, raw: &'a str) -> &'a str {
        &raw[self.0..self.1]
    }
    pub fn contains(&self, at: usize) -> bool {
        self.0 <= at && at < self.1
    }
}
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Header {
    pub marker: Option<String>,
    pub priority: Option<String>,
    pub heading: Option<u32>,
    /// Source bytes of the accepted marker / `[#X]` priority token (I-12: one
    /// answer for readers and writers): the parse's part, `None` for an
    /// accepted token without a part.
    pub marker_range: Option<Range>,
    pub priority_range: Option<Range>,
}

/// A block-level literal container lsdoc accepted (fence, `#+BEGIN_SRC`,
/// example, export, comment, `$$` math, LaTeX environment, raw HTML, custom).
/// `range` is the whole container including any trailing blank lines lsdoc
/// folded in; `open_end` ends its first (opener) line and `close_start` begins
/// its last non-blank (closer) line. Line arithmetic only, never fence syntax.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiteralBlock {
    #[serde(with = "literal_kind")]
    pub kind: StaticStr,
    pub lang: String,
    pub range: Range,
    pub open_end: usize,
    pub close_start: usize,
    /// End of the opener's delimiter token (three backticks/tildes, or
    /// `#+BEGIN_X`); the info string / language follows it.
    pub delim_end: usize,
}

/// The editor-state policy for a fence still being typed: lsdoc forms no
/// container without a closer, but Tine's editor treats the first fence-looking
/// line outside every accepted literal as an open fence running to the end of
/// the text. It is the only fence-shaped recognition outside the parser and is
/// computed only here (guarded by `src/ogP11Parser.guard.test.ts`, I-12).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OpenFence {
    pub lang: String,
    pub start: usize,
    pub open_end: usize,
    pub delim_end: usize,
}

fn opener_delim_end(opener: &str, limit: usize) -> usize {
    let t = opener.trim_start();
    let lead = opener.len() - t.len();
    let c = t.as_bytes().first().copied();
    lead + if matches!(c, Some(b'`' | b'~')) {
        t.bytes().take_while(|&b| Some(b) == c).count().min(limit)
    } else {
        t.find(char::is_whitespace).unwrap_or(t.len())
    }
}

impl LiteralBlock {
    fn new(raw: &str, kind: &'static str, lang: &str, range: Range) -> Self {
        let text = range.slice(raw);
        let open_end = range.0 + text.find('\n').map_or(text.len(), |at| at + 1);
        let body = text.trim_end();
        let close_start = range.0 + body.rfind('\n').map_or(0, |at| at + 1);
        // lsdoc fence_marker: exactly three marker bytes; extras are language.
        let delim_end = range.0 + opener_delim_end(&raw[range.0..open_end], 3);
        LiteralBlock {
            kind,
            lang: lang.to_owned(),
            range,
            open_end,
            close_start,
            delim_end,
        }
    }
}

fn open_fence(raw: &str, literals: &[Range]) -> Option<OpenFence> {
    if !(raw.contains("```") || raw.contains("~~~") || raw.contains("#+")) {
        return None;
    }
    let (mut at, mut cursor) = (0, 0);
    for line in raw.split_inclusive('\n') {
        let start = at;
        at += line.len();
        while literals.get(cursor).is_some_and(|r| r.1 <= start) {
            cursor += 1;
        }
        if literals.get(cursor).is_some_and(|r| r.contains(start)) {
            continue;
        }
        let t = line.trim_start();
        let opens = t.starts_with("```")
            || t.starts_with("~~~")
            || ["#+begin_src", "#+begin_example"]
                .iter()
                .any(|n| t.get(..n.len()).is_some_and(|h| h.eq_ignore_ascii_case(n)));
        if opens {
            let delim_end = start + opener_delim_end(line, usize::MAX);
            let fence_start = start + (line.len() - t.len());
            let info = raw[delim_end..start + line.trim_end().len()].trim();
            return Some(OpenFence {
                lang: info.split_whitespace().next().unwrap_or("").to_owned(),
                start: fence_start,
                open_end: start + line.len(),
                delim_end,
            });
        }
    }
    None
}
/// A property line lsdoc accepted. The JSON wire form (the editor's region
/// answer, `page_regions_json`) omits `directive` and `applicable`; the binary
/// launch-checkpoint form (a non-human-readable serializer) keeps every field,
/// because a positional format cannot skip a field it later deserializes.
#[derive(Debug, Clone, Deserialize)]
pub struct Property {
    pub key: String,
    pub value: String,
    pub line: Range,
    pub key_range: Range,
    pub value_range: Range,
    pub region: usize,
    pub primary: bool,
    pub directive: bool,
    pub applicable: bool,
    /// Also present in the block's top-level property facets.
    #[serde(skip)]
    pub sheet_field: bool,
}
impl PartialEq for Property {
    fn eq(&self, other: &Self) -> bool {
        // The editor's transient facet membership is outside the stored region.
        self.key == other.key
            && self.value == other.value
            && self.line == other.line
            && self.key_range == other.key_range
            && self.value_range == other.value_range
            && self.region == other.region
            && self.primary == other.primary
            && self.directive == other.directive
            && self.applicable == other.applicable
    }
}
impl Property {
    /// The edit that writes `value` into this row of `raw` and removes nothing
    /// but the old value; both writers' one answer to a set (W1). The value
    /// replaces the old value's span; an empty span sits where the parser's
    /// value part starts, after the run mldoc skips after the delimiter. A
    /// space goes right after the delimiter when the gap before the value does
    /// not start with one (G1: `old::` → `old:: z`, `:old:\tx` → `:old: \tz`).
    /// O(row).
    pub(crate) fn refill(&self, raw: &str, value: &str) -> (Range, String) {
        let Range(start, end) = self.value_range;
        // The gap: the bytes between the delimiter's last `:` and the value.
        let gap = raw.get(self.key_range.1..start).unwrap_or("");
        let gap = gap.rsplit(':').next().unwrap_or("");
        if value.is_empty() || gap.starts_with(' ') {
            return (self.value_range, value.to_string());
        }
        (Range(start - gap.len(), end), format!(" {gap}{value}"))
    }
}
impl Serialize for Property {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let wire = s.is_human_readable();
        let mut out = s.serialize_struct(
            "Property",
            if wire {
                7 + usize::from(!self.sheet_field)
            } else {
                9
            },
        )?;
        out.serialize_field("key", &self.key)?;
        out.serialize_field("value", &self.value)?;
        out.serialize_field("line", &self.line)?;
        out.serialize_field("key_range", &self.key_range)?;
        out.serialize_field("value_range", &self.value_range)?;
        out.serialize_field("region", &self.region)?;
        out.serialize_field("primary", &self.primary)?;
        if !wire {
            out.serialize_field("directive", &self.directive)?;
            out.serialize_field("applicable", &self.applicable)?;
        } else if !self.sheet_field {
            out.serialize_field("sheet_field", &false)?;
        }
        out.end()
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Planning {
    pub kind: String,
    pub line: Range,
    pub timestamp: Range,
    #[serde(with = "json_value")]
    pub date: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Drawer {
    pub name: String,
    pub range: Range,
    pub close: usize,
    pub clocks: Vec<Range>,
}
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct TransientRegion(pub Option<usize>);
impl PartialEq for TransientRegion {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct BlockRegions {
    pub header: Header,
    pub literals: Vec<Range>,
    pub property_regions: Vec<Range>,
    pub properties: Vec<Property>,
    pub planning: Vec<Planning>,
    pub drawers: Vec<Drawer>,
    pub id: Option<Box<Property>>,
    pub quarantined: bool,
    /// Block-level literal containers in source order (see [`LiteralBlock`]).
    pub literal_blocks: Vec<LiteralBlock>,
    /// A fence being typed, when no accepted container closes it.
    pub open_fence: Option<Box<OpenFence>>,
    /// Where lsdoc's headline (the block's title with its line terminator)
    /// ends, when that is not the end of the first line after the block's
    /// leading trim: an empty title before the rows lsdoc reads at the title
    /// position (`*\n:PROPERTIES:`, `- id:: x`). `None` on most blocks, so
    /// empty regions stay shared (GH #623); [`Self::title_end`] reads it.
    pub headline_end: Option<usize>,
    /// Org property regions (indices into `property_regions`) that are not
    /// exactly one drawer framed by their first and last lines: more than one
    /// drawer, a delimiter sharing its line, or other rows folded after the
    /// closer. The editor shows them as text, and a merge refuses them.
    #[serde(default)]
    pub opaque_regions: Vec<usize>,
    /// Index in `property_regions` of trailing Markdown rows recovered from a
    /// final quote's lazy continuation (GH #721/#895). Transient (not in wire).
    #[serde(skip)]
    pub(crate) swallowed_region: TransientRegion,
}

impl Serialize for BlockRegions {
    /// The window's JSON omits an empty `opaque_regions` and absent
    /// `swallowed_region`, as nearly every block has none; a binary form (the
    /// launch checkpoint) is positional and carries `opaque_regions` only.
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let opaque = !s.is_human_readable() || !self.opaque_regions.is_empty();
        let swallowed = s.is_human_readable() && self.swallowed_region.0.is_some();
        let mut out = s.serialize_struct(
            "BlockRegions",
            11 + usize::from(opaque) + usize::from(swallowed),
        )?;
        out.serialize_field("header", &self.header)?;
        out.serialize_field("literals", &self.literals)?;
        out.serialize_field("property_regions", &self.property_regions)?;
        out.serialize_field("properties", &self.properties)?;
        out.serialize_field("planning", &self.planning)?;
        out.serialize_field("drawers", &self.drawers)?;
        out.serialize_field("id", &self.id)?;
        out.serialize_field("quarantined", &self.quarantined)?;
        out.serialize_field("literal_blocks", &self.literal_blocks)?;
        out.serialize_field("open_fence", &self.open_fence)?;
        out.serialize_field("headline_end", &self.headline_end)?;
        if opaque {
            out.serialize_field("opaque_regions", &self.opaque_regions)?;
        }
        if swallowed {
            out.serialize_field("swallowed_region", &self.swallowed_region.0)?;
        }
        out.end()
    }
}

// The only conversion from a parse's offsets to stored ranges.
pub(crate) fn raw_range(raw: &str, span: &Option<Span>, coords: Coords) -> Option<Range> {
    let Span(start, end) = span.as_ref()?;
    let r = Range(coords.raw(raw, *start), coords.raw(raw, *end));
    (r.0 < r.1 && raw.is_char_boundary(r.0) && raw.is_char_boundary(r.1)).then_some(r)
}
pub(crate) fn whole_line(raw: &str, r: Range) -> Range {
    let start = raw[..r.0].rfind('\n').map_or(0, |p| p + 1);
    Range(start, end_of_line(raw, r.1, start))
}

fn end_of_line(raw: &str, end: usize, start: usize) -> usize {
    if end > start && raw.as_bytes()[end - 1] == b'\n' {
        end
    } else {
        raw[end..].find('\n').map_or(raw.len(), |p| end + p + 1)
    }
}

pub(crate) fn line_ranges(raw: &str, range: Range) -> Vec<Range> {
    records(raw, range).collect()
}
/// `range`'s LF records with absolute offsets, lazily. O(range bytes).
fn records(raw: &str, range: Range) -> impl Iterator<Item = Range> + '_ {
    let mut at = range.0;
    range.slice(raw).split_inclusive('\n').map(move |s| {
        let r = Range(at, at + s.len());
        at += s.len();
        r
    })
}
/// `range` without its leading and trailing whitespace. A whitespace-only
/// range becomes the empty range at its end, never an inverted one: lsdoc
/// folds a blank line into a property node before a trailing directive
/// (`a:: 1\n\n#+b: 2`), and slicing that line as `[end + 1..end]` panicked
/// every page open and the name index (GH #644).
pub(crate) fn trimmed_range(raw: &str, range: Range) -> Range {
    let s = range.slice(raw);
    let start = range.0 + (s.len() - s.trim_start().len());
    Range(start, start + s.trim().len())
}

/// Parse one raw block with the same read render uses. No page work.
pub fn parse(raw: &str, is_org: bool) -> BlockRegions {
    #[cfg(not(target_arch = "wasm32"))]
    let text = match std::panic::catch_unwind(|| BlockText::titled(raw, text_format(is_org))) {
        Ok(text) => text,
        Err(_) => {
            return BlockRegions {
                literals: vec![Range(0, raw.len())],
                quarantined: true,
                ..BlockRegions::default()
            }
        }
    };
    #[cfg(target_arch = "wasm32")]
    let text = BlockText::titled(raw, text_format(is_org));
    from_blocks(raw, is_org, &text)
}

/// Derive regions from render's existing read of `raw`; O(block bytes), zero parses.
pub fn from_blocks(raw: &str, is_org: bool, text: &BlockText) -> BlockRegions {
    let planning = &mut PlanningScan::default();
    mapped_regions(raw, is_org, text.tree(), Some(text.positions()), planning)
}

/// Structural and display planning ranges from the render tree in one pass.
pub fn from_blocks_with_planning(
    raw: &str,
    is_org: bool,
    text: &BlockText,
) -> (BlockRegions, Vec<RenderPlanning>) {
    let (blocks, mut planning) = (text.tree(), PlanningScan::for_render());
    let regions = mapped_regions(raw, is_org, blocks, Some(text.positions()), &mut planning);
    (regions, planning.into_render())
}

/// The accepted header of a block's first node, its tokens placed by their
/// parts in a block read (`positions`; none for a whole document).
fn header_of(blocks: &[Block], positions: Option<Positions>) -> Header {
    let Some(
        Block::Bullet {
            marker,
            priority,
            size,
            head,
            ..
        }
        | Block::Heading {
            marker,
            priority,
            size,
            head,
            ..
        },
    ) = blocks.first()
    else {
        return Header::default();
    };
    let place = |part: fn(&HeadParts) -> Option<Span>| {
        let r = positions?.cut(part(head.as_deref()?)?)?;
        Some(Range(r.start, r.end))
    };
    Header {
        marker: marker.clone(),
        priority: priority.clone(),
        heading: *size,
        marker_range: place(|h| h.marker),
        priority_range: place(|h| h.priority),
    }
}

/// Only the accepted header (marker, priority, their spans) of one raw block: the same
/// answer as `parse(raw, is_org).header`, without the regions walk or its JSON. Typing paths
/// that need just the task marker use this lighter door. O(block bytes).
pub fn header_tokens(raw: &str, is_org: bool) -> Header {
    let text = BlockText::titled(raw, text_format(is_org));
    header_of(text.tree(), Some(text.positions()))
}

/// Regions of `blocks`, a block read placed by `positions` or (none) a whole
/// document's parse at its own offsets.
fn mapped_regions(
    raw: &str,
    is_org: bool,
    blocks: &[Block],
    positions: Option<Positions>,
    planning: &mut PlanningScan,
) -> BlockRegions {
    let mut result = BlockRegions::default();
    let coords = positions.map_or(Coords::Document, Coords::Block);
    let document = positions.is_none();
    result.header = header_of(blocks, positions);
    // A whole document has no headline: its page-level rows keep the first
    // physical line as the title line.
    result.headline_end = match positions {
        None => Some(raw.find('\n').map_or(raw.len(), |p| p + 1)),
        Some(positions) => headline_end(raw, blocks, positions),
    };
    visit_blocks(raw, is_org, blocks, coords, &mut result, planning, true);
    if let Some(positions) = positions.filter(|_| !is_org) {
        crate::swallowed_rows::add_regions(raw, blocks, positions, &mut result);
    }
    sort_by_start(&mut result.literals, |r| r.0);
    let mut merged: Vec<Range> = Vec::new();
    for r in result.literals.drain(..) {
        if let Some(last) = merged.last_mut().filter(|last| r.0 <= last.1) {
            last.1 = last.1.max(r.1);
        } else {
            merged.push(r);
        }
    }
    result.literals = merged;
    sort_by_start(&mut result.literal_blocks, |b| b.range.0);
    if !document {
        result.open_fence = open_fence(raw, &result.literals).map(Box::new);
    }
    // Nested content under a literal Custom belongs to that container, even if
    // lsdoc emitted child Properties or timestamps there.
    exclude_literals(&mut result.properties, &result.literals, |p| p.line.0);
    exclude_literals(&mut result.planning, &result.literals, |p| p.line.0);
    exclude_literals(&mut result.drawers, &result.literals, |p| p.range.0);
    let own = result.own_org_region(raw);
    // The one owner of where a page header ends (OG `block.cljs
    // extract-blocks`): only top-level nodes before the first block count.
    // Org's: the directives there and the head drawer, outside its text.
    // A Markdown file's are the property lines of the first property node
    // there (a later node is prose, as in OG), up to the node's first line
    // that is no property, and only when nothing but blank lines precedes the
    // node. Tine shows a page as a header plus a prose row, so every other
    // byte must be prose: two named differences from OG, which also reads a
    // node after opening text and the lines after a folded one. A `#` key
    // stays a property, as in a block (OG's `valid-property-name?` drops it).
    let (mut top, mut first_node) = (Vec::new(), None);
    let before_first_block = blocks
        .iter()
        .position(|b| matches!(b, Block::Bullet { .. } | Block::Heading { .. }))
        .unwrap_or(blocks.len());
    for (r, properties) in crate::page_preamble::top_property_nodes(
        raw,
        &blocks[..before_first_block],
        Coords::Document,
    ) {
        top.push(r);
        first_node = first_node.or(Some(r).filter(|_| properties));
    }
    let first_node = first_node.filter(|r| {
        raw[..r.0]
            .chars()
            .all(|c| c.is_whitespace() || c == '\u{feff}')
    });
    let cut = first_node.map_or(0, |node| {
        let regions = &result.property_regions;
        let mut lines = (result.properties.iter())
            .filter(|p| p.primary && regions[p.region] == node)
            .map(|p| p.line.0)
            .peekable();
        let stray = line_ranges(raw, node)
            .into_iter()
            .find(|line| lines.next_if_eq(&line.0).is_none());
        stray.map_or(node.1, |line| line.0)
    });
    for p in &mut result.properties {
        let region = result.property_regions[p.region];
        p.directive &= !(document && is_org)
            || top
                .binary_search_by_key(&region.0, |r| r.0)
                .is_ok_and(|i| top[i] == region);
        p.primary &= if is_org {
            Some(p.region) == own
        } else {
            !document || (Some(region) == first_node && p.line.0 < cut)
        };
    }
    if document && is_org {
        result.demote_org_properties_inside_text(raw, blocks);
    }
    result.id = result
        .properties
        .iter()
        .find(|p| p.primary && p.key.eq_ignore_ascii_case("id"))
        .cloned()
        .map(Box::new);
    result
}

// AST visitors append entries in source order. A single interval cursor per
// entry kind keeps whole-file ownership filtering linear in entries + literals.
fn exclude_literals<T>(entries: &mut Vec<T>, literals: &[Range], start: impl Fn(&T) -> usize) {
    let mut cursor = 0;
    entries.retain(|entry| {
        let at = start(entry);
        while literals.get(cursor).is_some_and(|r| r.1 <= at) {
            cursor += 1;
        }
        !literals.get(cursor).is_some_and(|r| r.contains(at))
    });
}

pub use crate::page_preamble::{
    page_header, page_header_in, page_header_only, HeaderEntry, PageHeader,
};

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Edit {
    Fold {
        value: Option<bool>,
    },
    Property {
        key: String,
        value: Option<String>,
        /// A cell writes the first matching property line in authored order.
        #[serde(default)]
        exact: bool,
    },
    Properties {
        values: Vec<(String, String)>,
    },
    Planning {
        which: String,
        value: Option<String>,
    },
    StripCopy {
        template: bool,
    },
    Visible,
    NormalizePlanning,
    DrawerRow {
        name: String,
        value: String,
    },
    ClockOut {
        value: String,
    },
}

/// Negative-only prefilter for the editor's LOGBOOK projection. A true result
/// still requires parsed drawer ownership. Kept at the structural boundary so
/// callers can avoid an ownership parse for ordinary property-only buffers.
pub fn may_have_logbook(raw: &str) -> bool {
    raw.as_bytes()
        .windows(b":LOGBOOK:".len())
        .any(|word| word.eq_ignore_ascii_case(b":LOGBOOK:"))
}

/// Whether a row (a whole LF line) starting at `start` opens the head ending at
/// `head`: it starts the block, or starts at `head`, or `head` sits on its line
/// after only the lead the read trims (`\n\u{feff}key:: v`). O(lead).
pub(super) fn at_head(raw: &str, head: usize, start: usize) -> bool {
    let lead = |c: char| c != '\n' && (c.is_whitespace() || c == '\u{feff}');
    start == 0 || raw.get(start..head).is_some_and(|s| s.chars().all(lead))
}
pub(crate) fn splice(raw: &str, mut edits: Vec<(Range, String)>) -> String {
    sort_by_start(&mut edits, |(r, _)| r.0);
    let mut merged: Vec<(Range, String)> = Vec::new();
    for (r, text) in edits {
        if let Some((previous, replacement)) = merged.last_mut() {
            if replacement.is_empty() && text.is_empty() && previous.1 == r.0 {
                previous.1 = r.1;
                continue;
            }
        }
        merged.push((r, text));
    }
    let mut edits = merged;
    let preceding_end = edits.iter().rev().nth(1).map_or(0, |(r, _)| r.1);
    if let Some((r, _)) = edits
        .last_mut()
        .filter(|(r, text)| text.is_empty() && r.1 == raw.len() && r.0 > 0 && !raw.ends_with('\n'))
    {
        if raw[..r.0].ends_with("\r\n") && r.0 >= preceding_end + 2 {
            r.0 -= 2;
        } else if raw[..r.0].ends_with('\n') && r.0 > preceding_end {
            r.0 -= 1;
        }
    }
    let mut out = String::with_capacity(raw.len());
    let mut at = 0;
    for (r, text) in edits {
        assert!(r.0 >= at);
        out.push_str(&raw[at..r.0]);
        out.push_str(&text);
        at = r.1;
    }
    out.push_str(&raw[at..]);
    out
}
fn newline(raw: &str) -> &'static str {
    if raw.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    }
}
fn valid_property_input(key: &str, value: Option<&str>) -> bool {
    !key.is_empty()
        && !key.contains(['\n', '\r', ':'])
        && value.is_none_or(|v| !v.contains(['\n', '\r']))
}
impl BlockRegions {
    fn planning_removal(raw: &str, p: &Planning) -> Range {
        if raw[p.timestamp.1..p.line.1].trim().is_empty() {
            p.line
        } else {
            Range(p.line.0, p.timestamp.1)
        }
    }
    pub fn property(&self, key: &str) -> Option<&Property> {
        self.properties
            .iter()
            .find(|p| p.key.eq_ignore_ascii_case(key))
    }

    pub(crate) fn id_values(&self, primary_only: bool) -> impl Iterator<Item = String> + '_ {
        self.properties
            .iter()
            .filter(move |p| (!primary_only || p.primary) && p.key.eq_ignore_ascii_case("id"))
            .map(|p| p.value.trim().to_lowercase())
    }

    // Keep track of an empty first row so a later ID cannot become the move key.
    pub(crate) fn primary_ids(&self) -> (bool, Vec<String>) {
        let mut seen = std::collections::HashSet::new();
        let mut rows = self.id_values(true).peekable();
        let first_has_id = rows.peek().is_some_and(|id| !id.is_empty());
        let ids = rows
            .filter(|id| !id.is_empty() && seen.insert(id.clone()))
            .collect();
        (first_has_id, ids)
    }

    pub fn literal_at(&self, at: usize) -> bool {
        self.literals.iter().any(|r| r.contains(at))
    }
    fn hoist_planning(&self, raw: &str, org: bool, after: &str) -> String {
        let open = self.planning.iter().filter(|p| p.kind != "Closed");
        let scheduled = |p: &&Planning| p.kind == "Scheduled";
        let entries: Vec<_> = open
            .clone()
            .filter(scheduled)
            .chain(open.filter(|p| !scheduled(p)))
            .collect();
        let at = self.title_end(raw, org);
        if entries.is_empty() || entries.iter().any(|p| p.line.0 < at) {
            return raw.to_string();
        }
        let mut text = entries
            .iter()
            .map(|p| p.timestamp.slice(raw))
            .collect::<Vec<_>>()
            .join(newline(raw));
        if !after.is_empty() {
            text.push_str(newline(raw));
            text.push_str(after);
        }
        text.push_str(newline(raw));
        let mut edits: Vec<_> = entries
            .iter()
            .map(|p| (Self::planning_removal(raw, p), String::new()))
            .collect();
        if let Some((_, replacement)) = edits.iter_mut().find(|(r, _)| r.0 == at) {
            *replacement = text;
        } else {
            edits.push((Range(at, at), Self::planning_line(raw, at, text)));
        }
        splice(raw, edits)
    }
    /// Planning written where a block without title text begins goes after an
    /// empty first line: a block's first line is its title, and Logseq takes no date from it.
    fn planning_line(raw: &str, at: usize, text: String) -> String {
        if at == 0 {
            format!("{}{text}", newline(raw))
        } else {
            text
        }
    }
    /// Where rows after the title go: after lsdoc's headline, or around a
    /// container the block opens with.
    fn title_end(&self, raw: &str, org: bool) -> usize {
        #[cfg(test)]
        crate::block_text::LEAD_SCANS.with(|n| n.set(n.get() + 1));
        let lead = crate::bound::block_content_start(raw);
        // If the first thing is a literal container, insert after it, never into it.
        if let Some(r) = self.literals.iter().find(|r| r.0 == lead) {
            whole_line(raw, *r).1
        } else if !org && self.drawers.iter().any(|d| d.range.0 == lead) {
            // A Markdown block that opens with a drawer (`- :LOGBOOK:`) has no
            // title: metadata goes before the drawer, never into it. Properties
            // follow OG `frontend.util.property/insert-property`, which prepends
            // when `block-content/has-title?` is false (the first AST node is a
            // Drawer). Planning deliberately differs from OG: OG
            // `frontend.util.text/add-timestamp` always inserts SCHEDULED /
            // DEADLINE after the first line, here inside the logbook, where
            // neither app reads it; Tine puts it before the drawer so the
            // schedule is read (data safety over byte parity).
            // An Org block's first line is its heading, so it stays the title.
            raw[..lead].rfind('\n').map_or(0, |p| p + 1)
        } else {
            self.headline_end
                .unwrap_or_else(|| line_end_after(raw, lead))
        }
    }
    fn head_end(&self, raw: &str, org: bool) -> usize {
        let mut at = self.title_end(raw, org);
        loop {
            if let Some(p) = self.planning.iter().find(|p| p.line.0 == at) {
                at = p.line.1;
            } else {
                break;
            }
        }
        at
    }
    /// Whether property region `index` is contiguous with the head: the region
    /// starting at the block start or at `head_end`, then each region starting
    /// at or before the furthest end so far. Two regions overlap when lsdoc
    /// splits a line at a bare CR (`:END:\r:PROPERTIES:`). Regions are visited
    /// in start order by a scan per step, O(regions²) over a block's few
    /// regions, rather than sorting them.
    fn in_head_chain(&self, raw: &str, org: bool, index: usize) -> bool {
        let head = self.head_end(raw, org);
        let (mut end, mut previous) = (None::<usize>, None);
        loop {
            let Some((i, r)) = (self.property_regions.iter().enumerate())
                .filter(|(i, r)| previous.is_none_or(|p| (r.0, *i) > p))
                .min_by_key(|(i, r)| (r.0, *i))
            else {
                return false;
            };
            previous = Some((r.0, i));
            let chained = at_head(raw, head, r.0) || end.is_some_and(|end| r.0 <= end);
            if chained {
                end = Some(end.map_or(r.1, |end| end.max(r.1)));
            }
            if i == index {
                return chained;
            }
        }
    }
    fn inserted(&self, raw: &str, at: usize, text: &str) -> String {
        let nl = newline(raw);
        let prefix = if at > 0 && !raw[..at].ends_with('\n') {
            nl
        } else {
            ""
        };
        let suffix = if at < raw.len() { nl } else { "" };
        splice(
            raw,
            vec![(Range(at, at), format!("{prefix}{text}{suffix}"))],
        )
    }

    /// Reinsert an opaque, parser-owned drawer at the same head position used
    /// by clock-in. Preserve its bytes rather than rebuilding its clock rows.
    pub fn insert_drawer(&self, raw: &str, org: bool, drawer: &str) -> Result<String, String> {
        if self.quarantined {
            return Err("Drawer reattachment refused: block parsing is quarantined".into());
        }
        let mut at = self.head_end(raw, org);
        // A titleless Org PROPERTIES drawer starts on the first line. The
        // title heuristic points inside it; never insert between its rows.
        if let Some(r) = self.property_regions.iter().find(|r| r.0 <= at && at < r.1) {
            at = r.1;
        }
        // Verify ownership, not spelling: lazy quotes/lists and other parser
        // containers can consume an otherwise byte-perfect restored drawer.
        // Also retain every existing property (including primary ownership and
        // id) and drawer. This runs in release as well as debug builds.
        let canonical = self.inserted(raw, at, drawer);
        if self.insertion_preserves_metadata(raw, org, drawer, &canonical) {
            return Ok(canonical);
        }
        // A drawer before a container cannot be its lazy continuation. Try this
        // parser-verified layout without maintaining a syntax allowlist.
        let before = self.inserted(raw, 0, drawer);
        if self.insertion_preserves_metadata(raw, org, drawer, &before) {
            return Ok(before);
        }
        Err("Drawer reattachment refused: metadata ownership would change".into())
    }

    pub(crate) fn remove_properties(
        &self,
        raw: &str,
        org: bool,
        remove: &dyn Fn(&Property) -> bool,
    ) -> String {
        let mut edits: Vec<_> = self
            .properties
            .iter()
            .filter(|p| remove(p))
            .map(|p| (p.line, String::new()))
            .collect();
        if org {
            // A parser region can fold directives after the drawer. Only its
            // delimiters depend on whether the drawer's own entries survive.
            let mut entries = self.properties.iter().peekable();
            for (start, end) in self.property_drawer_boundaries(raw) {
                while entries.next_if(|p| p.line.0 < start).is_some() {}
                let mut drawer =
                    std::iter::from_fn(|| entries.next_if(|p| p.line.0 < end)).peekable();
                if drawer.peek().is_some() && drawer.all(|p| remove(p)) {
                    edits.extend(
                        [start, end].map(|at| (whole_line(raw, Range(at, at)), String::new())),
                    );
                }
            }
        }
        splice(raw, edits)
    }
    fn set_values(
        &self,
        raw: &str,
        org: bool,
        values: Vec<(String, String)>,
        only_add: bool,
    ) -> Result<String, String> {
        let own = self.own_org_region(raw);
        let mut edits = Vec::new();
        let mut add = Vec::new();
        let mut add_trailer = false;
        for (key, value) in values {
            if !valid_property_input(&key, Some(&value)) {
                return Err("Invalid property edit".into());
            }
            let value = crate::block_text::storable(&value);
            let matching: Vec<_> = self
                .properties
                .iter()
                .filter(|p| {
                    !only_add
                        && (!org || Some(p.region) == own)
                        && same_field(p.key_range.slice(raw), &key)
                })
                .collect();
            // Rows the final quote swallowed are not accepted properties: OG loads
            // them as quote text, so a write moves them before the quote, or the
            // old value stays beside the new one (GH #721 F1).
            let (stuck, matching): (Vec<_>, Vec<_>) = if org || only_add {
                (Vec::new(), matching)
            } else {
                matching.into_iter().partition(|p| self.is_swallowed(p))
            };
            edits.extend(stuck.iter().map(|p| (p.line, String::new())));
            // Every accepted row of the key gets the value.
            edits.extend(matching.iter().map(|p| p.refill(raw, &value)));
            // A legacy trailing user property also gets a row at the head.
            let trailer = ["id", "collapsed", "logseq.order-list-type"]
                .iter()
                .any(|t| same_field(t, &key));
            let legacy = matching.first().is_some_and(|first| {
                !org && !trailer && !self.in_head_chain(raw, org, first.region)
            });
            if matching.is_empty() || legacy {
                let folded =
                    (!stuck.is_empty() && matching.is_empty()).then(|| fold_property_key(&key));
                let write_key = folded.as_deref().unwrap_or(&key);
                if crate::property_keys::block_property_key_formats(write_key)
                    & (1 << u8::from(org))
                    == 0
                {
                    return Err("Invalid property edit".into());
                }
                add.push(if org {
                    format!(":{write_key}: {value}")
                } else {
                    format!("{write_key}:: {value}")
                });
                add_trailer |= trailer;
            }
        }
        if !add.is_empty() {
            let nl = newline(raw);
            return self.add_properties(raw, org, &add.join(nl), add_trailer, nl, edits);
        }
        Ok(splice(raw, edits))
    }
    // One placement policy for edited values and opaque, already-owned hidden rows.
    fn add_properties(
        &self,
        raw: &str,
        org: bool,
        lines: &str,
        trailer: bool,
        row_end: &str,
        mut edits: Vec<(Range, String)>,
    ) -> Result<String, String> {
        let own = self.own_org_region(raw);
        let (at, text) = if org {
            if let Some(index) = own {
                let close = self
                    .insertion_close(raw, index)
                    .ok_or("Properties drawer has no parser-owned closer")?;
                (close, lines.to_string())
            } else {
                let at = self.head_end(raw, org);
                let text = format!(":PROPERTIES:{}{lines}{row_end}:END:", newline(raw));
                // OG places accepted planning above a new drawer even when
                // authored below body content. Literal lookalikes are absent.
                if self
                    .planning
                    .iter()
                    .any(|p| p.kind != "Closed" && p.line.0 >= at)
                {
                    return Ok(self.hoist_planning(raw, org, &text));
                }
                (at, text)
            }
        } else {
            // New metadata goes before a quote, never after it, where the quote
            // swallows it as a lazy line: above a titleless quote's first line, and
            // after the title of a block that ends in a quote (GH #721 F3).
            let quote = if self.literal_at(0) {
                None
            } else {
                crate::swallowed_rows::quote_tail(raw)
            };
            let ends_in_quote = quote.as_ref().is_some_and(|t| t.start.is_some());
            let at = if self.literal_at(0) || (trailer && !ends_in_quote) {
                raw.len()
            } else if let Some(first) = quote
                .as_ref()
                .and_then(|t| t.titleless)
                .filter(|_| ends_in_quote || !trailer)
            {
                first
            } else {
                // After the head properties, but not a property region the final
                // quote swallowed or follows.
                let (head, limit) = (
                    self.head_end(raw, org),
                    quote.as_ref().and_then(|t| t.start).unwrap_or(usize::MAX),
                );
                let head_reg = self
                    .property_regions
                    .iter()
                    .enumerate()
                    .find(|(_, r)| r.1 <= limit && at_head(raw, head, r.0));
                head_reg.map_or(head, |(idx, r)| {
                    let tail = self
                        .properties
                        .iter()
                        .filter(|p| p.primary && p.region == idx);
                    let drawer = self.properties_drawer_at(raw, r.0)
                        && self.insertion_close(raw, idx).is_some();
                    tail.map(|p| p.line.1)
                        .max()
                        .unwrap_or(if drawer { head } else { r.1 })
                })
            };
            (at, lines.to_string())
        };
        let prefix = if at > 0 && !raw[..at].ends_with('\n') {
            newline(raw)
        } else {
            ""
        };
        let suffix = if at < raw.len() {
            if org && own.is_some() {
                row_end
            } else {
                newline(raw)
            }
        } else {
            ""
        };
        if !text.is_empty() {
            edits.push((Range(at, at), format!("{prefix}{text}{suffix}")));
        }
        Ok(splice(raw, edits))
    }
    /// Reattach already-split hidden Org property rows to this exact visible
    /// buffer. Shares property placement with `Properties`; O(block bytes), no
    /// additional ownership parse. Quarantined source refuses without writing.
    pub fn reattach_org_properties(&self, raw: &str, hidden: &str) -> Result<String, String> {
        if self.quarantined {
            return Err("Property reattachment refused: block parsing is quarantined".into());
        }
        let payload = hidden
            .split('\n')
            .filter(|line| !line.trim().is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        if payload.is_empty() {
            return Ok(raw.to_string());
        }
        // These rows already carry their original CR bytes. Add only LF at a
        // row boundary, even when the textarea and retained rows use different
        // line endings; normal property edits still use newline(raw).
        self.add_properties(raw, true, &payload, false, "\n", Vec::new())
    }
    /// Apply an operation using these regions from EXACTLY this raw source.
    /// Reuses regions except drawer restoration's ownership reparse; debug also checks literals.
    fn remove_fields(&self, raw: &str, org: bool, keys: &[&str], own: bool, fold: bool) -> String {
        let own_reg = own.then(|| self.own_org_region(raw)).flatten();
        self.remove_properties(raw, org, &|p| {
            let k = p.key_range.slice(raw);
            (!own || Some(p.region) == own_reg)
                && keys.iter().any(|w| {
                    if fold {
                        same_field(k, w)
                    } else {
                        k.eq_ignore_ascii_case(w)
                    }
                })
        })
    }

    pub fn apply(&self, raw: &str, org: bool, edit: Edit) -> Result<String, String> {
        if self.quarantined {
            return Err("Structural edit refused: block parsing is quarantined".into());
        }
        let (first, folded_insertion) = match &edit {
            Edit::Property {
                key, exact: true, ..
            } => {
                use crate::property_keys::sheet_property_key_fallback_formats as fallback_formats;
                use tine_base::property_key::{fold_property_key, normalized_property_key_eq};
                let folded = fold_property_key(key);
                let first = self.properties.iter().find(|p| {
                    p.sheet_field && normalized_property_key_eq(p.key_range.slice(raw), &folded)
                });
                let fallback = fallback_formats(key, &folded) >> u8::from(org) & 1;
                (first, (first.is_none() && fallback != 0).then_some(folded))
            }
            _ => (None, None),
        };
        #[cfg(debug_assertions)]
        let (property_keys, all_properties, planning_kind, drawer_name) = match &edit {
            Edit::Fold { .. } => (vec!["collapsed".into()], false, None, None),
            Edit::Property { key, .. } => (vec![key.clone()], false, None, None),
            Edit::Properties { values } => (
                values.iter().map(|(k, _)| k.clone()).collect(),
                false,
                None,
                None,
            ),
            Edit::StripCopy { template } => (
                crate::property_keys::STRIP_COPY_KEYS[usize::from(*template)]
                    .iter()
                    .map(|&s| s.into())
                    .collect(),
                false,
                None,
                None,
            ),
            Edit::Visible => (vec![], true, None, None),
            Edit::Planning { which, .. } => (vec![], false, Some(which.clone()), None),
            Edit::DrawerRow { name, .. } => (vec![], false, None, Some(name.clone())),
            Edit::ClockOut { .. } => (vec![], false, None, Some("LOGBOOK".into())),
            Edit::NormalizePlanning => (vec![], false, None, None),
        };
        let out = match edit {
            Edit::Fold { value } => self.set_fold(raw, org, value)?,
            Edit::Property { key, value, exact } => {
                if !valid_property_input(&key, value.as_deref()) {
                    return Err("Invalid property edit".into());
                }
                // A row the final quote swallowed is quote text to Logseq, so a cell
                // on such a key writes what the plain edit writes: the row is moved
                // out or removed, never left beside the new value.
                let named = first.map_or(key.as_str(), |p| p.key_range.slice(raw));
                let has_sw = self
                    .properties
                    .iter()
                    .any(|p| self.is_swallowed(p) && same_field(p.key_range.slice(raw), named));
                if exact && !org && has_sw {
                    match value {
                        Some(v) => self.set_values(raw, org, vec![(named.into(), v)], false)?,
                        None => self.remove_properties(raw, org, &|p| {
                            same_field(p.key_range.slice(raw), named)
                        }),
                    }
                } else if let Some(first) = first {
                    match value {
                        Some(value) => splice(
                            raw,
                            vec![first.refill(raw, &crate::block_text::storable(&value))],
                        ),
                        None => self.remove_properties(raw, org, &|p| p.line == first.line),
                    }
                } else if let Some(value) = value {
                    let key = folded_insertion.unwrap_or(key);
                    self.set_values(raw, org, vec![(key, value)], exact)?
                } else if exact {
                    raw.to_string()
                } else {
                    self.remove_fields(raw, org, &[key.as_str()], org, true)
                }
            }
            Edit::Properties { values } => self.set_values(raw, org, values, false)?,

            Edit::Planning { which, value } => {
                if !matches!(which.as_str(), "Scheduled" | "Deadline" | "Closed") {
                    return Err("Invalid planning kind".into());
                }
                let matches: Vec<&Planning> =
                    self.planning.iter().filter(|p| p.kind == which).collect();
                if let Some(value) = value {
                    if value.contains(['\n', '\r']) {
                        return Err("Invalid planning value".into());
                    }
                    let text = format!("{}: {value}", which.to_ascii_uppercase());
                    if let Some(first) = matches.first() {
                        let suffix = &raw[first.timestamp.1..first.line.1];
                        let text = if suffix.trim().is_empty() {
                            text
                        } else {
                            format!("{text}{}", newline(raw))
                        };
                        let mut edits = vec![(first.timestamp, text)];
                        edits.extend(
                            matches
                                .iter()
                                .skip(1)
                                .map(|p| (Self::planning_removal(raw, p), String::new())),
                        );
                        splice(raw, edits)
                    } else {
                        let at = self.title_end(raw, org);
                        self.inserted(raw, at, &Self::planning_line(raw, at, text))
                    }
                } else {
                    splice(
                        raw,
                        matches
                            .iter()
                            .map(|p| (Self::planning_removal(raw, p), String::new()))
                            .collect(),
                    )
                }
            }
            Edit::StripCopy { template } => {
                let keys = crate::property_keys::STRIP_COPY_KEYS[usize::from(template)];
                self.remove_fields(raw, org, keys, false, false)
            }
            Edit::Visible => {
                let own = org.then(|| self.own_org_region(raw)).flatten();
                let edits: Vec<_> = self
                    .property_regions
                    .iter()
                    .enumerate()
                    .filter(|(index, r)| !self.literal_at(r.0) && (!org || Some(*index) == own))
                    .map(|(_, r)| (*r, String::new()))
                    .collect();
                if edits.is_empty() {
                    raw.to_string()
                } else {
                    splice(raw, edits).trim_end_matches('\n').to_string()
                }
            }
            Edit::NormalizePlanning => {
                if self.planning.is_empty() || self.literal_at(0) {
                    raw.to_string()
                } else {
                    self.hoist_planning(raw, org, "")
                        .trim_end_matches('\n')
                        .to_string()
                }
            }
            Edit::DrawerRow { name, value } => {
                if value.contains(['\n', '\r']) {
                    return Err("Invalid drawer row".into());
                }
                if let Some(d) = self
                    .drawers
                    .iter()
                    .find(|d| d.name.eq_ignore_ascii_case(&name))
                {
                    self.inserted(raw, d.close, &value)
                } else {
                    self.insert_drawer(
                        raw,
                        org,
                        &format!(":{name}:{}{value}{}:END:", newline(raw), newline(raw)),
                    )?
                }
            }
            Edit::ClockOut { value } => {
                if value.contains(['\n', '\r']) {
                    return Err("Invalid clock row".into());
                }
                let row = self
                    .drawers
                    .iter()
                    .find(|d| d.name.eq_ignore_ascii_case("LOGBOOK"))
                    .and_then(|d| d.clocks.last());
                row.map_or_else(
                    || raw.to_string(),
                    |r| splice(raw, vec![(trimmed_range(raw, *r), value)]),
                )
            }
        };
        #[cfg(debug_assertions)]
        if out != raw {
            let after = parse(&out, org);
            debug_assert!(
                !after.quarantined,
                "I-2: edited region shape must remain parseable"
            );
            debug_assert_eq!(
                self.header, after.header,
                "I-4: structural edits preserve the parsed header"
            );
            let properties = |r: &BlockRegions, source: &str| {
                r.properties
                    .iter()
                    .filter(|p| {
                        !all_properties
                            && !property_keys
                                .iter()
                                .any(|k| same_field(p.key_range.slice(source), k))
                    })
                    .map(|p| (p.key.clone(), p.value.clone()))
                    .collect::<Vec<_>>()
            };
            debug_assert_eq!(
                properties(self, raw),
                properties(&after, &out),
                "I-4: unrelated property shape changed"
            );
            let planning = |r: &BlockRegions, source: &str| {
                let mut entries = r
                    .planning
                    .iter()
                    .filter(|p| Some(&p.kind) != planning_kind.as_ref())
                    .map(|p| (p.kind.clone(), p.timestamp.slice(source).to_string()))
                    .collect::<Vec<_>>();
                entries.sort();
                entries
            };
            debug_assert_eq!(
                planning(self, raw),
                planning(&after, &out),
                "I-4: unrelated planning shape changed"
            );
            let drawers = |r: &BlockRegions, source: &str| {
                r.drawers
                    .iter()
                    .filter(|d| {
                        !drawer_name
                            .as_ref()
                            .is_some_and(|n| d.name.eq_ignore_ascii_case(n))
                    })
                    .map(|d| {
                        (
                            d.name.clone(),
                            d.range
                                .slice(source)
                                .trim_end_matches(['\r', '\n'])
                                .to_string(),
                        )
                    })
                    .collect::<Vec<_>>()
            };
            debug_assert_eq!(
                drawers(self, raw),
                drawers(&after, &out),
                "I-4: unrelated drawer shape changed"
            );
            // Literal payload bytes remain identical. Edits may move their offsets,
            // so compare source slices rather than stale absolute coordinates.
            let before_literals: Vec<_> = self
                .literals
                .iter()
                .map(|r| r.slice(raw).trim_end_matches(['\r', '\n']))
                .collect();
            let after_literals: Vec<_> = after
                .literals
                .iter()
                .map(|r| r.slice(&out).trim_end_matches(['\r', '\n']))
                .collect();
            debug_assert_eq!(
                before_literals, after_literals,
                "I-4: structural edits preserve parser-owned literals"
            );
        }
        Ok(out)
    }
}
/// Parse and edit one block. Use `BlockRegions::apply` when its AST is cached.
pub fn edit(raw: &str, org: bool, request: Edit) -> Result<String, String> {
    parse(raw, org).apply(raw, org, request)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_text::LEAD_SCANS;

    /// Only `property_drawers` compares the two frame spellings for frame
    /// eligibility; the deleted per-caller recognisers stay deleted.
    #[test]
    fn property_frame_lines_have_one_owner() {
        let production = |s: &'static str| s.split("\n#[cfg(test)]\nmod tests").next().unwrap();
        let callers = [
            (
                "block_regions.rs",
                production(include_str!("block_regions.rs")),
            ),
            ("scan.rs", production(include_str!("block_regions/scan.rs"))),
            ("editor_text.rs", production(include_str!("editor_text.rs"))),
            ("text_trace.rs", production(include_str!("text_trace.rs"))),
        ];
        // A whole quoted token is a comparison; construction embeds it in a
        // longer literal.
        let spellings = ["\":PROPERTIES:\"", "\":END:\""];
        let gone = [
            "is_property_drawer_marker",
            "is_properties_drawer",
            "is_one_frame",
            "let mut delimiters",
            "let body_lines",
            "range.0.max(range.1.saturating_sub(1))",
        ];
        for (name, text) in callers {
            for needle in spellings.iter().chain(&gone) {
                assert!(!text.contains(needle), "{name} holds {needle}");
            }
        }
        let owner = production(include_str!("block_regions/property_drawers.rs"));
        for needle in ["\":PROPERTIES:\"", "\":END:\""] {
            assert_eq!(owner.matches(needle).count(), 1, "{needle}");
        }
    }

    /// Org primary rows all live in the own region, so the editor's one
    /// hidden frame is that region's first and last line, on fresh and cached
    /// regions alike; an empty, mixed-visible or opaque frame is never dropped.
    #[test]
    fn org_primary_rows_share_one_region_and_frame() {
        let heads = ["", "Title\n", "TODO x\nSCHEDULED: <2026-12-16 Wed>\n"];
        let drawers = [
            ":PROPERTIES:\n:id: X\n:END:\n",
            ":PROPERTIES:\n:id: X\n:collapsed: true\n:END:\n",
            ":PROPERTIES:\n:id: X\n:owner: me\n:END:\n",
            ":PROPERTIES:\n:END:\n",
            " :properties:\n:id: X\n\t:End:\n",
            ":PROPERTIES:\n:id: X\n:END: keep\n",
            ":PROPERTIES:\n:id: X\n:END:\n#+title: Foo\n",
            ":PROPERTIES:\n:id: X\n:END:\n:PROPERTIES:\n:id: Y\n:END:\n",
        ];
        let tails = ["", "body", "body\n:PROPERTIES:\n:id: Z\n:END:\n"];
        let hide = |p: &Property| p.key.eq_ignore_ascii_case("id") || p.key == "collapsed";
        let mut framed = 0;
        let cases = heads
            .iter()
            .flat_map(|h| drawers.iter().map(move |d| (h, d)));
        for ((head, drawer), tail) in cases.flat_map(|c| tails.iter().map(move |t| (c, t))) {
            for raw in [
                format!("{head}{drawer}{tail}"),
                format!("{head}{drawer}{tail}").replace('\n', "\r\n"),
            ] {
                let text = BlockText::titled(&raw, crate::block_text::text_format(true));
                for regions in [
                    parse(&raw, true),
                    from_blocks(&raw, true, &text),
                    parse_document(&raw, true),
                ] {
                    let mut primary = regions.properties.iter().filter(|p| p.primary);
                    let own = primary.next().map(|p| p.region);
                    assert!(primary.all(|p| Some(p.region) == own), "{raw:?}");
                    let frame = regions.hidden_frame(hide);
                    if let Some([a, b]) = frame {
                        let index = own.unwrap();
                        let r = regions.property_regions[index];
                        assert!(!regions.opaque_regions.contains(&index), "{raw:?}");
                        assert!(regions.properties.iter().filter(|p| p.primary).all(hide));
                        assert_eq!([a, b], [r.0, r.1 - 1], "{raw:?}");
                        framed += 1;
                    } else if let Some(index) = own {
                        let rows = regions.properties.iter().filter(|p| p.primary);
                        assert!(regions.opaque_regions.contains(&index) || !rows.clone().all(hide));
                    }
                }
                assert_eq!(
                    parse(&raw, true).hidden_frame(hide),
                    from_blocks(&raw, true, &text).hidden_frame(hide),
                    "{raw:?}"
                );
            }
        }
        assert!(framed > 0);
    }

    /// Every string over the bracket, padding and edge-whitespace alphabet up
    /// to six characters: `embed_page` answers exactly what the walker's
    /// `unbracket(..).trim()` and the renderer's own bracket strip answered.
    #[test]
    fn embed_page_keeps_both_former_embed_spellings() {
        fn old_unbracket(value: &str) -> &str {
            let trimmed = value.trim();
            trimmed
                .strip_prefix("[[")
                .and_then(|rest| rest.strip_suffix("]]"))
                .unwrap_or(value)
        }
        let alphabet = ['[', ']', ' ', 'a', 'A', ',', '\u{feff}', '\u{85}'];
        let mut layer = vec![String::new()];
        for depth in 0..=6 {
            let mut next = Vec::with_capacity(layer.len() * alphabet.len());
            for value in &layer {
                let arg = value.trim();
                assert_eq!(unbracket(value), old_unbracket(value), "{value:?}");
                let walker = embed_page(arg).unwrap_or(arg);
                assert_eq!(walker, old_unbracket(value).trim(), "{value:?}");
                let renderer = arg
                    .strip_prefix("[[")
                    .and_then(|s| s.strip_suffix("]]"))
                    .map(str::trim);
                assert_eq!(embed_page(arg), renderer, "{value:?}");
                if depth < 6 {
                    next.extend(alphabet.iter().map(|c| format!("{value}{c}")));
                }
            }
            layer = next;
        }
        assert_eq!(embed_page("[[]]"), Some(""));
        assert_eq!(embed_page("[[ Old ]]"), Some("Old"));
        assert_eq!(embed_page("((uuid))"), None);
    }

    #[test]
    fn start_order_preserves_row_identity_on_ties() {
        for starts in [
            vec![],
            vec![usize::MAX],
            vec![0, 1, 1, usize::MAX],
            (0..256).rev().collect(),
            vec![7; 256],
            (0..256).map(|i| i % 2).collect(),
            (0..65_536).map(|i| i * 37 % 251).collect(),
        ] {
            let mut rows: Vec<_> = starts.into_iter().enumerate().collect();
            let mut expected = rows.clone();
            expected.sort_by_key(|&(_, start)| start);
            sort_by_start(&mut rows, |&(_, start)| start);
            assert_eq!(rows, expected);
        }
    }

    #[test]
    fn normalization_keeps_encounter_order_within_each_planning_kind() {
        let d1 = "DEADLINE: <2026-03-01 Sun>";
        let s1 = "SCHEDULED: <2026-03-02 Mon>";
        let d2 = "DEADLINE: <2026-03-03 Tue>";
        let s2 = "SCHEDULED: <2026-03-04 Wed>";
        let closed = "CLOSED: [2026-03-05 Thu]";
        let raw = format!("TODO A\nbody\n{d2}\n{s2}\n{closed}\n{d1}\n{s1}");
        assert_eq!(
            edit(&raw, false, Edit::NormalizePlanning).unwrap(),
            format!("TODO A\n{s2}\n{s1}\n{d2}\n{d1}\nbody\n{closed}")
        );
    }

    #[test]
    fn title_placement_measures_padding_once() {
        let raw = "\n \tTitle\nBody";
        let regions = parse(raw, true);
        LEAD_SCANS.with(|n| n.set(0));
        assert_eq!(regions.title_end(raw, true), "\n \tTitle\n".len());
        assert_eq!(LEAD_SCANS.with(|n| n.replace(0)), 1);
    }
}

/// A `&'static str` field; an alias so serde does not infer a `'de: 'static`
/// borrow for it.
pub type StaticStr = &'static str;

/// `LiteralBlock::kind` over serde: the kinds are a closed set, so a
/// deserialized kind maps back to its static spelling and an unknown one is an
/// error (a launch checkpoint holding it is not loaded; never a leak).
pub mod literal_kind {
    use serde::{Deserialize, Deserializer, Serializer};
    /// Every kind `LiteralBlock::new` is called with.
    pub const KINDS: &[&str] = &["src", "example", "other"];
    pub fn serialize<S: Serializer>(value: &&'static str, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(value)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<&'static str, D::Error> {
        let value = String::deserialize(d)?;
        KINDS
            .iter()
            .copied()
            .find(|kind| *kind == value)
            .ok_or_else(|| serde::de::Error::custom("unknown literal kind"))
    }
}

/// A `serde_json::Value` field: itself for a human-readable serializer (the
/// JSON wire form is unchanged), its JSON text for a binary one, which cannot
/// carry a self-describing value.
pub mod json_value {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    pub fn serialize<S: Serializer>(value: &serde_json::Value, s: S) -> Result<S::Ok, S::Error> {
        if s.is_human_readable() {
            value.serialize(s)
        } else {
            serde_json::to_string(value)
                .map_err(serde::ser::Error::custom)?
                .serialize(s)
        }
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<serde_json::Value, D::Error> {
        if d.is_human_readable() {
            serde_json::Value::deserialize(d)
        } else {
            let text = String::deserialize(d)?;
            serde_json::from_str(&text).map_err(serde::de::Error::custom)
        }
    }
}

/// A block's `id::` property value (its uuid), trimmed, if any.
pub fn block_id(raw: &str, is_org: bool) -> Option<String> {
    parse(raw, is_org).id.map(|p| p.value.trim().to_string())
}

/// Distinct nonempty primary IDs in source order. O(block bytes).
pub fn block_ids(raw: &str, is_org: bool) -> Vec<String> {
    parse(raw, is_org).primary_ids().1
}

pub fn is_collapsed(raw: &str, is_org: bool) -> bool {
    parse(raw, is_org).collapsed()
}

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

#[cfg(test)]
mod page_tests;
