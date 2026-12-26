//! A block's read: its stored text parsed as Logseq parses it, and the one map
//! from the parser offsets of that parse to bytes of the stored text.
//!
//! The parse follows Logseq (`frontend/format/block.cljs::parse-title-and-body`):
//! the stored text's leading whitespace is trimmed ([`bound::trim_block_start`])
//! and a two-byte head (`- ` or `* `; `-\n` or `*\n` for text with no title) is
//! put before it. mldoc/lsdoc classify a Markdown line that starts with an
//! inline-code span containing `::` as a property drawer before inline parsing;
//! Tine treats that narrow shape as code. The separators are replaced with
//! equal-width bytes for the parse and the code node is restored from the
//! stored text by its span. Equal width keeps every parser offset valid;
//! restoring by span (not by a sentinel) makes the replacement collision-proof.
//!
//! The parse's offsets are private to it: [`Positions`] answers which stored
//! bytes they name, and [`BlockText::json`] writes the tree with stored
//! positions. The interface and its questions are listed in `block.md`
//! (`tests/interface.rs` compares it with this module).

use crate::bound::{self, admit_block_source, bounded_blocks};
use crate::parse_depth::is_fence_marker_line;
use crate::Format;
use lsdoc::ast::{Block, HeadParts, Inline, Refs, Span};
use std::ops::Range;

/// The bytes of the head put before the trimmed stored text (`- `, `* `,
/// `-\n`, `*\n`).
const HEAD: usize = 2;

/// One read of a block's stored text: the tree and the map of its positions.
pub struct BlockText {
    tree: Vec<Block>,
    positions: Positions,
}

impl BlockText {
    /// The read of a block's stored text `raw`, as Logseq shows the block: its
    /// first line is the title, from which a task word, priority and heading
    /// are taken onto the first node. A bare task word followed only by rows
    /// Tine's edits own (properties, planning, an Org directive, a LOGBOOK) or
    /// by blank lines is a task. One parse of `raw`; a second of the title
    /// line for a bare task word that is not at the end of `raw`.
    pub fn titled(raw: &str, format: Format) -> Self {
        let (mut tree, positions) = parse_framed(raw, format, false);
        restore_bare_task(raw, format, positions, &mut tree);
        BlockText { tree, positions }
    }

    /// The read of `raw` as text with no title: its first line is a body line
    /// like any other, so no task word or priority is taken off it. A page's
    /// opening text is read so. One parse.
    pub fn untitled(raw: &str, format: Format) -> Self {
        let (tree, positions) = parse_framed(raw, format, true);
        BlockText { tree, positions }
    }

    /// [`Self::titled`], with the references lsdoc finds in its tree outside
    /// property values (property values' members are `property_refs`'
    /// answer). One parse, as [`Self::titled`].
    pub fn projected(raw: &str, format: Format) -> (Self, Refs) {
        let text = Self::titled(raw, format);
        let lsdoc_format = if format == Format::Org { "org" } else { "md" };
        let mut refs = lsdoc::refs_without_property_page_refs(&text.tree, lsdoc_format);
        // The block each names, as an `id::` is given: its case does not count.
        for id in &mut refs.block {
            *id = crate::authored::AuthoredId::folded(id);
        }
        refs.block.sort();
        refs.block.dedup();
        (text, refs)
    }

    /// The parsed tree. Its spans are parser offsets; [`Self::positions`]
    /// says which stored bytes they name.
    pub fn tree(&self) -> &[Block] {
        &self.tree
    }

    /// The tree, for a reader that drops or rewrites nodes before showing it
    /// (rows a final quote swallowed, planning lines, a query's argument).
    pub fn tree_mut(&mut self) -> &mut Vec<Block> {
        &mut self.tree
    }

    /// The map from this read's parser offsets to stored bytes. O(1).
    pub fn positions(&self) -> Positions {
        self.positions
    }

    /// The tree as the window reads it: lsdoc's JSON with every position (both
    /// ends of each span, each span-map segment's source offset) written as
    /// [`Positions::covers`] answers it. O(nodes).
    pub fn json(&self) -> String {
        let positions = self.positions;
        lsdoc::blocks_to_json_mapped(&self.tree, &|at| positions.cover(at))
            .expect("a parsed tree serializes")
    }
}

