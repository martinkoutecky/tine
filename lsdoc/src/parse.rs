//! Block segmentation — the markdown block parser.
//!
//! A single-pass, line-based streaming scanner that splits input into
//! mldoc-equivalent blocks. Each block's inline content is fully parsed (see
//! `inline.rs`); this file owns only the block layer (segmentation + nesting).
//! The driver (`parse_md_streaming`) keeps an explicit container stack instead of
//! recursing on block bodies, so it is O(n) time / O(depth) heap with no native
//! recursion. Correctness is gated byte-exact against pinned latest mldoc by `harness/`
//! (the full corpus differential + `blockgate`/`inlinegate` + the fuzz tripwires),
//! comparing the whole projection — block tree AND inline content — modulo `span`.
//!
//! Complexity: O(n). Each line is classified in O(line length); container closers are found
//! ON-DEMAND at the dispatch point (never eagerly pre-paired). Callout (`#+END_…`), drawer
//! (`:END:`) and fence closers all use MONOTONE CURSORS (advance-only) over per-construct
//! sorted closer-line indexes — the drivers query each in non-decreasing line order, so a
//! lookup is O(1) amortized, not the O(log n) of a binary search (see `EndTrie::find`,
//! `find_drawer_end`, `find_matching_fence`). On-demand finding is context-aware: a
//! fence/closer inside a callout or drawer body (which the main loop jumps past) can never
//! pair with one outside it.
//!
//! mldoc quirks replicated (see DECISIONS.md / the block probe):
//! - only `-` bullets become `Bullet` (mldoc `Heading{unordered}`); `*`/`+` and
//!   `N.` become `List` nodes; `N)` is NOT a list. A `*`/`+`/`N.` marker with an
//!   empty title (`1. `, `* `, `* [ ]`) is NOT a list — it falls through to a
//!   Paragraph (mldoc requires non-empty list content).
//! - heading `size` = `#`-count (uncapped); a space/tab (or end-of-line) must
//!   follow the hashes. `level` = 1 + leading-whitespace count: mldoc allows
//!   leading whitespace before the `#`-run and bumps `level` per space/tab
//!   (uncapped — NOT CommonMark's ≤3 rule). The same leading-ws `level` applies to
//!   `-` bullets.
//! - an EMPTY heading/bullet whose line has trailing whitespace after the
//!   marker/size/task-marker/priority prefix splits into [heading|bullet,
//!   paragraph(trailing ws)] — mldoc emits the node for the prefix, then the
//!   leftover whitespace starts a paragraph (`## ` → [heading, paragraph]; a bare
//!   `##` / `-` with no trailing ws stays a single node).
//! - consecutive non-block lines (incl. blank lines) coalesce into ONE paragraph.
//! - unclosed fences and 4-space indents are paragraphs, not code.

// The md (`parse.rs`) and org (`org.rs`) block loops are intentionally PARALLEL implementations
// (different grammars); the leaf predicates + infrastructure they both use — `split_lines`,
// `EndTrie`, fence/drawer lookups, the task-marker table, `Builder`, `GT_FALLBACK_NEST_CAP` — live once
// in `crate::block_common`. The dispatch ladders and driver loops below stay per-format.
use crate::block_common::{
    begin_export_fields, displayed_math_opener, drawer_property, find_displayed_math_close,
    find_drawer_end, find_matching_fence, first_body_indent, leading_ws, mldoc_heading_boundary,
    mldoc_is_space, mldoc_spaces_len, mldoc_trim_spaces, mldoc_trim_spaces_end_len,
    mldoc_trim_spaces_start, ocaml_trim, ocaml_trim_end, para_ws_only, raw_html_block_start,
    raw_html_end_at, raw_html_raw_capture, raw_html_view_capture, split_checkbox, split_lines,
    Builder, EndTrie, Line, RawHtmlScan, StripCtx, StripSeqTree, GT_FALLBACK_NEST_CAP, MARKERS,
};
use crate::projection::{Block, Inline, ListItem, Property, Span, SpanMapSegment};
use crate::source_map::{OriginCursor, OriginMap};
use crate::v2::block::markdown_property_line as property;

// Depth guard for the ONE md re-dispatch that still native-recurses: the §3 `>`-quote fallback
// (`reparse_block_content`). The `>`-quote staircase and re-bulleted `#+BEGIN` bodies are now
// frames (P2/P3c) and never reach it. Only a `>`-quote body containing a fence / `#+BEGIN` /
// LaTeX env / hiccup is de-`>`'d and reparsed, and construct-in-`>`-quote nesting recurses one
// level per such body (O(d²) INPUT, fuzz-unreachable, where mldoc itself SIGABRTs). Counts that
// depth against the shared `block_common::GT_FALLBACK_NEST_CAP`, which degrades gracefully to a
// flat Paragraph rather than SIGABRT-ing. Unreachable by any gated / realistic / fuzz input.
std::thread_local! {
    static MD_BLOCK_DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub fn parse(input: &str) -> Vec<Block> {
    // Single-pass streaming block driver: O(n) time, O(depth) HEAP (the explicit container
    // stack), NO native recursion and NO depth cap. Byte-exact to mldoc (gated by `harness/`).
    // (The deep-nesting recurse-on-body — mldoc's O(n²) + stack-overflow — is gone.)
    if let Some((mut blocks, rest_start)) = markdown_front_matter(input) {
        let rest = &input[rest_start..];
        let mut tail = parse_md_streaming(rest, false, false, None, rest);
        offset_blocks(&mut tail, rest_start);
        blocks.extend(tail);
        blocks
    } else {
        parse_md_streaming(input, false, false, None, input)
    }
}

fn markdown_front_matter(input: &str) -> Option<(Vec<Block>, usize)> {
    let bytes = input.as_bytes();
    if !input.starts_with("---") {
        return None;
    }
    let body_start = match bytes.get(3) {
        Some(b'\n') => 4,
        Some(b'\r') if bytes.get(4) == Some(&b'\n') => 5,
        _ => return None,
    };
    let search = &input[body_start..];
    let close = match search.find("---") {
        Some(close) => {
            crate::metrics::scan_work(close + 3);
            close
        }
        None => {
            crate::metrics::scan_work(search.len());
            return None;
        }
    };
    let body = &search[..close];
    let directives = markdown_front_matter_body(body);
    Some((directives, body_start + close + 3))
}

fn markdown_front_matter_body(body: &str) -> Vec<Block> {
    if body.is_empty() {
        return Vec::new();
    }
    crate::metrics::scan_work(body.len());
    let bytes = body.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let key_start = i;
        while i < bytes.len() && bytes[i] != b':' && bytes[i] != b'\n' && bytes[i] != b'\r' {
            i += 1;
        }
        if i == key_start || i == bytes.len() || bytes[i] != b':' {
            return Vec::new();
        }
        let key = &body[key_start..i];
        i += 1;
        i += mldoc_spaces_len(&body[i..]);
        let value_start = i;
        while i < bytes.len() && bytes[i] != b'\n' && bytes[i] != b'\r' {
            i += 1;
        }
        let value = &body[value_start..i];
        out.push(Block::Directive {
            name: key.to_string(),
            value: value.to_string(),
            span: None,
            line: None,
            key: None,
            value_span: None,
        });
        if i < bytes.len() {
            if bytes[i] == b'\n' {
                i += 1;
            } else if bytes[i] == b'\r' && bytes.get(i + 1) == Some(&b'\n') {
                i += 2;
            } else {
                return Vec::new();
            }
        }
    }
    out
}

fn offset_span(span: &mut Option<Span>, delta: usize) {
    if let Some(Span(start, end)) = span {
        *start += delta;
        *end += delta;
    }
}

fn offset_blocks(blocks: &mut [Block], delta: usize) {
    if delta == 0 {
        return;
    }
    for block in blocks {
        offset_block(block, delta);
    }
}

fn offset_block(block: &mut Block, delta: usize) {
    match block {
        Block::Paragraph { inline, span } => {
            offset_inlines(inline, delta);
            offset_span(span, delta);
        }
        Block::Heading { inline, span, .. } | Block::Bullet { inline, span, .. } => {
            offset_inlines(inline, delta);
            offset_span(span, delta);
        }
        Block::List { items, span } => {
            for item in items {
                offset_list_item(item, delta);
            }
            offset_span(span, delta);
        }
        Block::Src { span, .. }
        | Block::Export { span, .. }
        | Block::CommentBlock { span, .. }
        | Block::RawHtml { span, .. }
        | Block::DisplayedMath { span, .. }
        | Block::Drawer { span, .. }
        | Block::Directive { span, .. }
        | Block::Comment { span, .. }
        | Block::Example { span, .. }
        | Block::LatexEnv { span, .. }
        | Block::Properties { span, .. }
        | Block::Hr { span }
        | Block::Hiccup { span, .. }
        | Block::Results { span } => offset_span(span, delta),
        Block::Quote { children, span, .. } | Block::Custom { children, span, .. } => {
            offset_blocks(children, delta);
            offset_span(span, delta);
        }
        Block::Table {
            header, rows, span, ..
        } => {
            if let Some(header) = header {
                for row in header {
                    for node in row {
                        offset_inline(node, delta);
                    }
                }
            }
            for row in rows {
                for cell in row {
                    offset_inlines(cell, delta);
                }
            }
            offset_span(span, delta);
        }
        Block::FootnoteDef { inline, span, .. } => {
            offset_inlines(inline, delta);
            offset_span(span, delta);
        }
    }
}

fn offset_list_item(item: &mut ListItem, delta: usize) {
    offset_blocks(&mut item.content, delta);
    for child in &mut item.items {
        offset_list_item(child, delta);
    }
    offset_inlines(&mut item.name, delta);
}

fn offset_inlines(inline: &mut [Inline], delta: usize) {
    for node in inline {
        offset_inline(node, delta);
    }
}

fn offset_inline(node: &mut Inline, delta: usize) {
    match node {
        Inline::Plain { span, span_map, .. } => {
            offset_span(span, delta);
            if let Some(map) = span_map {
                for SpanMapSegment(_, src, _) in map {
                    *src += delta;
                }
            }
        }
        Inline::Emphasis { children, span, .. }
        | Inline::Subscript { children, span }
        | Inline::Superscript { children, span }
        | Inline::Tag { children, span } => {
            offset_inlines(children, delta);
            offset_span(span, delta);
        }
        Inline::Link {
            label,
            span,
            dest_span,
            ..
        } => {
            *dest_span = dest_span.map(|d| d.offset(delta));
            offset_inlines(label, delta);
            offset_span(span, delta);
        }
        Inline::Code { span, .. }
        | Inline::Verbatim { span, .. }
        | Inline::Break { span }
        | Inline::HardBreak { span }
        | Inline::NestedLink { span, .. }
        | Inline::Target { span, .. }
        | Inline::Macro { span, .. }
        | Inline::ExportSnippet { span, .. }
        | Inline::Latex { span, .. }
        | Inline::Timestamp { span, .. }
        | Inline::Cookie { span, .. }
        | Inline::Fnref { span, .. }
        | Inline::InlineHtml { span, .. }
        | Inline::Email { span, .. }
        | Inline::Entity { span, .. }
        | Inline::Hiccup { span, .. } => offset_span(span, delta),
    }
}

/// Per-line de-indent view. Synthetic mid-line remainders bypass the strip: in mldoc they
/// continue inside the same already-cleared body string, so the tail's leading bytes are
/// paragraph content, not a fresh line indent.
#[inline]
fn line_text<'a>(lines: &[crate::block_common::Line<'a>], k: usize, ctx: StripCtx<'_>) -> &'a str {
    lines[k].viewed_text(ctx)
}

/// Peel `n` blockquote `>`-levels off `s` (CONTINUATION semantics: mldoc `spaces`, then strip one
/// leading `>` per level; a level with no `>` stops early — the lazy case). O(min(n, #`>`)) =
/// O(len). The md twin of org's `gt_peel`; composes the cumulative `>`-strip of a stack of
/// `>`-frames, the `>`-analogue of `strip_view`'s indent strip.
fn gt_peel(s: &str, n: usize) -> &str {
    let mut cur = s;
    for _ in 0..n {
        let t = mldoc_trim_spaces_start(cur);
        match t.strip_prefix('>') {
            Some(rest) => cur = rest, // next iteration's trim_start handles the ws
            None => {
                crate::metrics::scan_work(s.len() - t.len()); // `>`-prefix bytes examined
                return t; // lazy: no `>` at this level ⇒ stop
            }
        }
    }
    crate::metrics::scan_work(s.len() - cur.len());
    cur
}

#[inline]
fn line_has_eol(line: &Line) -> bool {
    line.end > line.start + line.text.len()
}

#[inline]
fn line_has_nl(input: &str, line: &Line) -> bool {
    line.end > line.start && input.as_bytes()[line.end - 1] == b'\n'
}

/// The view of a `>`-frame CONTINUATION line: peel `gt_level` `>`s off the strip-viewed raw line
/// (`gt_peel` the first `gt_level-1`, the FINAL peel via `md_quote_cont_line_slice` so the breaker /
/// `>`-blank / blank boundary is honored). `None` ⇒ the line ends the run (bare blank, EOF bare
/// `>`, or a de-`>`'d breaker) ⇒ the `>`-frame closes. `gt_level >= 1` (only `>`-frames call this).
fn gt_cont_line_view<'a>(line: &Line<'a>, ctx: StripCtx<'_>, gt_level: usize) -> Option<&'a str> {
    md_quote_cont_line_slice(
        gt_peel(line.viewed_text(ctx), gt_level - 1),
        line_has_eol(line),
    )
}

/// A-md single prefix consume (the md twin of org's `scan_gt_prefix`): walk `line2`'s leading
/// `>`-prefix ONCE (the enclosing indent already removed via `strip_view`), recording `offs[j]` =
/// the byte offset into `line2` where `gt_peel(line2, j)` begins, for j = 0..=g. So `&line2[offs[j]..]
/// == gt_peel(line2, j)`, and `md_quote_cont_line_slice` / `md_quote_first_slice` on those slices
/// reproduce the per-level continuation / opener views with NO re-scan (each peels only 1 / ≤2 `>`
/// — O(1)). Returns `g` (the `>`-count) and charges `crate::metrics::scan_work` EXACTLY once (the
/// `>`-prefix bytes) — the single walk that replaces every per-frame `gt_cont_line_view` re-peel
/// AND — because content now dispatches ONCE at the final depth — the per-re-dispatch `property`
/// re-scan (md bug 1a). `offs` is a reused scratch (cleared, not realloc'd).
fn scan_gt_prefix(line2: &str, offs: &mut Vec<usize>) -> usize {
    offs.clear();
    offs.push(0); // offs[0] = gt_peel(line2, 0) = line2 itself
    let mut cur = line2;
    loop {
        let t = mldoc_trim_spaces_start(cur);
        match t.strip_prefix('>') {
            Some(rest) => {
                cur = rest;
                offs.push(line2.len() - rest.len());
            }
            None => break,
        }
    }
    let g = offs.len() - 1;
    // Bytes examined = the whole prefix up to the (trimmed) content — the same charge a full
    // `gt_peel(line2, g)` would make, but once per line instead of once per frame / re-dispatch.
    let content = mldoc_trim_spaces_start(&line2[offs[g]..]);
    crate::metrics::scan_work(line2.len() - content.len());
    g
}

/// Pop the top frame and emit its block into the parent (`flush_para` → `finish`).
/// `consume` (a HARD frame's `#+END_` closer at line `i`) makes the span end at `lines[i].end`; a
/// `>`-frame (`consume == false`) ends at the last body line `lines[i-1].end`. The md twin of org's
/// `close_top` — but md has no `absorb` field; the blank-swallow is the driver's F6 loop
/// (`gt_closed` / the hard-close swallow). Shared by phase 1 (hard bound) and phase 2a.
fn close_top(
    stack: &mut Vec<Frame>,
    lines: &[Line],
    input: &str,
    i: usize,
    consume: bool,
    origin: Option<&OriginMap>,
    source_body: &str,
    origin_cursor: &mut OriginCursor,
) -> bool {
    let mut f = stack.pop().unwrap();
    let strip_seq_pushed = f.strip_seq_pushed;
    flush_para(
        &mut f.out,
        &mut f.para,
        &mut f.para_buf,
        &mut f.para_map,
        input,
        false,
        origin,
        source_body,
        origin_cursor,
    );
    let span_end = if consume {
        lines[i].end
    } else {
        // `>`-frame: line `i` (continuation-fail / hard-bound) is NOT in the run, so the last body
        // line is `i-1`; a `>`-frame is opened AND its content dispatched in one pass, so it always
        // survives ≥1 line past its opener before a LATER line closes it.
        debug_assert!(f.open_line < i);
        lines[i - 1].end
    };
    let block = f
        .builder
        .unwrap()
        .finish(f.out, Some(Span(f.open_span_start, span_end)));
    stack.last_mut().unwrap().out.push(block);
    strip_seq_pushed
}

/// The outcome of classifying ONE line (`dispatch_md_line`): either advance to line
/// `Next(ni)`, or recognize a container opener (`Open`) whose body is `[i+1, close)` and
/// whose closer is line `close`. `Open` defers the body handling to the driver:
/// `parse_md_streaming` pushes a stack frame for the body and keeps scanning the same
/// line array (no recursion on the body). (The dispatch helper never flushes the
/// paragraph for `Open` — the driver does, just before pushing the frame.)
///
/// `indent_strip` = the leading-ws count of the VIEWED first body line (0 for the bare
/// `#+BEGIN_X` form; first-body-line leading ws for re-bulleted bodies). The main loop
/// adds it to the parent's `strip` to get `child_strip`. `span_start` = byte offset of
/// the block's span start (line_start for the bare form; content_off for re-bulleted).
enum Step {
    Next(usize),
    Open {
        close: usize,
        builder: Builder,
        indent_strip: usize,
        span_start: usize,
    },
    /// A `>`-frame body line whose de-`>`'d view opens a construct that can't be classified
    /// copy-free against the global raw-input indexes/scanners (fenced code / `#+BEGIN_X` callout /
    /// LaTeX env / block hiccup / directive with raw eol-swallow) or needs a raw-input multi-line
    /// builder (table / list / def-list). The driver reparses the frame's REMAINING body `[i, end)`
    /// — prefixed by any pending copy-free paragraph so a degraded construct coalesces / a real
    /// block trims its preceding Break — ONCE via `reparse_block_content`, then jumps to `end`.
    GtFallback,
}

struct MdHtmlCommentScan {
    no_close_from: usize,
}

impl MdHtmlCommentScan {
    fn new() -> Self {
        Self {
            no_close_from: usize::MAX,
        }
    }

    fn has_no_close_from(&self, from: usize) -> bool {
        self.no_close_from <= from
    }

    fn record_no_close_from(&mut self, from: usize) {
        self.no_close_from = self.no_close_from.min(from);
    }
}

/// One open container on the streaming driver's explicit stack. Every re-dispatched
/// `#+BEGIN_X` callout body (Quote/Custom) — clean-window (indent-0 body) or strip-view
/// (indented body, `remap_spans = true`) — lives here as a heap `Frame`. `in_quote` marks
/// the "in block content" context; `in_item` marks list-item content.
struct Frame {
    hi: usize,      // EXCLUSIVE closer line index; line `hi` is the closer.
    in_quote: bool, // is THIS an in-block-content body (`>`-quote OR `#+BEGIN_X`
    // callout)? (suppresses heading/bullet/property/footnote/
    // drawer, trims para breaks before blocks — mldoc
    // `block_content_parsers`).
    in_item: bool, // is THIS a markdown list-item content body? (mldoc's
    // `list_content_parsers`: the in-block-content grammar
    // MINUS Lists AND — at the document level — Directive. So
    // it suppresses everything `in_quote` does, PLUS list/
    // def-list, PLUS Directive unless ALSO inside a quote.)
    out: Vec<Block>,              // children of THIS body.
    para: Option<(usize, usize)>, // the open paragraph byte-window for THIS body.
    // In a `remap_spans` (re-bulleted / strip>0) frame the paragraph's raw byte-window keeps
    // the per-line indent (only the first line is de-indented). Instead we accumulate the
    // VIEWED (`line_text`) line texts joined with `\n`, which normalizes the cumulative
    // indent (via `strip`). Active iff a paragraph is open in a remap_spans frame (clean
    // frames keep `para`'s `(start,end)` fast path).
    para_buf: Option<String>,
    para_map: OriginMap,
    builder: Option<Builder>, // the opener → emitted on pop (None for the root).
    open_span_start: usize,   // byte offset of the opener line start (for the span).
    strip: usize, // cumulative de-indent applied to every body-line view (0 = root/clean).
    strip_seq_pushed: bool, // this hard frame pushed a positive increment into the strip tree.
    remap_spans: bool, // body was transformed (strip>0 / quote peel) → remap inline spans on pop.
    // A-md `>`-blockquote container frame (`gt_level == 0` for the root / `#+BEGIN_X` callout
    // frames). `gt_level` = the cumulative `>`-peel applied to CONTINUATION lines (composed on top
    // of the indent `strip`). The per-line `scan_gt_prefix` walk decides close/open/content for the
    // WHOLE `>`-stack in one pass — no per-frame re-peel, no opener re-dispatch (so `property` runs
    // once, not per level). `open_line` is the opener line index (kept for the pop invariant).
    // `remap_spans` is always true for a `>`-frame. Frame no longer borrows input (the deleted
    // `opener_content` field held the only `&'a str`) ⇒ no lifetime parameter.
    gt_level: usize,
    gt_absorb_blank: bool,
    open_line: usize,
    md_html_comment_scan: MdHtmlCommentScan,
}

/// The shared precompute over the whole input (O(n), built ONCE): the `#+END_<name>`
/// closer trie, the `:END:` drawer-closer index, the whole-line fence-marker index, and the
/// block-hiccup `[:`…`]` balance (`hiccup_close`). Both drivers query the first three with a
/// `closer < hi` bound (the streaming driver) — at the top level `hi == lines.len()` so the bound
/// is a no-op, identical to legacy.
fn build_indexes(lines: &[Line], input: &str) -> (EndTrie, Vec<usize>, Vec<usize>, Vec<usize>) {
    // Callout closer index: a trie of `#+END_<name>` line names (see `EndTrie`). A `#+BEGIN_X`
    // opener finds its closer by an O(|X|) trie walk (mldoc's prefix match: `#+END_QUOTEX` closes
    // `QUOTE`), absent ⇒ O(1) — no EOF re-scan, no absence memo. O(n) build / O(n) total, where
    // mldoc's own `take_until` is O(n²) on unclosed-opener runs. Drawers/fences keep their indexes.
    let mut end_trie = EndTrie::new();
    let mut drawer_end_idxs: Vec<usize> = Vec::new(); // `:END:` lines (drawer closers)
                                                      // ALL whole-line fence markers (` ``` `/`~~~`), ascending — mldoc closes a fence at the first
                                                      // later 3+ run of EITHER char (length/info-agnostic), so closing is char-AGNOSTIC: one list.
    let mut fence_lines: Vec<usize> = Vec::new();
    for (idx, l) in lines.iter().enumerate() {
        crate::metrics::scan_work(1);
        let t = ocaml_trim(l.text);
        if t.get(..6).is_some_and(|p| p.eq_ignore_ascii_case("#+END_")) {
            end_trie.insert(&t[6..], idx);
        }
        if ocaml_trim(l.text).eq_ignore_ascii_case(":END:") {
            drawer_end_idxs.push(idx);
        }
        if fence_closer_marker(l.text).is_some() {
            fence_lines.push(idx);
        }
    }
    // B: the block-hiccup `[:`…`]` balance, precomputed ONCE (position-indexed `close[opener-`[`]`
    // = index-just-past the matching `]`, else `usize::MAX`) — the SAME string-aware `[:`-nested
    // scanner the inline path already uses (`build_hiccup_close`, byte-exact to `parse_hiccup`). The
    // block-hiccup dispatch then does an O(1) array lookup + a `close <= body_end` clamp, instead of
    // a per-opener `parse_hiccup` re-scan to `body_end` (the O(n²) on an unbalanced `[:`-run). Only
    // built when the input actually has a `[:` (else an empty `Vec` — the `.get` lookup falls to MAX).
    crate::metrics::scan_work(input.len());
    let hiccup_close = if input.contains("[:") {
        crate::inline::build_hiccup_close(input)
    } else {
        Vec::new()
    };
    (end_trie, drawer_end_idxs, fence_lines, hiccup_close)
}

