//! lsdoc's parses under Tine's bounds (I-22): lsdoc recurses while parsing a
//! quote staircase, so text whose staircase is too deep is refused before
//! lsdoc sees it, and a returned tree deeper than the block bound is drained
//! iteratively. The page outline parse, the unframed doors (a property value,
//! a whole file, inline text) and the tree bounds the block read
//! ([`crate::BlockText`]) applies. With `block.rs`, the only production callers of
//! `lsdoc::parse*` (`tine-index/tests/lsdoc_parse_boundary.rs` fails on any
//! other outside `tests/`), so every bound agrees.

use lsdoc::ast::{Block, Inline, ListItem, Projection};

const MAX_PARSED_TREE_DEPTH: usize = 1024;

/// OG `frontend/format/block.cljs::parse-title-and-body` re-bullets after
/// `clojure.string/triml` → Closure `trimLeft` (`/^[\s\xa0]+/`). Match that
/// ECMAScript whitespace set: BOM is removed, NEL is content. The block read
/// trims with it ([`crate::Positions::content_start`] is where its
/// result starts); TS uses `String.trimStart()`.
pub fn trim_block_start(raw: &str) -> &str {
    raw.trim_start_matches(|c| {
        matches!(c,
            '\u{0009}'..='\u{000d}' | '\u{0020}' | '\u{00a0}' | '\u{1680}' |
            '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' |
            '\u{205f}' | '\u{3000}' | '\u{feff}'
        )
    })
}

