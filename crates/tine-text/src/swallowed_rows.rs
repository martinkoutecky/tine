//! Metadata rows that mldoc folds into a final quote (GH #721, #895): the
//! kernel still owns them (regions) and the render AST drops them.

use crate::block_regions::{raw_range, trimmed_range, BlockRegions, Property, Range};
use crate::block_text::Coords;
use crate::property_keys::same_field;
use crate::{BlockText, Format, Positions};
use lsdoc::ast::{Block, Inline};

/// Built-in metadata rows that mldoc folds into a final quote's lazy
/// continuation (GH #721). OG writes `collapsed:: true` after the last line of a
/// block, so for `Outside\n> Something\ncollapsed:: true` the parser answers
/// "quote text" and no property node. OG nevertheless hides, replaces and
/// removes such a line by text (`property/remove-built-in-properties`,
/// `remove-property`), so the kernel must own it too, or every collapse toggle
/// appends another row and the rows render as text. Only [`SWALLOWED_KEYS`]
/// qualify, only as the trailing
/// unquoted rows of the block's last quote (a `>` line stops the scan, so quoted
/// content is never touched), and only when nothing but accepted property nodes
/// follows the quote. O(bytes of those trailing rows).
#[inline(never)]
pub(crate) fn add_regions(raw: &str, blocks: &[Block], at: Positions, out: &mut BlockRegions) {
    let found = rows(raw, blocks, at);
    if found.is_empty() {
        return;
    }
    let region = out.property_regions.len();
    out.property_regions
        .push(Range(found[0].0 .0, found.last().unwrap().0 .1));
    for (line, key_range, value_range) in found {
        let key = key_range.slice(raw);
        out.properties.push(Property {
            key: key.to_string(),
            value: value_range.slice(raw).to_string(),
            line,
            key_range,
            value_range,
            region,
            primary: true,
            directive: false,
            applicable: true,
            sheet_field: key.eq_ignore_ascii_case(crate::tine_keys::AUTHOR),
        });
    }
    crate::block_regions::sort_by_start(&mut out.properties, |p| p.line.0);
}

/// Hidden metadata claimed after a final quote, including Tine's per-block author.
/// Not `id`
/// (GH #721 review B1): mldoc ends a quote at any `id:: ` row
/// case-insensitively, lsdoc only at lowercase, so a swallowed `ID::` row is
/// one lsdoc's Properties facet (the backend uuid index) does not see;
/// claiming it would give the block a frontend-only identity, and Copy block
/// ref would hand out an unresolvable `((uuid))`. A lowercase `id::` row is a
/// Properties node already and needs no claim.
const SWALLOWED_KEYS: [&str; 3] = [
    "collapsed",
    "logseq.order-list-type",
    crate::tine_keys::AUTHOR,
];

/// Tine's author chrome reads the same recovered row as its editor. OG has no
/// special meaning for this key; fold/list facets retain their existing policy.
pub fn extend_author_facet(properties: &mut Vec<(String, String)>, regions: &BlockRegions) {
    if properties
        .iter()
        .any(|(key, _)| key.eq_ignore_ascii_case(crate::tine_keys::AUTHOR))
    {
        return;
    }
    properties.extend(
        regions
            .properties
            .iter()
            .filter(|p| p.primary && p.key.eq_ignore_ascii_case(crate::tine_keys::AUTHOR))
            .map(|p| (p.key.clone(), p.value.clone())),
    );
}

fn final_quote(blocks: &[Block]) -> Option<&Block> {
    blocks
        .iter()
        .rfind(|b| !matches!(b, Block::Properties { .. }))
        .filter(|b| matches!(b, Block::Quote { .. }))
}