/// Which stored bytes a parser offset of one [`BlockText`] names. Only a
/// [`BlockText`] makes one.
#[derive(Clone, Copy)]
pub struct Positions {
    /// The bytes the leading trim removed: where the parsed text starts.
    lead: usize,
    /// The stored text's length.
    len: usize,
}

impl Positions {
    /// The stored bytes a parsed node covers: each end `x` at `lead + (x - 2)`,
    /// an end inside the head at the content start, an end past the stored
    /// text at its end. Total. O(1).
    pub fn covers(self, span: Span) -> Range<usize> {
        self.cover(span.0)..self.cover(span.1)
    }

    /// The stored bytes an edit of the parsed span replaces: each end `x` at
    /// `lead + (x - 2)`; `None` when an end is inside the head, the span is
    /// reversed, or it ends past the stored text. O(1).
    pub fn cut(self, span: Span) -> Option<Range<usize>> {
        let at = |x: usize| x.checked_sub(HEAD)?.checked_add(self.lead);
        let (start, end) = (at(span.0)?, at(span.1)?);
        (start <= end && end <= self.len).then_some(start..end)
    }

    /// Where the stored content the parse reads starts: after the leading
    /// whitespace the read trims. O(1).
    pub fn content_start(self) -> usize {
        self.lead
    }

    /// The stored byte a parser offset names: [`Self::covers`] of one point. O(1).
    pub fn cover(self, at: usize) -> usize {
        (at.saturating_sub(HEAD) + self.lead).min(self.len)
    }
}

/// A code span the parse input hides, at its parser offsets, with its text.
#[derive(Debug)]
struct ProtectedCode {
    start: usize,
    end: usize,
    text: String,
}

#[derive(Debug)]
struct Candidate {
    opener: usize,
    ticks: usize,
    close: usize,
    /// Hiding it would hide a fence line, which may close a fence it stands
    /// in: the parser is asked first.
    may_be_fenced: bool,
}

fn run_len(bytes: &[u8], at: usize, byte: u8) -> usize {
    bytes[at..]
        .iter()
        .take_while(|candidate| **candidate == byte)
        .count()
}

fn matching_code_close(bytes: &[u8], opener: usize, ticks: usize) -> Option<usize> {
    let mut at = opener + ticks;
    while at < bytes.len() {
        if bytes[at] != b'`' {
            at += 1;
            continue;
        }
        let run = run_len(bytes, at, b'`');
        if run == ticks && at > opener + ticks {
            return Some(at);
        }
        at += run;
    }
    None
}

/// The line-leading code spans holding `::`. Whether one stands in a fence is
/// the parser's answer, never worked out here.
fn discover_markdown_candidates(trimmed: &str) -> Vec<Candidate> {
    let bytes = trimmed.as_bytes();
    let mut candidates = Vec::new();
    let mut line_start = 0;
    let mut covered_until = 0;

    while line_start < bytes.len() {
        let line_end = bytes[line_start..]
            .iter()
            .position(|byte| *byte == b'\n' || *byte == b'\r')
            .map(|offset| line_start + offset)
            .unwrap_or(bytes.len());
        let line = &bytes[line_start..line_end];

        // Continuation text inside the selected code span holds no candidate.
        if line_start >= covered_until {
            let leading = line
                .iter()
                .take_while(|byte| **byte == b' ' || **byte == b'\t')
                .count();
            let opener = line_start + leading;
            if opener < line_end && bytes[opener] == b'`' {
                let ticks = run_len(bytes, opener, b'`');
                // Three or more line-leading ticks are a fenced-code opener. The
                // one-block parser supports one- and two-tick inline code spans.
                if ticks <= 2 {
                    if let Some(close) = matching_code_close(bytes, opener, ticks) {
                        let content_start = opener + ticks;
                        let has_separator = bytes[content_start..close]
                            .windows(2)
                            .any(|window| window == b"::");
                        let holds_fence = trimmed[content_start..close]
                            .split('\n')
                            .skip(1)
                            .any(is_fence_marker_line);
                        if has_separator {
                            candidates.push(Candidate {
                                opener,
                                ticks,
                                close,
                                may_be_fenced: holds_fence,
                            });
                            covered_until = close + ticks;
                        }
                    }
                }
            }
        }

        if line_end == bytes.len() {
            break;
        }
        line_start = line_end
            + if bytes[line_end] == b'\r' && bytes.get(line_end + 1) == Some(&b'\n') {
                2
            } else {
                1
            };
    }

    candidates
}

