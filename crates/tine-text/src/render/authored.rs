//! Authored display lines from parser-owned byte ranges, shared with the window.

use crate::block_regions::{BlockRegions, Range};
use crate::bound::trim_block_start;
use std::borrow::Cow;
use std::iter::{from_fn, once};

/// Display lines of one block body, with inline markup as authored. Skips
/// metadata and the blank prefix. The iterator reads only through the lines
/// requested, plus the blank prefix and overlapping metadata. Metadata ranges
/// arrive in source order.
pub fn body_lines(
    raw: &str,
    heading: bool,
    marker_end: usize,
    priority: Range,
    metadata: impl Iterator<Item = Range>,
) -> impl Iterator<Item = Cow<'_, str>> {
    let from =
        marker_end + usize::from(marker_end > 0 && raw.as_bytes().get(marker_end) == Some(&b' '));
    let Range(priority_from, priority_to) = priority;
    let priority_to = priority_to
        + raw[priority_to..]
            .chars()
            .next()
            .filter(|ch| trim_block_start(ch.encode_utf8(&mut [0; 4])).is_empty())
            .map_or(0, char::len_utf8);
    let mut hidden = metadata.peekable();
    let mut start = 0;
    let mut lines = raw.split('\n').filter_map(move |line| {
        let line_start = start;
        let end = start + line.len();
        start = end + 1;
        while hidden.peek().is_some_and(|range| range.1 <= line_start) {
            hidden.next();
        }
        if end < from || (line_start >= from && hidden.peek().is_some_and(|range| range.0 < start))
        {
            return None;
        }
        let body = from.max(line_start);
        if priority_from >= body
            && priority_from <= end
            && priority_from < priority_to
            && priority.0 < priority.1
        {
            let tail = &raw[priority_to.min(end)..end];
            if priority_from == body {
                return Some(Cow::Borrowed(tail));
            }
            return Some(Cow::Owned([&raw[body..priority_from], tail].concat()));
        }
        Some(Cow::Borrowed(&raw[body..end]))
    });

    let mut first = lines.next().unwrap_or_default();
    while trim_block_start(&first).is_empty() {
        let Some(next) = lines.next() else { break };
        first = next;
    }
    // Hashes go exactly where the parser found a heading, and never a tag's
    // (a `heading::` property makes one too). After a marker they are already
    // behind `from`.
    if heading && marker_end == 0 {
        let title = trim_block_start(&first).trim_start_matches('#');
        if title.is_empty() || title.starts_with([' ', '\t']) {
            first = Cow::Owned(title.trim_start().to_owned());
        }
    }
    while trim_block_start(&first).is_empty() {
        let Some(next) = lines.next() else { break };
        first = next;
    }
    once(first).chain(lines)
}

/// One ancestor's label from its held block regions. Stops at the first
/// visible line and walks only the metadata that precedes or overlaps it.
pub fn block_crumb<'a>(raw: &'a str, heading: bool, regions: &'a BlockRegions) -> Cow<'a, str> {
    let (tail, properties) = regions
        .property_regions
        .split_last()
        .map_or((None, &[][..]), |(tail, properties)| {
            (Some(*tail), properties)
        });
    // The recovered property region from a final Markdown quote is appended
    // after the source-ordered regions, even if ordinary properties follow it.
    let properties = merge_ranges(properties.iter().copied(), tail.into_iter());
    let planning = regions.planning.iter().map(|token| token.line);
    let drawers = regions.drawers.iter().map(|drawer| drawer.range);
    let mut lines = body_lines(
        raw,
        heading,
        regions.header.marker_range.map_or(0, |range| range.1),
        regions.header.priority_range.unwrap_or_default(),
        merge_ranges(properties, merge_ranges(planning, drawers)),
    );
    crumb_label(lines.next().unwrap_or_default())
}

fn merge_ranges(
    left: impl Iterator<Item = Range>,
    right: impl Iterator<Item = Range>,
) -> impl Iterator<Item = Range> {
    let (mut left, mut right) = (left.peekable(), right.peekable());
    from_fn(move || match (left.peek(), right.peek()) {
        (Some(a), Some(b)) if a.0 <= b.0 => left.next(),
        (_, Some(_)) => right.next(),
        _ => left.next(),
    })
}

/// Visible text for a crumb, including the marker for a blank ancestor.
pub fn crumb_label(line: Cow<'_, str>) -> Cow<'_, str> {
    if trim_block_start(&line).is_empty() {
        Cow::Borrowed("…")
    } else {
        line
    }
}
