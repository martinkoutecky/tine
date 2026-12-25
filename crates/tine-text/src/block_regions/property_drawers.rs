use super::*;

use lsdoc::ast::DrawerSpan;
/// A physical property-drawer frame line. Only this module compares the two
/// token spellings for frame eligibility. Where a drawer ends is the parser's
/// answer ([`BlockRegions::frames`]), never this comparison's.
#[derive(PartialEq)]
enum Edge {
    Open,
    Close,
}
fn edge(body: &str) -> Option<Edge> {
    match body {
        s if s.eq_ignore_ascii_case(":PROPERTIES:") => Some(Edge::Open),
        s if s.eq_ignore_ascii_case(":END:") => Some(Edge::Close),
        _ => None,
    }
}
/// mldoc's exact indentation alphabet before the token; O(line bytes).
fn physical(body: &str) -> Option<Edge> {
    edge(body.trim_start_matches([' ', '\t', '\u{c}', '\u{1a}']))
}
/// Whether a line body without its terminator holds nothing but a frame token.
/// The parser closes a drawer at `:END:`, so spacing after a token is nothing.
pub(crate) fn drawer_layout(body: &str) -> bool {
    physical(body.trim_end_matches([' ', '\t', '\u{c}', '\u{1a}'])).is_some()
}
/// Whether only spacing (or a byte-order mark) is here.
pub(super) fn blank(s: &str) -> bool {
    s.chars().all(|c| c.is_whitespace() || c == '\u{feff}')
}
/// Where the bytes of a parser span (a property node or a drawer token) end:
/// with the rest of its last line when that is blank, else at its last
/// non-blank byte. Text or another token after it is never the span's. O(line).
pub(super) fn owned_end(raw: &str, span: Range) -> usize {
    let line = whole_line(raw, span);
    let end = span.0 + span.slice(raw).trim_end().len();
    if blank(&raw[end..line.1]) {
        line.1
    } else {
        end
    }
}
/// The bytes a drawer's token owns. Alone at its line's start: from there
/// through the token and its own line ending (a lone CR too), and the rest of
/// the line when that is blank. Behind something else: the token alone.
fn owned_token(raw: &str, span: Range) -> Range {
    let text = span.slice(raw);
    let start = span.1 - text.trim_start().len();
    let line = whole_line(raw, span).0;
    if blank(&raw[line..start]) {
        let rest = whole_line(raw, span).1;
        Range(
            line,
            if blank(&raw[span.1..rest]) {
                rest
            } else {
                span.1
            },
        )
    } else {
        Range(start, span.0 + text.trim_end().len())
    }
}
// lines() keeps a lone CR.
fn opens(raw: &str, r: Range) -> bool {
    r.slice(raw).lines().next().and_then(physical) == Some(Edge::Open)
}
/// Whether an Org property region is exactly one parser drawer whose opener
/// is its first line and whose closer is its last, with no text after the
/// closer, so the editor may drop that frame.
pub(super) fn single_frame(raw: &str, r: Range, coords: Coords, drawers: &[DrawerSpan]) -> bool {
    let [d] = drawers else { return false };
    let token = |span| raw_range(raw, &Some(span), coords);
    let (Some(open), Some(close)) = (token(d.open), token(d.close)) else {
        return false;
    };
    let (open, end) = (owned_token(raw, open), whole_line(raw, close).1);
    let ended = matches!(&raw[close.1..end], "" | "\n" | "\r" | "\r\n");
    open.0 == r.0 && end == r.1 && opens(raw, open) && ended
}

