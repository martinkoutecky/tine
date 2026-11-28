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

use crate::bound::{self, admit_block_source, bounded_blocks, bounded_projection};
use crate::Format;
use lsdoc::ast::{Block, Inline, ListItem, Projection, Refs, Span};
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

    /// [`Self::titled`] read through lsdoc's projection, with the references
    /// it finds outside property values (property values' members are
    /// `property_refs`' answer). One parse, as [`Self::titled`].
    pub fn projected(raw: &str, format: Format) -> (Self, Refs) {
        let (mut projection, positions) = parse_projected(raw, format);
        restore_bare_task(raw, format, positions, &mut projection.blocks);
        let text = BlockText {
            tree: projection.blocks,
            positions,
        };
        (text, projection.refs)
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
    pub fn covers(self, span: Span) -> StoredRange {
        StoredRange {
            start: self.cover(span.0),
            end: self.cover(span.1),
        }
    }

    /// The stored bytes an edit of the parsed span replaces: each end `x` at
    /// `lead + (x - 2)`; `None` when an end is inside the head, the span is
    /// reversed, or it ends past the stored text. O(1).
    pub fn cut(self, span: Span) -> Option<StoredRange> {
        let at = |x: usize| x.checked_sub(HEAD)?.checked_add(self.lead);
        let (start, end) = (at(span.0)?, at(span.1)?);
        (start <= end && end <= self.len).then_some(StoredRange { start, end })
    }

    /// Where the stored content the parse reads starts: after the leading
    /// whitespace the read trims. O(1).
    pub fn content_start(self) -> usize {
        self.lead
    }

    fn cover(self, at: usize) -> usize {
        (at.saturating_sub(HEAD) + self.lead).min(self.len)
    }
}

/// A byte range of a block's stored text, as [`Positions`] answers it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StoredRange {
    start: usize,
    end: usize,
}

impl StoredRange {
    /// The first byte.
    pub fn start(self) -> usize {
        self.start
    }
    /// The byte after the last.
    pub fn end(self) -> usize {
        self.end
    }
    /// `start..end`.
    pub fn range(self) -> Range<usize> {
        self.start..self.end
    }
}

#[derive(Debug)]
struct ProtectedCode {
    start: usize,
    end: usize,
    text: String,
}

struct Prepared {
    input: String,
    protected: Vec<ProtectedCode>,
}

enum Preparation {
    /// The ordinary path: exactly the framed input that lsdoc requires.
    /// In particular, there is no cloned source buffer or eager fallback.
    Plain(String),
    /// The exceptional line-leading-code path. The stored text is kept
    /// borrowed by the caller and its fallback input is allocated only if
    /// restoration fails.
    Protected(Prepared),
}