/// The md block driver: ONE left-to-right pass over an explicit container-frame stack. Each input
/// line is classified ONCE (`dispatch_md_line`); a callout body is a contiguous line *window*
/// pushed as a `Frame` (`Step::Open`) rather than copied + re-lexed (the old recurse-on-body, the
/// removed source of O(n²) + stack-overflow). Correctness: every closer-search in `dispatch_md_line`
/// is bounded by the frame's `hi`/`body_end`, so a closer/`\end{}`/`]`/run-line belongs to THIS
/// body, never the enclosing one. O(n) time, O(depth) HEAP — no native recursion, no depth cap.
/// `root_in_quote = false` at the document level; `true` when re-dispatching a `>`-blockquote
/// body (F1: the body is parsed with the full block grammar MINUS heading/bullet/property/
/// footnote/drawer, and a paragraph's trailing Break is trimmed before a following block).
fn parse_md_streaming<'a>(
    input: &'a str,
    root_in_quote: bool,
    root_in_item: bool,
    origin: Option<&OriginMap>,
    source_body: &str,
) -> Vec<Block> {
    let mut lines = split_lines(input);
    // scan-owner: (b) monotone block cursor + frame owner — Markdown driver document-level reverse bracket probe
    crate::metrics::scan_work(input.len());
    let last_rbracket = input.rfind(']');
    let (end_trie, drawer_end_idxs, fence_lines, hiccup_close) = build_indexes(&lines, input);
    let n = lines.len();

    // Root frame spans the whole input; its `out`/`para` are the document's. Non-root frames
    // are callout bodies, popped (and emitted via `builder.finish`) when `i` reaches their `hi`.
    let mut stack: Vec<Frame> = vec![Frame {
        hi: n,
        in_quote: root_in_quote,
        in_item: root_in_item,
        out: Vec::new(),
        para: None,
        para_buf: None,
        para_map: OriginMap::new(),
        builder: None,
        open_span_start: 0,
        strip: 0,
        strip_seq_pushed: false,
        remap_spans: false,
        gt_level: 0,
        gt_absorb_blank: false,
        open_line: 0,
        md_html_comment_scan: MdHtmlCommentScan::new(),
    }];
    let mut fence_cursor: usize = 0; // monotone & shared across the whole pass (`i` is monotone).
    let mut drawer_cursor: usize = 0; // ditto, for `:END:` lookups (find_drawer_end).
    let mut raw_html_scan = RawHtmlScan::new(); // same discipline for failed known-tag raw HTML.
    let mut strip_seq = StripSeqTree::new();
    let mut origin_cursor = OriginCursor::new(); // one cursor for this parse pass's parent OriginMap.
                                                 // The list-collapse memo (mldoc's recursive list-parser failure bubble): when a list item's
                                                 // deeper continuation is an unparseable list-item shape, the list collapses; `collapse_floor`
                                                 // marks the trigger line so the collapsed region is NOT re-scanned as a list (linearity). One
                                                 // per streaming pass, shared across frames — `i` is monotone, so a past floor never leaks
                                                 // into a later body. See `collect_list_md` / `collapse_resume`.
    let mut collapse_floor: usize = 0;
    // F4/M3: set by an empty heading/bullet marker to the marker line's END offset (the boundary
    // between the marker's trailing-ws `" \n"` and any following blank lines). Consumed by the
    // NEXT line's dispatch: a drop-trigger block drops the marker portion (keeping intervening
    // blank breaks as their own paragraph — M3), a truly-empty line carries the flag forward, and
    // any non-empty line clears it (the marker ws is then kept).
    let mut ws_drop: Option<usize> = None;
    let mut offs: Vec<usize> = Vec::new(); // reused `>`-prefix offset scratch (scan_gt_prefix)
    let mut i = 0;

    loop {
        // scan-owner: (b) monotone block cursor + frame owner — Markdown streaming line/frame loop
        crate::metrics::scan_work(1);
        // --- Phase 1: close at the HARD bound. Any frame with `hi <= i` closes: a HARD frame (root
        // / `#+BEGIN_X` callout, `gt_level==0`) CONSUMES its `#+END_` closer (`i+=1`) and swallows
        // following blanks (F6); a `>`-frame that lazily continued up to the enclosing closer closes
        // WITHOUT consuming. (A `>`-frame's DYNAMIC continuation-close, at `i < hi`, is phase 2a —
        // so phase 1 never needs `offs`, and after it every open frame has `hi > i`.)
        // scan-owner: (b) monotone block cursor + frame owner — Markdown frame close stack walk
        while stack.len() > 1 && stack.last().unwrap().hi <= i {
            crate::metrics::scan_work(1);
            let consume = stack.last().unwrap().gt_level == 0;
            if close_top(
                &mut stack,
                &lines,
                input,
                i,
                consume,
                origin,
                source_body,
                &mut origin_cursor,
            ) {
                strip_seq.pop_positive();
            }
            if consume {
                i += 1; // CONSUME the closer line.
                        // mldoc ends a `#+BEGIN_X` callout with `<* optional eols` (F6): swallow following
                        // blank lines. Bounded by the parent's `hi`; whitespace-only lines are NOT eols.
                let top_hi = stack.last().unwrap().hi;
                // scan-owner: (b) monotone block cursor + frame owner — Markdown callout trailing blank swallow
                while i < top_hi && lines[i].text.is_empty() {
                    crate::metrics::scan_work(1);
                    i += 1;
                }
            }
        }
        if i >= n {
            break;
        }

        // mldoc's `lines_while` parses an explicit empty quote line (`>`/`>>` with eol) as an item
        // that consumes its own eol, then the item's trailing `<* optional eol` may absorb ONE
        // following truly-blank line. The absorbed line is control input, not quote body content.
        if stack
            .last()
            .is_some_and(|f| f.gt_level > 0 && f.gt_absorb_blank)
        {
            if lines[i].text.is_empty() {
                stack.last_mut().unwrap().gt_absorb_blank = false;
                i += 1;
                continue;
            }
            stack.last_mut().unwrap().gt_absorb_blank = false;
        }

        // --- Phase 2: the single `>`-container prefix consume. `strip` is the enclosing hard frame's
        // indent (shared by every `>`-frame above it); `line2` the de-indented line. Run the walk iff
        // there are open `>`-frames OR the line might open one; a plain non-`>` line at a hard frame
        // skips to a normal dispatch (`view = None`).
        let strip = stack.last().unwrap().strip;
        let strip_ctx = StripCtx::new(strip, &strip_seq);
        let line2 = line_text(&lines, i, strip_ctx);
        let scanned =
            stack.last().unwrap().gt_level > 0 || mldoc_trim_spaces_start(line2).starts_with('>');

        let (dispatch_view, gt_level_disp, gt_absorb_eligible): (Option<&str>, usize, bool) =
            if scanned {
                let g = scan_gt_prefix(line2, &mut offs); // ONE `>`-prefix walk; charges scan_work once

                // Phase 2a: close `>`-frames whose continuation view is `None` (all `i < hi` now ⇒ no
                // `i`-advance). O(1) per pop via `md_quote_cont_line_slice` on the pre-scanned `offs[·]`
                // slice.
                let mut gt_closed = false;
                while stack.len() > 1 && stack.last().unwrap().gt_level > 0 {
                    crate::metrics::scan_work(1);
                    let l = stack.last().unwrap().gt_level;
                    if md_quote_cont_line_slice(
                        &line2[offs[(l - 1).min(g)]..],
                        line_has_eol(&lines[i]),
                    )
                    .is_some()
                    {
                        break;
                    }
                    let pushed_strip = close_top(
                        &mut stack,
                        &lines,
                        input,
                        i,
                        false,
                        origin,
                        source_body,
                        &mut origin_cursor,
                    );
                    debug_assert!(!pushed_strip);
                    gt_closed = true;
                }

                // F6 (md) blank-swallow — org's `absorb` reproduced via md's F6 (the P3c `m3-s09`
                // behavior): when a `>`-frame closed, `md_blockquote = … <* optional eols` swallows the
                // trailing blank(s) AFTER the whole quote nest — raw-empty OR a surviving `>`-frame's
                // `>`-blank continuation (`"> "` views to `""` but is NOT raw-empty). Swallow, then
                // RE-PROCESS from phase 1 (don't dispatch the swallowed blank). Done in the single
                // iteration so an inner close can't advance `i` past the blank and make an outer frame
                // absorb what follows.
                if gt_closed {
                    let (top_hi, top_gt, top_strip) = {
                        let t = stack.last().unwrap();
                        (t.hi, t.gt_level, t.strip)
                    };
                    let top_strip_ctx = StripCtx::new(top_strip, &strip_seq);
                    let before = i;
                    while i < top_hi
                        && (lines[i].text.is_empty()
                            || (top_gt > 0
                                && gt_cont_line_view(&lines[i], top_strip_ctx, top_gt) == Some("")))
                    {
                        crate::metrics::scan_work(1);
                        i += 1;
                    }
                    if i != before {
                        continue;
                    }
                }

                let h = stack.last().unwrap().gt_level;

                // mldoc precedence: the top-level ladder tries `property` (step 8) BEFORE the blockquote
                // (step 10), so a `>`-run IMMEDIATELY followed by a valid `key::` (`>>>>key:: val`, NO
                // space) is a Property_Drawer, not a quote — but ONLY where property is enabled (`h == 0`
                // AND the hard frame is NOT block-content: property is suppressed inside a callout / list
                // item / `>`-frame, where the `>`-run opens a quote as usual). Bail to the plain dispatch
                // (`view = None`) so the ladder's step 8 makes it a property. (Bullet-lazy `- >>>>key::`
                // rewrites its line and re-enters here, landing on the same property/quote decision.)
                let is_property = h == 0 && {
                    let top = stack.last().unwrap();
                    !(top.in_quote || top.in_item) && property(line2).is_some()
                };
                if is_property {
                    (None, 0, false)
                } else {
                    // Phase 2b: open new `>`-frames. `cur` starts at the surviving top's level-`H` view
                    // (`H == 0` ⇒ the hard frame ⇒ the whole de-indented line). `md_quote_first_slice`
                    // peels ≤2 `>` per step (opener-2; the ⌈N/2⌉ + reject-on-first-line rules live INSIDE
                    // it), advancing the slice — no re-dispatch, O(1) per opened frame. Flush the parent
                    // (+F4/M3 marker ws-drop) ONCE, before the nested-quote chain.
                    let mut cur = if h == 0 {
                        line2
                    } else {
                        md_quote_cont_line_slice(
                            &line2[offs[(h - 1).min(g)]..],
                            line_has_eol(&lines[i]),
                        )
                        .unwrap_or("")
                    };
                    let mut opened_any = false;
                    let mut opened_count = 0usize;
                    // scan-owner: (b) monotone block cursor + frame owner — Markdown quote-frame open chain
                    while let Some(inner) =
                        md_quote_first_slice(cur, line_has_eol(&lines[i]) || h > 0 || opened_any)
                    {
                        crate::metrics::scan_work(1);
                        let (p_hi, p_strip, p_gt) = {
                            let top = stack.last_mut().unwrap();
                            if !opened_any {
                                // F4/M3: drop the empty heading/bullet marker's ws-para (keeping
                                // intervening blank breaks), then flush the parent's para (`between_eols`).
                                drop_marker_ws(&mut top.para, ws_drop.take(), input);
                                let trim = top.in_quote || top.in_item;
                                flush_para(
                                    &mut top.out,
                                    &mut top.para,
                                    &mut top.para_buf,
                                    &mut top.para_map,
                                    input,
                                    trim,
                                    origin,
                                    source_body,
                                    &mut origin_cursor,
                                );
                                opened_any = true;
                            }
                            (top.hi, top.strip, top.gt_level)
                        };
                        stack.push(Frame {
                            hi: p_hi, // inherit the enclosing hard bound (can't cross a callout closer)
                            in_quote: true,
                            in_item: false,
                            out: Vec::new(),
                            para: None,
                            para_buf: None,
                            para_map: OriginMap::new(),
                            builder: Some(Builder::Quote),
                            open_span_start: lines[i].start,
                            strip: p_strip, // inherit the ancestor indent strip
                            strip_seq_pushed: false,
                            remap_spans: true, // a `>`-body is transformed ⇒ remap inline spans on pop
                            gt_level: p_gt + 1,
                            gt_absorb_blank: false,
                            open_line: i,
                            md_html_comment_scan: MdHtmlCommentScan::new(),
                        });
                        opened_count += 1;
                        cur = inner;
                    }
                    let absorb_eligible =
                        (opened_count == 0 && h > 0) || (opened_count == 1 && h == 0);
                    (Some(cur), stack.last().unwrap().gt_level, absorb_eligible)
                }
            } else {
                (None, 0, false)
            };

        // Phase 2c: dispatch the (final) view ONCE, at the deepest level — so `property` etc. run
        // ONCE, not per re-dispatch (md bug 1a gone). `dispatch_view` is the `>`-view for a `>`-line
        // (dispatch's quote-step is deleted — opening is phase 2b) / `None` for a plain line
        // (⇒ `line_text`). A `>`-frame dispatch returns Next / GtFallback; a hard-frame line may
        // return Open (`#+BEGIN_X` callout), or the bullet-lazy `- > …` rewrites line `i` to its
        // `>`-content and returns Next(i) so phase 2 opens the quote on the RE-PROCESS.
        let step = {
            let top = stack.last_mut().unwrap();
            let hi = top.hi;
            let in_quote = top.in_quote;
            let in_item = top.in_item;
            let remap_spans = top.remap_spans;
            let md_html_comment_scan = &mut top.md_html_comment_scan;
            dispatch_md_line(
                i,
                &mut lines,
                &mut top.out,
                &mut top.para,
                &mut top.para_buf,
                &mut top.para_map,
                &mut origin_cursor,
                in_quote,
                in_item,
                &mut ws_drop,
                &mut collapse_floor,
                hi,
                &end_trie,
                &drawer_end_idxs,
                &fence_lines,
                &mut fence_cursor,
                &mut drawer_cursor,
                &mut raw_html_scan,
                md_html_comment_scan,
                last_rbracket,
                &hiccup_close,
                input,
                origin,
                source_body,
                strip_ctx,
                remap_spans,
                gt_level_disp,
                dispatch_view,
            )
        };
        if gt_level_disp > 0 {
            stack.last_mut().unwrap().gt_absorb_blank =
                gt_absorb_eligible && dispatch_view == Some("") && line_has_eol(&lines[i]);
        }
        match step {
            Step::Next(ni) => i = ni,
            Step::Open {
                close,
                builder,
                indent_strip,
                span_start,
            } => {
                // A `#+BEGIN_X` callout body — the SAME in-block-content grammar as a `>`-quote body
                // (`in_quote = true`); clean-window (spans global) or strip-view (indent>0 ⇒ remap).
                // Callouts only open at `gt_level==0` (inside a `>`-frame they are a §3 tell).
                let top_strip = stack.last().unwrap().strip;
                {
                    let top = stack.last_mut().unwrap();
                    let pq = top.in_quote;
                    flush_para(
                        &mut top.out,
                        &mut top.para,
                        &mut top.para_buf,
                        &mut top.para_map,
                        input,
                        pq,
                        origin,
                        source_body,
                        &mut origin_cursor,
                    );
                }
                let child_strip = top_strip + indent_strip;
                let strip_seq_pushed = strip_seq.push(indent_strip);
                let remap_spans = child_strip > 0;
                stack.push(Frame {
                    hi: close,
                    in_quote: true,
                    in_item: false, // a `#+BEGIN_X` callout body is in-block-content, NOT list-item content
                    out: Vec::new(),
                    para: None,
                    para_buf: None,
                    para_map: OriginMap::new(),
                    builder: Some(builder),
                    open_span_start: span_start,
                    strip: child_strip,
                    strip_seq_pushed,
                    remap_spans,
                    gt_level: 0,
                    gt_absorb_blank: false,
                    open_line: 0,
                    md_html_comment_scan: MdHtmlCommentScan::new(),
                });
                i += 1;
            }
            Step::GtFallback => {
                // §3 (md): the top `>`-frame's content (`cur`) opens a construct that can't be
                // classified copy-free. Reparse `[i, end)` de-`>`'d ONCE via `reparse_block_content`,
                // PREFIXED by the pending copy-free paragraph. Line `i`'s view is exactly `cur`.
                let (p_hi, p_gt) = {
                    let t = stack.last().unwrap();
                    (t.hi, t.gt_level)
                };
                let (mut de_gt, mut de_gt_map) = {
                    let top = stack.last_mut().unwrap();
                    top.para = None;
                    (
                        top.para_buf.take().unwrap_or_default(),
                        std::mem::take(&mut top.para_map),
                    )
                };
                append_view_with_origin(
                    &mut de_gt,
                    &mut de_gt_map,
                    &mut origin_cursor,
                    input,
                    origin,
                    dispatch_view.unwrap_or(""),
                );
                append_line_joiner(
                    &mut de_gt,
                    &mut de_gt_map,
                    &mut origin_cursor,
                    &lines,
                    i,
                    origin,
                );
                let mut end = i + 1;
                while end < p_hi {
                    crate::metrics::scan_work(1);
                    match gt_cont_line_view(&lines[end], strip_ctx, p_gt) {
                        Some(v) => {
                            append_view_with_origin(
                                &mut de_gt,
                                &mut de_gt_map,
                                &mut origin_cursor,
                                input,
                                origin,
                                v,
                            );
                            append_line_joiner(
                                &mut de_gt,
                                &mut de_gt_map,
                                &mut origin_cursor,
                                &lines,
                                end,
                                origin,
                            );
                            end += 1;
                        }
                        None => break,
                    }
                }
                let children = reparse_block_content(&de_gt, &de_gt_map, source_body);
                stack.last_mut().unwrap().out.extend(children);
                i = end; // the frame closes next iteration (i == end ⇒ continuation `None` or `hi`)
            }
        }
    }

    // Only the root remains (all callout bodies closed before EOF); flush its paragraph.
    let mut root = stack.pop().unwrap();
    flush_para(
        &mut root.out,
        &mut root.para,
        &mut root.para_buf,
        &mut root.para_map,
        input,
        false,
        origin,
        source_body,
        &mut origin_cursor,
    );
    root.out
}

