use super::*;

use lsdoc::ast::DrawerSpan;
/// A physical property-drawer frame line. Only this module compares the two
/// token spellings for frame eligibility.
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
/// Whether a line body without its terminator is a strict frame line.
pub(crate) fn drawer_layout(body: &str) -> bool {
    physical(body).is_some()
}
// lines() keeps a lone CR. Removal tolerates an extra CR run only on a closer.
fn opens(raw: &str, r: Range) -> bool {
    r.slice(raw).lines().next().and_then(physical) == Some(Edge::Open)
}
/// Whether an Org property region is exactly one parser drawer whose opener
/// is its first line and whose closer is its last, so the editor may drop
/// that frame. Each frame line strips one LF, then one CR.
pub(super) fn single_frame(raw: &str, r: Range, coords: Coords, drawers: &[DrawerSpan]) -> bool {
    let [d] = drawers else { return false };
    let line = |span| raw_range(raw, &Some(span), coords).map(|p| whole_line(raw, p));
    let (Some(a), Some(b)) = (line(d.open), line(d.close)) else {
        return false;
    };
    let role = |p: Range| {
        let t = p.slice(raw);
        let t = t.strip_suffix('\n').unwrap_or(t);
        physical(t.strip_suffix('\r').unwrap_or(t))
    };
    a.0 == r.0 && b.1 == r.1 && role(a) == Some(Edge::Open) && role(b) == Some(Edge::Close)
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
    /// Where Add inserts rows: the first own-region line whose trimmed body
    /// is a closer. Looser than removal; insertion keeps all padding.
    pub(super) fn insertion_close(&self, raw: &str, index: usize) -> Option<usize> {
        records(raw, self.property_regions[index])
            .find(|r| edge(r.slice(raw).trim()) == Some(Edge::Close))
            .map(|r| r.0)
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
    /// Delimiter byte offsets inside parser-accepted property regions. Used by
    /// the page form to remove an emptied drawer without reading literal text.
    pub fn property_drawer_boundaries(&self, raw: &str) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        for region in &self.property_regions {
            let mut open = None;
            for line in records(raw, *region) {
                if opens(raw, line) {
                    open = Some(line.0);
                } else if physical(line.slice(raw).trim_end_matches(['\r', '\n']))
                    == Some(Edge::Close)
                {
                    out.extend(open.take().map(|start| (start, line.0)));
                }
            }
        }
        out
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
        let (open, close) = self.property_drawer_boundaries(raw).first().copied()?;
        if !raw[..open]
            .bytes()
            .all(|b| matches!(b, b' ' | b'\t' | b'\x0c' | b'\x1a' | b'\r' | b'\n'))
        {
            return None;
        }
        self.property_regions
            .iter()
            .copied()
            .find(|r| r.0 <= open && close < r.1)
    }
}
