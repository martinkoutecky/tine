use super::{
    end_of_line, line_ranges, raw_range, whole_line, BlockRegions, Drawer, LiteralBlock, Planning,
    Property, Range,
};
use crate::block_text::Coords;
use crate::BlockText;
use lsdoc::ast::{Block, EntrySyntax, Inline, ListItem};
use serde::Serialize;
use std::collections::HashMap;

/// A parser-recognized token used by the date chips and body renderer.
/// `span_start` is the stored start of the token's node, as the window's tree
/// writes it ([`crate::BlockText::json`]). `line_start` is a raw UTF-8 offset.
#[derive(Debug, Serialize)]
pub struct RenderPlanning {
    pub kind: &'static str,
    pub span_start: usize,
    pub line_start: usize,
    pub value: Option<String>,
    pub has_trailing_body: bool,
    pub top_level: bool,
    /// The one token per kind whose value is the block's date facet.
    pub facet: bool,
}

/// Collect top-level display planning from a block's existing AST.
/// Visits top-level nodes and their direct inline flows, with no structural regions.
pub fn top_level_render_planning(raw: &str, text: &BlockText) -> Vec<RenderPlanning> {
    let coords = Coords::Block(text.positions());
    let mut planning = PlanningScan::for_render();
    planning.skip_title(&title_dates(raw, text.tree(), coords));
    for inline in text.tree().iter().filter_map(flow_inline) {
        visit_inline(raw, inline, coords, None, &mut planning, Some(true));
    }
    planning.into_render()
}

/// The dates of a block's first line when it holds nothing else: title text, never the
/// block's dates, as in Logseq. The one answer to "can the first line date the block";
/// empty for any other first line. O(first line).
pub(super) fn title_dates(raw: &str, blocks: &[Block], coords: Coords) -> Vec<Planning> {
    let Some(Block::Bullet { inline, .. } | Block::Heading { inline, .. }) = blocks.first() else {
        return Vec::new();
    };
    let mut parsed = inline
        .iter()
        .filter_map(|i| match i {
            Inline::Timestamp { ts, date, span, .. }
                if matches!(ts.as_str(), "Scheduled" | "Deadline" | "Closed") =>
            {
                Some((ts.as_str(), date.clone(), raw_range(raw, span, coords)?))
            }
            _ => None,
        })
        .peekable();
    let line = whole_line(raw, Range(0, 0));
    let (mut out, mut at) = (Vec::new(), 0);
    while let Some(rest) = raw.get(at..line.1) {
        let text = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
        if text.is_empty() {
            return out;
        }
        at = line.1 - text.len();
        let (kind, date, timestamp) = match parsed.next_if(|(_, _, r)| r.0 == at) {
            Some(token) => token,
            None => match unparsed_date(text) {
                Some((kind, date, len)) => (kind, date, Range(at, at + len)),
                None => return Vec::new(),
            },
        };
        at = timestamp.1;
        out.push(Planning {
            kind: kind.to_string(),
            line,
            timestamp,
            date,
        });
    }
    out
}

/// The kind, date and length of a date at the start of `text` that lsdoc reads as text (no
/// weekday, `SCHEDULED: <2026-12-25 09:00>`) and the query's own scan reads as a date.
/// lsdoc decides whether it is one: it is asked again with the missing part put in. Words
/// it would pass over are the user's, so the line is no date alone. At most two parses of
/// one line.
fn unparsed_date(text: &str) -> Option<(&'static str, serde_json::Value, usize)> {
    let keys = [("Scheduled", "SCHEDULED:"), ("Deadline", "DEADLINE:")];
    let (kind, rest) =
        (keys.iter()).find_map(|(kind, key)| Some((*kind, text.strip_prefix(key)?)))?;
    let (body, after) = rest.trim_start().strip_prefix('<')?.split_once('>')?;
    let (day, more) = body.split_once(' ').unwrap_or((body, ""));
    let date = [format!("{day} {more}"), format!("{day} Day {more}")]
        .iter()
        .find_map(|body| {
            let read = super::read(&format!("SCHEDULED: <{}>", body.trim_end()), false)?;
            let [Inline::Timestamp { date, .. }] = flow_inline(read.tree().first()?)? else {
                return None;
            };
            let parts = ["date", "wday", "time", "repetition"];
            let known = parts.iter().filter(|part| date.get(part).is_some());
            (known.count() == body.split_whitespace().count()).then(|| date.clone())
        })?;
    Some((kind, date, text.len() - after.len()))
}