/// The framed parser input of the trimmed stored text, and the code spans it
/// hides. Most blocks have neither a backtick nor a property separator (and
/// Org has no such span): one String, no census, copy or restoration walk.
/// The prefilter also keeps ordinary properties (`key:: value`) on that path.
fn prepare(trimmed: &str, format: Format, untitled: bool) -> (String, Vec<ProtectedCode>) {
    let mut input = format!("{}{trimmed}", head(format, untitled));
    if format == Format::Org || !trimmed.contains('`') || !trimmed.contains("::") {
        return (input, Vec::new());
    }
    let mut protected = Vec::new();
    for candidate in discover_markdown_candidates(trimmed) {
        let code = ProtectedCode {
            start: candidate.opener + HEAD,
            end: candidate.close + HEAD + candidate.ticks,
            text: trimmed[candidate.opener + candidate.ticks..candidate.close].to_string(),
        };
        // Asked with the earlier spans hidden, whose fence lines then open
        // nothing. One parse per such span.
        if candidate.may_be_fenced {
            let probe = shield(input.clone(), &protected);
            let blocks = bounded_blocks(lsdoc::parse_with_source_parts(&probe, "md"));
            if fenced_at(&blocks, code.start) {
                continue;
            }
        }
        protected.push(code);
    }
    (shield(input, &protected), protected)
}

/// Whether the parser has a fenced block over the offset `at`. O(nodes).
fn fenced_at(blocks: &[Block], at: usize) -> bool {
    fn in_item(item: &lsdoc::ast::ListItem, at: usize) -> bool {
        fenced_at(&item.content, at) || item.items.iter().any(|item| in_item(item, at))
    }
    blocks.iter().any(|block| match block {
        Block::Src {
            span: Some(span), ..
        } => (span.0..span.1).contains(&at),
        Block::Quote { children, .. } | Block::Custom { children, .. } => fenced_at(children, at),
        Block::List { items, .. } => items.iter().any(|item| in_item(item, at)),
        _ => false,
    })
}

/// `input` with the property separators of each protected span hidden.
fn shield(input: String, protected: &[ProtectedCode]) -> String {
    let mut bytes = input.into_bytes();
    for code in protected {
        let ticks = (code.end - code.start - code.text.len()) / 2;
        let (mut at, close) = (code.start + ticks, code.end - ticks);
        while at < close {
            if bytes[at] == b':' && at + 1 < close && bytes[at + 1] == b':' {
                bytes[at..at + 2].copy_from_slice(b";;");
                at += 2;
            } else {
                // Hide non-closing tick runs and EOLs from lsdoc's narrower
                // inline scanners. Every byte keeps its width and the full code
                // text is restored by exact span.
                match bytes[at] {
                    b'`' => bytes[at] = b'~',
                    b'\n' | b'\r' => bytes[at] = b' ',
                    _ => {}
                }
                at += 1;
            }
        }
    }
    String::from_utf8(bytes).expect("ASCII replacement preserves UTF-8")
}

/// The head put before the trimmed stored text. `untitled` puts the text on
/// the line after an empty title: the same two bytes before it, so offsets
/// map alike.
fn head(format: Format, untitled: bool) -> &'static str {
    match (format, untitled) {
        (Format::Org, false) => "* ",
        (Format::Org, true) => "*\n",
        (Format::Markdown, false) => "- ",
        (Format::Markdown, true) => "-\n",
    }
}

fn restore_blocks(blocks: &mut [Block], protected: &[ProtectedCode], restored: &mut [bool]) {
    if protected.is_empty() {
        return;
    }
    let _: Result<(), std::convert::Infallible> =
        crate::render::walk_inlines_mut(blocks, |inline| {
            for node in inline {
                if let Inline::Code {
                    text,
                    span: Some(Span(start, end)),
                } = node
                {
                    if let Ok(index) = protected
                        .binary_search_by_key(&(*start, *end), |code| (code.start, code.end))
                    {
                        *text = protected[index].text.clone();
                        restored[index] = true;
                    }
                }
            }
            Ok(())
        });
}