impl BlockRegions {
    /// The byte anchors of the own Org drawer's frame lines when every primary
    /// row is hidden by `hide` and the region is transparent. Primary rows all
    /// live in the own region (`mapped_regions`). O(primary rows).
    pub(crate) fn hidden_frame(&self, hide: impl Fn(&Property) -> bool) -> Option<[usize; 2]> {
        let mut rows = self.properties.iter().filter(|p| p.primary).peekable();
        let index = rows.peek()?.region;
        let r = self.property_regions.get(index)?;
        (!self.opaque_regions.contains(&index) && rows.all(hide))
            .then_some([r.0, r.0.max(r.1.saturating_sub(1))])
    }
    /// Every drawer the parser reads in `regions`, in order, as the bytes its
    /// opener and its closer token own. Parses only regions with
    /// an opener; O(region bytes).
    pub(super) fn frames(raw: &str, regions: &[Range], org: bool) -> Vec<(Range, Range)> {
        let format = if org { "org" } else { "md" };
        let mut out = Vec::new();
        for region in regions {
            let mut lines = region.slice(raw).lines();
            if !lines.any(|line| physical(line) == Some(Edge::Open)) {
                continue;
            }
            let parsed = crate::bound::parse_text_bounded(region.slice(raw), format);
            for block in parsed.iter().flat_map(|parsed| &parsed.blocks) {
                let Block::Properties { drawers, .. } = block else {
                    continue;
                };
                let token = |s: lsdoc::ast::Span| Range(region.0 + s.0, region.0 + s.1);
                out.extend((drawers.iter()).map(|d| {
                    (
                        owned_token(raw, token(d.open)),
                        owned_token(raw, token(d.close)),
                    )
                }));
            }
        }
        out
    }
    /// Where Add inserts rows: the closer line of the region's first drawer.
    pub(super) fn insertion_close(&self, raw: &str, index: usize, org: bool) -> Option<usize> {
        let frames = Self::frames(raw, &self.property_regions[index..=index], org);
        frames.first().map(|(_, close)| close.0)
    }
    pub(super) fn own_org_region(&self, raw: &str) -> Option<usize> {
        let at = self.head_end(raw, true);
        self.property_regions
            .iter()
            .position(|r| super::at_head(raw, at, r.0) && opens(raw, *r))
    }
    /// Whether a `:PROPERTIES:` drawer region starts at `at`.
    pub fn properties_drawer_at(&self, raw: &str, at: usize) -> bool {
        self.property_regions
            .iter()
            .any(|r| r.0 == at && opens(raw, *r))
    }
    /// [`Self::frames`] of every parser-accepted property region. Used by the
    /// writers, the page form and the native reader without reading literal
    /// text.
    pub fn property_drawer_boundaries(&self, raw: &str, org: bool) -> Vec<(Range, Range)> {
        Self::frames(raw, &self.property_regions, org)
    }
    /// Where each Org page-property line stands, as whole lines: a
    /// directive's line, a head drawer from `:PROPERTIES:` to `:END:` (an
    /// empty one too), in source order. The text a page header owns; every
    /// other non-blank byte before the first headline is prose. O(entries).
    pub fn org_page_property_spans(&self, raw: &str) -> Vec<Range> {
        let mut spans: Vec<Range> = (self.page_properties())
            .map(|p| {
                self.property_regions
                    .get(p.region)
                    .copied()
                    .unwrap_or(p.line)
            })
            .chain(self.find_org_preamble_property_region(raw))
            .collect();
        spans.sort_by_key(|r| (r.0, r.1));
        spans.dedup();
        spans
    }
    /// The Org half of the page-header rule (`mapped_regions`): OG reads
    /// every directive as a page property and the text around them as the
    /// pre-block's body (graph-parser `mldoc.cljc collect-page-properties`,
    /// `block.cljs with-pre-block-if-exists`). Tine shows a page as a header
    /// plus one prose row, so the prose runs from the first text line before
    /// the first headline to the last one, and a directive or drawer between
    /// two text lines is prose, never a page property (a named difference).
    /// O(bytes before the first headline + entries).
    pub(super) fn demote_org_properties_inside_text(&mut self, raw: &str, blocks: &[Block]) {
        let end = blocks
            .iter()
            .find_map(|b| match b {
                Block::Bullet { span, .. } | Block::Heading { span, .. } => Some(span),
                _ => None,
            })
            .and_then(|span| raw_range(raw, span, Coords::Document))
            .map_or(raw.len(), |r| r.0);
        let (mut first, mut last, mut at) = (None, None, 0);
        for span in self
            .org_page_property_spans(raw)
            .iter()
            .chain([&Range(end, end)])
        {
            let gap = &raw[at.min(span.0)..span.0.min(end)];
            if let Some(i) = gap.find(|c: char| !c.is_whitespace() && c != '\u{feff}') {
                first = first.or(Some(at + i));
                last = Some(at + gap.trim_end().len());
            }
            at = at.max(span.1);
        }
        let (Some(first), Some(last)) = (first, last) else {
            return;
        };
        for p in &mut self.properties {
            let line = self
                .property_regions
                .get(p.region)
                .copied()
                .unwrap_or(p.line);
            if (p.primary || p.directive) && first < line.0 && line.0 < last {
                p.primary = false;
                p.directive = false;
            }
        }
    }
    /// Native Org preamble container after leading physical trivia, including
    /// an empty one. Uses parsed ownership; O(raw bytes), no I/O.
    pub fn find_org_preamble_property_region(&self, raw: &str) -> Option<Range> {
        let (open, close) = self
            .property_drawer_boundaries(raw, true)
            .first()
            .copied()?;
        if !raw[..open.0]
            .bytes()
            .all(|b| matches!(b, b' ' | b'\t' | b'\x0c' | b'\x1a' | b'\r' | b'\n'))
        {
            return None;
        }
        self.property_regions
            .iter()
            .copied()
            .find(|r| r.0 <= open.0 && close.0 < r.1)
    }
}