fn flow_inline(block: &Block) -> Option<&[Inline]> {
    match block {
        Block::Paragraph { inline, .. }
        | Block::Bullet { inline, .. }
        | Block::Heading { inline, .. } => Some(inline),
        _ => None,
    }
}

pub(super) fn visit_blocks(
    raw: &str,
    org: bool,
    blocks: &[Block],
    coords: Coords,
    out: &mut BlockRegions,
    planning: &mut PlanningScan,
    top_level: bool,
) {
    for block in blocks {
        if let Some(inline) = flow_inline(block) {
            visit_inline(raw, inline, coords, Some(out), planning, Some(top_level));
            continue;
        }
        match block {
            Block::Src { span, .. }
            | Block::Example { span, .. }
            | Block::Export { span, .. }
            | Block::CommentBlock { span, .. }
            | Block::DisplayedMath { span, .. }
            | Block::LatexEnv { span, .. }
            | Block::RawHtml { span, .. } => {
                if let Some(r) = raw_range(raw, span, coords) {
                    out.literals.push(r);
                    let (kind, lang) = match block {
                        Block::Src { lang, .. } => ("src", lang.as_str()),
                        Block::Example { .. } => ("example", ""),
                        _ => ("other", ""),
                    };
                    out.literal_blocks
                        .push(LiteralBlock::new(raw, kind, lang, r));
                }
            }
            Block::Custom { span, children, .. } => {
                if let Some(r) = raw_range(raw, span, coords) {
                    out.literals.push(r);
                    out.literal_blocks
                        .push(LiteralBlock::new(raw, "other", "", r));
                }
                visit_blocks(raw, org, children, coords, out, planning, false);
            }
            Block::Quote { children, span, .. } => {
                // `#+BEGIN_QUOTE` is a box; a `>` quote has no closer line.
                let boxed = raw_range(raw, span, coords)
                    .filter(|r| r.slice(raw).trim_start().starts_with("#+"));
                if let Some(r) = boxed {
                    out.literal_blocks
                        .push(LiteralBlock::new(raw, "quote", "", r));
                }
                visit_blocks(raw, org, children, coords, out, planning, false)
            }
            Block::FootnoteDef { inline, .. } => {
                visit_inline(raw, inline, coords, Some(out), planning, None)
            }
            Block::List { items, .. } => visit_items(raw, org, items, coords, out, planning),
            Block::Table { header, rows, .. } => {
                for row in header.iter().chain(rows) {
                    for cell in row {
                        visit_inline(raw, cell, coords, Some(out), planning, None);
                    }
                }
            }
            Block::Properties {
                props,
                span,
                drawers,
                entries,
            } => {
                if let Some(r) = raw_range(raw, span, coords) {
                    let r = whole_line(raw, r);
                    let index = out.property_regions.len();
                    out.property_regions.push(r);
                    if org
                        && !drawers.is_empty()
                        && !super::property_drawers::single_frame(raw, r, coords, drawers)
                    {
                        out.opaque_regions.push(index);
                    }
                    // Each key keeps the spelling of its first accepted entry.
                    let mut names = HashMap::new();
                    // The parse's entries (one per prop) say where each sits.
                    for (i, (property, entry)) in props.iter().zip(entries).enumerate() {
                        let first = *names.entry(property.0.to_ascii_lowercase()).or_insert(i);
                        let (directive, appropriate) = match entry.syntax {
                            EntrySyntax::Markdown => (false, !org),
                            EntrySyntax::Drawer => (false, org),
                            EntrySyntax::Directive => (true, false),
                        };
                        let place = |span| coords.part(raw, span);
                        let (Some(line), Some(key_range)) = (
                            place(entry.line).and_then(|l| row_line(raw, l)),
                            place(entry.key),
                        ) else {
                            continue;
                        };
                        let Some(value_range) = coords.value(raw, entry.value) else {
                            continue;
                        };
                        // Other-format entries own spans (template id removal), not
                        // metadata; a `#+` line's references count (OG hoists it).
                        out.properties.push(Property {
                            key: props[first].0.clone(),
                            value: value_range.slice(raw).to_string(),
                            line,
                            key_range,
                            value_range,
                            region: index,
                            primary: appropriate,
                            directive: org && directive,
                            applicable: appropriate || directive,
                            sheet_field: top_level,
                        });
                    }
                }
            }
            Block::Directive {
                name,
                span,
                line,
                key,
                value_span,
                ..
            } if org => {
                // The row is the directive's own line; the node's region keeps the
                // empty lines lsdoc folds after it.
                let row = raw_range(raw, line, coords).and_then(|r| row_line(raw, r));
                if let (Some(line), Some(node)) = (row, raw_range(raw, span, coords)) {
                    let region = out.property_regions.len();
                    out.property_regions.push(whole_line(raw, node));
                    let key_range = key.and_then(|k| coords.part(raw, k));
                    let value_range = value_span.and_then(|v| coords.value(raw, v));
                    if let (Some(key_range), Some(value_range)) = (key_range, value_range) {
                        out.properties.push(Property {
                            key: name.clone(),
                            value: value_range.slice(raw).to_string(),
                            line,
                            key_range,
                            value_range,
                            region,
                            primary: false,
                            directive: true,
                            applicable: true,
                            sheet_field: false,
                        });
                    }
                }
            }
            Block::Drawer { name, span, .. } => {
                if let Some(r) = raw_range(raw, span, coords) {
                    let r = whole_line(raw, r);
                    let lines = line_ranges(raw, r);
                    if let Some(last) = lines.last() {
                        let clocks = if name.eq_ignore_ascii_case("LOGBOOK") {
                            lines
                                .iter()
                                .skip(1)
                                .take(lines.len().saturating_sub(2))
                                .filter(|r| r.slice(raw).trim_start().starts_with("CLOCK:"))
                                .copied()
                                .collect()
                        } else {
                            Vec::new()
                        };
                        out.drawers.push(Drawer {
                            name: name.clone(),
                            range: r,
                            close: last.0,
                            clocks,
                        });
                    }
                }
            }
            _ => {}
        }
    }
}
/// The bytes a parsed entry's row owns: the whole LF line holding `entry`, when
/// only whitespace shares that line with it (a bare CR is a byte of the line).
/// Otherwise no row: the entry stays text of the line it shares. O(line).
fn row_line(raw: &str, entry: Range) -> Option<Range> {
    let line = whole_line(raw, entry);
    let blank = |s: &str| s.chars().all(|c| c.is_whitespace() || c == '\u{feff}');
    (blank(&raw[line.0..entry.0]) && blank(&raw[entry.1..line.1])).then_some(line)
}
fn visit_items(
    raw: &str,
    org: bool,
    items: &[ListItem],
    coords: Coords,
    out: &mut BlockRegions,
    planning: &mut PlanningScan,
) {
    for item in items {
        visit_blocks(raw, org, &item.content, coords, out, planning, false);
        visit_inline(raw, &item.name, coords, Some(out), planning, None);
        visit_items(raw, org, &item.items, coords, out, planning);
    }
}
#[derive(Default)]
pub(super) struct PlanningScan {
    /// Where the title's dates end; no date before it is the block's.
    title: usize,
    last_line: Option<(Range, usize)>,
    render: Option<Vec<RenderPlanning>>,
    shown: [bool; 2],
}