/// Classify ONE md line `i` in the body bounded by `hi` (EXCLUSIVE closer line index), writing
/// any completed block into `out` / accumulating into `para`, and return a `Step`. This is the
/// single per-line dispatch ladder used by the streaming driver (which pushes a frame on `Open`).
/// The whole streaming-correctness story lives here: every forward closer-search
/// is bounded by `hi` / `body_end`, so a closer/`\end{}`/`]`/run-line BELONGS to this body and
/// never the enclosing one. At the top level `hi == lines.len()` (and `body_end == input.len()`),
/// so all bounds are no-ops and the behavior is identical to the pre-refactor inline ladder.
#[allow(clippy::too_many_arguments)]
fn dispatch_md_line<'a>(
    i: usize,
    lines: &mut [Line<'a>],
    out: &mut Vec<Block>,
    para: &mut Option<(usize, usize)>,
    para_buf: &mut Option<String>,
    para_map: &mut OriginMap,
    origin_cursor: &mut OriginCursor,
    in_quote: bool,
    in_item: bool,
    ws_drop: &mut Option<usize>,
    collapse_floor: &mut usize,
    hi: usize,
    end_trie: &EndTrie,
    drawer_end_idxs: &[usize],
    fence_lines: &[usize],
    fence_cursor: &mut usize,
    drawer_cursor: &mut usize,
    raw_html_scan: &mut RawHtmlScan,
    md_html_comment_scan: &mut MdHtmlCommentScan,
    last_rbracket: Option<usize>,
    hiccup_close: &[usize], // B: precomputed block-hiccup `[:`…`]` balance (position-indexed)
    input: &'a str,
    origin: Option<&OriginMap>,
    source_body: &str,
    strip_ctx: StripCtx<'_>,
    remap_spans: bool,
    // A-md: `gt_level` is the FINAL `>`-depth the driver's prefix consume settled this line at
    // (0 for a hard-frame / plain line — behavior identical to before; `> 0` for a `>`-frame). `view`
    // is the pre-computed view the driver already de-`>`'d (`cur`) — `None` only for a plain line,
    // where `t` falls back to `line_text`. The dispatch NO LONGER opens quotes (the prefix consume
    // did) — its former step-10 is deleted; a `>`-line reaches here only for its leaf/blank/§3-tell.
    gt_level: usize,
    view: Option<&'a str>,
) -> Step {
    // Copy the line's fields out (a `&'a str` + two `usize`s, none borrowing the `lines`
    // slice) so the block-hiccup remainder split (step 11d') can REWRITE `lines[ri]` in place.
    // `t` is the line's VIEW: the driver's pre-de-`>`'d `view` (`>`-frame or `>`-line at the root),
    // else the strip-viewed `line_text` (plain line). `line_content_end_orig` uses the original text
    // length so `parse_latex_env`'s `line_end` bound is correct (hard frames only — a `>`-frame
    // routes latex to the §3 fallback before `parse_latex_env` is reached).
    let t = match view {
        Some(v) => v,
        None => line_text(lines, i, strip_ctx),
    };
    let line_start = lines[i].start;
    let line_end = lines[i].end;
    let line_content_end_orig = line_start + lines[i].text.len();
    // "in block content" = a `>`-quote / `#+BEGIN_X` callout body (`in_quote`) OR a markdown
    // list-item content body (`in_item`). Both trim a paragraph's trailing Break before a
    // following block and suppress heading/bullet/property/footnote/drawer (mldoc's
    // `block_content_parsers` / `list_content_parsers` omit those leaf parsers). F1/M-item.
    let in_block_content = in_quote || in_item;
    let trim = in_block_content;
    // F4/M3: read + clear the empty-marker ws-drop flag (the marker line's END offset) set by a
    // PREVIOUS line. A drop-trigger block (fence/callout/hr/table/`>`-quote/`$$`/raw-html) drops
    // the marker's `" \n"` portion (keeping intervening blank breaks — M3); a truly-empty line
    // re-arms it below (step 12); any other line leaves it cleared (marker ws kept).
    let was_ws_drop = ws_drop.take();
    // Byte offset where THIS body ends (the closer line's start, or EOF at the root). Used to
    // CLAMP the to-end-of-input forward-scanners (`parse_latex_env`, `parse_hiccup`).
    let body_end = if hi < lines.len() {
        lines[hi].start
    } else {
        input.len()
    };

    // P3c §3: inside a `>`-frame, a de-`>`'d view opening a construct whose recognition needs the
    // literal `>`s stripped from what the GLOBAL raw-input indexes/scanners see — fenced code /
    // `#+BEGIN_X` callout (`fence_lines`/`EndTrie` never record a `>`-prefixed closer), a LaTeX env
    // / block hiccup (`parse_latex_env`/`parse_hiccup` scan raw bytes), a directive (its `<* eols`
    // swallow reads raw lines and would cross the `>`-run boundary), or a raw-input multi-line
    // BUILDER (table cells / list / def-list read raw `input`) — cannot be handled copy-free. Hand
    // the frame's remaining body to the bounded de-`>`'d reparse (`Step::GtFallback`). The
    // single-line leaves (`$$`/raw-html/hr), paragraphs, and NESTED `>`-quotes stay copy-free below,
    // so a pure-quote staircase never reaches here. (Over-routing is only a perf cost — the fallback
    // runs the identical ladder — so these tells may be conservative.)
    // scan-owner: (b) monotone block cursor + frame owner — Markdown gt-frame fallback tell probes
    if gt_level > 0
        && (fence_marker(t).is_some()
            || callout_begin(t).is_some()
            || crate::org::directive(t).is_some()
            || mldoc_trim_spaces_start(t).starts_with("\\begin{")
            || mldoc_trim_spaces_start(t).starts_with("[:")
            || displayed_math_opener(t).is_some()
            || raw_html_block_start(t)
            || md_table_line(t, line_has_nl(input, &lines[i]))
            || md_marker(t).is_some()
            || (!mldoc_trim_spaces_start(t).is_empty()
                && i + 1 < hi
                && gt_cont_line_view(&lines[i + 1], strip_ctx, gt_level)
                    .is_some_and(is_def_opener)))
    {
        return Step::GtFallback;
    }

    // 1. fenced code (Src) — ON-DEMAND, context-aware. A fence-marker line the loop REACHES is
    // an opener at THIS level. Its closer = the first whole-line fence marker after it of EITHER
    // char (`find_matching_fence`). The closer must lie inside THIS body (`< hi`); a match `>= hi`
    // belongs to an enclosing body, so the fence here is unclosed → fall through to paragraph.
    if let Some((_c, mend)) = fence_marker(t) {
        if let Some(close) = find_matching_fence(fence_lines, fence_cursor, i) {
            if close < hi {
                drop_marker_ws(para, was_ws_drop, input); // F4/M3: drop marker `" \n"`, keep blanks.
                flush_para(
                    out,
                    para,
                    para_buf,
                    para_map,
                    input,
                    trim,
                    origin,
                    source_body,
                    origin_cursor,
                );
                let lang = fence_lang(&t[mend..]);
                let code = if close > i + 1 {
                    let body = &input[lines[i + 1].start..lines[close - 1].end];
                    crate::metrics::scan_work(body.len());
                    body.to_string()
                } else {
                    String::new()
                };
                // mldoc's Src swallows trailing blank lines (so they don't become a leading
                // break on the following paragraph). Bounded by `hi` (the closer is non-blank).
                let mut ni = close + 1;
                let mut end = lines[close].end;
                // scan-owner: (b) monotone block cursor + frame owner — Markdown fence trailing blank swallow
                while ni < hi && lines[ni].text.is_empty() {
                    crate::metrics::scan_work(1);
                    end = lines[ni].end;
                    ni += 1;
                }
                out.push(Block::Src {
                    lang,
                    code,
                    span: Some(Span(line_start, end)),
                    literal: None,
                });
                return Step::Next(ni);
            }
            // closer is outside this body → unclosed here → fall through.
        }
        // unclosed fence → fall through (treat as paragraph text).
    }

    // 2. callout #+BEGIN_X … #+END_X → an Open container (the driver handles the body). The
    // closer must lie inside THIS body (`< hi`); otherwise it belongs to an enclosing callout →
    // this `#+BEGIN_X` is unclosed here → fall through to paragraph.
    if let Some(name) = callout_begin(t) {
        if let Some(close) = end_trie.find(&name, i) {
            if close < hi {
                drop_marker_ws(para, was_ws_drop, input); // F4/M3: drop marker `" \n"`, keep blanks.
                                                          // B: SRC/EXAMPLE/EXPORT/COMMENT are body blocks consumed in place — NOT re-dispatched
                                                          // containers. mldoc's markdown block parser (block0.ml, shared with org) maps
                                                          // `#+BEGIN_SRC`→Src{lang, code} and `#+BEGIN_EXAMPLE`→Example{code}, with the
                                                          // body indent-cleared (`block_code_texts`) and the lang the first token after
                                                          // the name (`begin_lang`) — MIRRORING org.rs exactly. EXPORT keeps the export
                                                          // backend/options and COMMENT keeps opaque content. Trailing truly-empty lines
                                                          // are swallowed (mldoc `<* optional eols`, like the fence handler), so a
                                                          // following paragraph gets no leading Break.
                if raw_callout_block_name(&name) {
                    flush_para(
                        out,
                        para,
                        para_buf,
                        para_map,
                        input,
                        trim,
                        origin,
                        source_body,
                        origin_cursor,
                    );
                    let (block, ni) =
                        raw_callout_block(&name, t, lines, i, close, hi, line_start, strip_ctx);
                    out.push(block);
                    return Step::Next(ni);
                }
                let indent_strip = if close > i + 1 {
                    first_body_indent(line_text(lines, i + 1, strip_ctx))
                } else {
                    0
                };
                return Step::Open {
                    close,
                    builder: callout_builder(&name),
                    indent_strip,
                    span_start: line_start,
                };
            }
            // closer is outside this body → fall through.
        }
        // no matching END → fall through (treat as paragraph text).
    }

    // 2c. standalone directive `#+KEY: value` (KEY non-empty, not `BEGIN_…`). The md driver had
    // NO standalone-directive parser, so a bare `#+TITLE: x` was mis-classified as a Paragraph
    // whose `#+name` became a phantom `+name` page-tag. mldoc — and lsdoc's OWN org driver —
    // parse it as a `Block::Directive{name, value}` with a RAW value (no inline parse, no ref
    // walk), identically in BOTH formats. So we MIRROR the org classifier byte-for-byte by reusing
    // `crate::org::directive` (leading-ws tolerant key, value LEFT-trimmed only, `BEGIN_…`
    // excluded). NOT gated on `in_quote`: Directive IS in mldoc's `block_content_parsers`, so it
    // fires inside a `>`-quote / `#+BEGIN_X` body too (org gates only `in_item`, never the quote
    // body). Placed AFTER the `#+BEGIN_X` callout opener (so block markers aren't swallowed: a
    // `#+BEGIN_…` is rejected by `directive`'s `BEGIN_` guard, and a colon-free `#+END_X` has no
    // `:` so it stays a paragraph — matching mldoc). mldoc `Directive.parse` = `… <* optional
    // eols`, swallowing following truly-empty lines (the md mirror of org's `*absorb = true`; the
    // span extends over them). A directive is ALSO a drop-trigger block: an empty heading/bullet
    // marker's trailing-ws paragraph is dropped before it (F4/M3, e.g. `## \n#+a: 1`).
    // Suppressed ONLY in DOCUMENT-level list-item content (`in_item && !in_quote`): mldoc's
    // top-level `list_content_parsers` (mldoc_parser.ml) OMITS Directive — so a folded
    // `#+TITLE: x` stays paragraph text with a `#+name` inline tag — whereas inside a `>`-quote /
    // callout the WITH-Directive `list_content_parsers` (block0.ml) keeps it (verified vs oracle).
    if let Some((name, value)) = crate::org::directive(t).filter(|_| in_quote || !in_item) {
        drop_marker_ws(para, was_ws_drop, input); // F4/M3: drop the marker `" \n"`, keep blanks.
        flush_para(
            out,
            para,
            para_buf,
            para_map,
            input,
            trim,
            origin,
            source_body,
            origin_cursor,
        );
        let mut ni = i + 1;
        let mut end = line_end;
        while ni < hi && lines[ni].text.is_empty() {
            crate::metrics::scan_work(1);
            end = lines[ni].end;
            ni += 1;
        }
        out.push(Block::Directive {
            name,
            value,
            span: Some(Span(line_start, end)),
            line: None,
            key: None,
            value_span: None,
        });
        return Step::Next(ni);
    }

    // 1.5.7 blockquote content: an HR line MID-PARAGRAPH interrupts and emits directly (bypassing
    // the def-list's HR-as-term deferral), while at a FRESH position the def-list wins over both
    // HR and LaTeX env, exactly like the top-level ladder (pins q1/t5/t8/t10 mid-para vs t4/z1
    // fresh). The open-paragraph state (`para`) is the discriminator.
    if in_quote && !in_item && para.is_some() && is_hr(t) {
        drop_marker_ws(para, was_ws_drop, input);
        flush_para(
            out,
            para,
            para_buf,
            para_map,
            input,
            trim,
            origin,
            source_body,
            origin_cursor,
        );
        out.push(Block::Hr {
            span: Some(Span(line_start, line_end)),
        });
        return Step::Next(i + 1);
    }
    if in_quote
        && !in_item
        && !mldoc_trim_spaces_start(t).is_empty()
        && i + 1 < hi
        && is_def_opener(line_text(lines, i + 1, strip_ctx))
    {
        flush_para(
            out,
            para,
            para_buf,
            para_map,
            input,
            false,
            origin,
            source_body,
            origin_cursor,
        );
        let (items, ni) = build_def_list(
            lines,
            i,
            hi,
            input,
            origin,
            source_body,
            origin_cursor,
            strip_ctx,
        );
        out.push(Block::List {
            items,
            span: Some(Span(line_start, lines[ni - 1].end)),
        });
        return Step::Next(ni);
    }

    // 2b. LaTeX environment `\begin{X} … \end{X}` (mldoc Latex_env, before Block). CLAMP the
    // `\end{}` search to `&input[..body_end]` so an `\end{X}` outside this body is not captured
    // (verified load-bearing: `#+BEGIN_QUOTE\n\begin{eq}\n#+END_QUOTE\n\end{eq}`).
    // `line_content_end_orig` (set above from the original text length) keeps the closing-brace
    // search in-bounds even when `t` is a strip-view shorter than the original line.
    if let Some((name, content, consumed_end)) =
        crate::inline::parse_latex_env(&input[..body_end], line_start, line_content_end_orig)
    {
        // latex_env is the ONLY block_content construct that does NOT consume the preceding
        // eol (no `optional eols`/`between_eols`), so inside a `>`-quote body a paragraph KEEPS
        // its trailing Break before it, and the eol AFTER it becomes a `Paragraph_Sep` →
        // a Break-paragraph (mldoc's `Paragraph.sep`-last ordering). Never trim. F1.
        flush_para(
            out,
            para,
            para_buf,
            para_map,
            input,
            false,
            origin,
            source_body,
            origin_cursor,
        );
        let mut ni = i + 1;
        // scan-owner: (b) monotone block cursor + frame owner — Markdown LaTeX consumed-line mapping
        while ni < lines.len() && lines[ni].start < consumed_end {
            crate::metrics::scan_work(1);
            ni += 1;
        }
        // In a remap_spans frame `content` sliced from raw `input` keeps the per-line indent.
        // Re-run parse_latex_env over the VIEWED (de-indented) body window to get the correct
        // content; the STRUCTURE (name / consumed_end / ni) stays from the raw pass. O(n): each
        // body line belongs to exactly one leaf construct.
        let content = if remap_spans {
            let mut s = String::new();
            // scan-owner: (b) monotone block cursor + frame owner — Markdown remapped LaTeX body copy
            for k in i..ni {
                let view = line_text(lines, k, strip_ctx);
                crate::metrics::scan_work(view.len());
                s.push_str(view);
                crate::metrics::scan_work(1);
                s.push('\n');
            }
            let first_len = line_text(lines, i, strip_ctx).len();
            crate::inline::parse_latex_env(&s, 0, first_len)
                .map(|(_, c, _)| c)
                .unwrap_or(content)
        } else {
            content
        };
        out.push(Block::LatexEnv {
            name,
            content,
            span: Some(Span(line_start, consumed_end)),
        });
        // resume at the first line starting at/after consumed_end (always > i, and <= hi since
        // consumed_end <= body_end == lines[hi].start).
        if !in_item || in_quote {
            seed_latex_tail_para(
                lines,
                ni,
                body_end,
                consumed_end,
                para,
                para_buf,
                para_map,
                origin,
                origin_cursor,
                remap_spans,
            );
        }
        return Step::Next(ni);
    }

    // 3. heading. `level` = 1 + leading-ws (mldoc bumps level per leading
    // space/tab, uncapped); `size` = `#`-count. An empty heading whose line has
    // trailing whitespace splits into [heading, paragraph(trailing ws)].
    // (suppressed inside a `>`-blockquote body — mldoc `block_content_parsers` omits Heading,
    // so `# h` / a `-` bullet there stay paragraph text. F1.)
    if let Some((level, size, hend)) = heading_at(t).filter(|_| !in_block_content) {
        let (marker, priority, title) = split_markers(
            mldoc_trim_spaces_start(&t[hend..]),
            !line_has_eol(&lines[i]),
        );
        let title_off = line_start + (t.len() - title.len());
        if !title.is_empty()
            && md_heading_split_opener(
                title,
                input,
                title_off,
                i,
                hi,
                body_end,
                line_has_nl(input, &lines[i]),
                end_trie,
                drawer_end_idxs,
                drawer_cursor,
                fence_lines,
                fence_cursor,
                raw_html_scan,
            )
        {
            flush_para(
                out,
                para,
                para_buf,
                para_map,
                input,
                trim,
                origin,
                source_body,
                origin_cursor,
            );
            out.push(Block::Heading {
                level,
                size: Some(size),
                inline: vec![],
                marker,
                priority,
                htags: vec![],
                span: Some(Span(line_start, title_off)),
                head: None,
            });
            lines[i] = Line {
                start: title_off,
                end: line_end,
                text: title,
                no_strip: false,
            };
            return Step::Next(i);
        }
        flush_para(
            out,
            para,
            para_buf,
            para_map,
            input,
            trim,
            origin,
            source_body,
            origin_cursor,
        );
        let trail = mldoc_trim_spaces_end_len(t);
        if title.is_empty() && trail < t.len() {
            out.push(Block::Heading {
                level,
                size: Some(size),
                inline: vec![],
                marker,
                priority,
                htags: vec![],
                span: Some(Span(line_start, line_start + trail)),
                head: None,
            });
            *para = Some((line_start + trail, line_end));
            *ws_drop = Some(line_end); // F4/M3: marker line-end boundary; droppable before a block.
            return Step::Next(i + 1);
        }
        out.push(Block::Heading {
            level,
            size: Some(size),
            inline: stub_inline(title, crate::inline::ptr_base(title, input)),
            marker,
            priority,
            htags: vec![],
            span: Some(Span(line_start, line_end)),
            head: None,
        });
        return Step::Next(i + 1);
    }

    // 4. horizontal rule (before dash bullet / list). Markdown definition lists are tried before
    // HR in mldoc's Lists parser, so an HR-looking line defers only when the immediate next line is
    // a valid first definition body; later bad tails do not backtrack the already-built def list.
    if is_hr(t) && !(!in_item && i + 1 < hi && is_def_opener(line_text(lines, i + 1, strip_ctx))) {
        drop_marker_ws(para, was_ws_drop, input); // F4/M3: drop marker `" \n"`, keep blank breaks.
        flush_para(
            out,
            para,
            para_buf,
            para_map,
            input,
            trim,
            origin,
            source_body,
            origin_cursor,
        );
        out.push(Block::Hr {
            span: Some(Span(line_start, line_end)),
        });
        return Step::Next(i + 1);
    }

    // 5. `-` bullet (mldoc Heading{unordered}) — suppressed inside a `>`-blockquote body
    // (mldoc `block_content_parsers` omits Heading, so `- x` there stays a paragraph). F1.
    if let Some(level) = dash_bullet_level(t).filter(|_| !in_block_content) {
        // mldoc's bullet title is a lookahead (heading0.ml `title_aux_p`): if the
        // post-marker/priority text parses as a block construct, the bullet gets
        // an EMPTY title and the construct is parsed as the next block. These
        // split-specific arms intentionally stay bespoke because they consume
        // block bodies directly or open streaming frames.
        let dw = mldoc_spaces_len(t);
        let after = mldoc_trim_spaces_start(&t[dw + 1..]); // after '-' + mldoc spaces
        let (size, content0) = atx_size(after); // heading `#{1,n}` size + the rest
        let (marker, priority, content) = split_markers(content0, !line_has_eol(&lines[i]));
        let content_off = line_start + (t.len() - content.len());
        // emit the empty (title-less) bullet that precedes a split-off sibling block.
        macro_rules! empty_bullet {
            () => {
                out.push(Block::Bullet {
                    level,
                    size,
                    inline: vec![],
                    marker: marker.clone(),
                    priority: priority.clone(),
                    htags: vec![],
                    span: Some(Span(line_start, content_off)),
                    head: None,
                });
            };
        }
        // (a) fenced code opener on the bullet line — only splits if it CLOSES inside this body
        // (an unclosed/out-of-body `- ``` ` stays a normal bullet titled "```", per mldoc).
        if let Some((_fchar, frun)) = fence_marker(content) {
            // `content` is already leading-ws-stripped, so `fence_marker` matched at
            // its very start (a true fence opener).
            if let Some(close) = find_matching_fence(fence_lines, fence_cursor, i) {
                if close < hi {
                    flush_para(
                        out,
                        para,
                        para_buf,
                        para_map,
                        input,
                        trim,
                        origin,
                        source_body,
                        origin_cursor,
                    );
                    empty_bullet!();
                    let lang = fence_lang(&content[frun..]);
                    let code = if close > i + 1 {
                        let body = &input[lines[i + 1].start..lines[close - 1].end];
                        crate::metrics::scan_work(body.len());
                        body.to_string()
                    } else {
                        String::new()
                    };
                    let mut end = lines[close].end;
                    let mut ni = close + 1;
                    while ni < hi && lines[ni].text.is_empty() {
                        end = lines[ni].end;
                        ni += 1;
                    }
                    out.push(Block::Src {
                        lang,
                        code,
                        span: Some(Span(content_off, end)),
                        literal: None,
                    });
                    return Step::Next(ni);
                }
            }
        }
        // (a2) `#+BEGIN_<TYPE>` block opener on the bullet line (B): the title lookahead reparses
        // the bullet content as a block, so `- #+BEGIN_<TYPE> … #+END_<TYPE>` → [empty bullet,
        // <block>] where <block> is dispatched IDENTICALLY to the bare `#+BEGIN_<TYPE>` form (step
        // 2): SRC→Src / EXAMPLE→Example (raw-body, consumed in place, `raw_callout_block`), QUOTE→
        // Quote / anything-else→Custom{name lowercased} (a re-dispatched container via `Step::Open`,
        // body block-parsed by the driver with the in-block-content grammar using a strip-view
        // frame instead of block_code + reparse_block_content). Only splits when the block CLOSES
        // inside this body (`< hi`); otherwise the bullet content has no matching END here and it
        // stays a normal bullet titled `#+BEGIN_<TYPE> …` (mldoc).
        if let Some(bname) = callout_begin(content) {
            if let Some(close) = end_trie.find(&bname, i).filter(|&c| c < hi) {
                flush_para(
                    out,
                    para,
                    para_buf,
                    para_map,
                    input,
                    trim,
                    origin,
                    source_body,
                    origin_cursor,
                );
                empty_bullet!();
                if raw_callout_block_name(&bname) {
                    let (block, ni) = raw_callout_block(
                        &bname,
                        content,
                        lines,
                        i,
                        close,
                        hi,
                        content_off,
                        strip_ctx,
                    );
                    out.push(block);
                    return Step::Next(ni);
                }
                // QUOTE→Quote / anything-else→Custom: zero-copy strip-view frame (P2). The body
                // carries the bullet continuation indent; `indent_strip` = mldoc get_indent of
                // the VIEWED first body line (parent strip already applied via line_text;
                // child_strip = strip + indent_strip in the Step::Open handler). The empty
                // bullet is already in `out` before we return Open, so ordering is preserved.
                // SRC/EXAMPLE/EXPORT/COMMENT stay body blocks (raw_callout_block above);
                // only QUOTE/Custom become frames.
                let indent_strip = if close > i + 1 {
                    first_body_indent(line_text(lines, i + 1, strip_ctx))
                } else {
                    0
                };
                return Step::Open {
                    close,
                    builder: callout_builder(&bname),
                    indent_strip,
                    span_start: content_off,
                };
            }
        }
        // (a3) standalone directive `#+KEY: value` (Drawer.parse parse2 in the title
        // lookahead). Re-dispatch the post-marker suffix so the normal directive arm keeps
        // its exact blank swallowing/span behavior.
        if crate::org::directive(content).is_some() {
            flush_para(
                out,
                para,
                para_buf,
                para_map,
                input,
                trim,
                origin,
                source_body,
                origin_cursor,
            );
            empty_bullet!();
            lines[i] = Line {
                start: content_off,
                end: line_end,
                text: content,
                no_strip: false,
            };
            return Step::Next(i);
        }
        // (a4) org-style drawer on the bullet line, including `:PROPERTIES:` parse1 and
        // generic-drawer fallback. Reparse the suffix through the normal drawer ladder.
        if drawer_begin(content)
            .and_then(|_| find_drawer_end(drawer_end_idxs, drawer_cursor, i))
            .is_some_and(|close| close < hi)
        {
            flush_para(
                out,
                para,
                para_buf,
                para_map,
                input,
                trim,
                origin,
                source_body,
                origin_cursor,
            );
            empty_bullet!();
            lines[i] = Line {
                start: content_off,
                end: line_end,
                text: content,
                no_strip: false,
            };
            return Step::Next(i);
        }
        // (b) markdown blockquote opener on the bullet line (A-md, lazy continuation). Emit the
        // empty bullet FIRST, then REWRITE line `i` to the bullet's `>`-content and RE-PROCESS it
        // (`Step::Next(i)`, no advance): the driver's prefix consume then opens the `>`-quote in ONE
        // pass, exactly like a top-level `>`-line — no re-dispatch, no separate build. The empty
        // bullet is already in `out`, so ordering is preserved; the quote's continuation lines flow
        // through the same prefix consume on later iterations. Fires only at the document root
        // (bullets suppressed in every in-block-content body), so `strip == 0` / `content_off` maps
        // straight into `input`. C2.
        if md_quote_first_slice(content, line_has_eol(&lines[i])).is_some() {
            flush_para(
                out,
                para,
                para_buf,
                para_map,
                input,
                trim,
                origin,
                source_body,
                origin_cursor,
            );
            empty_bullet!();
            lines[i] = Line {
                start: content_off,
                end: line_end,
                text: content,
                no_strip: false,
            };
            return Step::Next(i);
        }
        // (c) property line on the bullet line (mldoc heading0.ml: the title is a
        // lookahead, and `markdown_property` is one of the constructs tried — so
        // `- key:: value` yields an EMPTY bullet then a Property_Drawer that BEGINS
        // at the bullet content and folds in subsequent property/directive lines
        // (exactly like step 8). `content` is post-`#{1,n}`-strip, matching the size
        // run; the property `key` rejects bullet prefixes via its space check.
        if let Some(kv) = property(content) {
            flush_para(
                out,
                para,
                para_buf,
                para_map,
                input,
                trim,
                origin,
                source_body,
                origin_cursor,
            );
            empty_bullet!();
            let fold = fold_md_property_group(
                kv,
                line_end,
                lines,
                i + 1,
                hi,
                strip_ctx,
                drawer_end_idxs,
                drawer_cursor,
            );
            out.push(Block::Properties {
                props: fold.props,
                span: Some(Span(content_off, fold.span_end)),
                drawers: Vec::new(),
                entries: Vec::new(),
            });
            return Step::Next(fold.next);
        }
        // (d) horizontal rule opener (`---`/`***`/`___`).
        if is_hr(content) {
            flush_para(
                out,
                para,
                para_buf,
                para_map,
                input,
                trim,
                origin,
                source_body,
                origin_cursor,
            );
            empty_bullet!();
            out.push(Block::Hr {
                span: Some(Span(content_off, line_end)),
            });
            return Step::Next(i + 1);
        }
        // (e) block displayed-math opener `$$ … $$` (first matching close may span lines).
        if displayed_math_opener(content)
            .and_then(|off| find_displayed_math_close(input, content_off + off, body_end))
            .is_some()
        {
            flush_para(
                out,
                para,
                para_buf,
                para_map,
                input,
                trim,
                origin,
                source_body,
                origin_cursor,
            );
            empty_bullet!();
            lines[i] = Line {
                start: content_off,
                end: line_end,
                text: content,
                no_strip: false,
            };
            return Step::Next(i);
        }
        // (f) raw-HTML opener (mldoc Raw_html.parse: known tags/special forms may span lines).
        if raw_html_block_start(content) {
            let cap = raw_html_raw_capture(lines, i, hi, body_end, input, content, raw_html_scan);
            if let Some(cap) = cap {
                flush_para(
                    out,
                    para,
                    para_buf,
                    para_map,
                    input,
                    trim,
                    origin,
                    source_body,
                    origin_cursor,
                );
                empty_bullet!();
                out.push(Block::RawHtml {
                    text: cap.text,
                    span: Some(Span(cap.span_start, cap.span_end)),
                });
                if let Some((ri, start, content_end)) = cap.rewrite {
                    lines[ri] = Line {
                        start,
                        end: lines[ri].end,
                        text: &input[start..content_end],
                        no_strip: true,
                    };
                }
                return Step::Next(cap.next);
            }
        }
        // (g) LaTeX environment opener `\begin{X} … \end{X}` (may span lines). CLAMP as in 2b.
        if let Some((name, lc, consumed_end)) =
            crate::inline::parse_latex_env(&input[..body_end], content_off, line_start + t.len())
        {
            flush_para(
                out,
                para,
                para_buf,
                para_map,
                input,
                trim,
                origin,
                source_body,
                origin_cursor,
            );
            empty_bullet!();
            out.push(Block::LatexEnv {
                name,
                content: lc,
                span: Some(Span(content_off, consumed_end)),
            });
            let mut ni = i + 1;
            while ni < lines.len() && lines[ni].start < consumed_end {
                ni += 1;
            }
            if !in_item || in_quote {
                seed_latex_tail_para(
                    lines,
                    ni,
                    body_end,
                    consumed_end,
                    para,
                    para_buf,
                    para_map,
                    origin,
                    origin_cursor,
                    remap_spans,
                );
            }
            return Step::Next(ni);
        }
        // (h) table opener `| … |` (consumes following table-row lines, bounded by `hi`).
        if md_table_line(content, line_has_nl(input, &lines[i])) {
            flush_para(
                out,
                para,
                para_buf,
                para_map,
                input,
                trim,
                origin,
                source_body,
                origin_cursor,
            );
            empty_bullet!();
            let mut table_rows: Vec<MdTableRow<'_>> = vec![MdTableRow {
                text: content,
                has_nl: line_has_nl(input, &lines[i]),
            }];
            let mut ni = i + 1;
            while ni < hi && md_table_line(lines[ni].text, line_has_nl(input, &lines[ni])) {
                table_rows.push(MdTableRow {
                    text: lines[ni].text,
                    has_nl: line_has_nl(input, &lines[ni]),
                });
                ni += 1;
            }
            let tblfm_line = if ni < hi && md_tblfm_line(lines[ni].text) {
                let tblfm = ni;
                ni += 1;
                Some(tblfm)
            } else {
                None
            };
            let table_end = tblfm_line.map_or(lines[ni - 1].end, |tblfm| lines[tblfm].end);
            out.push(build_table_from_rows(
                &table_rows,
                content_off,
                table_end,
                input,
                origin,
                source_body,
                origin_cursor,
            ));
            if let Some(tblfm) = tblfm_line {
                retain_tblfm_line_eol_as_para(
                    &lines[tblfm],
                    para,
                    para_buf,
                    para_map,
                    origin,
                    origin_cursor,
                    remap_spans,
                );
            }
            return Step::Next(ni);
        }
        // (i) footnote-definition opener — only WITHOUT a `#` prefix (with a `#`,
        // `[^id]` is an inline footnote ref in the heading title, per mldoc heading0).
        if size.is_none() {
            if let Some(fold) =
                fold_md_footnote_def(content, i, lines, hi, input, origin, strip_ctx)
            {
                flush_para(
                    out,
                    para,
                    para_buf,
                    para_map,
                    input,
                    trim,
                    origin,
                    source_body,
                    origin_cursor,
                );
                empty_bullet!();
                let mut body_map_cursor = OriginCursor::new();
                let inline = stub_inline_mapped(
                    &fold.body,
                    0,
                    &fold.body,
                    Some(&fold.body_map),
                    source_body,
                    &mut body_map_cursor,
                );
                out.push(Block::FootnoteDef {
                    name: fold.name,
                    inline,
                    span: Some(Span(content_off, lines[fold.next - 1].end)),
                });
                return Step::Next(fold.next);
            }
        }
        // normal bullet — or, when the title is empty and the line has trailing
        // whitespace after the marker/size/task-marker/priority prefix, an empty
        // bullet followed by a paragraph of that trailing whitespace (mldoc emits
        // the bullet for the prefix, then the leftover ws starts a paragraph:
        // `- ` / `-   ` / `- ## ` / `- TODO ` → [bullet, paragraph]; a bare `-`
        // / `- ##` / `- TODO` with no trailing ws stays a single empty bullet).
        flush_para(
            out,
            para,
            para_buf,
            para_map,
            input,
            trim,
            origin,
            source_body,
            origin_cursor,
        );
        let title = content;
        let trail = mldoc_trim_spaces_end_len(t);
        if title.is_empty() && trail < t.len() {
            out.push(Block::Bullet {
                level,
                size,
                inline: vec![],
                marker,
                priority,
                htags: vec![],
                span: Some(Span(line_start, line_start + trail)),
                head: None,
            });
            *para = Some((line_start + trail, line_end));
            *ws_drop = Some(line_end); // F4/M3: marker line-end boundary; droppable before a block.
            return Step::Next(i + 1);
        }
        out.push(Block::Bullet {
            level,
            size,
            inline: stub_inline(title, crate::inline::ptr_base(title, input)),
            marker,
            priority,
            htags: vec![],
            span: Some(Span(line_start, line_end)),
            head: None,
        });
        return Step::Next(i + 1);
    }

    // 6. footnote definition — suppressed inside a `>`-blockquote body (mldoc
    // `block_content_parsers` omits Footnote, so `[^id]: …` stays paragraph text). F1.
    if !in_block_content {
        if let Some(fold) = fold_md_footnote_def(t, i, lines, hi, input, origin, strip_ctx) {
            flush_para(
                out,
                para,
                para_buf,
                para_map,
                input,
                trim,
                origin,
                source_body,
                origin_cursor,
            );
            let mut body_map_cursor = OriginCursor::new();
            let inline = stub_inline_mapped(
                &fold.body,
                0,
                &fold.body,
                Some(&fold.body_map),
                source_body,
                &mut body_map_cursor,
            );
            out.push(Block::FootnoteDef {
                name: fold.name,
                inline,
                span: Some(Span(line_start, lines[fold.next - 1].end)),
            });
            return Step::Next(fold.next);
        }
    }

    // 7. table (group of consecutive table-row lines, bounded by `hi`)
    if md_table_line(t, line_has_nl(input, &lines[i])) {
        drop_marker_ws(para, was_ws_drop, input); // F4/M3: drop marker `" \n"`, keep blank breaks.
        flush_para(
            out,
            para,
            para_buf,
            para_map,
            input,
            trim,
            origin,
            source_body,
            origin_cursor,
        );
        let start = i;
        let mut ni = i;
        while ni < hi && md_table_line(lines[ni].text, line_has_nl(input, &lines[ni])) {
            ni += 1;
        }
        let rows_end = ni;
        let tblfm_line = if ni < hi && md_tblfm_line(lines[ni].text) {
            let tblfm = ni;
            ni += 1;
            Some(tblfm)
        } else {
            None
        };
        let table_end = tblfm_line.map_or(lines[ni - 1].end, |tblfm| lines[tblfm].end);
        out.push(build_table(
            &lines[start..rows_end],
            lines[start].start,
            table_end,
            input,
            origin,
            source_body,
            origin_cursor,
        ));
        if let Some(tblfm) = tblfm_line {
            retain_tblfm_line_eol_as_para(
                &lines[tblfm],
                para,
                para_buf,
                para_map,
                origin,
                origin_cursor,
                remap_spans,
            );
        }
        return Step::Next(ni);
    }

    // 8. property drawer (group of consecutive `key:: value` lines, bounded by `hi`). mldoc folds
    // trailing `#+name: value` org directives into the same drawer (drawer.ml
    // `many1 (parse1 <|> parse2)`), so `a:: 1\n#+b: 2` → props a, b. Suppressed inside a
    // `>`-blockquote body (mldoc omits the markdown property from `block_content_parsers`). F1.
    if let Some(kv) = property(t).filter(|_| !in_block_content) {
        flush_para(
            out,
            para,
            para_buf,
            para_map,
            input,
            trim,
            origin,
            source_body,
            origin_cursor,
        );
        let fold = fold_md_property_group(
            kv,
            line_end,
            lines,
            i + 1,
            hi,
            strip_ctx,
            drawer_end_idxs,
            drawer_cursor,
        );
        out.push(Block::Properties {
            props: fold.props,
            span: Some(Span(line_start, fold.span_end)),
            drawers: Vec::new(),
            entries: Vec::new(),
        });
        return Step::Next(fold.next);
    }

    // 9. list (`*`/`+`/`N.` items, bounded by `hi`) — a faithful port of mldoc's shared
    // `lists0.ml` list parser (markdown branch). Each item folds its indented multi-line
    // continuation (de-indented via per-line `String.trim`) into its content, which is re-parsed
    // with the list-item content grammar (`reparse_item_content`, the `in_item` driver). Deeper
    // is-item lines become children (flat collection + `nest_items`); an unparseable deeper
    // is-item shape COLLAPSES the list (the recursive-parser failure bubble — `collapse_resume` +
    // `collapse_floor`). Disabled inside list-item content (`!in_item`: `list_content_parsers`
    // omits `Lists.parse`); `collapse_floor` skips list-starts inside an already-collapsed region.
    if !in_item && i >= *collapse_floor && md_marker(t).is_some() {
        let mut list_origin_cursor = *origin_cursor;
        match collect_list_md(
            lines,
            i,
            hi,
            in_quote,
            input,
            origin,
            source_body,
            &mut list_origin_cursor,
        ) {
            Ok((block, next)) => {
                flush_para(
                    out,
                    para,
                    para_buf,
                    para_map,
                    input,
                    trim,
                    origin,
                    source_body,
                    origin_cursor,
                );
                *origin_cursor = list_origin_cursor;
                out.push(block);
                return Step::Next(next);
            }
            Err(Collapse {
                kept,
                resume,
                trigger,
            }) => {
                *collapse_floor = trigger;
                if let Some(block) = kept {
                    flush_para(
                        out,
                        para,
                        para_buf,
                        para_map,
                        input,
                        trim,
                        origin,
                        source_body,
                        origin_cursor,
                    );
                    *origin_cursor = list_origin_cursor;
                    out.push(block);
                    return Step::Next(resume);
                }
                // full collapse (resume == i == start): fall through to paragraph.
            }
        }
    }

    // 10. markdown blockquote — DELETED (A-md). Opening a `>`-quote is now the driver's
    // `scan_gt_prefix` prefix consume (close/open/content in ONE walk, no re-dispatch; `property`
    // etc. run once at the final depth, killing bug 1a); `t` here is already fully de-`>`'d content,
    // so it never opens a quote. The F4/M3 marker ws-drop before a quote moved to the driver's open
    // loop. The bullet-lazy `- > …` path (step 5b) rewrites its line and re-enters this same consume.

    // 11. raw HTML (mldoc Raw_html.parse: special forms and known tags may span lines).
    {
        let mut cur = i;
        let mut captured = false;
        let mut rewritten_line = None;
        loop {
            crate::metrics::scan_work(1);
            if cur >= hi {
                return Step::Next(cur);
            }
            let cur_view = if cur == i && !captured {
                t
            } else if rewritten_line == Some(cur) {
                lines[cur].text
            } else {
                line_text(lines, cur, strip_ctx)
            };
            if !raw_html_block_start(cur_view) {
                break;
            }
            let body_end = if hi < lines.len() {
                lines[hi].start
            } else {
                input.len()
            };
            let cap = if remap_spans || (cur == i && !captured && view.is_some()) {
                raw_html_view_capture(
                    lines,
                    cur,
                    hi,
                    strip_ctx,
                    cur_view,
                    body_end,
                    input,
                    raw_html_scan,
                )
            } else {
                raw_html_raw_capture(lines, cur, hi, body_end, input, cur_view, raw_html_scan)
            };
            let Some(cap) = cap else {
                break;
            };
            if !captured {
                drop_marker_ws(para, was_ws_drop, input); // F4/M3: drop marker `" \n"`, keep blanks.
                flush_para(
                    out,
                    para,
                    para_buf,
                    para_map,
                    input,
                    trim,
                    origin,
                    source_body,
                    origin_cursor,
                );
            }
            out.push(Block::RawHtml {
                text: cap.text,
                span: Some(Span(cap.span_start, cap.span_end)),
            });
            captured = true;
            if let Some((ri, start, content_end)) = cap.rewrite {
                lines[ri] = Line {
                    start,
                    end: lines[ri].end,
                    text: &input[start..content_end],
                    no_strip: true,
                };
                rewritten_line = Some(ri);
            } else {
                rewritten_line = None;
            }
            cur = cap.next;
        }
        if captured {
            return Step::Next(cur);
        }
    }

    // 11b. block-level displayed math: `$$` after leading indent opens a block;
    // content runs to the FIRST following `$$`, may span lines, and any same-line
    // remainder re-enters block parsing as a fresh block.
    {
        let mut cur = i;
        let mut captured = false;
        let mut rewritten_line = None;
        loop {
            if cur >= hi {
                return Step::Next(cur);
            }
            let cur_view = if cur == i && !captured {
                t
            } else if rewritten_line == Some(cur) {
                lines[cur].text
            } else {
                line_text(lines, cur, strip_ctx)
            };
            let Some(opener_off) = displayed_math_opener(cur_view) else {
                break;
            };
            let cap = if remap_spans || (cur == i && !captured && view.is_some()) {
                displayed_math_view_capture(lines, cur, hi, strip_ctx, cur_view, opener_off)
            } else {
                let body_end = if hi < lines.len() {
                    lines[hi].start
                } else {
                    input.len()
                };
                displayed_math_raw_capture(lines, cur, hi, body_end, input, opener_off)
            };
            let Some(cap) = cap else {
                break;
            };
            if !captured {
                drop_marker_ws(para, was_ws_drop, input); // F4/M3: drop marker `" \n"`, keep blanks.
                flush_para(
                    out,
                    para,
                    para_buf,
                    para_map,
                    input,
                    trim,
                    origin,
                    source_body,
                    origin_cursor,
                );
            }
            out.push(Block::DisplayedMath {
                text: cap.text,
                span: Some(Span(cap.span_start, cap.span_end)),
                literal: None,
            });
            captured = true;
            if let Some((ri, start, content_end)) = cap.rewrite {
                lines[ri] = Line {
                    start,
                    end: lines[ri].end,
                    text: &input[start..content_end],
                    no_strip: false,
                };
                rewritten_line = Some(ri);
            } else {
                rewritten_line = None;
            }
            cur = cap.next;
        }
        if captured {
            return Step::Next(cur);
        }
    }

    // 11c. org-style drawer `:NAME: … :END:` (e.g. :LOGBOOK:). The special
    // `:PROPERTIES:` drawer becomes a Property_Drawer even in Markdown (mldoc
    // drawer.ml), with `:key: value` lines parsed as properties. The `:END:` must lie
    // inside THIS body (`< hi`); else it belongs to an enclosing body → fall through.
    // Suppressed inside a `>`-blockquote body (mldoc omits Drawer from `block_content_parsers`,
    // so `:NAME: … :END:` there is paragraph text). F1.
    if let Some(name) = drawer_begin(t).filter(|_| !in_block_content) {
        if let Some(close) = find_drawer_end(drawer_end_idxs, drawer_cursor, i) {
            if close < hi {
                flush_para(
                    out,
                    para,
                    para_buf,
                    para_map,
                    input,
                    trim,
                    origin,
                    source_body,
                    origin_cursor,
                );
                let span = Some(Span(line_start, lines[close].end));
                // mldoc (`drawer.ml`) emits a `Property_Drawer` ONLY when the WHOLE body
                // parses as `many1 property` — every body line a valid `:key: value` (an
                // empty body is allowed). If ANY body line fails (plain text, a blank line,
                // a markdown `key:: v`), `parse1` can't reach `:END:` → it falls back to
                // `drawer_parse` → a generic `Drawer{name:"properties"}` (NO props, NO
                // value ref-walking). C3.
                if name == "properties"
                    && lines[i + 1..close]
                        .iter()
                        .all(|l| drawer_property(l.text).is_some())
                {
                    let mut props: Vec<Property> = lines[i + 1..close]
                        .iter()
                        .filter_map(|l| drawer_property(l.text))
                        .map(Property::parse1)
                        .collect();
                    // M2: mldoc (`drawer.ml`) continues a `Property_Drawer` with a
                    // `many (parse1 <|> parse2)` AFTER the `:END:`, folding following lines into
                    // the SAME props: `parse1` = a markdown `key:: value` property (consumes one
                    // eol, no blank absorption); `parse2` = a `#+name: value` directive, which
                    // ALSO swallows surrounding blank lines (`optional eols`, so blank-then-
                    // directive and directive-then-blank both fold). Bounded by `hi` (never cross
                    // the frame closer). A `:PROPERTIES:` with a stray body line is a generic
                    // `Drawer` (above) and does NOT fold (F3 unchanged).
                    let mut j = close + 1;
                    loop {
                        if j < hi {
                            if let Some(kv) = property(lines[j].text) {
                                props.push(Property::parse1(kv));
                                j += 1;
                                continue;
                            }
                            // directive with leading + trailing truly-empty-line absorption.
                            let mut k = j;
                            while k < hi && lines[k].text.is_empty() {
                                crate::metrics::scan_work(1);
                                k += 1;
                            }
                            if k < hi {
                                if let Some(kv) = directive_property(lines[k].text) {
                                    props.push(Property::parse2(kv));
                                    j = k + 1;
                                    while j < hi && lines[j].text.is_empty() {
                                        crate::metrics::scan_work(1);
                                        j += 1;
                                    }
                                    continue;
                                }
                            }
                        }
                        break;
                    }
                    let end = lines[j - 1].end;
                    out.push(Block::Properties {
                        props,
                        span: Some(Span(line_start, end)),
                        drawers: Vec::new(),
                        entries: Vec::new(),
                    });
                    return Step::Next(j);
                } else {
                    out.push(Block::Drawer {
                        name,
                        span,
                        open: None,
                        close: None,
                    });
                }
                return Step::Next(close + 1);
            }
            // :END: is outside this body → fall through.
        }
        // no :END: → fall through to paragraph.
    }

    // 11d'. block-level Clojure-hiccup `[:tag …]` at BOL (after leading ws). mldoc
    // emits a `Hiccup` block when a line (no shielding construct claimed it) starts
    // with a balanced hiccup vector; the balanced capture is string-aware and MAY
    // span lines, and the remainder past the `]` re-enters block parsing at BOL
    // (`[:div]x` → [Hiccup, Paragraph x]; `[:a][:b]` → two Hiccups). Tried before the
    // def-list / paragraph fallbacks (a hiccup wins: `[:div]\n: def` → [Hiccup, Para]).
    // A run of consecutive block hiccups (`[:a][:b]…`, or one that spills onto later lines) is
    // consumed in ONE LOCAL LOOP here, NOT by re-dispatching the whole shrinking remainder line
    // through the full ladder once per vector. The old per-vector `Step::Next(remainder)` re-ran
    // every earlier ladder predicate on the tail each time — and `property` (step 8) does an
    // O(line) `find("::")` — so N vectors cost Σ O(remaining) = O(n²). Capturing them locally
    // makes each ladder predicate run O(1) times per source line ⇒ O(n). We hand control back to
    // the main loop exactly ONCE: at the frame boundary (so it pops + absorbs trailing eols) or
    // for the first NON-hiccup remainder (so it goes through def-list / paragraph normally).
    {
        let mut cur = i; // line index whose leading `[:…]` we are trying to consume
        let mut captured = false;
        loop {
            crate::metrics::scan_work(1);
            // At/after the frame's closer line: defer to the main loop (frame pop + eol absorb).
            // `i < hi` always holds on entry, so the first iteration never trips this.
            if cur >= hi {
                return Step::Next(cur);
            }
            let cur_start = lines[cur].start;
            let cur_text = lines[cur].text;
            let lw = mldoc_spaces_len(cur_text);
            let rec = cur_start + lw;
            if !(last_rbracket.is_some_and(|last| rec <= last) && input[rec..].starts_with("[:")) {
                break;
            }
            // B: O(1) precomputed-balance lookup + `close <= body_end` clamp, replacing the
            // per-opener `parse_hiccup(&input[..body_end], rec)` re-scan (the O(n²) 2a bug).
            // `hiccup_head_ok` is the tag-validity gate `parse_hiccup` applied internally; the
            // clamp is byte-exact to the old clamped scan (global 0-crossing that lands `< body_end`
            // == the clamped scan's; one `>= body_end` == the clamped scan hitting the bound → None).
            let cap_end = hiccup_close.get(rec).copied().unwrap_or(usize::MAX);
            if cap_end == usize::MAX
                || cap_end > body_end
                || !crate::inline::hiccup_head_ok(input, rec)
            {
                break;
            }
            flush_para(
                out,
                para,
                para_buf,
                para_map,
                input,
                trim,
                origin,
                source_body,
                origin_cursor,
            ); // no-op after the first (para already flushed)
            crate::metrics::scan_work(cap_end - rec);
            out.push(Block::Hiccup {
                v: input[rec..cap_end].to_string(),
                span: Some(Span(cur_start, cap_end)),
            });
            captured = true;
            // Resume after the `]`, first absorbing consecutive eols (mldoc's `<* optional eols`:
            // `[:div]\n\nx` → [Hiccup, Para "x"] — blank lines after a whole-line hiccup are
            // swallowed — but a same-line remainder `[:div]x\n\ny` is NOT, so skip only `\n`/`\r`).
            // The eol run stops at `body_end` (the closer line starts with `#`/`:`), never crossing
            // into the enclosing body.
            let bytes = input.as_bytes();
            let mut resume = cap_end;
            while resume < bytes.len() && matches!(bytes[resume], b'\n' | b'\r') {
                crate::metrics::scan_work(1);
                resume += 1;
            }
            if resume >= bytes.len() {
                return Step::Next(lines.len()); // captured to EOF (+ trailing eols)
            }
            // Find the line containing `resume`; leave it as-is when `resume` is at its start,
            // else rewrite it to the remainder slice — then loop to try the next vector at it.
            let mut ri = cur;
            while ri < lines.len() && lines[ri].end <= resume {
                crate::metrics::scan_work(1);
                ri += 1;
            }
            if ri >= lines.len() {
                return Step::Next(lines.len()); // defensive (resume < len ⇒ unreachable)
            }
            if resume > lines[ri].start {
                let content_end = lines[ri].start + lines[ri].text.len();
                lines[ri] = Line {
                    start: resume,
                    end: lines[ri].end,
                    text: &input[resume..content_end],
                    no_strip: false,
                };
            }
            cur = ri;
        }
        if captured {
            // First non-hiccup remainder (or frame boundary handled above): re-dispatch it ONCE
            // through the full ladder — identical to the old per-vector hand-off, minus the
            // O(n²) repetition.
            return Step::Next(cur);
        }
        // Not a block hiccup at all → fall through to def-list / paragraph.
    }

    // 11d. markdown definition list (mldoc `lists0.ml` `md_definition`, the Lists
    // fallback, tried just above paragraph): a (would-be paragraph) term line
    // immediately followed by a `: <def>` line. mldoc pulls the term out of a
    // running paragraph (`intro\nterm\n: def` → Paragraph[intro] + def-list), so
    // we check it here at the paragraph point, after every other block construct.
    // The term peek + `build_def_list`'s item/continuation/true-empty scans are bounded by `hi`.
    // Suppressed in list-item content (`in_item`): mldoc's `list_content_parsers` omits the WHOLE
    // `Lists.parse` (= regular list <|> `md_definition`), so a def-list never nests inside an item.
    if !in_item
        && !mldoc_trim_spaces_start(t).is_empty()
        && i + 1 < hi
        && is_def_opener(line_text(lines, i + 1, strip_ctx))
    {
        if is_hr(t) {
            drop_marker_ws(para, was_ws_drop, input);
        }
        flush_para(
            out,
            para,
            para_buf,
            para_map,
            input,
            false,
            origin,
            source_body,
            origin_cursor,
        );
        let (items, ni) = build_def_list(
            lines,
            i,
            hi,
            input,
            origin,
            source_body,
            origin_cursor,
            strip_ctx,
        );
        out.push(Block::List {
            items,
            span: Some(Span(line_start, lines[ni - 1].end)),
        });
        return Step::Next(ni);
    }

    // 11e. markdown comments (mldoc `Markdown_comment`), after every earlier block/list
    // construct including definition lists and before Paragraph. Raw HTML has already had first
    // refusal, so the short `<!--\n-->` family falls through here while f1/f12 stay raw_html.
    if let Some(comment) = md_comment_capture(lines, i, hi, strip_ctx, t, md_html_comment_scan) {
        // Markdown Comment is not wrapped in `between_eols`, so neither the preceding paragraph
        // EOL nor the comment line/closer EOL is absorbed.
        flush_para(
            out,
            para,
            para_buf,
            para_map,
            input,
            false,
            origin,
            source_body,
            origin_cursor,
        );
        out.push(Block::Comment {
            text: comment.text,
            span: Some(Span(comment.span_start, comment.span_end)),
        });
        retain_tblfm_line_eol_as_para(
            &lines[comment.eol_line],
            para,
            para_buf,
            para_map,
            origin,
            origin_cursor,
            remap_spans,
        );
        return Step::Next(comment.next);
    }

    // 12. plain line — accumulate into the current paragraph.
    // In remap_spans (strip>0) frames, the content lives in para_buf (viewed, de-indented).
    // Each viewed line is appended with its trailing `\n` so that flush_para's trim_eol=false
    // (body-final flush at frame close) preserves the trailing Break, while trim_eol=true
    // (mid-body flush before a following block, in_quote=true) trims it — exactly matching
    // what the old reparse_block_content path produced via block_code_texts("x\n").
    if remap_spans {
        let viewed = t; // already line_text(lines, i, strip_ctx)
        let buf = para_buf.get_or_insert_with(String::new);
        append_view_with_origin(buf, para_map, origin_cursor, input, origin, viewed);
        append_line_joiner(buf, para_map, origin_cursor, lines, i, origin);
        // Keep para in lockstep so flush_para and ws_drop still work.
        *para = Some(match *para {
            Some((s, _)) => (s, line_end),
            None => (line_start, line_end),
        });
    } else {
        *para = Some(match *para {
            Some((s, _)) => (s, line_end),
            None => (line_start, line_end),
        });
    }
    // M3: an empty-marker ws-drop survives across a TRULY-EMPTY line (mldoc `optional eols`), so a
    // block opener after intervening blank line(s) still drops the marker's `" \n"` (keeping the
    // blanks as a break-paragraph). A non-empty line — even whitespace-only `"  "` — clears it, so
    // the marker ws is kept (`## \n  \n```` → marker ws kept; `## \n\n```` → marker ws dropped).
    if was_ws_drop.is_some() && t.is_empty() {
        *ws_drop = was_ws_drop;
    }
    Step::Next(i + 1)
}