/// The swallowed `(line, key, value)` ranges of [`add_regions`], in source order.
fn rows(raw: &str, blocks: &[Block], positions: Positions) -> Vec<(Range, Range, Range)> {
    let Some(Block::Quote { span: quote, .. }) = final_quote(blocks) else {
        return Vec::new();
    };
    let Some(range) = raw_range(raw, quote, Coords::Block(positions)) else {
        return Vec::new();
    };
    let (mut found, slice, mut end) = (Vec::new(), range.slice(raw), range.1 - range.0);
    while end > 0 {
        let prev = end;
        end = slice[..end - usize::from(slice.as_bytes()[end - 1] == b'\n')]
            .rfind('\n')
            .map_or(0, |p| p + 1);
        let line = Range(range.0 + end, range.0 + prev);
        let t = trimmed_range(raw, line);
        let s = t.slice(raw);
        if s.is_empty() && found.is_empty() {
            continue;
        }
        let Some((kr, vr)) = (!s.starts_with('>'))
            .then(|| lsdoc::markdown_property_line(s))
            .flatten()
            .filter(|(k, _)| {
                k.start == 0 && SWALLOWED_KEYS.iter().any(|w| same_field(&s[k.clone()], w))
            })
        else {
            end = prev;
            break;
        };
        let ks = t.0;
        found.push((
            line,
            Range(ks + kr.start, ks + kr.end),
            trimmed_range(raw, Range(ks + vr.start, ks + vr.end)),
        ));
    }
    if slice[..end].trim().is_empty() {
        return Vec::new();
    }
    found.reverse();
    found
}

/// How a Markdown block relates to quotes (GH #721 follow-up F1/F3). Writers use
/// it to place metadata BEFORE a quote, where the parser accepts it: a row
/// appended after a final quote is its lazy continuation, and a row put after
/// the first line of a titleless block lands inside that quote (the window's
/// `joinProps` #684 placement and OG's `insert-property`, which prepends to a
/// titleless quote, agree).
pub(crate) struct QuoteTail {
    /// Start of the line the final quote opens on, when the block's last
    /// non-property node is a quote.
    pub start: Option<usize>,
    /// Start of the line the block's FIRST non-property node opens on, when that
    /// node is itself a quote: the block has no title, its first line is quoted.
    pub titleless: Option<usize>,
}

/// Parse a Markdown block only when it can contain a `>` blockquote.
/// The one Rust pre-check ahead of lsdoc's quote AST for raw-text callers.
fn parse_quoted(raw: &str) -> Option<BlockText> {
    raw.contains('>')
        .then(|| BlockText::titled(raw, Format::Markdown))
}

/// The quote facts of one raw Markdown block, or `None` when it has no
/// titleless first quote and does not end in a quote. One parse, only for a
/// block containing `>`, and only on the add/relocate paths of a property edit.
pub(crate) fn quote_tail(raw: &str) -> Option<QuoteTail> {
    let text = parse_quoted(raw)?;
    let (blocks, at) = (text.tree(), text.positions());
    let line_start = |at: usize| raw[..at].rfind('\n').map_or(0, |p| p + 1);
    let coords = Coords::Block(at);
    let quote_line = |b: &Block| match b {
        Block::Quote { span, .. } => raw_range(raw, span, coords).map(|r| line_start(r.0)),
        _ => None,
    };
    // The header bullet of a titleless block carries no title text, marker or priority.
    let untitled = |b: &&Block| match b {
        Block::Properties { .. } => true,
        Block::Bullet {
            inline,
            marker: None,
            priority: None,
            ..
        } => inline.is_empty(),
        _ => false,
    };
    let titleless = blocks.iter().find(|b| !untitled(b)).and_then(quote_line);
    let start = final_quote(blocks).and_then(quote_line);
    (start.is_some() || titleless.is_some()).then_some(QuoteTail { start, titleless })
}

/// The swallowed `(line, key, value)` ranges of `raw`'s final quote.
pub(crate) fn swallowed(raw: &str) -> Vec<(Range, Range, Range)> {
    parse_quoted(raw).map_or_else(Vec::new, |text| rows(raw, text.tree(), text.positions()))
}