impl PlanningScan {
    pub(super) fn for_render() -> Self {
        Self {
            render: Some(Vec::new()),
            ..Self::default()
        }
    }

    pub(super) fn into_render(self) -> Vec<RenderPlanning> {
        self.render.unwrap()
    }

    pub(super) fn skip_title(&mut self, dates: &[Planning]) {
        self.title = dates.last().map_or(0, |date| date.timestamp.1);
    }

    fn line(&mut self, raw: &str, timestamp: Range) -> (Range, usize) {
        let (mut line, first_nonblank) = match self.last_line {
            Some(cached) if cached.0.contains(timestamp.0) => cached,
            _ => {
                let line = whole_line(raw, Range(timestamp.0, timestamp.0));
                #[cfg(test)]
                PLANNING_BOUNDARY_BYTES.set(PLANNING_BOUNDARY_BYTES.get() + line.1 - line.0);
                let cached = (line, line.1 - line.slice(raw).trim_start().len());
                self.last_line = Some(cached);
                cached
            }
        };
        // lsdoc can accept a line break inside a timestamp. Cache the start's
        // physical line while the structural range includes the ending line.
        if timestamp.1 > line.1 {
            line.1 = end_of_line(raw, timestamp.1, line.0);
            #[cfg(test)]
            PLANNING_BOUNDARY_BYTES.set(PLANNING_BOUNDARY_BYTES.get() + line.1 - timestamp.1);
        }
        (line, first_nonblank)
    }
}