struct MathCapture {
    text: String,
    span_start: usize,
    span_end: usize,
    next: usize,
    rewrite: Option<(usize, usize, usize)>, // line index, new start, content end
}

fn displayed_math_raw_capture<'a>(
    lines: &[Line<'a>],
    cur: usize,
    hi: usize,
    body_end: usize,
    input: &'a str,
    opener_off: usize,
) -> Option<MathCapture> {
    let opener = lines[cur].start + opener_off;
    let close = find_displayed_math_close(input, opener, body_end)?;
    let close_end = close + 2;
    let mut close_line = cur;
    while close_line < hi && lines[close_line].start + lines[close_line].text.len() < close_end {
        close_line += 1;
    }
    if close_line >= hi {
        return None;
    }
    let content_end = lines[close_line].start + lines[close_line].text.len();
    let math_text = &input[opener + 2..close];
    crate::metrics::scan_work(math_text.len());
    let text = math_text.to_string();
    if close_end < content_end {
        Some(MathCapture {
            text,
            span_start: lines[cur].start,
            span_end: close_end,
            next: close_line,
            rewrite: Some((close_line, close_end, content_end)),
        })
    } else {
        let mut next = close_line + 1;
        let mut span_end = lines[close_line].end;
        while next < hi && lines[next].text.is_empty() {
            span_end = lines[next].end;
            next += 1;
        }
        Some(MathCapture {
            text,
            span_start: lines[cur].start,
            span_end,
            next,
            rewrite: None,
        })
    }
}

fn find_displayed_math_close_in_view(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut p = 0usize;
    while p + 1 < bytes.len() {
        if bytes[p] == b'$' && bytes[p + 1] == b'$' {
            crate::metrics::scan_work(p + 2);
            return Some(p);
        }
        p += 1;
    }
    crate::metrics::scan_work(bytes.len());
    None
}