/// The lines of the swallowed rows whose field is `key`, empty unless
/// `key` is one of [`SWALLOWED_KEYS`] (so an ordinary property edit never parses).
pub(crate) fn swallowed_lines(raw: &str, key: &str) -> Vec<Range> {
    if !SWALLOWED_KEYS.iter().any(|k| same_field(k, key)) {
        return Vec::new();
    }
    swallowed(raw)
        .into_iter()
        .filter_map(|(l, k, _)| same_field(k.slice(raw), key).then_some(l))
        .collect()
}

/// Remove the swallowed rows' text from the render AST so they are not painted
/// inside the quote (GH #721, #895). Source spans identify the start of the
/// owned trailing run, including author values parsed as markup or hard breaks.
/// An unexpected AST shape stays untouched rather than losing quoted content.
pub fn strip_swallowed_rows(raw: &str, text: &mut BlockText) {
    let positions = text.positions();
    let blocks = text.tree_mut();
    let Some(&(first, _, _)) = rows(raw, blocks, positions).first() else {
        return;
    };
    let start = trimmed_range(raw, first).0;
    let Some(Block::Quote { children, .. }) = blocks
        .iter_mut()
        .rev()
        .find(|b| !matches!(b, Block::Properties { .. }))
    else {
        return;
    };
    let Some(Block::Paragraph { inline, .. }) = children.last_mut() else {
        return;
    };
    let coords = Coords::Block(positions);
    let at = inline.iter().position(|i| match i {
        Inline::Plain { span, .. } => raw_range(raw, span, coords).is_some_and(|r| r.0 == start),
        _ => false,
    });
    if let Some(at) = at.filter(|at| {
        *at > 0
            && matches!(
                inline[*at - 1],
                Inline::Break { .. } | Inline::HardBreak { .. }
            )
    }) {
        inline.truncate(at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quote_author_text_is_stripped_with_markup_and_hard_breaks() {
        for nl in ["\n", "\r\n"] {
            for author in ["Ada", "Ada Test  \t", "**Ada**", "[[Ada]]", "艾达"] {
                let raw = format!("> quoted words{nl}tine.author:: {author}");
                let mut text = BlockText::titled(&raw, Format::Markdown);
                strip_swallowed_rows(&raw, &mut text);
                let json = text.json();
                assert!(!json.contains("tine.author"), "{raw:?}: {json}");
                assert!(json.contains("quoted words"), "{json}");
            }
        }
    }

    /// GH #721 review B1: an uppercase `ID::` row lsdoc folds into a quote is
    /// never claimed (lsdoc's facets do not see it as an id).
    #[test]
    fn a_swallowed_id_row_is_not_claimed() {
        let read = |raw| BlockText::titled(raw, Format::Markdown);
        for raw in ["> a\nID:: x", "> a\nId:: x"] {
            let text = read(raw);
            assert!(
                rows(raw, text.tree(), text.positions()).is_empty(),
                "{raw:?}"
            );
        }
        // Since lsdoc v0.5.9 the quote ends at `ID::` (as mldoc), so `ID:: x` is a
        // Properties node the backend sees; only the swallowed `collapsed::` row
        // above it is claimed.
        let raw = "> a\ncollapsed:: true\nID:: x";
        let text = read(raw);
        let blocks = text.tree();
        assert!(
            matches!(blocks.last(), Some(Block::Properties { .. })),
            "{blocks:?}"
        );
        let found = rows(raw, blocks, text.positions());
        assert_eq!(
            found.iter().map(|r| r.1.slice(raw)).collect::<Vec<_>>(),
            ["collapsed"],
            "{raw:?}"
        );
        let raw = "> a\ncollapsed:: true";
        let text = read(raw);
        assert_eq!(rows(raw, text.tree(), text.positions()).len(), 1);
    }

    #[test]
    fn swallowed_rows_claim_folded_order_list_type_and_reject_invisible_edges() {
        for nl in ["\n", "\r\n"] {
            for key in [
                "logseq.order-list-type",
                "logseq.order_list_type",
                "LOGSEQ.ORDER_LIST_TYPE",
                "Logseq.Order_List-Type",
                "logseq.order-list_type",
            ] {
                let raw = format!("> quote{nl}{key}:: number");
                let text = BlockText::titled(&raw, Format::Markdown);
                let found = rows(&raw, text.tree(), text.positions());
                assert_eq!(found.len(), 1, "{raw:?}");
                assert_eq!(found[0].1.slice(&raw), key, "{raw:?}");
                let mut stripped = BlockText::titled(&raw, Format::Markdown);
                strip_swallowed_rows(&raw, &mut stripped);
                assert!(!stripped.json().contains(key), "{raw:?}");
            }
        }
        // Stacked valid rows above an underscore order-list-type are both claimed.
        for upper in ["collapsed:: true", "tine.author:: Ada"] {
            let raw = format!("> quote\n{upper}\nlogseq.order_list_type:: number");
            let text = BlockText::titled(&raw, Format::Markdown);
            let keys: Vec<_> = rows(&raw, text.tree(), text.positions())
                .into_iter()
                .map(|(_, k, _)| k.slice(&raw))
                .collect();
            assert_eq!(keys.len(), 2, "{raw:?}: {keys:?}");
            assert_eq!(keys[1], "logseq.order_list_type");
        }
        // Invisible edge whitespace and non-dot `tine_author` are rejected.
        for rejected in [
            "> quote\ncollapsed\u{a0}:: true",
            "> quote\n\u{feff}collapsed:: true",
            "> quote\nlogseq.order_list_type\u{a0}:: number",
            "> quote\ntine_author:: Ada",
        ] {
            let text = BlockText::titled(rejected, Format::Markdown);
            assert!(
                rows(rejected, text.tree(), text.positions()).is_empty(),
                "{rejected:?}"
            );
        }
    }

    #[test]
    fn quote_precheck_parses_only_when_gt_present() {
        let count = |f: &dyn Fn()| {
            crate::block::PARSES.with(|n| n.set(0));
            f();
            crate::block::PARSES.with(|n| n.replace(0))
        };
        assert_eq!(
            count(&|| {
                let _ = quote_tail("Title\nbody\nowner:: x");
            }),
            0
        );
        assert_eq!(
            count(&|| {
                let _ = swallowed("Title\nbody\ncollapsed:: true");
            }),
            0
        );
        assert_eq!(
            count(&|| {
                let _ = swallowed_lines("Title\n> quote\nowner:: x", "owner");
            }),
            0
        );
        assert_eq!(
            count(&|| {
                let _ = quote_tail("Title\n> quote");
            }),
            1
        );
        assert_eq!(
            count(&|| {
                let _ = swallowed("Title\n> quote\nlogseq.order_list_type:: number");
            }),
            1
        );
        assert_eq!(
            count(&|| {
                let _ = crate::block_regions::parse("Title\nbody\nowner:: x", false);
            }),
            1
        );
        assert_eq!(
            count(&|| {
                let _ = crate::block_regions::parse("Title\n> quote\ncollapsed:: true", false);
            }),
            1
        );
    }

    #[test]
    fn single_gt_precheck_lives_only_in_swallowed_rows() {
        fn prod(src: &str) -> &str {
            src.split("\n#[cfg(test)]\nmod tests").next().unwrap()
        }
        let in_swallowed = prod(include_str!("swallowed_rows.rs"))
            .matches("raw.contains('>')")
            .count();
        let in_regions = prod(include_str!("block_regions.rs"))
            .matches("raw.contains('>')")
            .count();
        assert_eq!(in_swallowed, 1);
        assert_eq!(in_regions, 0);
    }
}