struct PlanningRun {
    line: Range,
    begin: usize,
    end: usize,
    accepts_more: bool,
}

impl PlanningRun {
    fn finish(self, raw: &str, render: &mut [RenderPlanning]) {
        if self.begin < render.len() {
            let has_trailing_body = !crate::editor_text::js_blank(&raw[self.end..self.line.1]);
            for token in &mut render[self.begin..] {
                token.has_trailing_body = has_trailing_body;
            }
        }
    }
}

fn visit_inline(
    raw: &str,
    inline: &[Inline],
    coords: Coords,
    mut out: Option<&mut BlockRegions>,
    planning: &mut PlanningScan,
    render_flow: Option<bool>,
) {
    let mut run: Option<PlanningRun> = None;
    for i in inline {
        match i {
            Inline::Code { span, .. } | Inline::Verbatim { span, .. } => {
                let Some(out) = out.as_deref_mut() else {
                    continue;
                };
                if let Some(r) = raw_range(raw, span, coords) {
                    out.literals.push(r);
                    #[cfg(test)]
                    INLINE_LITERAL_RECORDS.set(INLINE_LITERAL_RECORDS.get() + 1);
                }
            }
            Inline::Timestamp { ts, date, span, .. }
                if matches!(ts.as_str(), "Scheduled" | "Deadline")
                    || (ts == "Closed" && out.is_some()) =>
            {
                if let Some(r) = raw_range(raw, span, coords).filter(|r| r.0 >= planning.title) {
                    let (line, first_nonblank) = planning.line(raw, r);
                    // The Timestamp owns the planning prefix. A glued suffix
                    // remains body text; only whitespace may precede the token.
                    if let Some(out) = out.as_deref_mut().filter(|_| r.0 <= first_nonblank) {
                        out.planning.push(Planning {
                            kind: ts.clone(),
                            line,
                            timestamp: r,
                            date: date.clone(),
                        });
                    }
                    // The body and date chips also own subsequent Scheduled/Deadline
                    // tokens separated only by whitespace in this inline flow.
                    if ts == "Closed" {
                        continue;
                    }
                    let (Some(top_level), Some(render)) = (render_flow, &mut planning.render)
                    else {
                        continue;
                    };
                    if run.as_ref().is_some_and(|run| !run.line.contains(r.0)) {
                        run.take().unwrap().finish(raw, render);
                    }
                    let run = run.get_or_insert_with(|| PlanningRun {
                        line,
                        begin: render.len(),
                        end: line.0,
                        accepts_more: true,
                    });
                    if !run.accepts_more {
                        continue;
                    }
                    run.accepts_more = raw
                        .get(run.end..r.0)
                        .is_some_and(crate::editor_text::js_blank);
                    if run.accepts_more {
                        let (kind, keyword) = if ts == "Scheduled" {
                            ("Scheduled", "SCHEDULED:")
                        } else {
                            ("Deadline", "DEADLINE:")
                        };
                        let text = r.slice(raw);
                        let value = text
                            .split_once('<')
                            .and_then(|(_, rest)| rest.split_once('>'))
                            .map(|(value, _)| value.to_owned());
                        let shown = &mut planning.shown[usize::from(kind == "Deadline")];
                        let facet =
                            top_level && value.is_some() && text.starts_with(keyword) && !*shown;
                        *shown |= facet;
                        render.push(RenderPlanning {
                            kind,
                            span_start: r.0,
                            line_start: run.line.0,
                            value,
                            has_trailing_body: false,
                            top_level,
                            facet,
                        });
                        run.end = r.1;
                        run.line.1 = run.line.1.max(line.1);
                    }
                }
            }
            Inline::Emphasis { children, .. }
            | Inline::Subscript { children, .. }
            | Inline::Superscript { children, .. }
            | Inline::Tag { children, .. }
            | Inline::Link {
                label: children, ..
            } => {
                if let Some(out) = out.as_deref_mut() {
                    visit_inline(raw, children, coords, Some(out), planning, None);
                }
            }
            _ => {}
        }
    }
    if let (Some(run), Some(render)) = (run, &mut planning.render) {
        run.finish(raw, render);
    }
}