#[derive(Debug)]
struct Candidate {
    opener: usize,
    ticks: usize,
    close: usize,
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

fn fence_marker(line: &[u8]) -> Option<(u8, usize)> {
    let indent = line.iter().take_while(|byte| **byte == b' ').count();
    if indent > 3 || indent >= line.len() {
        return None;
    }
    let marker = line[indent];
    if marker != b'`' && marker != b'~' {
        return None;
    }
    let len = run_len(line, indent, marker);
    (len >= 3).then_some((marker, len))
}

fn discover_markdown_candidates(trimmed: &str) -> Vec<Candidate> {
    let bytes = trimmed.as_bytes();
    let mut candidates = Vec::new();
    let mut line_start = 0;
    let mut covered_until = 0;
    let mut fence: Option<(u8, usize)> = None;

    while line_start < bytes.len() {
        let line_end = bytes[line_start..]
            .iter()
            .position(|byte| *byte == b'\n' || *byte == b'\r')
            .map(|offset| line_start + offset)
            .unwrap_or(bytes.len());
        let line = &bytes[line_start..line_end];

        if line_start < covered_until {
            // Fence-looking continuation text is still inside the selected code
            // span and must not alter block-fence state for following lines.
        } else if let Some((marker, minimum)) = fence {
            if fence_marker(line)
                .is_some_and(|(candidate, len)| candidate == marker && len >= minimum)
            {
                fence = None;
            }
        } else if let Some(marker) = fence_marker(line) {
            fence = Some(marker);
        } else {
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
                        if has_separator {
                            candidates.push(Candidate {
                                opener,
                                ticks,
                                close,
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

fn prepare_markdown(trimmed: &str, head: &str) -> Preparation {
    // Most blocks have neither a backtick nor a property separator. Keep their
    // pre-fix cost shape: one required framed String and no protection
    // census, source clone, restoration walk, or fallback. This cheap immutable
    // prefilter also keeps ordinary properties (`key:: value`) on the fast path.
    if !trimmed.contains('`') || !trimmed.contains("::") {
        return Preparation::Plain(format!("{head}{trimmed}"));
    }

    // Discovery is immutable. Only an actual line-leading inline-code candidate
    // earns the exceptional copy/mutation work below.
    let candidates = discover_markdown_candidates(trimmed);
    if candidates.is_empty() {
        return Preparation::Plain(format!("{head}{trimmed}"));
    }

    let mut protected_input = trimmed.as_bytes().to_vec();
    let mut protected = Vec::with_capacity(candidates.len());
    for candidate in candidates {
        let content_start = candidate.opener + candidate.ticks;
        let mut at = content_start;
        while at < candidate.close {
            if protected_input[at] == b':'
                && at + 1 < candidate.close
                && protected_input[at + 1] == b':'
            {
                protected_input[at] = b';';
                protected_input[at + 1] = b';';
                at += 2;
            } else {
                // Hide non-closing tick runs and EOLs from lsdoc's narrower
                // inline scanners. Every byte keeps its width and the full code
                // text is restored by exact span below.
                if protected_input[at] == b'`' {
                    protected_input[at] = b'~';
                } else if protected_input[at] == b'\n' || protected_input[at] == b'\r' {
                    protected_input[at] = b' ';
                }
                at += 1;
            }
        }
        protected.push(ProtectedCode {
            // The parser offsets of the code node: after the head.
            start: candidate.opener + HEAD,
            end: candidate.close + candidate.ticks + HEAD,
            text: trimmed[content_start..candidate.close].to_string(),
        });
    }

    let protected_text =
        String::from_utf8(protected_input).expect("ASCII replacement preserves UTF-8");
    Preparation::Protected(Prepared {
        input: format!("{head}{protected_text}"),
        protected,
    })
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

/// The framed parser input of the trimmed stored text.
fn prepare(trimmed: &str, format: Format, untitled: bool) -> Preparation {
    let head = head(format, untitled);
    match format {
        Format::Org => Preparation::Plain(format!("{head}{trimmed}")),
        Format::Markdown => prepare_markdown(trimmed, head),
    }
}

fn restore_inlines(inline: &mut [Inline], protected: &[ProtectedCode], restored: &mut [bool]) {
    for node in inline {
        match node {
            Inline::Code {
                text,
                span: Some(Span(start, end)),
            } => {
                if let Ok(index) =
                    protected.binary_search_by_key(&(*start, *end), |code| (code.start, code.end))
                {
                    *text = protected[index].text.clone();
                    restored[index] = true;
                }
            }
            Inline::Emphasis { children, .. }
            | Inline::Subscript { children, .. }
            | Inline::Superscript { children, .. }
            | Inline::Tag { children, .. } => restore_inlines(children, protected, restored),
            Inline::Link { label, .. } => restore_inlines(label, protected, restored),
            _ => {}
        }
    }
}

fn restore_list_items(items: &mut [ListItem], protected: &[ProtectedCode], restored: &mut [bool]) {
    for item in items {
        restore_blocks(&mut item.content, protected, restored);
        restore_list_items(&mut item.items, protected, restored);
        restore_inlines(&mut item.name, protected, restored);
    }
}

fn restore_blocks(blocks: &mut [Block], protected: &[ProtectedCode], restored: &mut [bool]) {
    if protected.is_empty() {
        return;
    }
    for block in blocks {
        match block {
            Block::Paragraph { inline, .. }
            | Block::Heading { inline, .. }
            | Block::Bullet { inline, .. }
            | Block::FootnoteDef { inline, .. } => restore_inlines(inline, protected, restored),
            Block::List { items, .. } => restore_list_items(items, protected, restored),
            Block::Quote { children, .. } | Block::Custom { children, .. } => {
                restore_blocks(children, protected, restored)
            }
            Block::Table { header, rows, .. } => {
                if let Some(header) = header {
                    for cell in header {
                        restore_inlines(cell, protected, restored);
                    }
                }
                for row in rows {
                    for cell in row {
                        restore_inlines(cell, protected, restored);
                    }
                }
            }
            _ => {}
        }
    }
}

/// The trimmed stored text and the map of a read of `raw`: the one place the
/// leading trim is measured.
fn trimmed(raw: &str) -> (&str, Positions) {
    #[cfg(test)]
    LEAD_SCANS.with(|n| n.set(n.get() + 1));
    let trimmed = bound::trim_block_start(raw);
    let positions = Positions {
        lead: raw.len() - trimmed.len(),
        len: raw.len(),
    };
    (trimmed, positions)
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
            ..
        }
        | Block::Heading {
            marker: marker @ None,
            inline,
            span: Some(Span(head, _)),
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
        span: Some(Span(_, word_end)),
        ..
    }] = inline.as_slice()
    else {
        return;
    };
    if text.is_empty() || !text.bytes().all(|c| c.is_ascii_uppercase() || c == b'-') {
        return;
    }
    // The headline's source up to the word, where lsdoc located them (`# TODO`
    // stays a heading). At the end of input lsdoc has already decided it.
    let title = positions.covers(Span(*head, *word_end));
    let (head, end) = (title.start(), title.end());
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

fn lsdoc_format(format: Format) -> &'static str {
    match format {
        Format::Org => "org",
        Format::Markdown => "md",
    }
}

// Parses and leading-trim scans per read, pinned by the tests below (PC-3).
#[cfg(test)]
thread_local! {
    static PARSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static LEAD_SCANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn parse_framed(raw: &str, format: Format, untitled: bool) -> (Vec<Block>, Positions) {
    #[cfg(test)]
    PARSES.with(|n| n.set(n.get() + 1));
    admit_block_source(raw);
    let (trimmed, positions) = trimmed(raw);
    let prepared = match prepare(trimmed, format, untitled) {
        Preparation::Plain(input) => {
            return (
                bounded_blocks(lsdoc::parse(&input, lsdoc_format(format))),
                positions,
            )
        }
        Preparation::Protected(prepared) => prepared,
    };
    let mut blocks = lsdoc::parse(&prepared.input, "md");
    let mut restored = vec![false; prepared.protected.len()];
    restore_blocks(&mut blocks, &prepared.protected, &mut restored);
    let blocks = if restored.iter().all(|value| *value) {
        bounded_blocks(blocks)
    } else {
        // Fail closed: an unanticipated parser shape may retain lsdoc's original
        // classification, but transformed bytes must never leak into the AST.
        let head = head(format, untitled);
        bounded_blocks(lsdoc::parse(&format!("{head}{trimmed}"), "md"))
    };
    (blocks, positions)
}

fn parse_projected(raw: &str, format: Format) -> (Projection, Positions) {
    #[cfg(test)]
    PARSES.with(|n| n.set(n.get() + 1));
    admit_block_source(raw);
    let (trimmed, positions) = trimmed(raw);
    let prepared = match prepare(trimmed, format, false) {
        Preparation::Plain(input) => {
            return (
                bounded_projection(lsdoc::parse_format_without_property_page_refs(
                    &input,
                    lsdoc_format(format),
                )),
                positions,
            )
        }
        Preparation::Protected(prepared) => prepared,
    };
    let mut projection = lsdoc::parse_format_without_property_page_refs(&prepared.input, "md");
    let mut restored = vec![false; prepared.protected.len()];
    restore_blocks(&mut projection.blocks, &prepared.protected, &mut restored);
    let projection = if restored.iter().all(|value| *value) {
        bounded_projection(projection)
    } else {
        bounded_projection(lsdoc::parse_format_without_property_page_refs(
            &format!("- {trimmed}"),
            "md",
        ))
    };
    (projection, positions)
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
            let Preparation::Plain(input) = prepare(raw, MD, false) else {
                panic!("ordinary block entered protection path: {raw}")
            };
            assert_eq!(input, format!("- {raw}"));
        }

        let Preparation::Plain(input) = prepare("DONE finished", ORG, false) else {
            panic!("Org must never enter the Markdown protection path")
        };
        assert_eq!(input, "* DONE finished");
    }

    #[test]
    fn property_lookalike_enters_the_exceptional_path() {
        let Preparation::Protected(prepared) = prepare("`a:: b` tail", MD, false) else {
            panic!("line-leading inline code requires protection")
        };
        assert_eq!(prepared.protected.len(), 1);
        assert_eq!(prepared.input, "- `a;; b` tail");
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
                        assert_eq!(
                            p.cut(Span(a, b)).map(StoredRange::range),
                            want,
                            "{raw:?} {a}..{b}"
                        );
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
                    assert_eq!((r.start(), r.end()), (map(a), map(b)), "{raw:?} {a}..{b}");
                }
            }
        }
        let p = BlockText::titled("x", MD).positions();
        assert_eq!(p.covers(Span(2, 4)).range(), 0..1);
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
                    lsdoc::blocks_to_json_mapped(text.tree(), &|at| p.covers(Span(at, at)).start())
                        .unwrap();
                assert_eq!(text.json(), want, "{raw:?}");
                for block in text.tree() {
                    let Some(span) = top_span(block) else {
                        continue;
                    };
                    let r = p.covers(span);
                    let written = format!("\"span\":[{},{}]", r.start(), r.end());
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