fn view_abs_start(line: &Line<'_>, view: &str) -> usize {
    // scan-owner: (a2) caller-owned slice/helper — suffix assertion on current line view
    debug_assert!(line.text.ends_with(view));
    line.start + line.text.len() - view.len()
}

fn displayed_math_view_capture<'a>(
    lines: &[Line<'a>],
    cur: usize,
    hi: usize,
    ctx: StripCtx<'_>,
    first_view: &str,
    opener_off: usize,
) -> Option<MathCapture> {
    let mut text = String::new();
    let mut k = cur;
    let mut view = first_view;
    let mut start = opener_off + 2;
    loop {
        let tail = &view[start..];
        if let Some(close) = find_displayed_math_close_in_view(tail) {
            crate::metrics::scan_work(close);
            text.push_str(&tail[..close]);
            let close_end_view = start + close + 2;
            let vstart = view_abs_start(&lines[k], view);
            if close_end_view < view.len() {
                let close_end = vstart + close_end_view;
                let content_end = lines[k].start + lines[k].text.len();
                return Some(MathCapture {
                    text,
                    span_start: lines[cur].start,
                    span_end: close_end,
                    next: k,
                    rewrite: Some((k, close_end, content_end)),
                });
            }
            let mut next = k + 1;
            let mut span_end = lines[k].end;
            while next < hi && lines[next].text.is_empty() {
                span_end = lines[next].end;
                next += 1;
            }
            return Some(MathCapture {
                text,
                span_start: lines[cur].start,
                span_end,
                next,
                rewrite: None,
            });
        }
        crate::metrics::scan_work(tail.len());
        text.push_str(tail);
        k += 1;
        if k >= hi {
            return None;
        }
        crate::metrics::scan_work(1);
        text.push('\n');
        view = line_text(lines, k, ctx);
        start = 0;
    }
}

// ---- helpers --------------------------------------------------------------

/// Flush the open paragraph. `trim_eol` drops trailing newline(s) from the slice (so no
/// trailing `Break_Line`): inside a `>`-blockquote body (`in_quote`) a *following block*
/// absorbs the paragraph's trailing eol via mldoc's `between_eols`/`concat_paragraph_lines`,
/// whereas at the document level the eol stays a Break. Body-final / EOF flushes pass `false`.
///
/// `para_buf`: in a transformed frame, the paragraph content lives in viewed line text joined
/// by `\n`; `para_map` maps that rebuilt buffer back to absolute source bytes.
fn flush_para(
    out: &mut Vec<Block>,
    para: &mut Option<(usize, usize)>,
    para_buf: &mut Option<String>,
    para_map: &mut OriginMap,
    input: &str,
    trim_eol: bool,
    origin: Option<&OriginMap>,
    source_body: &str,
    origin_cursor: &mut OriginCursor,
) {
    if let Some(mut buf) = para_buf.take() {
        *para = None;
        if trim_eol {
            while buf.ends_with('\n') || buf.ends_with('\r') {
                crate::metrics::scan_work(1);
                buf.pop();
            }
            para_map.truncate_text_len(buf.len());
            if buf.is_empty() {
                para_map.clear();
                return;
            }
        }
        let mut para_map_cursor = OriginCursor::new();
        let inline = stub_inline_mapped(
            &buf,
            0,
            &buf,
            Some(para_map),
            source_body,
            &mut para_map_cursor,
        );
        para_map.clear();
        out.push(Block::Paragraph { inline, span: None });
        return;
    }
    if let Some((s, mut e)) = para.take() {
        if trim_eol {
            while e > s && matches!(input.as_bytes()[e - 1], b'\n' | b'\r') {
                crate::metrics::scan_work(1);
                e -= 1;
            }
            if e == s {
                return;
            }
        }
        out.push(Block::Paragraph {
            inline: stub_inline_mapped(&input[s..e], s, input, origin, source_body, origin_cursor),
            span: Some(Span(s, e)),
        });
    }
}

/// F4/M3: a drop-trigger block follows an empty heading/bullet marker whose trailing-ws
/// paragraph is open (`was_ws_drop == Some(boundary)`, where `boundary` is the marker line's
/// end offset). Drop the marker's `" \n"` portion `[para.start, boundary)`; KEEP any intervening
/// blank lines `[boundary, para.end)` as their own break-paragraph (M3 — the no-blank F4 case is
/// `boundary == para.end`, dropping the whole para). A no-op unless the para is whitespace-only.
fn drop_marker_ws(para: &mut Option<(usize, usize)>, was_ws_drop: Option<usize>, input: &str) {
    if let Some(boundary) = was_ws_drop {
        if let Some((_, e)) = *para {
            if para_ws_only(para, input) {
                *para = if boundary < e {
                    Some((boundary, e))
                } else {
                    None
                };
            }
        }
    }
}

fn retain_tblfm_line_eol_as_para(
    line: &Line<'_>,
    para: &mut Option<(usize, usize)>,
    para_buf: &mut Option<String>,
    para_map: &mut OriginMap,
    origin: Option<&OriginMap>,
    origin_cursor: &mut OriginCursor,
    remap_spans: bool,
) {
    let eol_start = line.start + line.text.len();
    if eol_start >= line.end {
        return;
    }
    *para = Some((eol_start, line.end));
    if remap_spans {
        let buf = para_buf.get_or_insert_with(String::new);
        let text_off = buf.len();
        para_map.push_composed_eol(
            text_off,
            origin,
            eol_start,
            line.end - eol_start,
            Some(origin_cursor),
        );
        buf.push('\n');
    }
}