fn restore_bare_task(raw: &str, format: Format, positions: Positions, blocks: &mut [Block]) {
    // lsdoc (like mldoc) accepts a bare task marker only at end of input, so
    // a parser-owned row after the title turns `TODO` into the plain word.
    // Structural edits add and remove exactly those rows (an id, a fold, a
    // SCHEDULED line, the LOGBOOK), so the task state must not depend on them
    // (I-4): GH741 (a LOGBOOK anywhere after the title) and
    // REG-BARE-TASK-HIDDEN-ROWS (the title followed only by such rows).
    // Repaired at the shared AST boundary so facets, body rendering and writers
    // agree; lsdoc, rather than another spelling grammar, decides the marker.
    let logbook =
        |b: &Block| matches!(b, Block::Drawer { name, .. } if name.eq_ignore_ascii_case("LOGBOOK"));
    let rest = blocks.get(1..).unwrap_or_default();
    // Blank paragraphs beside the rows (`TODO\n\nid:: x`, trailing blank
    // lines, a CRLF raw's final CR) do not count either: removing the last row
    // must leave the task a task.
    if !rest
        .iter()
        .all(|b| logbook(b) || parser_owned_row(b, format) || blank_paragraph(b))
        && !rest.iter().any(logbook)
    {
        return;
    }
    let Some(
        Block::Bullet {
            marker: marker @ None,
            inline,
            span: Some(Span(head, _)),
            head: parts,
            ..
        }
        | Block::Heading {
            marker: marker @ None,
            inline,
            span: Some(Span(head, _)),
            head: parts,
            ..
        },
    ) = blocks.first_mut()
    else {
        return;
    };
    // Only a lone marker-shaped word can become a bare task; anything else
    // skips the second parse.
    let [Inline::Plain {
        text,
        span: Some(word),
        ..
    }] = inline.as_slice()
    else {
        return;
    };
    let word = *word;
    if text.is_empty() || !text.bytes().all(|c| c.is_ascii_uppercase() || c == b'-') {
        return;
    }
    // The headline's source up to the word, where lsdoc located them (`# TODO`
    // stays a heading). At the end of input lsdoc has already decided it.
    let Range { start: head, end } = positions.covers(Span(*head, word.1));
    if end == raw.len() || !raw.is_char_boundary(head) || !raw.is_char_boundary(end) {
        return;
    }
    let (title_blocks, _) = parse_framed(&raw[head..end], format, false);
    if let Some(
        Block::Bullet {
            marker: Some(accepted),
            inline: title_inline,
            ..
        }
        | Block::Heading {
            marker: Some(accepted),
            inline: title_inline,
            ..
        },
    ) = title_blocks.first()
    {
        // Continuation prose before the drawer must remain prose. Only the
        // exact bare-marker header can become an empty task body.
        if title_inline.is_empty()
            && matches!(inline.as_slice(), [Inline::Plain { text, .. }] if text == accepted)
        {
            *marker = Some(accepted.clone());
            inline.clear();
            // The word is the marker's part now; the title after it is empty.
            *parts = Some(Box::new(HeadParts {
                heading_prefix: parts.as_ref().and_then(|p| p.heading_prefix),
                marker: Some(word),
                priority: None,
                title: Span(word.1, word.1),
            }));
        }
    }
}

/// A block-level node that is a row Tine's structural edits own rather than
/// body text: a property drawer or `key::` lines, an Org directive (a
/// metadata row in `block_regions`, folded into the drawer once one is
/// added), or a planning line (`SCHEDULED:`/`DEADLINE:`/`CLOSED:` only).
fn parser_owned_row(block: &Block, format: Format) -> bool {
    match block {
        Block::Properties { .. } => true,
        Block::Directive { .. } => format == Format::Org,
        Block::Paragraph { inline, .. } => {
            inline.iter().any(|i| matches!(i, Inline::Timestamp { .. }))
                && inline.iter().all(|i| match i {
                    Inline::Timestamp { ts, .. } => {
                        matches!(ts.as_str(), "Scheduled" | "Deadline" | "Closed")
                    }
                    i => blank_inline(i),
                })
        }
        _ => false,
    }
}

fn blank_paragraph(block: &Block) -> bool {
    matches!(block, Block::Paragraph { inline, .. } if inline.iter().all(blank_inline))
}