#[cfg(test)]
thread_local! {
    static PLANNING_BOUNDARY_BYTES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static INLINE_LITERAL_RECORDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_regions::{from_blocks_with_planning, top_level_render_planning};
    use crate::block_text::text_format;
    use crate::BlockText;

    #[test]
    fn export_planning_builds_no_literal_records() {
        for (org, delimiter) in [(false, "`"), (true, "~"), (true, "=")] {
            let raw = format!(
                "Review {} {delimiter}SCHEDULED: <2026-11-19 Thu>{delimiter}\nDEADLINE: <2026-11-20 Fri>",
                format!("{delimiter}code{delimiter} ").repeat(999)
            );
            let text = BlockText::titled(&raw, text_format(org));
            INLINE_LITERAL_RECORDS.set(0);
            from_blocks_with_planning(&raw, org, &text);
            assert_eq!(INLINE_LITERAL_RECORDS.get(), 1000, "{delimiter}");
            INLINE_LITERAL_RECORDS.set(0);
            let planning = top_level_render_planning(&raw, &text);
            assert_eq!(planning.len(), 1, "{delimiter}");
            assert_eq!(planning[0].kind, "Deadline", "{delimiter}");
            assert_eq!(INLINE_LITERAL_RECORDS.get(), 0, "{delimiter}");
        }
    }

    #[test]
    fn planning_region_scan_is_linear() {
        let keywords: &[&[&str]] = &[
            &["SCHEDULED"],
            &["DEADLINE"],
            &["CLOSED"],
            &["SCHEDULED", "DEADLINE", "CLOSED"],
        ];
        let mut failures = Vec::new();
        for org in [false, true] {
            for keys in keywords {
                for separator in [" ", "\t"] {
                    for newline in ["\n", "\r\n"] {
                        for tail in ["", " trailing prose"] {
                            let cost = |n| {
                                let run = keys
                                    .iter()
                                    .cycle()
                                    .take(n)
                                    .map(|key| {
                                        let (open, close) = if *key == "CLOSED" {
                                            ('[', ']')
                                        } else {
                                            ('<', '>')
                                        };
                                        format!("{key}: {open}2026-11-19 Thu{close}")
                                    })
                                    .collect::<Vec<_>>()
                                    .join(separator);
                                let raw = format!("prose{newline}{run}{tail}{newline}after");
                                let text = BlockText::titled(&raw, text_format(org));
                                PLANNING_BOUNDARY_BYTES.set(0);
                                let (regions, _) = from_blocks_with_planning(&raw, org, &text);
                                assert_eq!(
                                    regions.planning.len(),
                                    1,
                                    "{org} {keys:?} {separator:?} {newline:?} {tail:?}"
                                );
                                PLANNING_BOUNDARY_BYTES.get()
                            };
                            let (small, large) = (cost(128), cost(256));
                            assert!(small > 0);
                            if large > 2 * small + 64 {
                                failures.push(format!("org={org} {keys:?} {separator:?} {newline:?} {tail:?}: {small} -> {large}"));
                            }
                        }
                    }
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[test]
    fn planning_ranges_keep_line_ownership_across_multiline_timestamps() {
        for org in [false, true] {
            let raw = "Review\nSCHEDULED: <2026-11-19\n Thu> DEADLINE: <2026-11-20 Fri> tail\nCLOSED: [2026-11-21 Sat]";
            let text = BlockText::titled(raw, text_format(org));
            let (regions, render) = from_blocks_with_planning(raw, org, &text);
            assert_eq!(
                regions
                    .planning
                    .iter()
                    .map(|p| p.kind.as_str())
                    .collect::<Vec<_>>(),
                ["Scheduled", "Closed"]
            );
            assert_eq!(
                render
                    .iter()
                    .map(|token| (token.kind, token.line_start, token.has_trailing_body))
                    .collect::<Vec<_>>(),
                [("Scheduled", 7, true), ("Deadline", 7, true)]
            );
        }
    }
}