// Parses of a block or a free text with the bytes parsed, and the source bytes
// the leading trim measured, for linearity tests (PC-3).
#[cfg(test)]
thread_local! {
    pub(crate) static PARSED: std::cell::Cell<(usize, usize)> = const { std::cell::Cell::new((0, 0)) };
    pub(crate) static LEAD_BYTES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn count_parse(text: &str) {
    PARSED.with(|n| n.set((n.get().0 + 1, n.get().1 + text.len())));
}

/// Byte offset of the suffix read by [`trim_block_start`]. O(leading whitespace).
pub(crate) fn block_content_start(raw: &str) -> usize {
    #[cfg(test)]
    LEAD_BYTES.with(|n| n.set(n.get() + raw.len() - trim_block_start(raw).len()));
    raw.len() - trim_block_start(raw).len()
}

/// Refuse before lsdoc recurses: the block doors keep their panic contract
/// (the page parse isolates it), sized to the tree bound so no input that
/// parsed before is refused by this check alone.
pub(crate) fn admit_block_source(raw: &str) {
    if !quote_depth_within(raw, MAX_PARSED_TREE_DEPTH) {
        panic!("lsdoc quote nesting exceeds 1024 levels");
    }
}

// lsdoc's parser uses heap frames, but its returned AST has recursive drop.
// Check the *actual* AST before any of Tine's recursive consumers see it.
fn parsed_tree_within_limit<const LIMIT: usize>(blocks: &[Block]) -> bool {
    enum Node<'a> {
        Block(&'a Block, usize),
        Item(&'a ListItem, usize),
        Inline(&'a Inline, usize),
    }
    let mut todo: Vec<_> = blocks.iter().map(|block| Node::Block(block, 1)).collect();
    while let Some(node) = todo.pop() {
        match node {
            Node::Block(block, depth) => {
                if depth > LIMIT {
                    return false;
                }
                match block {
                    Block::Quote { children, .. } | Block::Custom { children, .. } => {
                        todo.extend(children.iter().map(|child| Node::Block(child, depth + 1)));
                    }
                    Block::List { items, .. } => {
                        todo.extend(items.iter().map(|item| Node::Item(item, depth + 1)));
                    }
                    Block::Paragraph { inline, .. }
                    | Block::Heading { inline, .. }
                    | Block::Bullet { inline, .. }
                    | Block::FootnoteDef { inline, .. } => {
                        todo.extend(inline.iter().map(|item| Node::Inline(item, depth + 1)));
                    }
                    _ => {}
                }
            }
            Node::Item(item, depth) => {
                if depth > LIMIT {
                    return false;
                }
                todo.extend(item.items.iter().map(|child| Node::Item(child, depth + 1)));
                todo.extend(
                    item.content
                        .iter()
                        .map(|child| Node::Block(child, depth + 1)),
                );
                todo.extend(item.name.iter().map(|child| Node::Inline(child, depth + 1)));
            }
            Node::Inline(item, depth) => {
                if depth > LIMIT {
                    return false;
                }
                let children = match item {
                    Inline::Emphasis { children, .. }
                    | Inline::Subscript { children, .. }
                    | Inline::Superscript { children, .. }
                    | Inline::Tag { children, .. } => Some(children),
                    Inline::Link { label, .. } => Some(label),
                    Inline::Fnref { definition, .. } => Some(definition),
                    _ => None,
                };
                if let Some(children) = children {
                    todo.extend(children.iter().map(|child| Node::Inline(child, depth + 1)));
                }
            }
        }
    }
    true
}

// Drain children before dropping a refused tree. Ordinary `Drop` on a deep
// `Block`/`ListItem`/`Inline` chain would overflow the parser thread's stack.
fn drop_parsed_tree(blocks: Vec<Block>) {
    enum Node {
        Block(Block),
        Item(ListItem),
        Inline(Inline),
    }
    let mut todo: Vec<_> = blocks.into_iter().map(Node::Block).collect();
    while let Some(node) = todo.pop() {
        match node {
            Node::Block(mut block) => match &mut block {
                Block::Quote { children, .. } | Block::Custom { children, .. } => {
                    todo.extend(std::mem::take(children).into_iter().map(Node::Block));
                }
                Block::List { items, .. } => {
                    todo.extend(std::mem::take(items).into_iter().map(Node::Item));
                }
                Block::Paragraph { inline, .. }
                | Block::Heading { inline, .. }
                | Block::Bullet { inline, .. }
                | Block::FootnoteDef { inline, .. } => {
                    todo.extend(std::mem::take(inline).into_iter().map(Node::Inline));
                }
                _ => {}
            },
            Node::Item(mut item) => {
                todo.extend(std::mem::take(&mut item.items).into_iter().map(Node::Item));
                todo.extend(
                    std::mem::take(&mut item.content)
                        .into_iter()
                        .map(Node::Block),
                );
                todo.extend(std::mem::take(&mut item.name).into_iter().map(Node::Inline));
            }
            Node::Inline(mut item) => {
                let children = match &mut item {
                    Inline::Emphasis { children, .. }
                    | Inline::Subscript { children, .. }
                    | Inline::Superscript { children, .. }
                    | Inline::Tag { children, .. } => Some(children),
                    Inline::Link { label, .. } => Some(label),
                    Inline::Fnref { definition, .. } => Some(definition),
                    _ => None,
                };
                if let Some(children) = children {
                    todo.extend(std::mem::take(children).into_iter().map(Node::Inline));
                }
            }
        }
    }
}

/// `blocks` when no node is deeper than the tree bound; otherwise `None`,
/// the tree drained iteratively.
fn within_bound(blocks: Vec<Block>) -> Option<Vec<Block>> {
    if parsed_tree_within_limit::<MAX_PARSED_TREE_DEPTH>(&blocks) {
        Some(blocks)
    } else {
        drop_parsed_tree(blocks);
        None
    }
}

pub(crate) fn bounded_blocks(blocks: Vec<Block>) -> Vec<Block> {
    within_bound(blocks).expect("lsdoc parsed tree exceeds 1024 levels")
}

/// Parse free text that is NOT a block's stored text (a property value, a
/// whole file): no head, offsets are the text's own. A quote staircase past
/// the source ceiling is refused before lsdoc recurses, and a tree past the
/// block bound is drained iteratively; either way
/// `None`, and the caller degrades (no refs from that value, an empty
/// document) instead of aborting (I-22). Text lsdoc does not yet own (an
/// ownership gap in v2, e.g. `"- s::\r"`) is likewise `None` through the
/// strict hook rather than the panicking `parse_format`: in the wasm build
/// (`panic = "abort"`) that panic is an `unreachable` trap with no message and
/// no way to isolate it.
pub fn parse_text_bounded(text: &str, format: &str) -> Option<Projection> {
    if !quote_depth_within(text, SOURCE_QUOTE_DEPTH_MAX) {
        return None;
    }
    #[cfg(test)]
    count_parse(text);
    let mut projection =
        lsdoc::__try_parse_format_v2(text, if format == "org" { "org" } else { "md" })?;
    projection.blocks = within_bound(std::mem::take(&mut projection.blocks))?;
    Some(projection)
}

/// [`lsdoc::inline`] under the same bound, for inline-only readers.
pub fn parse_inline_bounded(text: &str, format: &str) -> Option<Vec<Inline>> {
    bounded_inlines(lsdoc::inline(text, format))
}

/// [`lsdoc::property_references`] (mldoc's macro-disabled property-value
/// parse) under the same bound.
pub(crate) fn parse_property_references_bounded(text: &str, format: &str) -> Option<Vec<Inline>> {
    bounded_inlines(lsdoc::property_references(text, format))
}

fn bounded_inlines(inline: Vec<Inline>) -> Option<Vec<Inline>> {
    match within_bound(vec![Block::Paragraph { inline, span: None }])?
        .into_iter()
        .next()
    {
        Some(Block::Paragraph { inline, .. }) => Some(inline),
        _ => None,
    }
}

/// Source-side ceiling on a line's quote staircase for free-text doors; the
/// same 128-level ceiling the page admission applies (`PARSE_INPUT_MAX_DEPTH`).
pub(crate) const SOURCE_QUOTE_DEPTH_MAX: usize = 128;

/// `>` markers that open a quote staircase on one line: after leading spaces
/// and any list markers, each `>` optionally followed by spaces. lsdoc parses
/// every level by recursing *during the parse* (`markdown_blockquote_sequence`
/// re-parses the stripped body), so a tree check after the parse is too late:
/// ~1,300 levels overflow a 2 MiB debug stack before any tree exists (I-22).
/// Counts markers, an upper bound on levels (lsdoc may strip two per level).
pub(crate) fn line_quote_depth(line: &str) -> usize {
    let spaces = |bytes: &[u8], mut at: usize| {
        while matches!(bytes.get(at), Some(b' ' | b'\t' | b'\x0c' | b'\x1a')) {
            at += 1;
        }
        at
    };
    let bytes = line.as_bytes();
    let mut at = spaces(bytes, 0);
    loop {
        let digits = bytes[at..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count();
        let marker_end = match bytes.get(at + digits) {
            Some(b'.' | b')') if digits > 0 => at + digits + 1,
            Some(b'-' | b'+' | b'*') if digits == 0 => at + 1,
            _ => break,
        };
        if !matches!(bytes.get(marker_end), Some(b' ' | b'\t')) {
            break;
        }
        at = spaces(bytes, marker_end);
    }
    let mut depth = 0;
    while bytes.get(at) == Some(&b'>') {
        depth += 1;
        at = spaces(bytes, at + 1);
    }
    depth
}

/// Whether no line of `text` opens a quote staircase deeper than `limit`.
pub(crate) fn quote_depth_within(text: &str, limit: usize) -> bool {
    // Each level takes a byte, so a short text needs no look at its lines.
    text.len() <= limit
        || text
            .split(['\n', '\r'])
            .all(|line| line_quote_depth(line) <= limit)
}

/// A whole page's lsdoc outline headers ([`lsdoc::parse_outline`]) under the
/// free-text bound: `None` when the page's quote staircase exceeds the
/// source ceiling (refused before lsdoc recurses) or lsdoc does not
/// take ownership of the text. lsdoc drops its own parse tree stack-safely.
pub fn parse_outline_bounded(text: &str, org: bool) -> Option<Vec<lsdoc::OutlineHeader>> {
    if !quote_depth_within(text, SOURCE_QUOTE_DEPTH_MAX) {
        return None;
    }
    lsdoc::parse_outline(text, if org { "org" } else { "md" })
        .ok()
        .map(|outline| outline.headers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn og_editor_trim_uses_ecmascript_whitespace() {
        assert_eq!(trim_block_start("\u{0085}Title"), "\u{0085}Title");
        assert_eq!(trim_block_start("\u{feff}Title"), "Title");
        assert_eq!(
            trim_block_start(" \t\r\n\u{a0}\u{2028}\u{2029}Title"),
            "Title"
        );
    }

    #[test]
    fn actual_parsed_tree_depth_is_checked_and_drained_iteratively() {
        let make_tree = |depth| {
            let mut tree = vec![Block::Paragraph {
                inline: Vec::new(),
                span: None,
            }];
            for _ in 0..depth {
                tree = vec![Block::Quote {
                    children: tree,
                    span: None,
                    literal: None,
                }];
            }
            tree
        };
        assert_eq!(bounded_blocks(make_tree(510)).len(), 1);
        assert_eq!(bounded_blocks(make_tree(1_020)).len(), 1);
        assert!(std::panic::catch_unwind(|| bounded_blocks(make_tree(20_000))).is_err());
    }

    #[test]
    fn quote_staircase_is_counted_as_lsdoc_nests_it() {
        for (line, depth) in [
            ("> > > x", 3),
            (">>>x", 3),
            ("  - > > x", 2),
            ("1. >\t> x", 2),
            ("text > not a quote", 0),
            ("-> arrow", 0),
            ("a:: >>> value", 0),
        ] {
            assert_eq!(line_quote_depth(line), depth, "{line}");
        }
        let at_cap = format!("{}x", "> ".repeat(SOURCE_QUOTE_DEPTH_MAX));
        assert!(parse_text_bounded(&at_cap, "md").is_some());
        let deep = format!("{}x", "> ".repeat(20_000));
        assert!(parse_text_bounded(&deep, "md").is_none());
    }

    #[test]
    fn lsdoc_nesting_forms_are_actual_deep_trees() {
        let mut callouts = String::from("- root\n");
        for index in 0..600 {
            callouts.push_str(&format!("  #+BEGIN_a{index}\n"));
        }
        callouts.push_str("  text\n");
        for index in (0..600).rev() {
            callouts.push_str(&format!("  #+END_a{index}\n"));
        }
        let mut lists = String::from("- root\n");
        for depth in 0..600 {
            lists.push_str(&" ".repeat(depth + 2));
            lists.push_str("+ item\n");
        }
        for (source, format) in [
            (callouts, "md"),
            (lists, "md"),
            (format!("{}x\n", ">".repeat(1_200)), "org"),
        ] {
            let blocks = lsdoc::parse(&source, format);
            let deep = !parsed_tree_within_limit::<512>(&blocks);
            drop_parsed_tree(blocks);
            assert!(deep, "{format} construct should build a deep lsdoc tree");
        }
    }
}