/// Whitespace between a title and its rows, as lsdoc reads it: a line break
/// (soft, or hard when a whitespace-only line of two or more spaces precedes
/// another row) or blank text. The one answer both classifiers above ask.
fn blank_inline(inline: &Inline) -> bool {
    match inline {
        Inline::Break { .. } | Inline::HardBreak { .. } => true,
        Inline::Plain { text, .. } => text.trim().is_empty(),
        _ => false,
    }
}

// Parses and leading-trim scans per read, pinned by the tests below (PC-3).
#[cfg(test)]
thread_local! {
    pub(crate) static PARSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static LEAD_SCANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// One parse of `raw`'s framed input, the hidden code restored, under the
/// tree bound.
fn parse_framed(raw: &str, format: Format, untitled: bool) -> (Vec<Block>, Positions) {
    #[cfg(test)]
    {
        PARSES.with(|n| n.set(n.get() + 1));
        bound::count_parse(raw);
    }
    admit_block_source(raw);
    #[cfg(test)]
    LEAD_SCANS.with(|n| n.set(n.get() + 1));
    let positions = Positions {
        lead: bound::block_content_start(raw),
        len: raw.len(),
    };
    let trimmed = &raw[positions.content_start()..];
    let (mut input, mut protected) = prepare(trimmed, format, untitled);
    let lsdoc_format = if format == Format::Org { "org" } else { "md" };
    let mut retried = false;
    let blocks = loop {
        let mut blocks = lsdoc::parse_with_source_parts(&input, lsdoc_format);
        let mut restored = vec![false; protected.len()];
        restore_blocks(&mut blocks, &protected, &mut restored);
        if restored.iter().all(|value| *value) {
            break blocks;
        }
        // A span that is no code node (it stands in a fence) is left as
        // written and the rest hidden again. Fail closed after that:
        // transformed bytes must never leak into the AST.
        for at in (0..protected.len()).rev() {
            if retried || !restored[at] {
                protected.remove(at);
            }
        }
        retried = true;
        input = shield(format!("{}{trimmed}", head(format, untitled)), &protected);
    };
    (bounded_blocks(blocks), positions)
}

/// The parses, the bytes handed to the parser and the bytes of leading trim
/// `run` spends on this thread.
#[cfg(test)]
pub(crate) fn read_work(run: impl FnOnce()) -> (usize, usize, usize) {
    bound::PARSED.with(|n| n.set((0, 0)));
    bound::LEAD_BYTES.with(|n| n.set(0));
    run();
    let (parses, bytes) = bound::PARSED.with(|n| n.get());
    (parses, bytes, bound::LEAD_BYTES.with(|n| n.get()))
}

/// Doubled input: as many parses, over at most twice the bytes and trim, with
/// 16 bytes to spare for fixed framing.
#[cfg(test)]
pub(crate) fn assert_linear(name: &str, run: impl Fn(usize), n: usize) {
    let (small, large) = (read_work(|| run(n)), read_work(|| run(2 * n)));
    assert!(small.0 > 0, "{name}: no parse was counted");
    assert!(
        large.0 == small.0 && large.1 <= 2 * small.1 + 16 && large.2 <= 2 * small.2 + 16,
        "{name}: (parses, parsed bytes, trimmed bytes) {small:?} -> {large:?} for doubled input"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const MD: Format = Format::Markdown;
    const ORG: Format = Format::Org;

    fn json(blocks: &[Block]) -> String {
        lsdoc::blocks_to_json(blocks).unwrap()
    }

    #[test]
    fn gh741_backend_projection_and_render_ast_agree_on_bare_clocked_tasks() {
        for format in [MD, ORG] {
            let raw = "DOING\n:LOGBOOK:\nCLOCK: [2026-06-25 Thu 09:00:00]\n:END:";
            let blocks = BlockText::titled(raw, format);
            let (projection, _) = BlockText::projected(raw, format);
            assert_eq!(json(blocks.tree()), json(projection.tree()));
            assert!(
                matches!(blocks.tree().first(), Some(Block::Bullet { marker: Some(m), inline, .. } | Block::Heading { marker: Some(m), inline, .. }) if m == "DOING" && inline.is_empty())
            );
        }
    }

    fn task(raw: &str, format: Format) -> Option<String> {
        let blocks = BlockText::titled(raw, format);
        assert_eq!(
            json(blocks.tree()),
            json(BlockText::projected(raw, format).0.tree()),
            "{raw:?}"
        );
        match blocks.tree().first() {
            Some(Block::Bullet { marker, inline, .. } | Block::Heading { marker, inline, .. }) => {
                marker.clone().filter(|_| inline.is_empty())
            }
            _ => None,
        }
    }

    #[test]
    fn a_bare_task_before_parser_owned_rows_only_is_a_task() {
        let todo = Some("TODO".to_string());
        for format in [MD, ORG] {
            for raw in [
                "TODO",
                "TODO\nSCHEDULED: <2026-11-12 Thu>",
                "TODO\nSCHEDULED: <2026-11-12 Thu> DEADLINE: <2026-11-13 Fri>",
                "TODO\n:PROPERTIES:\n:id: 6679-abc\n:END:",
                "TODO\nSCHEDULED: <2026-11-12 Thu>\n:PROPERTIES:\n:id: 6679-abc\n:END:",
            ] {
                assert_eq!(task(raw, format), todo, "{format:?} {raw:?}");
            }
            // Body text after the title stays text, as in Logseq.
            for raw in [
                "TODO\nbody",
                "TODO\n:PROPERTIES:\n:id: 6679-abc\n:END:\nbody",
                "TODO\nSCHEDULED: <2026-11-12 Thu> later",
            ] {
                assert_eq!(task(raw, format), None, "{format:?} {raw:?}");
            }
        }
        assert_eq!(task("TODO\nid:: 6679-abc", MD), todo);
        // An Org directive is a row, as its folded drawer is.
        assert_eq!(task("TODO\n#+comment: x", ORG), todo);
        assert_eq!(
            task("TODO\n#+comment: x\n:PROPERTIES:\n:id: x\n:END:", ORG),
            todo
        );
        assert_eq!(task("TODO\n#+comment: x\nbody", ORG), None);
        assert_eq!(task("TODO\n#+comment: x", MD), None);
        // CRLF titles and blank lines beside the rows.
        for (raw, format) in [
            ("TODO\r", ORG),
            ("TODO\r", MD),
            ("TODO\r\n:PROPERTIES:\r\n:id: x\r\n:END:", ORG),
            ("TODO\r\nid:: x", MD),
            ("TODO\n\nid:: x", MD),
            ("TODO\n:PROPERTIES:\n:id: x\n:END:\n\n", ORG),
            ("TODO\n:PROPERTIES:\n:id: x\n:END:\n\n", MD),
        ] {
            assert_eq!(task(raw, format), todo, "{format:?} {raw:?}");
        }
        // Removing the last row leaves the title with blank lines, which must
        // stay a task in both formats and both line endings.
        for (raw, format) in [
            ("TODO\n", ORG),
            ("TODO\n", MD),
            ("TODO\n\n", ORG),
            ("TODO\n\n", MD),
            ("TODO\r\n\r\n", ORG),
        ] {
            assert_eq!(task(raw, format), todo, "{format:?} {raw:?}");
        }
        // Leading blank lines or spaces before the title, which the read
        // trims, are skipped by the repair too.
        for (raw, format) in [
            ("\nTODO\nid:: x", MD),
            ("\n\nTODO\ncollapsed:: true", MD),
            ("  TODO\nid:: x", MD),
            ("\nTODO\n:PROPERTIES:\n:id: x\n:END:", ORG),
            ("\r\nTODO\r\nid:: x", MD),
        ] {
            assert_eq!(task(raw, format), todo, "{format:?} {raw:?}");
        }
        assert_eq!(task("\nTODO\nbody\nid:: x", MD), None);
        for (raw, format) in [("TODO\n\nbody\nid:: x", MD), ("TODO\nbody\n\n", ORG)] {
            assert_eq!(task(raw, format), None, "{format:?} {raw:?}");
        }
    }

    /// PC-3: parses per read. Every block costs one parse; only a lone
    /// marker-shaped word that lsdoc did not see at the end of input, with
    /// nothing but rows or blank lines after it, costs a second parse of that
    /// word. A lone uppercase title (`INTRODUCTION`) costs one. The leading
    /// trim is measured once per parse, so mapping any number of nodes
    /// measures nothing again.
    #[test]
    fn a_read_parses_once_and_a_bare_task_repair_parses_its_word_once_more() {
        let parses = |raw: &str, format: Format| {
            PARSES.with(|n| n.set(0));
            LEAD_SCANS.with(|n| n.set(0));
            let text = BlockText::titled(raw, format);
            let _ = text.json();
            for _ in 0..4 {
                let _ = text.positions().covers(Span(2, 3));
            }
            let block = PARSES.with(|n| n.replace(0));
            assert_eq!(LEAD_SCANS.with(|n| n.replace(0)), block, "{raw:?}");
            let _ = BlockText::projected(raw, format);
            let projection = PARSES.with(|n| n.replace(0));
            assert_eq!(block, projection, "{format:?} {raw:?}");
            block
        };
        for format in [MD, ORG] {
            for raw in [
                "INTRODUCTION",
                "INTRODUCTION\nbody",
                "TODO",
                "TODO x\nid:: y",
                "TODO\nbody",
                "plain\nid:: y",
                "\nTODO",
                "TODO [#A]\nid:: y",
            ] {
                assert_eq!(parses(raw, format), 1, "{format:?} {raw:?}");
            }
            for raw in [
                "TODO\n:PROPERTIES:\n:id: x\n:END:",
                "TODO\r",
                "TODO\n",
                "\nTODO\n:PROPERTIES:\n:id: x\n:END:",
            ] {
                assert_eq!(parses(raw, format), 2, "{format:?} {raw:?}");
            }
        }
    }

    #[test]
    fn quote_staircase_is_refused_by_the_block_read() {
        let deep = format!("{}x", "> ".repeat(20_000));
        assert!(std::panic::catch_unwind(|| BlockText::projected(&deep, MD)).is_err());
    }

    #[test]
    fn ordinary_blocks_keep_the_single_input_fast_path() {
        for raw in [
            "ordinary **formatted** text",
            "tine.view:: grid",
            "inline `code` without a separator",
            "a:: value with `later code`",
        ] {
            let (input, protected) = prepare(raw, MD, false);
            assert!(
                protected.is_empty(),
                "ordinary block entered protection path: {raw}"
            );
            assert_eq!(input, format!("- {raw}"));
        }

        let (input, protected) = prepare("DONE finished", ORG, false);
        assert!(
            protected.is_empty(),
            "Org must never enter the Markdown protection path"
        );
        assert_eq!(input, "* DONE finished");
        // Org never protects, even a Markdown property look-alike.
        assert!(prepare("`a:: b` tail", ORG, false).1.is_empty());
    }

    #[test]
    fn property_lookalike_enters_the_exceptional_path() {
        let (input, protected) = prepare("`a:: b` tail", MD, false);
        assert_eq!(protected.len(), 1);
        assert_eq!(input, "- `a;; b` tail");
        // The hidden span is restored from the stored text.
        let tree = json(BlockText::titled("`a:: b` tail", MD).tree());
        assert!(tree.contains("a:: b") && !tree.contains("a;; b"), "{tree}");
    }

    /// The parser says where a fence ends: a longer opener is closed by any
    /// three backticks, so the span after it is shielded, and a fenced line is
    /// left alone.
    #[test]
    fn a_property_lookalike_is_shielded_outside_the_parsers_fences_only() {
        // A closed fence before a span whose next line starts like a fence.
        for marker in ["```", "~~~"] {
            let text =
                format!("{marker}\ncode\n{marker}\nintro\n`a:: b\n{marker}inside continued` tail");
            let tree = json(BlockText::titled(&text, MD).tree());
            assert!(!tree.contains("\"properties\""), "{tree}");
            assert!(tree.contains("a:: b") && !tree.contains("a;; b"), "{tree}");
        }
        // Two such spans: the first's fence line pairs with the second's until hidden.
        let two = "```\nx\n```\ny\n`a:: b\n```i` t\n`c:: d\n```j` u";
        let tree = json(BlockText::titled(two, MD).tree());
        assert!(!tree.contains("\"properties\""), "{tree}");
        // A span inside a fence that it holds the closer of stays fenced.
        let inside = "```\n```\n```\n`a:: b\n```\ntail`";
        let tree = json(BlockText::titled(inside, MD).tree());
        assert!(tree.matches("\"src\"").count() == 2, "{tree}");
        let after = json(BlockText::titled("intro\n````\ncode\n```\n`a:: b` tail", MD).tree());
        assert!(!after.contains("\"properties\""), "{after}");
        assert!(
            after.contains("a:: b") && !after.contains("a;; b"),
            "{after}"
        );
        let both = json(BlockText::titled("```\n`a:: b` x\n```\n`c:: d` tail", MD).tree());
        assert!(!both.contains("\"properties\""), "{both}");
        assert!(
            both.contains("a:: b` x") && both.contains("c:: d"),
            "{both}"
        );
    }

    /// Stored texts with leads of the trimmed set (and NEL, which it keeps),
    /// multibyte content and both formats.
    fn stored_texts() -> Vec<String> {
        let leads = [
            "",
            " ",
            "\t",
            "\n",
            "\u{feff}",
            "\u{3000}",
            " \n\u{a0}",
            "\u{85}",
            " \u{85}",
        ];
        let bodies = ["", "x", "é", "TODO a\nb", "`a:: b` tail", "a [[é]]\n  c"];
        let mut out = Vec::new();
        for lead in leads {
            for body in bodies {
                out.push(format!("{lead}{body}"));
            }
        }
        out
    }

    /// `cut` is `lead + (x - 2)` on both ends where both ends are at least 2,
    /// ordered and inside the stored text, and `None` elsewhere: reversed,
    /// empty, out-of-bounds spans and ends inside a multibyte character
    /// included (the answer is numeric; slicing is the caller's).
    #[test]
    fn cut_is_the_framed_offset_less_the_head_plus_the_lead() {
        for raw in stored_texts() {
            for format in [MD, ORG] {
                let p = BlockText::titled(&raw, format).positions();
                let lead = raw.len() - bound::trim_block_start(&raw).len();
                assert_eq!(p.content_start(), lead, "{raw:?}");
                let framed = HEAD + raw.len() - lead;
                for a in 0..framed + 3 {
                    for b in 0..framed + 3 {
                        let want = (a >= 2 && b >= 2 && a <= b && lead + b - 2 <= raw.len())
                            .then(|| (lead + a - 2)..(lead + b - 2));
                        assert_eq!(p.cut(Span(a, b)), want, "{raw:?} {a}..{b}");
                    }
                }
            }
        }
    }

    /// `covers` is develop's framed position map on both ends: saturated to
    /// the content start inside the head, clamped to the stored text's end.
    #[test]
    fn covers_saturates_inside_the_head_and_clamps_past_the_end() {
        for raw in stored_texts() {
            let p = BlockText::titled(&raw, MD).positions();
            let lead = p.content_start();
            let map = |at: usize| (at.saturating_sub(2) + lead).min(raw.len());
            for a in 0..raw.len() + 6 {
                for b in [0, 1, a, a + 1, raw.len() + 9] {
                    let r = p.covers(Span(a, b));
                    assert_eq!((r.start, r.end), (map(a), map(b)), "{raw:?} {a}..{b}");
                }
            }
        }
        let p = BlockText::titled("x", MD).positions();
        assert_eq!(p.covers(Span(2, 4)), 0..1);
    }

    /// The window's tree is the parsed tree with every position through
    /// `covers`: lsdoc's JSON written through that map, and each top-level
    /// node's span in it is the stored range `covers` answers.
    #[test]
    fn json_writes_each_position_through_covers() {
        for raw in stored_texts() {
            for format in [MD, ORG] {
                let text = BlockText::titled(&raw, format);
                let p = text.positions();
                let want =
                    lsdoc::blocks_to_json_mapped(text.tree(), &|at| p.covers(Span(at, at)).start)
                        .unwrap();
                assert_eq!(text.json(), want, "{raw:?}");
                for block in text.tree() {
                    let Some(span) = top_span(block) else {
                        continue;
                    };
                    let r = p.covers(span);
                    let written = format!("\"span\":[{},{}]", r.start, r.end);
                    assert!(text.json().contains(&written), "{raw:?} {written}");
                }
            }
        }
    }

    fn top_span(block: &Block) -> Option<Span> {
        match block {
            Block::Paragraph { span, .. }
            | Block::Heading { span, .. }
            | Block::Bullet { span, .. } => *span,
            _ => None,
        }
    }
}