fn seed_latex_tail_para(
    lines: &[Line<'_>],
    ni: usize,
    body_end: usize,
    consumed_end: usize,
    para: &mut Option<(usize, usize)>,
    para_buf: &mut Option<String>,
    para_map: &mut OriginMap,
    origin: Option<&OriginMap>,
    origin_cursor: &mut OriginCursor,
    remap_spans: bool,
) {
    let trail_end = if ni < lines.len() {
        lines[ni].start
    } else {
        body_end
    };
    if consumed_end >= trail_end {
        return;
    }
    *para = Some((consumed_end, trail_end));
    if remap_spans {
        let buf = para_buf.get_or_insert_with(String::new);
        let text_off = buf.len();
        para_map.push_composed_eol(
            text_off,
            origin,
            consumed_end,
            trail_end - consumed_end,
            Some(origin_cursor),
        );
        buf.push('\n');
    }
}

fn append_view_with_origin(
    buf: &mut String,
    map: &mut OriginMap,
    cursor: &mut OriginCursor,
    input: &str,
    origin: Option<&OriginMap>,
    view: &str,
) {
    let text_off = buf.len();
    if !view.is_empty() {
        let src_off = crate::inline::ptr_base(view, input);
        map.push_composed(text_off, origin, src_off, view.len(), Some(cursor));
        crate::metrics::scan_work(view.len());
        buf.push_str(view);
    }
}

fn append_line_joiner(
    buf: &mut String,
    map: &mut OriginMap,
    cursor: &mut OriginCursor,
    lines: &[Line],
    line_idx: usize,
    origin: Option<&OriginMap>,
) {
    let text_off = buf.len();
    let eol_start = lines[line_idx].start + lines[line_idx].text.len();
    let eol_len = lines[line_idx].end.saturating_sub(eol_start);
    if eol_len > 0 {
        map.push_composed_eol(text_off, origin, eol_start, eol_len, Some(cursor));
    }
    crate::metrics::scan_work(1);
    buf.push('\n');
}

fn stub_inline(s: &str, base: usize) -> Vec<Inline> {
    // The real inline parser. `base` = the absolute byte offset of `s` in the block body.
    crate::resolver::parse_inline(s, base)
}

fn stub_inline_mapped(
    s: &str,
    base: usize,
    current_input: &str,
    origin: Option<&OriginMap>,
    source_body: &str,
    cursor: &mut OriginCursor,
) -> Vec<Inline> {
    let mut inline = stub_inline(s, base);
    if let Some(origin) = origin {
        crate::source_map::remap_inlines(&mut inline, current_input, source_body, origin, cursor);
    }
    inline
}

/// Title text of an ATX-ish bullet/heading content: strip a leading `#{1,n} ` run
/// (mldoc parses a heading inside a bullet, e.g. `- ## X` → bullet titled `X`), then
/// a leading task marker (`TODO `…) and priority (`[#A]`), matching mldoc's
/// `level *> marker *> priority *> title` order.
/// Split a leading ATX `#`-run that forms a heading size (uncapped `#`-count, must be
/// followed by a space/tab or end-of-line) off `s`. Returns (size, rest-after-the-run,
/// leading-ws-trimmed). `None` when there is no valid `#`-run (`#nospace`, `text`).
// scan-owner: (a2) caller-owned line helper — ATX marker run scan on current line/title slice
fn atx_size(s: &str) -> (Option<u32>, &str) {
    let hashes = s.bytes().take_while(|&b| b == b'#').count();
    crate::metrics::scan_work(hashes + usize::from(hashes < s.len()));
    if hashes > 0 {
        let after = &s[hashes..];
        if mldoc_heading_boundary(after) {
            return (Some(hashes as u32), mldoc_trim_spaces_start(after));
        }
    }
    (None, s)
}

/// Extract a leading task marker (`TODO `…) and priority `[#X]`, in mldoc's
/// `marker *> priority *> title` order. Returns (marker, priority, remaining title).
fn split_markers(s: &str, marker_eof: bool) -> (Option<String>, Option<String>, &str) {
    let mut marker = None;
    let mut s = s;
    for m in MARKERS {
        if let Some(rest) = s.strip_prefix(m) {
            if rest.starts_with(' ') || (rest.is_empty() && marker_eof) {
                crate::metrics::scan_work(m.len());
                marker = Some((*m).to_string());
                s = mldoc_trim_spaces_start(rest);
                break;
            }
        }
    }
    // priority `[#X]` (exactly "[#", one ASCII char, "]")
    let b = s.as_bytes();
    let priority = if b.len() >= 4 && b[0] == b'[' && b[1] == b'#' && b[2] < 0x80 && b[3] == b']' {
        crate::metrics::scan_work(1);
        let p = (b[2] as char).to_string();
        s = mldoc_trim_spaces_start(&s[4..]);
        Some(p)
    } else {
        None
    };
    (marker, priority, s)
}

/// Markdown heading title lookahead (mldoc `heading0.ml`): after marker/priority parsing,
/// split only when the title suffix would parse as Drawer, Hr, Table, Latex_env, selected
/// Block forms, or Footnote. The looked-ahead node is not emitted; the caller rewrites to
/// `content` and lets the normal top-level ladder reparse it, so e.g. `#+TITLE:` becomes a
/// Directive there.
fn md_heading_split_opener(
    content: &str,
    input: &str,
    content_off: usize,
    i: usize,
    hi: usize,
    body_end: usize,
    followed_by_nl: bool,
    end_trie: &EndTrie,
    drawer_end_idxs: &[usize],
    drawer_cursor: &mut usize,
    fence_lines: &[usize],
    fence_cursor: &mut usize,
    raw_html_scan: &mut RawHtmlScan,
) -> bool {
    // Drawer.parse: markdown properties, parse2 `#+KEY:`, and org-style drawers with a
    // matching `:END:` inside this body.
    if property(content).is_some() || directive_property(content).is_some() {
        return true;
    }
    if drawer_begin(content)
        .and_then(|_| find_drawer_end(drawer_end_idxs, drawer_cursor, i))
        .is_some_and(|close| close < hi)
    {
        return true;
    }
    // Hr, Table, Latex_env.
    if is_hr(content)
        || md_table_line(content, followed_by_nl)
        || crate::inline::parse_latex_env(
            &input[..body_end],
            content_off,
            content_off + content.len(),
        )
        .is_some()
    {
        return true;
    }
    // Block.parse succeeds only for genuinely closed block forms where a closer is required.
    if md_quote_first_slice(content, followed_by_nl).is_some() {
        return true;
    }
    if let Some(name) = callout_begin(content) {
        return end_trie.find(&name, i).is_some_and(|close| close < hi);
    }
    if fence_marker(content).is_some() {
        return find_matching_fence(fence_lines, fence_cursor, i).is_some_and(|close| close < hi);
    }
    if displayed_math_opener(content)
        .and_then(|off| find_displayed_math_close(input, content_off + off, body_end))
        .is_some()
        || raw_html_block_start(content)
            && raw_html_end_at(input, content_off, body_end, raw_html_scan).is_some()
    {
        return true;
    }
    // Footnote.parse. Paragraph is the sentinel and therefore returns false.
    md_footnote_def_start(content)
        .and_then(|(_, body)| md_footnote_body_line(body, followed_by_nl))
        .is_some()
}

struct MdCommentCapture {
    text: String,
    span_start: usize,
    span_end: usize,
    eol_line: usize,
    next: usize,
}

#[inline]
fn md_view_abs_start(line: &Line<'_>, view: &str) -> usize {
    // scan-owner: (a2) caller-owned slice/helper — suffix assertion on current line view
    debug_assert!(line.text.ends_with(view));
    line.start + line.text.len() - view.len()
}

fn md_comment_capture(
    lines: &[Line<'_>],
    i: usize,
    hi: usize,
    strip_ctx: StripCtx<'_>,
    first_view: &str,
    html_scan: &mut MdHtmlCommentScan,
) -> Option<MdCommentCapture> {
    md_line_comment_capture(lines, i, first_view)
        .or_else(|| md_html_comment_capture(lines, i, hi, strip_ctx, first_view, html_scan))
}

fn md_line_comment_capture(
    lines: &[Line<'_>],
    i: usize,
    first_view: &str,
) -> Option<MdCommentCapture> {
    let lead = mldoc_spaces_len(first_view);
    let body = first_view[lead..].strip_prefix("[//]: #")?;
    let body = mldoc_trim_spaces_start(body);
    if body.is_empty() {
        return None;
    }
    crate::metrics::scan_work(body.len());
    let start = md_view_abs_start(&lines[i], first_view) + lead;
    Some(MdCommentCapture {
        text: body.to_string(),
        span_start: start,
        span_end: md_view_abs_start(&lines[i], first_view) + first_view.len(),
        eol_line: i,
        next: i + 1,
    })
}

fn md_html_comment_opener(first_view: &str) -> Option<usize> {
    // scan-owner: (a2) caller-owned slice/helper — current-line HTML comment opener probe
    let tail = first_view
        .strip_prefix("<!---")
        .or_else(|| first_view.strip_prefix("<!--"))?;
    if !tail.is_empty() {
        return None;
    }
    Some(0)
}

fn md_html_comment_capture(
    lines: &[Line<'_>],
    i: usize,
    hi: usize,
    strip_ctx: StripCtx<'_>,
    first_view: &str,
    scan: &mut MdHtmlCommentScan,
) -> Option<MdCommentCapture> {
    let lead = md_html_comment_opener(first_view)?;
    if !line_has_eol(&lines[i]) {
        return None;
    }
    let span_start = md_view_abs_start(&lines[i], first_view) + lead;
    let scan_start = i + 1;
    if scan.has_no_close_from(scan_start) {
        return None;
    }
    let mut k = i + 1;
    while k < hi {
        let view = line_text(lines, k, strip_ctx);
        if ocaml_trim(view) == "-->" {
            let close_start = md_view_abs_start(&lines[k], view);
            let mut text = String::new();
            for p in scan_start..k {
                let body_view = line_text(lines, p, strip_ctx);
                crate::metrics::scan_work(body_view.len());
                text.push_str(body_view);
                if line_has_eol(&lines[p]) {
                    crate::metrics::scan_work(1);
                    text.push('\n');
                }
            }
            return Some(MdCommentCapture {
                text,
                span_start,
                span_end: close_start + view.len(),
                eol_line: k,
                next: k + 1,
            });
        }
        crate::metrics::scan_work(view.len());
        if line_has_eol(&lines[k]) {
            crate::metrics::scan_work(1);
        }
        k += 1;
    }
    scan.record_no_close_from(scan_start);
    None
}

/// Language of a fence from its info string (the text after the ``` run): mldoc's
/// `language` is the FIRST whitespace-delimited token (`clj :results` → `clj`, the
/// `:results` is a separate `options` field we don't model).
fn fence_lang(info: &str) -> String {
    let info = mldoc_trim_spaces_start(info);
    let end = info.bytes().take_while(|&b| !mldoc_is_space(b)).count();
    crate::metrics::scan_work(end + usize::from(end < info.len()));
    crate::metrics::scan_work(end);
    info[..end].to_string()
}

/// A code-fence marker line: 3+ ` or ~ after optional leading whitespace (Logseq
/// indents fences under bullets). Returns (marker char, byte offset just past the
/// run — i.e. where the language tag begins).
fn fence_marker(s: &str) -> Option<(u8, usize)> {
    let b = s.as_bytes();
    let ws = mldoc_spaces_len(s);
    let c = *b.get(ws)?;
    if c != b'`' && c != b'~' {
        return None;
    }
    let mut k = ws;
    while k < b.len() && b[k] == c {
        k += 1;
    }
    crate::metrics::scan_work(k - ws + usize::from(k < b.len()));
    // mldoc's fence marker is EXACTLY 3 chars: a 3+ run opens/closes, but only the first 3 are
    // the marker — extra run chars (and the rest of the line) are the info/lang string. So the
    // info begins at `ws + 3`, not past the whole run (`####js` → lang "`js", not "js").
    if k - ws >= 3 {
        Some((c, ws + 3))
    } else {
        None
    }
}

/// Fence closer path (`block0.ml:67-70`): `String.trim line` before `starts_with`.
/// OCaml trims FF but not SUB, unlike opener `between_eols` / `spaces`.
fn fence_closer_marker(s: &str) -> Option<(u8, usize)> {
    let b0 = s.as_bytes();
    let mut off = 0usize;
    while off < b0.len() && crate::block_common::ocaml_trim_byte(b0[off]) {
        off += 1;
    }
    crate::metrics::scan_work(off + usize::from(off < b0.len()));
    let t = ocaml_trim_end(&s[off..]);
    let b = t.as_bytes();
    let c = *b.first()?;
    if c != b'`' && c != b'~' {
        return None;
    }
    let mut k = 0usize;
    while k < b.len() && b[k] == c {
        k += 1;
    }
    crate::metrics::scan_work(k + usize::from(k < b.len()));
    (k >= 3).then_some((c, off + 3))
}

/// Heading detection, allowing leading whitespace. Returns `(level, size, hend)`:
/// `level` = 1 + leading-ws count (mldoc bumps `level` per leading space/tab,
/// uncapped — it does NOT apply CommonMark's ≤3-space rule), `size` = the `#`-count
/// (uncapped), and `hend` = the within-line byte index just past the `#`-run. A
/// space/tab must follow the hashes — or the line is just (ws +) the hashes. `None`
/// when the first non-ws char isn't such a `#`-run.
// scan-owner: (a2) caller-owned line helper — heading marker run scan on current line
fn heading_at(s: &str) -> Option<(u32, u32, usize)> {
    let lw = mldoc_spaces_len(s);
    let rest0 = &s[lw..];
    let hashes = rest0.bytes().take_while(|&b| b == b'#').count();
    crate::metrics::scan_work(hashes + usize::from(hashes < rest0.len()));
    if hashes == 0 {
        return None;
    }
    let rest = &rest0[hashes..];
    if mldoc_heading_boundary(rest) {
        Some((1 + lw as u32, hashes as u32, lw + hashes))
    } else {
        None
    }
}

fn is_hr(s: &str) -> bool {
    let t = mldoc_trim_spaces(s);
    if t.len() < 3 {
        return false;
    }
    let c = t.as_bytes()[0];
    crate::metrics::scan_work(t.len());
    (c == b'-' || c == b'*' || c == b'_') && t.bytes().all(|b| b == c)
}

/// `(ws)- ` (or a lone `(ws)-` at end-of-line) ⇒ bullet of level `1 + ws` (each
/// space/tab counts 1). mldoc (heading0) accepts `-` followed by a space/tab OR
/// end-of-line (`- ` and a bare `-` are both empty bullets), OR directly by an ATX
/// heading run (`-## x` → bullet with size 2, no space needed; but `-#x`/`-x` are not).
fn dash_bullet_level(s: &str) -> Option<u32> {
    let ws = mldoc_spaces_len(s);
    let rest = &s[ws..];
    let after = rest.strip_prefix('-')?;
    if mldoc_heading_boundary(after) || atx_size(after).0.is_some() {
        Some(1 + ws as u32)
    } else {
        None
    }
}

/// A parsed markdown list marker (mldoc `format_checkbox_parser` + the first content line),
/// PLUS the raw body offset after `marker + ws + checkbox + spaces` (before `collect_list_md`
/// applies the per-line `String.trim` mldoc does at content join).
struct MdMarker {
    ordered: bool,
    number: Option<u32>,
    checkbox: Option<bool>,
    indent: u32,
    body_start: usize,
}

/// Parse a markdown list marker (`*`/`+` then ws, or `N.` then ws; mldoc `format_parser` for
/// `is_markdown`: `+`/`*` always, plus ordered `digits '.'`). Requires non-empty content after
/// any checkbox (mldoc's `take_till1` needs ≥1 char) — a bare `* `/`+ `/`1. `/`* [ ]` yields None
/// (those fall through to a Paragraph). `-` is a Bullet in markdown, never a list marker; `N)` is
/// not a list. The body is the raw rest after the marker+ws+checkbox+spaces.
fn md_marker(s: &str) -> Option<MdMarker> {
    let ws = mldoc_spaces_len(s);
    let rest = &s[ws..];
    let mk = |ordered, number, content: &str| {
        let (checkbox, body) = split_checkbox(content);
        if ocaml_trim(body).is_empty() {
            return None;
        }
        Some(MdMarker {
            ordered,
            number,
            checkbox,
            indent: ws as u32,
            body_start: s.len() - body.len(),
        })
    };
    // unordered * or +
    if let Some(after) = rest.strip_prefix('*').or_else(|| rest.strip_prefix('+')) {
        if after.as_bytes().first().is_some_and(|&b| mldoc_is_space(b)) {
            return mk(false, None, mldoc_trim_spaces_start(after));
        }
    }
    // ordered N.  (NOT N))
    let digits = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
    crate::metrics::scan_work(digits + usize::from(digits < rest.len()));
    if digits > 0 {
        if let Some(after) = rest[digits..].strip_prefix('.') {
            if after.as_bytes().first().is_some_and(|&b| mldoc_is_space(b)) {
                if let Ok(number) = rest[..digits].parse::<u32>() {
                    return mk(true, Some(number), mldoc_trim_spaces_start(after));
                }
            }
        }
    }
    None
}

/// mldoc `check_listitem` (markdown branch): `(indent, is_item, is_heading)`. `is_item` marks a
/// line as a *list-item shape* for the continuation logic — BROADER than a parseable marker: a
/// leading integer (`Scanf "%d"` on the trimmed line, even `12abc`/`-5`) is `is_item` regardless
/// of a following `.`; `+ ` and `* ` (at ANY indent in markdown) are `is_item`. `is_heading` is a
/// `-`-bullet line (`"- "`, or a lone `-`) — it ENDS an item's content (the `-` becomes a Bullet),
/// it does NOT fold. The mismatch between `is_item` and the parseable `md_marker` (which fails on
/// a leading int that is not `N. `) is exactly what drives the collapse.
fn check_listitem_md(line: &str) -> (u32, bool, bool) {
    let indent = leading_ws(line);
    if scan_leading_int(ocaml_trim(line)) {
        return (indent as u32, true, false);
    }
    let b = line.as_bytes();
    if b.len() >= indent + 2 {
        let (p0, p1) = (b[indent], b[indent + 1]);
        let is_item = (p0 == b'+' && p1 == b' ') || (p0 == b'*' && p1 == b' ');
        let is_heading = p0 == b'-' && p1 == b' ';
        (indent as u32, is_item, is_heading)
    } else if b.len() >= indent + 1 {
        (indent as u32, false, b[indent] == b'-')
    } else {
        (indent as u32, false, false)
    }
}

/// mldoc `Scanf.sscanf (String.trim line) "%d"`: does the (already-trimmed) string begin with an
/// integer (optional `+`/`-` then ≥1 digit)? (Mirrors org's identical helper.)
fn scan_leading_int(t: &str) -> bool {
    let b = t.as_bytes();
    let i = if matches!(b.first(), Some(b'+' | b'-')) {
        1
    } else {
        0
    };
    b.get(i).is_some_and(u8::is_ascii_digit)
}

/// mldoc `lists0.ml` `definition` (markdown, UNORDERED items only): a `name :: ` item splits its
/// trimmed-joined content into (`name` inline, description). `end_string " ::"` matched with
/// `consume:All` only succeeds when the FIRST " ::" is at the very END of the content — so it
/// fires iff content == `<name> ::` with `<name>` non-empty and containing no earlier " ::"; the
/// description is then always "" (the `>= l+1` branch is dead under `consume:All`). `* term :: x`
/// / `* term ::\n…` do NOT fire (something follows the first " ::"); `* term ::` → name "term",
/// content "". Returns `(name_inline, stripped_content)`; `None` = no split (content unchanged).
fn md_definition_split(
    content: &str,
    origin: &OriginMap,
    source_body: &str,
) -> Option<(Vec<Inline>, String, OriginMap)> {
    let found = content.find(" ::");
    crate::metrics::scan_work(found.map_or(content.len(), |pos| pos + 3));
    let pos = found?;
    if pos + 3 != content.len() {
        return None; // the first " ::" is not at the end ⇒ consume:All fails ⇒ no definition
    }
    let name = &content[..pos];
    if name.is_empty() {
        return None; // `take_while1` needs ≥1 char before " ::"
    }
    let mut name_cursor = OriginCursor::new();
    let inl = stub_inline_mapped(
        name,
        0,
        content,
        Some(origin),
        source_body,
        &mut name_cursor,
    );
    Some((inl, String::new(), OriginMap::new()))
}

/// A (possibly partial) list collapse — mldoc's recursive list parser failed on a deeper
/// continuation that is a list-item shape but NOT a parseable marker. `kept` is the `List` of
/// items parsed before the failing item (None if none survive — a full collapse → the start
/// line re-parses as a Paragraph); `resume` is the line the document parser resumes at (the
/// failing/first-unkept item's marker); `trigger` memoises the collapse region (`collapse_floor`,
/// for linearity). Mirrors org's identical struct.
struct Collapse {
    kept: Option<Block>,
    resume: usize,
    trigger: usize,
}

/// Collect a markdown list starting at line `start` — a faithful port of mldoc's shared
/// `lists0.ml` list parser (markdown branch). Each item folds its indented multi-line
/// continuation (de-indented via per-line `String.trim`) into its content, re-parsed with the
/// list-item content grammar (`reparse_item_content`, inheriting `in_quote`); deeper is-item
/// lines become children via the flat sequence + `nest_items`. UNORDERED items run `md_definition_split`.
///
/// COLLAPSE: a continuation that is a list-item shape (`check_listitem_md`) DEEPER than the
/// current item but NOT a parseable marker there (`md_marker` None — a leading int that is not
/// `N. `) makes the item's child `list_parser` fail. In mldoc that failure bubbles up through
/// every item that is *first at its level*, terminating at (and keeping) the first ancestor level
/// with a prior sibling; the failing item onward re-parses as a Paragraph. `collapse_resume`
/// reproduces that bubble from the flat indent sequence.
///
/// `hi` bounds every scan to THIS body (a list inside a callout window must not absorb the
/// `#+END_…` closer); at the top level `hi == lines.len()` (no-op).
fn collect_list_md(
    lines: &[Line],
    start: usize,
    hi: usize,
    in_quote: bool,
    input: &str,
    origin: Option<&OriginMap>,
    source_body: &str,
    origin_cursor: &mut OriginCursor,
) -> Result<(Block, usize), Collapse> {
    let mut flat: Vec<ListItem> = Vec::new();
    let mut flat_boundaries: Vec<bool> = Vec::new();
    let mut flat_lines: Vec<usize> = Vec::new();
    let mut flat_indents: Vec<u32> = Vec::new();
    let mut flat_cursors: Vec<OriginCursor> = Vec::new();
    let start_cursor = *origin_cursor;
    let mut after_two_eols = false;
    let mut i = start;
    while i < hi {
        let t = lines[i].text;
        // terminator at a would-be marker position: a blank line, or any non-marker line (a
        // `#` heading / `-` bullet is the mldoc `Heading.parse` breakout — never an `md_marker`).
        if t.is_empty() {
            break;
        }
        let marker = match md_marker(t) {
            Some(m) => m,
            None => break,
        };
        let boundary_before = after_two_eols;
        after_two_eols = false;
        let cur_indent = marker.indent;
        // content = first line (marker body) + folded indented continuation lines, each trimmed.
        let mut joined = String::new();
        let mut joined_map = OriginMap::new();
        let mut item_origin_cursor = *origin_cursor;
        let first_raw = &lines[i].text[marker.body_start..];
        append_view_with_origin(
            &mut joined,
            &mut joined_map,
            &mut item_origin_cursor,
            input,
            origin,
            ocaml_trim(first_raw),
        );
        let mut last_content_line = i;
        let mut j = i + 1;
        let mut trigger: Option<usize> = None;
        loop {
            if j >= hi {
                break; // EOF / body boundary ends this item's content
            }
            let cl = lines[j].text;
            if cl.is_empty() {
                j += 1; // mldoc `two_eols`: a (truly) blank line ends the content AND is consumed
                after_two_eols = true;
                break;
            }
            let (ci, is_item, is_heading) = check_listitem_md(cl);
            if ci == 0 && !cl.as_bytes().first().is_some_and(|&b| mldoc_is_space(b)) {
                break; // a col-0 line ends the content (left for the outer loop)
            }
            if is_heading {
                break; // a `-` bullet line ends the content (left to become a Bullet)
            }
            if is_item {
                if ci > cur_indent && md_marker(cl).is_none() {
                    trigger = Some(j); // COLLAPSE trigger (deeper unparseable list-item shape)
                }
                break; // child / breakout / collapse — handled below
            }
            append_line_joiner(
                &mut joined,
                &mut joined_map,
                &mut item_origin_cursor,
                lines,
                last_content_line,
                origin,
            );
            append_view_with_origin(
                &mut joined,
                &mut joined_map,
                &mut item_origin_cursor,
                input,
                origin,
                ocaml_trim(cl),
            );
            last_content_line = j;
            j += 1;
        }
        if let Some(trigger) = trigger {
            // The failing item P is the one at line `i` (indent `cur_indent`), NOT pushed.
            let r = collapse_resume(&flat_indents, cur_indent);
            let resume = if r < flat_lines.len() {
                flat_lines[r]
            } else {
                i
            };
            *origin_cursor = if r == 0 {
                start_cursor
            } else {
                flat_cursors[r - 1]
            };
            flat.truncate(r);
            flat_boundaries.truncate(r);
            let kept = if flat.is_empty() {
                None
            } else {
                let items = std::mem::take(&mut flat);
                let boundaries = std::mem::take(&mut flat_boundaries);
                Some(Block::List {
                    items: crate::projection::nest_items_with_boundaries(items, boundaries),
                    span: Some(Span(lines[start].start, lines[resume - 1].end)),
                })
            };
            return Err(Collapse {
                kept,
                resume,
                trigger,
            });
        }
        // mldoc: `content = List.map String.trim content |> concat "\n"`, then UNORDERED items
        // run `definition` (which may strip a trailing `name ::` and empty the content).
        let (name, content_str, content_map) = if marker.ordered {
            (Vec::new(), joined, joined_map)
        } else {
            match md_definition_split(&joined, &joined_map, source_body) {
                Some((name, stripped, stripped_map)) => (name, stripped, stripped_map),
                None => (Vec::new(), joined, joined_map),
            }
        };
        flat.push(ListItem {
            ordered: marker.ordered,
            number: marker.number,
            indent: cur_indent,
            content: reparse_item_content(&content_str, &content_map, in_quote, source_body),
            items: vec![],
            name,
            checkbox: marker.checkbox,
            checkbox_span: None,
        });
        flat_boundaries.push(boundary_before);
        *origin_cursor = item_origin_cursor;
        flat_cursors.push(item_origin_cursor);
        flat_lines.push(i);
        flat_indents.push(cur_indent);
        i = j;
    }
    if flat.is_empty() {
        // defensive: the caller gates on `md_marker`, so unreachable.
        return Err(Collapse {
            kept: None,
            resume: start,
            trigger: start,
        });
    }
    let span = Some(Span(lines[start].start, lines[i - 1].end));
    Ok((
        Block::List {
            items: crate::projection::nest_items_with_boundaries(flat, flat_boundaries),
            span,
        },
        i,
    ))
}

/// Given the indents of the successfully-collected list items and the indent of the failing item
/// P (conceptually at index `flat_indents.len()`), return the flat index `r` such that items
/// `[0, r)` are kept and the resume point is item `r`'s marker (or P's marker if `r ==
/// flat_indents.len()`). Walks up while the current item is the *first at its level* (its nearest
/// shallower-or-equal predecessor is strictly shallower — a parent, not a prior sibling), matching
/// mldoc's failure bubble-up. Mirrors org's identical helper.
fn collapse_resume(flat_indents: &[u32], p_indent: u32) -> usize {
    let mut cur_indent = p_indent;
    let mut cur_index = flat_indents.len();
    loop {
        crate::metrics::scan_work(cur_index);
        let q = (0..cur_index)
            .rev()
            .find(|&j| flat_indents[j] <= cur_indent);
        match q {
            None => return cur_index, // first item overall
            Some(j) if flat_indents[j] == cur_indent => return cur_index, // prior sibling
            Some(j) => {
                cur_index = j; // a parent → bubble up
                cur_indent = flat_indents[j];
            }
        }
    }
}

/// A post-`>` core that makes the WHOLE `>` line a plain Paragraph (mldoc does not open
/// a blockquote for these): a lone `-`/`#` outline marker (`- x`/`# x`/bare `-`/`#`) or
/// an `id::` property. NOTE `##`/`-x`/`* `/`+ `/`N.` are NOT triggers (those DO open a
/// quote; `*`/`+`/`N.` then parse as a List inside it). C2.
fn quote_para_trigger(core: &str) -> bool {
    core == "#"
        || core.starts_with("# ")
        || core == "-"
        || core.starts_with("- ")
        || crate::block_common::starts_with_id_prop(core)
}

/// First line of a markdown blockquote (mldoc `md_blockquote = char '>' *> lines_while …`):
/// the opener consumes one `>` (`char '>'`) and `lines_while`'s first item may strip a SECOND
/// `>` followed only by spaces and eol, yielding an empty first body line (`>>\n`, `> >\n`).
/// Otherwise the de-`>`'d content must be non-empty and must not start a new block
/// (`- `/`# `/`id:: `/bare `-`/`#`). Returns the content as a SUFFIX slice (no alloc) so the
/// streaming driver peels in place. F1/F5.
fn md_quote_first_slice(s: &str, has_eol: bool) -> Option<&str> {
    let r1 = mldoc_trim_spaces_start(s).strip_prefix('>')?;
    let r1 = mldoc_trim_spaces_start(r1);
    let (content, had_second_gt) = match r1.strip_prefix('>') {
        Some(r2) => (mldoc_trim_spaces_start(r2), true),
        None => (r1, false),
    };
    if content.is_empty() {
        return (had_second_gt && has_eol).then_some(content);
    }
    if quote_para_trigger(content) {
        return None;
    }
    Some(content)
}

/// One CONTINUATION line of a markdown blockquote body (mldoc `lines_while`): a `>`(+ws)-only
/// line → `Some("")` (an empty body line) only when it has an eol; else strip ONE optional `>` (+ws)
/// and keep the rest (lazy — a non-`>` line still continues). `None` STOPS the run: a blank line
/// (no `>`), EOF bare `>`, or a de-`>`'d line that starts a new block. Strips exactly ONE `>` (the F5
/// fix vs the old recursive flatten). Borrowing suffix slice. F1/F5.
fn md_quote_cont_line_slice(s: &str, has_eol: bool) -> Option<&str> {
    let t = mldoc_trim_spaces_start(s);
    let had_gt = t.starts_with('>');
    let rest = if had_gt {
        mldoc_trim_spaces_start(&t[1..])
    } else {
        t
    };
    if rest.is_empty() {
        return if had_gt && has_eol { Some("") } else { None };
    }
    if quote_para_trigger(rest) {
        return None;
    }
    Some(rest)
}

/// The §3 `>`-quote fallback (org `streaming_reparse` analog): a `>`-quote body containing a
/// fence / `#+BEGIN_X` callout / LaTeX env / block hiccup — constructs whose recognizers don't
/// tolerate literal `>`s — is de-`>`'d and reparsed once through the md driver with
/// `in_quote = true`. Re-bulleted `#+BEGIN_X` bodies (P2) and the `>`-quote staircase (P3c) are
/// now frames and no longer reach here. Guarded by `GT_FALLBACK_NEST_CAP` so construct-in-`>`-quote
/// nesting degrades gracefully (flat Paragraph past 64) instead of a parse-time SIGABRT — mldoc
/// overflows on the same shape. See the const's doc.
fn reparse_block_content(residual: &str, origin: &OriginMap, source_body: &str) -> Vec<Block> {
    let depth = MD_BLOCK_DEPTH.with(|c| c.get());
    if depth >= GT_FALLBACK_NEST_CAP {
        if residual.is_empty() {
            Vec::new()
        } else {
            let mut cursor = OriginCursor::new();
            vec![Block::Paragraph {
                inline: stub_inline_mapped(
                    residual,
                    0,
                    residual,
                    Some(origin),
                    source_body,
                    &mut cursor,
                ),
                span: Some(Span(0, residual.len())),
            }]
        }
    } else {
        MD_BLOCK_DEPTH.with(|c| c.set(depth + 1));
        let o = parse_md_streaming(residual, true, false, Some(origin), source_body);
        MD_BLOCK_DEPTH.with(|c| c.set(depth));
        o
    }
}

/// Re-parse a markdown list item's folded content (de-indented continuation lines, joined
/// with `\n`) through the md driver with the list-item content grammar (mldoc's
/// `list_content_parsers`: in-block-content MINUS Lists, MINUS Directive at the document
/// level). `in_quote` is inherited from the list's enclosing frame (a list inside a `>`-quote
/// keeps Directive in its item content — mldoc instantiates `Lists.parse` with the WITH-Directive
/// `list_content_parsers` inside `block_content_parsers`). List re-entry is disabled by `in_item`,
/// so this is depth-1 (any nested callout/quote inside the content takes the guarded
/// `reparse_block_content` path) — no extra depth guard needed, mirroring org's `streaming_reparse`.
/// mldoc's content reparse falls back to a single empty Paragraph on an empty content string
/// (`definition` may strip a `name ::` item to ""), so an empty reparse yields `[Paragraph []]`.
fn reparse_item_content(
    content: &str,
    origin: &OriginMap,
    in_quote: bool,
    source_body: &str,
) -> Vec<Block> {
    if content.is_empty() {
        return vec![Block::Paragraph {
            inline: Vec::new(),
            span: None,
        }];
    }
    parse_md_streaming(content, in_quote, true, Some(origin), source_body)
}

struct MdPropertyFold {
    props: Vec<Property>,
    next: usize,
    span_end: usize,
}

fn fold_md_property_group<'a>(
    first: (String, String),
    first_end: usize,
    lines: &[Line<'a>],
    mut cur: usize,
    hi: usize,
    strip_ctx: StripCtx<'_>,
    drawer_end_idxs: &[usize],
    drawer_cursor: &mut usize,
) -> MdPropertyFold {
    let mut props = vec![Property::parse1(first)];
    let mut span_end = first_end;

    while cur < hi {
        crate::metrics::scan_work(1);
        let text = line_text(lines, cur, strip_ctx);
        if let Some(kv) = property(text) {
            props.push(Property::parse1(kv));
            span_end = lines[cur].end;
            cur += 1;
            continue;
        }
        if let Some(kv) = directive_property(text) {
            props.push(Property::parse2(kv));
            span_end = lines[cur].end;
            cur += 1;
            continue;
        }
        if let Some((drawer_props, next, end)) = fold_adjacent_md_properties_drawer(
            lines,
            cur,
            hi,
            strip_ctx,
            drawer_end_idxs,
            drawer_cursor,
        ) {
            props.extend(drawer_props);
            span_end = end;
            cur = next;
            continue;
        }
        if text.is_empty() {
            let mut k = cur + 1;
            while k < hi && line_text(lines, k, strip_ctx).is_empty() {
                crate::metrics::scan_work(1);
                k += 1;
            }
            if k < hi {
                if let Some(kv) = directive_property(line_text(lines, k, strip_ctx)) {
                    props.push(Property::parse2(kv));
                    span_end = lines[k].end;
                    cur = k + 1;
                    continue;
                }
            }
        }
        break;
    }

    MdPropertyFold {
        props,
        next: cur,
        span_end,
    }
}

fn fold_adjacent_md_properties_drawer<'a>(
    lines: &[Line<'a>],
    opener: usize,
    hi: usize,
    strip_ctx: StripCtx<'_>,
    drawer_end_idxs: &[usize],
    drawer_cursor: &mut usize,
) -> Option<(Vec<Property>, usize, usize)> {
    if !line_text(lines, opener, strip_ctx)
        .trim_start_matches(|c| matches!(c, ' ' | '\t' | '\x0c' | '\x1a'))
        .eq_ignore_ascii_case(":PROPERTIES:")
    {
        return None;
    }
    let close = find_drawer_end(drawer_end_idxs, drawer_cursor, opener)?;
    if close >= hi {
        return None;
    }
    let mut props = Vec::new();
    for k in opener + 1..close {
        crate::metrics::scan_work(1);
        props.push(drawer_property(line_text(lines, k, strip_ctx)).map(Property::parse1)?);
    }
    Some((props, close + 1, lines[close].end))
}

struct MdFootnoteFold {
    name: String,
    body: String,
    body_map: OriginMap,
    next: usize,
}

fn fold_md_footnote_def<'a>(
    first: &'a str,
    first_line: usize,
    lines: &[Line<'a>],
    hi: usize,
    input: &str,
    origin: Option<&OriginMap>,
    strip_ctx: StripCtx<'_>,
) -> Option<MdFootnoteFold> {
    let (name, first_body) = md_footnote_def_start(first)?;
    let first_body = md_footnote_body_line(first_body, line_has_nl(input, &lines[first_line]))?;
    let mut body = String::new();
    let mut body_map = OriginMap::new();
    let mut body_cursor = OriginCursor::new();
    append_view_with_origin(
        &mut body,
        &mut body_map,
        &mut body_cursor,
        input,
        origin,
        first_body,
    );
    let mut last_content_line = first_line;
    let mut j = first_line + 1;
    while j < hi {
        crate::metrics::scan_work(1);
        match md_footnote_body_line(
            line_text(lines, j, strip_ctx),
            line_has_nl(input, &lines[j]),
        ) {
            Some(content) => {
                append_line_joiner(
                    &mut body,
                    &mut body_map,
                    &mut body_cursor,
                    lines,
                    last_content_line,
                    origin,
                );
                append_view_with_origin(
                    &mut body,
                    &mut body_map,
                    &mut body_cursor,
                    input,
                    origin,
                    content,
                );
                last_content_line = j;
                j += 1;
            }
            None => break,
        }
    }
    while j < hi && lines[j].text.is_empty() {
        crate::metrics::scan_work(1);
        j += 1;
    }
    Some(MdFootnoteFold {
        name,
        body,
        body_map,
        next: j,
    })
}

fn md_footnote_def_start(s: &str) -> Option<(String, &str)> {
    let rest = mldoc_trim_spaces_start(s).strip_prefix("[^")?;
    let bytes = rest.as_bytes();
    let mut end = 0usize;
    while end < bytes.len() {
        let b = bytes[end];
        if b == b']' {
            break;
        }
        if b == b'\n' || b == b'\r' || mldoc_is_space(b) {
            return None;
        }
        end += 1;
    }
    crate::metrics::scan_work(end + usize::from(end < bytes.len()));
    if end == 0 || bytes.get(end) != Some(&b']') {
        return None;
    }
    let after = rest[end + 1..].strip_prefix(':')?;
    crate::metrics::scan_work(end);
    Some((rest[..end].to_string(), mldoc_trim_spaces_start(after)))
}

fn md_footnote_body_line(text: &str, followed_by_nl: bool) -> Option<&str> {
    let start = mldoc_spaces_len(text);
    let rest = &text[start..];
    let bytes = rest.as_bytes();
    let first = *bytes.first()?;
    if matches!(first, b'-' | b'*' | b'#' | b'[' | b'\r' | b'\n') {
        return None;
    }
    let eol = bytes.iter().position(|&b| b == b'\r' || b == b'\n');
    crate::metrics::scan_work(eol.map_or(bytes.len(), |pos| pos + 1));
    let core_len = eol.unwrap_or(bytes.len());
    if core_len < 2 {
        return None;
    }
    if let Some(pos) = eol {
        if bytes[pos] != b'\r' || pos != bytes.len() - 1 || !followed_by_nl {
            return None;
        }
    }
    Some(&rest[..core_len])
}

/// `#+name: value` org directive line, folded into an adjacent markdown property
/// drawer (mldoc drawer.ml `parse2`). Returns (name, value).
fn directive_property(s: &str) -> Option<(String, String)> {
    let t = mldoc_trim_spaces_start(s).strip_prefix("#+")?;
    let found = t.find(':');
    crate::metrics::scan_work(found.map_or(t.len(), |pos| pos + 1));
    let pos = found?;
    let key = &t[..pos];
    crate::metrics::scan_work(key.len());
    if key.is_empty()
        || key
            .bytes()
            .any(|b| b == b':' || b == b'\n' || b == b'\r' || mldoc_is_space(b))
    {
        return None;
    }
    let value = mldoc_trim_spaces_start(&t[pos + 1..]);
    crate::metrics::scan_work(key.len() + value.len());
    Some((key.to_string(), value.to_string()))
}

/// Does line `s` OPEN a markdown definition (a `: <def>` line)? mldoc
/// `markdown_definition.ml`: `spaces *> ':' *> ws(≥1) *> term_definition` where the
/// first `l` is `spaces *> satisfy(∉ ':' '#' eol) *> line(take_till1 eol)` — so after
/// the `:` and its required whitespace there must be ≥2 non-eol BYTES whose first is
/// not `:`/`#` (the quirky take_till1-after-satisfy gives the ≥2-byte rule, e.g. `: a`
/// is NOT a def but `: ab` and `: é` are).
fn is_def_opener(s: &str) -> bool {
    let rest = match mldoc_trim_spaces_start(s).strip_prefix(':') {
        Some(r) => r,
        None => return false,
    };
    // ws = take_while1 is_space: ≥1 MSPACE required (`:nospace` is not a def).
    if !rest.as_bytes().first().is_some_and(|&b| mldoc_is_space(b)) {
        return false;
    }
    def_line_content_ok(mldoc_trim_spaces_start(rest))
}

/// A definition continuation line (mldoc term_definition `l`): after leading spaces,
/// the same ≥2-byte / first-∉`:`#` rule (`: ab\nx` stops at `ab`; `: ab\ncc` joins).
fn is_def_continuation(s: &str) -> bool {
    def_line_content_ok(mldoc_trim_spaces_start(s))
}

/// The shared `satisfy(∉ ':' '#' eol) *> take_till1 eol` test on the content (already
/// leading-space-stripped): first byte ∉ {`:`,`#`,CR,LF}, and ≥1 more non-eol byte.
fn def_line_content_ok(content: &str) -> bool {
    let bytes = content.as_bytes();
    if bytes.len() < 2 {
        return false;
    }
    !matches!(bytes[0], b':' | b'#' | b'\r' | b'\n') && !matches!(bytes[1], b'\r' | b'\n')
}

/// Build the markdown definition list whose first term is `lines[i]`.
///
/// mldoc parses `many1 (definition_parse <* optional eols)`: each definition has one term
/// and one-or-more `:` bodies, and true-empty lines after a definition are absorbed before
/// trying the next term. Whitespace-only lines are never eols here.
fn build_def_list(
    lines: &[Line],
    i: usize,
    hi: usize,
    input: &str,
    origin: Option<&OriginMap>,
    source_body: &str,
    origin_cursor: &mut OriginCursor,
    strip_ctx: StripCtx<'_>,
) -> (Vec<ListItem>, usize) {
    // All scans are bounded by `hi`: at the top level `hi == lines.len()` (identical to
    // before); inside a callout body the closer line (`#+END_X`) is never a def
    // opener/continuation/blank, so the bound matches the legacy body-local scan exactly.
    // Term/body views are strip-aware sub-slices, so inline spans stay source-mapped in callout
    // bodies and de-`>` reparses.
    let mut items = Vec::new();
    let mut term_i = i;
    loop {
        crate::metrics::scan_work(1);
        let term = mldoc_trim_spaces_start(line_text(lines, term_i, strip_ctx)); // name = `spaces *> line`
        let name = stub_inline_mapped(
            term,
            crate::inline::ptr_base(term, input),
            input,
            origin,
            source_body,
            origin_cursor,
        );
        let mut content: Vec<Block> = Vec::new();
        let mut j = term_i + 1;
        while j < hi && is_def_opener(line_text(lines, j, strip_ctx)) {
            crate::metrics::scan_work(1);
            // item first line: drop `<spaces>:` then the required ws (and any more spaces).
            let line = line_text(lines, j, strip_ctx);
            let first = mldoc_trim_spaces_start(
                mldoc_trim_spaces_start(line)
                    .strip_prefix(':')
                    .unwrap_or(""),
            );
            let mut item_text = String::new();
            let mut item_map = OriginMap::new();
            append_view_with_origin(
                &mut item_text,
                &mut item_map,
                origin_cursor,
                input,
                origin,
                first,
            );
            let mut last_content_line = j;
            j += 1;
            // continuation lines (non-`:`-leading, same ≥2-byte rule), joined with '\n'.
            while j < hi && is_def_continuation(line_text(lines, j, strip_ctx)) {
                crate::metrics::scan_work(1);
                append_line_joiner(
                    &mut item_text,
                    &mut item_map,
                    origin_cursor,
                    lines,
                    last_content_line,
                    origin,
                );
                append_view_with_origin(
                    &mut item_text,
                    &mut item_map,
                    origin_cursor,
                    input,
                    origin,
                    mldoc_trim_spaces_start(line_text(lines, j, strip_ctx)),
                );
                last_content_line = j;
                j += 1;
            }
            // mldoc inline-parses `String.trim`-ed of the joined item.
            let trimmed = ocaml_trim(&item_text);
            let trim_base = crate::inline::ptr_base(trimmed, &item_text);
            let mut item_map_cursor = OriginCursor::new();
            let inl = stub_inline_mapped(
                trimmed,
                trim_base,
                &item_text,
                Some(&item_map),
                source_body,
                &mut item_map_cursor,
            );
            content.push(Block::Paragraph {
                inline: inl,
                span: None,
            });
        }
        items.push(ListItem {
            ordered: false,
            number: None,
            indent: 0,
            content,
            items: vec![],
            name,
            checkbox: None,
            checkbox_span: None,
        });

        // absorb true-empty lines only (mldoc `definition_parse <* optional eols`).
        while j < hi && line_text(lines, j, strip_ctx).is_empty() {
            crate::metrics::scan_work(1);
            j += 1;
        }
        if j < hi
            && !mldoc_trim_spaces_start(line_text(lines, j, strip_ctx)).is_empty()
            && j + 1 < hi
            && is_def_opener(line_text(lines, j + 1, strip_ctx))
        {
            term_i = j;
        } else {
            return (items, j);
        }
    }
}

fn callout_begin(s: &str) -> Option<String> {
    let t = mldoc_trim_spaces_start(s);
    // `get(..8)` is char-boundary-safe (returns None on a multibyte split).
    if t.get(..8)?.eq_ignore_ascii_case("#+BEGIN_") {
        // mldoc's block name is `take_while1(non-space)` IMMEDIATELY after `#+BEGIN_`: the name
        // is the leading non-ws run, and an empty one (`#+BEGIN_`, or `#+BEGIN_ X` where ws
        // leads) is NOT a block — a plain paragraph. (Do NOT `split_whitespace`-skip leading ws.)
        let rest = &t[8..];
        let n = rest.bytes().take_while(|&b| !mldoc_is_space(b)).count();
        crate::metrics::scan_work(n + usize::from(n < rest.len()));
        (n > 0).then(|| {
            crate::metrics::scan_work(n);
            rest[..n].to_string()
        })
    } else {
        None
    }
}

/// The shared `#+BEGIN_<TYPE>` container dispatch (the md mirror of org): `QUOTE`→`Quote`,
/// anything-else→`Custom{name lowercased}`. SRC/EXAMPLE never reach here — they are raw-body
/// blocks consumed in place (`raw_callout_block`). Reused by BOTH the bare `#+BEGIN_X` opener
/// (step 2) and the re-bulleted `- #+BEGIN_X` opener (step 5 a2) so the two can't drift.
fn callout_builder(name: &str) -> Builder {
    if name.eq_ignore_ascii_case("QUOTE") {
        Builder::Quote
    } else {
        Builder::Custom(name.to_ascii_lowercase())
    }
}

fn raw_callout_block_name(name: &str) -> bool {
    name.eq_ignore_ascii_case("SRC")
        || name.eq_ignore_ascii_case("EXAMPLE")
        || name.eq_ignore_ascii_case("EXPORT")
        || name.eq_ignore_ascii_case("COMMENT")
}

/// Build a body `#+BEGIN_SRC`/`EXAMPLE`/`EXPORT`/`COMMENT` block: the body indent is
/// cleared by mldoc's `block_code_texts`; `Src`'s lang and `Export`'s backend/options
/// are read from `name_src` — the opener line / bullet content. Trailing truly-empty
/// lines are swallowed (mldoc `<* optional eols`), so the returned resume index `ni`
/// skips them. `span_start` is the block's span start (the line start for the bare
/// form, the bullet CONTENT for the re-bulleted form). Shared by step 2 (bare) and
/// step 5 a2 (re-bulleted) so the special block handling can't drift.
fn raw_callout_block(
    name: &str,
    name_src: &str,
    lines: &[Line<'_>],
    i: usize,
    close: usize,
    hi: usize,
    span_start: usize,
    strip_ctx: StripCtx<'_>,
) -> (Block, usize) {
    crate::metrics::scan_work(close.saturating_sub(i + 1));
    let texts: Vec<&str> = (i + 1..close)
        .map(|k| line_text(lines, k, strip_ctx))
        .collect();
    let code = crate::org::block_code_texts(&texts);
    let mut ni = close + 1;
    let mut end = lines[close].end;
    while ni < hi && lines[ni].text.is_empty() {
        crate::metrics::scan_work(1);
        end = lines[ni].end;
        ni += 1;
    }
    let span = Some(Span(span_start, end));
    let block = if name.eq_ignore_ascii_case("SRC") {
        Block::Src {
            lang: crate::org::begin_lang(name_src),
            code,
            span,
            literal: None,
        }
    } else if name.eq_ignore_ascii_case("EXAMPLE") {
        Block::Example {
            code,
            span,
            literal: None,
        }
    } else if name.eq_ignore_ascii_case("EXPORT") {
        let (name, options) = begin_export_fields(name_src);
        Block::Export {
            name,
            options,
            content: code,
            span,
            literal: None,
        }
    } else {
        debug_assert!(name.eq_ignore_ascii_case("COMMENT"));
        Block::CommentBlock {
            content: code,
            span,
            literal: None,
        }
    };
    (block, ni)
}

/// `:NAME:` alone on a line opens a drawer.
fn drawer_begin(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut start = 0;
    while start < bytes.len() && matches!(bytes[start], b' ' | b'\t' | 0x0c | 0x1a) {
        start += 1;
    }
    crate::metrics::scan_work(start + usize::from(start < bytes.len()));
    let inner = s[start..].strip_prefix(':')?.strip_suffix(':')?;
    if inner.is_empty() {
        return None;
    }
    crate::metrics::scan_work(inner.len());
    if inner
        .bytes()
        .all(|b| b != b':' && b != b' ' && b != b'\n' && b != b'\r')
    {
        crate::metrics::scan_work(inner.len());
        Some(inner.to_ascii_lowercase())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projection::Block;

    /// Strip inline spans (added by the source-span feature) so structural `assert_eq!`s over
    /// inline vecs stay span-agnostic — the span invariants are checked separately (lib.rs).
    fn ns(v: &[Inline]) -> Vec<Inline> {
        let mut v = v.to_vec();
        for n in &mut v {
            clear_inline_span_for_test(n);
        }
        v
    }

    fn clear_inline_span_for_test(n: &mut Inline) {
        crate::projection::set_inline_span(n, None);
        match n {
            Inline::Plain { span_map, .. } => *span_map = None,
            Inline::Emphasis { children, .. }
            | Inline::Subscript { children, .. }
            | Inline::Superscript { children, .. }
            | Inline::Tag { children, .. } => {
                for c in children {
                    clear_inline_span_for_test(c);
                }
            }
            Inline::Link { label, .. } => {
                for c in label {
                    clear_inline_span_for_test(c);
                }
            }
            _ => {}
        }
    }

    fn kinds(input: &str) -> Vec<&'static str> {
        parse(input)
            .iter()
            .map(|b| match b {
                Block::Paragraph { .. } => "paragraph",
                Block::Heading { .. } => "heading",
                Block::Bullet { .. } => "bullet",
                Block::List { .. } => "list",
                Block::Src { .. } => "src",
                Block::Export { .. } => "export",
                Block::CommentBlock { .. } => "comment_block",
                Block::Quote { .. } => "quote",
                Block::Custom { .. } => "custom",
                Block::Properties { .. } => "properties",
                Block::Hr { .. } => "hr",
                Block::Table { .. } => "table",
                Block::FootnoteDef { .. } => "footnote_def",
                Block::RawHtml { .. } => "raw_html",
                Block::DisplayedMath { .. } => "displayed_math",
                Block::Drawer { .. } => "drawer",
                Block::Directive { .. } => "directive",
                Block::Comment { .. } => "comment",
                Block::Example { .. } => "example",
                Block::LatexEnv { .. } => "latex_env",
                Block::Hiccup { .. } => "hiccup",
                Block::Results { .. } => "results",
            })
            .collect()
    }

    fn raw_html_texts(input: &str) -> Vec<String> {
        parse(input)
            .into_iter()
            .filter_map(|b| match b {
                Block::RawHtml { text, .. } => Some(text),
                _ => None,
            })
            .collect()
    }

    fn prop_pairs(input: &str) -> Vec<(String, String)> {
        match parse(input).first() {
            Some(Block::Properties { props, .. }) => props.iter().map(Property::pair).collect(),
            _ => Vec::new(),
        }
    }

    #[test]
    fn bullet_heading_size_and_openers() {
        // Gap 1: `- ## Title` carries the heading level as Bullet.size (uncapped).
        let size = |s: &str| match &parse(s)[0] {
            Block::Bullet { size, .. } => *size,
            _ => panic!("expected Bullet"),
        };
        assert_eq!(size("- # h"), Some(1));
        assert_eq!(size("- ###### h"), Some(6));
        assert_eq!(size("- ####### h"), Some(7)); // uncapped
        assert_eq!(size("- # TODO x"), Some(1)); // size then marker
        assert_eq!(size("- #nospace"), None); // no space ⇒ not a heading
        assert_eq!(size("- plain"), None);
        // Gap 2: post-marker block openers split into [empty bullet, sibling block].
        assert_eq!(kinds("- ---"), ["bullet", "hr"]);
        assert_eq!(kinds("- $$ x $$"), ["bullet", "displayed_math"]);
        assert_eq!(kinds("- [^1]: body"), ["bullet", "footnote_def"]);
        assert_eq!(kinds("- <div>x</div>"), ["bullet", "raw_html"]);
        assert_eq!(kinds("- \\begin{eq}a\\end{eq}"), ["bullet", "latex_env"]);
        assert_eq!(kinds("- | a | b |"), ["bullet", "table"]);
        // size + opener combine; but `[^id]:` after a `#` is an inline ref (no split).
        assert_eq!(kinds("- # ---"), ["bullet", "hr"]);
        assert_eq!(kinds("- # [^1]: b"), ["bullet"]);
    }

    #[test]
    fn block_hiccup() {
        // whole-line hiccup → Hiccup block; not-a-tag → paragraph.
        assert_eq!(kinds("[:div]"), ["hiccup"]);
        assert_eq!(kinds("  [:div]"), ["hiccup"]); // leading ws absorbed
        assert_eq!(kinds("[:foo]"), ["paragraph"]);
        // remainder past the `]` re-enters block parsing at BOL.
        assert_eq!(kinds("[:div]x"), ["hiccup", "paragraph"]);
        assert_eq!(kinds("[:div]# h"), ["hiccup", "heading"]);
        assert_eq!(kinds("[:div]- x"), ["hiccup", "bullet"]);
        assert_eq!(kinds("[:div][:span]"), ["hiccup", "hiccup"]);
        assert_eq!(kinds("[:div]\n: def"), ["hiccup", "paragraph"]); // hiccup beats def-list
                                                                     // shielded by a fenced code block / breaks a paragraph.
        assert_eq!(kinds("```\n[:div]\n```"), ["src"]);
        assert_eq!(
            kinds("foo\n[:div]\nbar"),
            ["paragraph", "hiccup", "paragraph"]
        );
        // payload is the raw bracket text.
        match &parse("[:div.cls {:a 1}]")[0] {
            Block::Hiccup { v, .. } => assert_eq!(v, "[:div.cls {:a 1}]"),
            _ => panic!("expected Hiccup"),
        }
        // list-item content is block-parsed for leading hiccups.
        match &parse("* [:div]")[0] {
            Block::List { items, .. } => {
                assert!(matches!(items[0].content[0], Block::Hiccup { .. }));
            }
            _ => panic!("expected List"),
        }
    }

    #[test]
    fn block_hiccup_runs_terminate() {
        let _ = parse(&"[:div ".repeat(20000)); // unclosed block-hiccup lines
        let _ = parse(&"[:a]".repeat(20000)); // consecutive whole-line hiccups
    }

    #[test]
    fn raw_html_multiline_block_capture() {
        assert_eq!(raw_html_texts("<kbd>a\nb</kbd>"), ["<kbd>a\nb</kbd>"]);
        assert_eq!(raw_html_texts("<div>a\nb</div>"), ["<div>a\nb</div>"]);
        assert_eq!(
            raw_html_texts("<div><span>a\nb</span></div>"),
            ["<div><span>a\nb</span></div>"]
        );
        assert_eq!(
            raw_html_texts("<div><div>a</div>\nb</div>"),
            ["<div><div>a</div>\nb</div>"]
        );
        assert_eq!(kinds("<div><div>a</div>"), ["paragraph"]);
        assert_eq!(kinds("<br />"), ["paragraph"]);
        assert_eq!(raw_html_texts("<img src=\"x\" />"), ["<img src=\"x\" />"]);
        assert_eq!(kinds("<?php\na?>"), ["paragraph"]);
        assert_eq!(raw_html_texts("<!DOCTYPE\nhtml>"), ["<!DOCTYPE\nhtml>"]);
        assert_eq!(raw_html_texts("<div>\na\n</div>"), ["<div>\na\n</div>"]);
        assert_eq!(raw_html_texts("<!-- c\nd -->"), ["<!-- c\nd -->"]);
        assert_eq!(kinds("<kbd>a\nb</kbd>\nc"), ["raw_html", "paragraph"]);
        assert_eq!(kinds("pre\n<kbd>a\nb</kbd>"), ["paragraph", "raw_html"]);

        // D10/D11/D12 and unterminated cases stay plain under mldoc Raw_html.parse.
        assert_eq!(kinds("<unknown>a\nb</unknown>"), ["paragraph"]);
        assert_eq!(kinds("<foo>bar</foo>"), ["paragraph"]);
        assert_eq!(kinds("<br/>"), ["paragraph"]);
        assert_eq!(kinds("<b>ab</b>"), ["paragraph"]);
        assert_eq!(raw_html_texts("<b>a\nb</b>"), ["<b>a\nb</b>"]);
        assert_eq!(kinds("<div>a\nb"), ["paragraph"]);
    }

    #[test]
    fn realmut_tracked_edges() {
        // table header+separator, no body → the separator stays a body row.
        match &parse("| a | b |\n|---|---|")[0] {
            Block::Table { header, rows, .. } => {
                assert!(header.is_some());
                assert_eq!(rows.len(), 1); // the `|---|` row, kept
            }
            _ => panic!("expected Table"),
        }
        match &parse("| a | b |\n|---|---|\n| 1 | 2 |")[0] {
            Block::Table { rows, .. } => assert_eq!(rows.len(), 1), // sep dropped, 1 body row
            _ => panic!(),
        }
        // `*`/`N.` list content is raw (no `#`/marker strip).
        let item0_text = |s: &str| match &parse(s)[0] {
            Block::List { items, .. } => match &items[0].content[0] {
                Block::Paragraph { inline, .. } => match &inline[0] {
                    Inline::Plain { text, .. } => text.clone(),
                    _ => panic!(),
                },
                _ => panic!(),
            },
            _ => panic!("expected List"),
        };
        assert_eq!(item0_text("* # heading"), "# heading");
        assert_eq!(item0_text("* TODO task"), "TODO task");
        assert_eq!(item0_text("1. # h"), "# h");
        // a single blank between items is absorbed; 2+ blanks split.
        assert_eq!(kinds("* a\n\n* b"), ["list"]);
        assert_eq!(kinds("* a\n\n\n* b"), ["list", "paragraph", "list"]);
        assert_eq!(kinds("* a\n\n# h"), ["list", "heading"]); // list absorbs the trailing blank
    }

    #[test]
    fn block_kinds() {
        assert_eq!(kinds("# h"), ["heading"]);
        assert_eq!(kinds("#nospace"), ["paragraph"]);
        assert_eq!(kinds("#"), ["heading"]); // bare hashes are a heading
        assert_eq!(kinds("- a\n- b"), ["bullet", "bullet"]);
        assert_eq!(kinds("* a\n+ b"), ["list"]); // *,+ → one List
        assert_eq!(kinds("1. a\n2. b"), ["list"]);
        assert_eq!(kinds("1) a"), ["paragraph"]); // N) is not a list
        assert_eq!(kinds("```js\nx\n```"), ["src"]);
        assert_eq!(kinds("```\nunclosed"), ["paragraph"]); // unclosed fence
        assert_eq!(kinds("key:: v\nk2:: w"), ["properties"]);
        assert_eq!(kinds("a::b mid"), ["paragraph"]); // needs space after ::
        assert_eq!(kinds("> q\n  > more"), ["quote"]); // indented continuation
        assert_eq!(kinds("---"), ["hr"]);
        assert_eq!(kinds("| a | b |\n|-|-|\n| 1 | 2 |"), ["table"]);
        assert_eq!(kinds("[^1]: note"), ["footnote_def"]);
        assert_eq!(kinds(":LOGBOOK:\nx\n:END:"), ["drawer"]);
        assert_eq!(kinds("$$x$$"), ["displayed_math"]);
        assert_eq!(kinds("<div>x</div>"), ["raw_html"]);
        assert_eq!(kinds("<https://x.com>"), ["paragraph"]); // autolink, not html
        assert_eq!(kinds("a\nb\n\nc"), ["paragraph"]); // text coalesces across blanks
        assert_eq!(kinds(""), Vec::<&str>::new());
    }

    #[test]
    fn markdown_property_mldoc_spaces_and_trim() {
        assert_eq!(prop_pairs("k::  v"), vec![("k".into(), "v".into())]);
        assert_eq!(prop_pairs("k:: \tv"), vec![("k".into(), "v".into())]);
        assert_eq!(prop_pairs("k::  v  "), vec![("k".into(), "v".into())]);
        assert_eq!(
            prop_pairs("k:: \x0cvalue\x0c"),
            vec![("k".into(), "value".into())]
        );
        assert_eq!(prop_pairs("k:: \x1av"), vec![("k".into(), "v".into())]);
        assert_eq!(prop_pairs("k:: v\x1a"), vec![("k".into(), "v\x1a".into())]);
        assert_eq!(prop_pairs("k::\t\n"), vec![("k".into(), String::new())]);
        assert_eq!(kinds("k::\tv"), ["paragraph"]);
        assert_eq!(kinds("a\x0cb:: v"), ["paragraph"]);
        assert_eq!(kinds("a\x1ab:: v"), ["paragraph"]);
    }

    #[test]
    fn displayed_math_first_match_multiline() {
        let math_texts = |s: &str| {
            parse(s)
                .into_iter()
                .filter_map(|b| match b {
                    Block::DisplayedMath { text, .. } => Some(text),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(math_texts("$$a\nb$$"), ["a\nb"]);
        assert_eq!(math_texts("$$\na\nb\n$$"), ["\na\nb\n"]);
        assert_eq!(math_texts("  $$a\nb$$"), ["a\nb"]);
        assert_eq!(math_texts("\t$$a\nb$$"), ["a\nb"]);
        assert_eq!(kinds("$$ab$$x"), ["displayed_math", "paragraph"]);
        assert_eq!(math_texts("$$a$$ $$b$$"), ["a", "b"]);
        assert_eq!(kinds("$$a\nb$$\nc"), ["displayed_math", "paragraph"]);
        assert_eq!(kinds("pre\n$$a\nb$$"), ["paragraph", "displayed_math"]);
        assert_eq!(kinds("x$$a\nb$$"), ["paragraph"]);
        assert_eq!(kinds("$$ab"), ["paragraph"]);
    }

    #[test]
    fn displayed_math_split_from_bullet_title() {
        assert_eq!(kinds("- $$x"), ["bullet"]);
        assert_eq!(kinds("- $$x\ny$$"), ["bullet", "displayed_math"]);
        assert_eq!(
            kinds("- $$x$$tail"),
            ["bullet", "displayed_math", "paragraph"]
        );
    }

    #[test]
    fn fuzz_surfaced_block_edges() {
        // quote opens only with non-whitespace after `>`
        assert_eq!(kinds(">"), ["paragraph"]);
        assert_eq!(kinds("> "), ["paragraph"]);
        assert_eq!(kinds(">x"), ["quote"]);
        assert_eq!(kinds("> x"), ["quote"]);
        // property key must not contain `:` (URLs are prose, not properties)
        assert_eq!(kinds("http://x.com:: y"), ["paragraph"]);
        assert_eq!(kinds("a/b:: c"), ["properties"]);
        assert_eq!(kinds("a.b:: c"), ["properties"]);
        // raw html needs a closing tag; a bare/incomplete tag is a paragraph
        assert_eq!(kinds("<div>"), ["paragraph"]);
        assert_eq!(kinds("<note this>"), ["paragraph"]);
        assert_eq!(kinds("<div>x</div>"), ["raw_html"]);
    }

    #[test]
    fn heading_size_and_bullet_level() {
        match &parse("### h")[0] {
            Block::Heading { level, size, .. } => {
                assert_eq!(*level, 1);
                assert_eq!(*size, Some(3));
            }
            _ => panic!(),
        }
        match &parse("  - x")[0] {
            Block::Bullet { level, .. } => assert_eq!(*level, 3), // 1 + 2 leading spaces
            _ => panic!(),
        }
    }

    #[test]
    fn spans_tile_contiguously() {
        // Spans aren't oracle-checked, so verify them here: each top-level block's
        // span is contiguous and covers the whole input.
        let input = "# Title\n- a\n- b";
        let blocks = parse(input);
        let mut prev_end = 0;
        for b in &blocks {
            let span = block_span(b).expect("top-level block has a span");
            assert_eq!(span.0, prev_end, "spans must be contiguous");
            prev_end = span.1;
        }
        assert_eq!(prev_end, input.len(), "spans cover the whole input");
    }

    #[test]
    fn block_span_round_trips_source() {
        // FOR-TINE wire contract (point 1): a block's `span` [s,e] is its byte-range in the input,
        // so a consumer can slice the raw text by span (Tine: search-text = raw MINUS the
        // Properties/Drawer spans). Spans must stay EMITTED (the `Block` enum keeps
        // `skip_serializing_if = "Option::is_none"`, NOT skip-always) and round-trip exactly.
        let input = "- foo\nkey:: val"; // [Bullet("foo"), Properties{key}]
        let blocks = parse(input);
        let props = blocks
            .iter()
            .find(|b| matches!(b, Block::Properties { .. }))
            .expect("trailing `key::` ⇒ a Properties block");
        let Span(s, e) = block_span(props).expect("the Properties block carries a span");
        assert_eq!(
            &input[s..e],
            "key:: val",
            "the span must round-trip to the block's source"
        );
    }

    fn block_span(b: &Block) -> Option<Span> {
        match b {
            Block::Paragraph { span, .. }
            | Block::Heading { span, .. }
            | Block::Bullet { span, .. }
            | Block::List { span, .. }
            | Block::Src { span, .. }
            | Block::Export { span, .. }
            | Block::CommentBlock { span, .. }
            | Block::Quote { span, .. }
            | Block::Custom { span, .. }
            | Block::Properties { span, .. }
            | Block::Hr { span, .. }
            | Block::Table { span, .. }
            | Block::FootnoteDef { span, .. }
            | Block::RawHtml { span, .. }
            | Block::DisplayedMath { span, .. }
            | Block::Drawer { span, .. }
            | Block::Directive { span, .. }
            | Block::Comment { span, .. }
            | Block::Example { span, .. }
            | Block::LatexEnv { span, .. }
            | Block::Hiccup { span, .. }
            | Block::Results { span } => *span,
        }
    }

    #[test]
    fn properties_drawer_and_directive_fold() {
        // :PROPERTIES: drawer parses to a Property_Drawer even in Markdown (M5).
        match &parse(":PROPERTIES:\n:type: x\n:creator: y\n:END:")[0] {
            Block::Properties { props, .. } => {
                assert_eq!(
                    props,
                    &vec![("type".into(), "x".into()), ("creator".into(), "y".into())]
                );
            }
            _ => panic!(),
        }
        // a #+name: value directive is folded into an adjacent property drawer.
        match &parse("a:: 1\n#+b: 2")[0] {
            Block::Properties { props, .. } => {
                assert_eq!(
                    props,
                    &vec![("a".into(), "1".into()), ("b".into(), "2".into())]
                );
            }
            _ => panic!(),
        }
        assert_eq!(kinds("a:: 1\n#+b: 2"), ["properties"]);
    }

    #[test]
    fn empty_and_eol_bullets() {
        // `- ##` is a bullet whose heading-prefix leaves an empty title (M5).
        assert_eq!(kinds("- ##"), ["bullet"]);
        match &parse("- ##")[0] {
            Block::Bullet { inline, .. } => assert!(inline.is_empty()),
            _ => panic!(),
        }
        // a lone `-` at end-of-line is an (empty) bullet.
        assert_eq!(kinds("+ x\n  -"), ["list", "bullet"]);
    }

    #[test]
    fn empty_marker_and_leading_ws_segmentation() {
        // Helpers to read heading/bullet level + the first paragraph's plain text.
        let hlevel = |s: &str| match &parse(s)[0] {
            Block::Heading { level, .. } | Block::Bullet { level, .. } => *level,
            b => panic!("expected heading/bullet, got {b:?}"),
        };
        let para_text = |b: &Block| match b {
            Block::Paragraph { inline, .. } => match inline.first() {
                Some(Inline::Plain { text, .. }) => text.clone(),
                _ => String::new(),
            },
            _ => panic!("expected paragraph"),
        };

        // (1) empty ordered / `*` / `+` markers are Paragraphs, not Lists.
        assert_eq!(kinds("1. "), ["paragraph"]);
        assert_eq!(kinds("3. "), ["paragraph"]);
        assert_eq!(kinds("1."), ["paragraph"]); // no space at all
        assert_eq!(kinds("1.  "), ["paragraph"]);
        assert_eq!(kinds("1. \t"), ["paragraph"]);
        assert_eq!(kinds("* "), ["paragraph"]);
        assert_eq!(kinds("+ "), ["paragraph"]);
        assert_eq!(kinds("* [ ]"), ["paragraph"]); // checkbox but no title
        assert_eq!(kinds("1. [ ]"), ["paragraph"]);
        assert_eq!(kinds("1. x"), ["list"]); // non-empty ⇒ still a list
        assert_eq!(kinds("* x"), ["list"]);
        assert_eq!(kinds("* [ ] x"), ["list"]);
        // a trailing empty marker after a real item ends the list (separate paragraph).
        assert_eq!(kinds("1. x\n2. "), ["list", "paragraph"]);

        // (2) empty ATX heading + trailing ws ⇒ [heading, paragraph(trailing ws)].
        assert_eq!(kinds("## "), ["heading", "paragraph"]);
        assert_eq!(kinds("# "), ["heading", "paragraph"]);
        assert_eq!(kinds("##"), ["heading"]); // bare hashes ⇒ single heading
        assert_eq!(para_text(&parse("##  ")[1]), "  "); // both spaces in the paragraph
        assert_eq!(para_text(&parse("# TODO ")[1]), " "); // marker on heading, ws split
        match &parse("# TODO ")[0] {
            Block::Heading { marker, inline, .. } => {
                assert_eq!(marker.as_deref(), Some("TODO"));
                assert!(inline.is_empty());
            }
            _ => panic!(),
        }

        // (3) empty `-` bullet + trailing ws ⇒ [bullet, paragraph(trailing ws)].
        assert_eq!(kinds("- "), ["bullet", "paragraph"]);
        assert_eq!(kinds("-"), ["bullet"]); // bare dash ⇒ single bullet
        assert_eq!(kinds("- ## "), ["bullet", "paragraph"]); // size kept, ws split
        assert_eq!(kinds("- ##"), ["bullet"]); // no trailing ws ⇒ single bullet
        assert_eq!(para_text(&parse("-   ")[1]), "   ");
        assert_eq!(para_text(&parse("- \t ")[1]), " \t ");
        match &parse("- TODO ")[0] {
            Block::Bullet { marker, inline, .. } => {
                assert_eq!(marker.as_deref(), Some("TODO"));
                assert!(inline.is_empty());
            }
            _ => panic!(),
        }
        // trailing ws starts a paragraph that absorbs following lines (lazy).
        assert_eq!(kinds("- \nfoo"), ["bullet", "paragraph"]);
        assert_eq!(kinds("## \nfoo"), ["heading", "paragraph"]);

        // (4) leading whitespace before `#` ⇒ heading; level = 1 + ws (uncapped, tab=1).
        assert_eq!(kinds("  # heading"), ["heading"]);
        assert_eq!(hlevel("  # heading"), 3); // 1 + 2 spaces
        assert_eq!(hlevel("   # heading"), 4);
        assert_eq!(hlevel("    # heading"), 5); // 4 spaces still a heading (no ≤3 rule)
        assert_eq!(hlevel("\t# heading"), 2); // tab counts 1
        assert_eq!(hlevel(" \t # heading"), 4); // mixed ws
                                                // a heading interrupts a running paragraph.
        assert_eq!(kinds("foo\n  # bar"), ["paragraph", "heading"]);

        // (5) combinations: leading-ws + empty heading/bullet trailing-ws split.
        assert_eq!(kinds("  ## "), ["heading", "paragraph"]);
        assert_eq!(hlevel("  ## "), 3);
        assert_eq!(kinds("  - "), ["bullet", "paragraph"]);
        assert_eq!(hlevel("  - "), 3);
        // HR with leading ws is still an HR (heading check yields to it).
        assert_eq!(kinds("   ---"), ["hr"]);
    }

    #[test]
    fn blockquote_flat_paragraph_and_lazy_continuation() {
        // quote body is a flat paragraph, NOT re-segmented into a property drawer (M5).
        match &parse("> a:: b")[0] {
            Block::Quote { children, .. } => {
                assert!(matches!(children[0], Block::Paragraph { .. }))
            }
            _ => panic!(),
        }
        // a following non-`>` line lazily continues the quote (one quote block).
        assert_eq!(kinds(">foo\nbar"), ["quote"]);
        // a `- ` line ends the quote (new block).
        assert_eq!(kinds("> q\n- item"), ["quote", "bullet"]);
    }

    #[test]
    fn latex_environment_block() {
        // multi-line env: content is everything between `\begin{X}` (after one eol) and
        // `\end{X}`; the node name is lowercased.
        match &parse("\\begin{equation}\nx=1\ny=2\n\\end{equation}")[0] {
            Block::LatexEnv { name, content, .. } => {
                assert_eq!(name, "equation");
                assert_eq!(content, "x=1\ny=2\n");
            }
            _ => panic!(),
        }
        // single-line env.
        match &parse("\\begin{eq}a b\\end{eq}")[0] {
            Block::LatexEnv { name, content, .. } => {
                assert_eq!(name, "eq");
                assert_eq!(content, "a b");
            }
            _ => panic!(),
        }
        assert_eq!(kinds("  \\begin{eq}a\\end{eq}"), ["latex_env"]); // leading indent
                                                                     // an unclosed `\begin` still becomes an env to EOF (mldoc).
        match &parse("\\begin{eq}\nx=1")[0] {
            Block::LatexEnv { content, .. } => assert_eq!(content, "x=1"),
            _ => panic!(),
        }
        // text before `\begin` ⇒ NOT an env (it's a paragraph).
        assert_eq!(kinds("hi \\begin{eq}x\\end{eq}"), ["paragraph"]);
        // case-insensitive end match.
        match &parse("\\begin{Eq}x\\END{eq}")[0] {
            Block::LatexEnv { name, content, .. } => {
                assert_eq!(name, "eq");
                assert_eq!(content, "x");
            }
            _ => panic!(),
        }
    }

    #[test]
    fn markdown_definition_list() {
        // term + `: def` → a List whose item carries the term as `name`.
        match &parse("term\n: definition")[0] {
            Block::List { items, .. } => {
                assert_eq!(items.len(), 1);
                assert_eq!(
                    ns(&items[0].name),
                    vec![Inline::Plain {
                        text: "term".into(),
                        span: None,
                        span_map: None
                    }]
                );
                assert!(matches!(items[0].content[0], Block::Paragraph { .. }));
            }
            _ => panic!(),
        }
        assert_eq!(kinds("term\n: definition"), ["list"]);
        // multi-def: one item, two content paragraphs.
        match &parse("term\n: def1\n: def2")[0] {
            Block::List { items, .. } => assert_eq!(items[0].content.len(), 2),
            _ => panic!(),
        }
        // true-empty separator continues mldoc's outer many1 in one List block.
        match &parse("term1\n: d1\n\nterm2\n: d2")[0] {
            Block::List { items, .. } => assert_eq!(items.len(), 2),
            _ => panic!(),
        }
        // two terms (continuation): item1 content joins `d1`+`t2` across a Break.
        match &parse("t1\n: d1\nt2\n: d2")[0] {
            Block::List { items, .. } => {
                assert_eq!(
                    ns(&items[0].name),
                    vec![Inline::Plain {
                        text: "t1".into(),
                        span: None,
                        span_map: None
                    }]
                );
                match &items[0].content[0] {
                    Block::Paragraph { inline, .. } => assert_eq!(
                        ns(inline),
                        vec![
                            Inline::Plain {
                                text: "d1".into(),
                                span: None,
                                span_map: None
                            },
                            Inline::Break { span: None },
                            Inline::Plain {
                                text: "t2".into(),
                                span: None,
                                span_map: None
                            },
                        ]
                    ),
                    _ => panic!(),
                }
            }
            _ => panic!(),
        }
        // quirks: no space after `:`, single-char def, and a `:`/`#`-leading def all fail.
        assert_eq!(kinds("term\n:nospace"), ["paragraph"]);
        assert_eq!(kinds("term\n: a"), ["paragraph"]); // <2 chars after `: `
        assert_eq!(kinds("term\n: #x"), ["paragraph"]);
        assert_eq!(kinds("term\n: é"), ["list"]); // ≥2 bytes, one scalar
        assert_eq!(kinds("---\n: def x"), ["list"]); // HR-looking term defers
        assert_eq!(kinds("---\n: x"), ["hr", "paragraph"]); // invalid first item: no defer
        assert_eq!(kinds("term\n: def x\n "), ["list", "paragraph"]); // ws-only is not eols
                                                                      // a running paragraph keeps all but the last line; that becomes the term.
        assert_eq!(kinds("intro\nterm\n: definition"), ["paragraph", "list"]);
    }

    #[test]
    fn block_construct_on_bullet_line() {
        // a `-` bullet whose content opens a fence → empty bullet + Src.
        assert_eq!(kinds("- ```\ncode\n```"), ["bullet", "src"]);
        match &parse("- ```\ncode\n```")[0] {
            Block::Bullet { inline, .. } => assert!(inline.is_empty()),
            _ => panic!(),
        }
        match &parse("- ``` clj :results\n(inc 2)\n```")[1] {
            Block::Src { lang, code, .. } => {
                assert_eq!(lang, "clj");
                assert_eq!(code, "(inc 2)\n");
            }
            _ => panic!(),
        }
        // a `-` bullet opening a blockquote (with lazy continuation).
        assert_eq!(kinds("- > q"), ["bullet", "quote"]);
        assert_eq!(kinds("  - > line3\n    > line4"), ["bullet", "quote"]);
        // `*`/`+` are Lists — NOT split (the ``` is item content).
        assert_eq!(kinds("* ```\nx\n```"), ["list", "paragraph"]);
        // an UNCLOSED fence stays a normal bullet (title "```"); a lone `-`/`> ` too.
        assert_eq!(kinds("- ```\nnoclose"), ["bullet", "paragraph"]);
        assert_eq!(kinds("- normal text"), ["bullet"]);
        match &parse("- >")[0] {
            Block::Bullet { inline, .. } => assert_eq!(
                ns(inline),
                vec![Inline::Plain {
                    text: ">".into(),
                    span: None,
                    span_map: None
                }]
            ),
            _ => panic!(),
        }
    }

    #[test]
    fn begin_callout_on_bullet_line() {
        // A `-` bullet whose content is `#+BEGIN_<TYPE> … #+END_<TYPE>` splits into
        // [empty bullet, <block>], dispatched IDENTICALLY to the bare form: QUOTE→Quote,
        // SRC→Src, EXAMPLE→Example, EXPORT→Export, COMMENT→CommentBlock,
        // anything-else→Custom{name lowercased}.
        let name2 = |s: &str| match &parse(s)[1] {
            Block::Custom { name, .. } => name.clone(),
            b => panic!("expected Custom, got {b:?}"),
        };
        // first plain text of the 2nd block's first child paragraph (verifies body dedent).
        let body2 = |s: &str| {
            let kids = match &parse(s)[1] {
                Block::Custom { children, .. } | Block::Quote { children, .. } => children.clone(),
                b => panic!("expected Custom/Quote, got {b:?}"),
            };
            match &kids[0] {
                Block::Paragraph { inline, .. } => match &inline[0] {
                    Inline::Plain { text, .. } => text.clone(),
                    i => panic!("expected Plain, got {i:?}"),
                },
                b => panic!("expected Paragraph, got {b:?}"),
            }
        };
        // NOTE / TIP / WARNING → Custom{name}; the empty bullet precedes the block.
        assert_eq!(
            kinds("- #+BEGIN_NOTE\n  x\n  #+END_NOTE"),
            ["bullet", "custom"]
        );
        assert_eq!(name2("- #+BEGIN_NOTE\n  x\n  #+END_NOTE"), "note");
        assert_eq!(name2("- #+BEGIN_TIP\n  t\n  #+END_TIP"), "tip");
        assert_eq!(name2("- #+BEGIN_WARNING\n  w\n  #+END_WARNING"), "warning");
        match &parse("- #+BEGIN_NOTE\n  x\n  #+END_NOTE")[0] {
            Block::Bullet { inline, .. } => assert!(inline.is_empty()),
            _ => panic!("expected empty bullet"),
        }
        // QUOTE → Quote; unknown TYPE → Custom{type lowercased}.
        assert_eq!(
            kinds("- #+BEGIN_QUOTE\n  q\n  #+END_QUOTE"),
            ["bullet", "quote"]
        );
        assert_eq!(name2("- #+BEGIN_FOO\n  f\n  #+END_FOO"), "foo");
        // case-insensitive BEGIN/END/name.
        assert_eq!(name2("- #+begin_note\n  x\n  #+END_NOTE"), "note");
        // body INDENT-CLEARED (block0.ml): the 2-space continuation indent is stripped.
        assert_eq!(body2("- #+BEGIN_NOTE\n  x\n  #+END_NOTE"), "x");
        assert_eq!(body2("- #+BEGIN_QUOTE\n  q\n  #+END_QUOTE"), "q");
        // mismatched / unterminated END → NOT split: a normal bullet + following paragraph.
        assert_eq!(kinds("- #+BEGIN_TIP\n  x"), ["bullet", "paragraph"]);
        assert_eq!(
            kinds("- #+BEGIN_TIP\n  x\n  #+END_OTHER"),
            ["bullet", "paragraph"]
        );
        // SRC/EXAMPLE stay raw-body blocks (non-regression — the v0.2.3 B fix).
        assert_eq!(kinds("- #+BEGIN_SRC\n  x\n  #+END_SRC"), ["bullet", "src"]);
        assert_eq!(
            kinds("- #+BEGIN_EXAMPLE\n  x\n  #+END_EXAMPLE"),
            ["bullet", "example"]
        );
        assert_eq!(
            kinds("- #+BEGIN_EXPORT html opt\n  x\n  #+END_EXPORT"),
            ["bullet", "export"]
        );
        assert_eq!(
            kinds("- #+BEGIN_COMMENT\n  x\n  #+END_COMMENT"),
            ["bullet", "comment_block"]
        );
        match &parse("#+BEGIN_EXPORT html opt\n  x\n#+END_EXPORT")[0] {
            Block::Export {
                name,
                options,
                content,
                ..
            } => {
                assert_eq!(name, "html");
                assert_eq!(options.as_deref(), Some(&["opt".to_string()][..]));
                assert_eq!(content, "x\n");
            }
            b => panic!("expected Export, got {b:?}"),
        }
        match &parse("#+BEGIN_COMMENT\n  x\n#+END_COMMENT")[0] {
            Block::CommentBlock { content, .. } => assert_eq!(content, "x\n"),
            b => panic!("expected CommentBlock, got {b:?}"),
        }
        // bare forms unchanged (no bullet split).
        assert_eq!(kinds("#+BEGIN_NOTE\nx\n#+END_NOTE"), ["custom"]);
        assert_eq!(kinds("#+BEGIN_QUOTE\nq\n#+END_QUOTE"), ["quote"]);
    }

    #[test]
    fn nested_md_lists() {
        // Compact tree shape: "a[b,c]" = a with children b,c. Label = the item's
        // first plain inline. Verifies mldoc's indent-folding (see `nest_items`).
        fn label(it: &ListItem) -> String {
            match &it.content[0] {
                Block::Paragraph { inline, .. } => match inline.first() {
                    Some(Inline::Plain { text, .. }) => text.clone(),
                    _ => String::new(),
                },
                _ => String::new(),
            }
        }
        fn shape(items: &[ListItem]) -> String {
            items
                .iter()
                .map(|it| {
                    if it.items.is_empty() {
                        label(it)
                    } else {
                        format!("{}[{}]", label(it), shape(&it.items))
                    }
                })
                .collect::<Vec<_>>()
                .join(",")
        }
        let items = |input: &str| -> Vec<ListItem> {
            match &parse(input)[0] {
                Block::List { items, .. } => items.clone(),
                b => panic!("not a list: {b:?}"),
            }
        };
        assert_eq!(shape(&items("* a\n  * b")), "a[b]");
        assert_eq!(shape(&items("* a\n  * b\n    * c")), "a[b[c]]");
        assert_eq!(shape(&items("* a\n * b")), "a[b]"); // any greater indent nests
        assert_eq!(shape(&items("* a\n* b")), "a,b"); // equal indent → siblings
        assert_eq!(shape(&items("+ a\n  + b")), "a[b]");
        assert_eq!(shape(&items("1. a\n   2. b\n   3. c")), "a[b,c]"); // b,c siblings under a
        assert_eq!(shape(&items("* a\n  1. b")), "a[b]"); // mixed un/ordered nests
        assert_eq!(shape(&items("1. a\n   1. nested")), "a[nested]"); // the former b021
        assert_eq!(shape(&items("* a\n  * b\n  * b2\n    * c")), "a[b,b2[c]]");
        // mid (indent 2) unwinds past deep's run floor (4) → TOP sibling of a, not a child.
        assert_eq!(shape(&items("* a\n    * deep\n  * mid")), "a[deep],mid");
        // A consumed `two_eols` boundary prevents the previous item from opening the
        // post-blank item as its child, while ancestor child-run floors still apply.
        assert_eq!(shape(&items("* a\n\n * h")), "a,h");
        assert_eq!(shape(&items("1. a\n\n 1. b")), "a,b");
        assert_eq!(shape(&items("* a\n  * b\n\n   * c")), "a[b,c]");
        assert_eq!(shape(&items("* a\n  * b\n\n * c")), "a[b],c");
        assert_eq!(shape(&items("* a\n  more\n\n * b")), "a,b");
    }

    #[test]
    fn unicode_does_not_panic() {
        // Real content has multibyte chars; byte-slicing must stay on boundaries.
        for s in [
            "#+BEGIN_QUOTE\ncafé 中文 😀\n#+END_QUOTE",
            "café",
            "中文 #tag",
            "😀 [[page]]",
        ] {
            let _ = parse(s);
        }
    }
}

/// A Markdown table row: after trimming, starts AND ends with `|` (≥2 bytes). mldoc
/// (and org's `is_table_row`) require BOTH ends — a bare leading `|` (`|a`, `| a | b`)
/// is a Paragraph, not a row (C3: prevents table over-detection + phantom refs).
fn md_table_row(s: &str) -> bool {
    let t = ocaml_trim_end(mldoc_trim_spaces_start(s));
    crate::metrics::scan_work(usize::from(!t.is_empty()) * 2);
    t.len() >= 2 && t.starts_with('|') && t.ends_with('|')
}

#[inline]
fn md_separator_body_byte(b: u8) -> bool {
    matches!(b, b'-' | b'+' | b'|' | b' ' | b':')
}

fn md_separator_body_range(s: &str, has_nl: bool) -> Option<(usize, usize)> {
    if !has_nl {
        return None;
    }
    let bytes = s.as_bytes();
    let mut scanned = 0usize;
    let mut i = 0usize;
    while i < bytes.len() && mldoc_is_space(bytes[i]) {
        i += 1;
    }
    scanned += i;
    if bytes.get(i) != Some(&b'|') {
        crate::metrics::scan_work(scanned + usize::from(i < bytes.len()));
        return None;
    }
    i += 1;
    scanned += 1;
    let body_start = i;
    if !bytes.get(i).is_some_and(|&b| md_separator_body_byte(b)) {
        crate::metrics::scan_work(scanned + usize::from(i < bytes.len()));
        return None;
    }
    while i < bytes.len() && md_separator_body_byte(bytes[i]) {
        i += 1;
    }
    scanned += i - body_start;
    let body_end = i;
    while i < bytes.len() && mldoc_is_space(bytes[i]) {
        i += 1;
    }
    scanned += i - body_end;
    crate::metrics::scan_work(scanned + usize::from(i < bytes.len()));
    (i == bytes.len()).then_some((body_start, body_end))
}

fn md_table_line(s: &str, has_nl: bool) -> bool {
    md_table_row(s) || md_separator_body_range(s, has_nl).is_some()
}

fn md_tblfm_line(s: &str) -> bool {
    crate::metrics::scan_work("#+TBLFM:".len().min(s.len()));
    mldoc_trim_spaces_start(s).starts_with("#+TBLFM:")
}

#[derive(Clone, Copy)]
struct MdTableRow<'a> {
    text: &'a str,
    has_nl: bool,
}

fn align_from_sep_cell(
    has_dash: bool,
    first: Option<u8>,
    last: Option<u8>,
) -> Option<crate::ast::Align> {
    if !has_dash {
        return None;
    }
    match (first == Some(b':'), last == Some(b':')) {
        (true, true) => Some(crate::ast::Align::Center),
        (false, true) => Some(crate::ast::Align::Right),
        (true, false) => Some(crate::ast::Align::Left),
        (false, false) => None,
    }
}

fn md_separator_aligns(row: MdTableRow<'_>) -> Option<Vec<Option<crate::ast::Align>>> {
    let (body_start, body_end) = md_separator_body_range(row.text, row.has_nl)?;
    let row_trimmed = ocaml_trim_end(mldoc_trim_spaces_start(row.text));
    let inner = if md_table_row(row.text) {
        &row_trimmed.as_bytes()[1..row_trimmed.len() - 1]
    } else {
        &row.text.as_bytes()[body_start..body_end]
    };
    let mut aligns = Vec::new();
    let mut has_dash = false;
    let mut first = None;
    let mut last = None;
    for &b in inner {
        crate::metrics::scan_work(1);
        match b {
            b'|' => {
                aligns.push(align_from_sep_cell(has_dash, first, last));
                has_dash = false;
                first = None;
                last = None;
            }
            b'-' | b'+' | b':' | b' ' => {
                if b != b' ' {
                    if first.is_none() {
                        first = Some(b);
                    }
                    last = Some(b);
                    has_dash |= b == b'-';
                }
            }
            _ => return None,
        }
    }
    aligns.push(align_from_sep_cell(has_dash, first, last));
    Some(aligns)
}

fn build_table(
    rows: &[Line],
    start: usize,
    end: usize,
    input: &str,
    origin: Option<&OriginMap>,
    source_body: &str,
    origin_cursor: &mut OriginCursor,
) -> Block {
    crate::metrics::scan_work(rows.len());
    let table_rows: Vec<MdTableRow<'_>> = rows
        .iter()
        .map(|l| MdTableRow {
            text: l.text,
            has_nl: line_has_nl(input, l),
        })
        .collect();
    build_table_from_rows(
        &table_rows,
        start,
        end,
        input,
        origin,
        source_body,
        origin_cursor,
    )
}

/// Build a `Table` from raw row strings (used by both the top-level table block and the
/// `- | … |` bullet-opener split, whose first row is a mid-line bullet body, not a `Line`).
/// Each `rows[k]` is a sub-slice of `input` (a real row line, or a bullet content line), so
/// each cell's byte offset into the block body is recovered by pointer arithmetic (S2).
fn build_table_from_rows(
    rows: &[MdTableRow<'_>],
    start: usize,
    end: usize,
    input: &str,
    origin: Option<&OriginMap>,
    source_body: &str,
    origin_cursor: &mut OriginCursor,
) -> Block {
    let mut split_cells = |s: &str| -> Vec<Vec<Inline>> {
        let t = ocaml_trim_end(mldoc_trim_spaces_start(s));
        let t = t.strip_prefix('|').unwrap_or(t);
        let t = t.strip_suffix('|').unwrap_or(t);
        crate::metrics::scan_work(t.len());
        t.split('|')
            .map(|c| {
                let c = ocaml_trim(c);
                let base = crate::inline::ptr_base(c, input);
                stub_inline_mapped(c, base, input, origin, source_body, origin_cursor)
            })
            .collect()
    };

    let mut header_text: Option<&str> = None;
    let mut body_texts: Vec<&str> = Vec::new();
    let mut aligns: Vec<Option<crate::ast::Align>> = Vec::new();
    let mut first_group = true;
    let mut current_group_rows = 0usize;
    for &row in rows {
        if let Some(row_aligns) = md_separator_aligns(row) {
            if aligns.is_empty() {
                aligns = row_aligns;
            }
            if first_group {
                first_group = false;
            }
            current_group_rows = 0;
            continue;
        }

        if first_group {
            if current_group_rows == 0 {
                header_text = Some(row.text);
            } else {
                body_texts.push(row.text);
            }
            current_group_rows += 1;
        } else {
            body_texts.push(row.text);
        }
    }

    // mldoc preserves table body groups, but lsdoc's public AST is flat; the differential
    // normalizer flattens mldoc groups too, so rows after separator boundaries are appended here.
    let header = header_text.map(|l| split_cells(l));
    let body: Vec<Vec<Vec<Inline>>> = body_texts.iter().map(|l| split_cells(l)).collect();

    Block::Table {
        header,
        rows: body,
        aligns,
        span: Some(Span(start, end)),
    }
}
