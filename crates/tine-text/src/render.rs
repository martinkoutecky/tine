//! Bridge to [`lsdoc`]: parse a Tine outline block's `raw` body into lsdoc's
//! render AST, reproducing OG's recipe.
//!
//! Tine owns the outline layer — a page is split into blocks each carrying `raw`
//! with the leading `- `/`* ` stripped and continuations de-indented (Logseq's
//! `:block/content`). To render, OG re-prepends the block pattern and re-parses
//! with mldoc (`frontend/format/block.cljs` `parse-title-and-body`), which breaks
//! out `marker`/`priority`/heading-`size` onto the first (bullet/heading) node.
//! We do exactly that so the AST carries the block-header semantics natively —
//! verified 1:1 against `mldoc@1.5.7` for this re-bulleted form (lsdoc v0.1.1).

use crate::block_text::text_format;
use crate::{bound, BlockText};
use lsdoc::ast::{Block, Inline, ListItem, Span, Url};

pub mod authored;

/// Read one block's stored text the way OG feeds mldoc ([`BlockText::titled`]):
/// a line-leading Markdown inline-code span containing `::` is code, not block
/// metadata. The tree's first node is the bullet/heading carrying the block
/// header (marker / priority / heading size); any continuation constructs
/// follow as sibling nodes. [`BlockText::positions`] places them in `raw`.
pub fn parse_block(raw: &str, is_org: bool) -> BlockText {
    BlockText::titled(raw, text_format(is_org))
}

/// The body of one block without what the block draws apart from it: its
/// properties, metadata rows a final Markdown quote swallowed (GH #721) and
/// planning lines. O(block bytes), one parse.
pub fn parse_body(raw: &str, is_org: bool) -> BlockText {
    let mut text = parse_block(raw, is_org);
    if !is_org {
        crate::block_regions::strip_swallowed_rows(raw, &mut text);
    }
    crate::doc::strip_planning_lines(&mut text, raw);
    text.tree_mut()
        .retain(|b| !matches!(b, Block::Properties { .. }));
    text
}

/// One block body → its read and its references in a SINGLE parse
/// ([`BlockText::projected`]). `lsdoc::parse` and `lsdoc::refs` each call
/// `parse_format` internally, so calling both parses the same block twice; this
/// parses once and the caller takes the tree (facets / visible / body) and the
/// refs (backlinks).
pub fn parse_projection(raw: &str, is_org: bool) -> (BlockText, lsdoc::ast::Refs) {
    #[cfg(any(test, feature = "test-counters"))]
    BLOCK_PARSES.with(|n| n.set(n.get() + 1));
    BlockText::projected(raw, text_format(is_org))
}

#[cfg(any(test, feature = "test-counters"))]
thread_local! {
    #[doc(hidden)]
    pub static BLOCK_PARSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Free text that is not a block body (a property value), parsed without
/// re-bulleting under the block boundary's depth bound; `None` when deeper
/// (I-22). The one door for such reparses.
pub fn parse_text_bounded(text: &str, is_org: bool) -> Option<lsdoc::ast::Projection> {
    bound::parse_text_bounded(text, if is_org { "org" } else { "md" })
}

/// Visit authored tag names in top-level text runs in O(inline nodes and tag text).
/// Heading tags have no inline span. The render view also includes footnote definitions.
pub fn visit_visible_tags(
    blocks: &[Block],
    include_footnotes: bool,
    mut visit: impl FnMut(&str, Option<Span>),
) {
    for block in blocks {
        let inlines = match block {
            Block::Bullet { htags, inline, .. } | Block::Heading { htags, inline, .. } => {
                for tag in htags {
                    visit(tag, None);
                }
                inline
            }
            Block::Paragraph { inline, .. } => inline,
            Block::FootnoteDef { inline, .. } if include_footnotes => inline,
            _ => continue,
        };
        visit_inlines(inlines, |inline| {
            if let Inline::Tag { children, span } = inline {
                visit(&tag_text(children), *span);
            }
        });
    }
}

pub(crate) fn tag_text(children: &[Inline]) -> String {
    // `#[[a [[b]]]]` names `a [[b]]`, as the link does: a nested link's text keeps the outer brackets.
    if let [Inline::NestedLink { content, .. }] = children {
        if let Some(outer) = crate::block_regions::nested_reference_ranges(content).pop() {
            return content[outer].to_owned();
        }
    }
    let mut name = String::new();
    bare_inline_text(children, &mut name);
    name
}

/// Visit every inline node in pre-order iteratively (stack-safe). The one
/// inline-container traversal shared by tag, macro and reference readers.
#[cfg_attr(target_arch = "wasm32", inline(never))]
pub(crate) fn visit_inlines<'a>(nodes: &'a [Inline], mut visit: impl FnMut(&'a Inline)) {
    let mut stack = vec![nodes];
    while let Some(mut slice) = stack.pop() {
        while let Some((inline, rest)) = slice.split_first() {
            visit(inline);
            slice = rest;
            let children = match inline {
                Inline::Link { label, .. } => label.as_slice(),
                Inline::Tag { children, .. }
                | Inline::Emphasis { children, .. }
                | Inline::Subscript { children, .. }
                | Inline::Superscript { children, .. } => children.as_slice(),
                _ => &[],
            };
            if !children.is_empty() {
                if !slice.is_empty() {
                    stack.push(slice);
                }
                slice = children;
            }
        }
    }
}

/// Visit every mutable inline run in a block tree iteratively (stack-safe).
/// Flat `Paragraph`/`Heading`/`Bullet`/`FootnoteDef` runs without nested
/// inline containers leave `todo` unallocated (0 heap allocations).
#[cfg_attr(target_arch = "wasm32", inline(never))]
pub fn walk_inlines_mut<E>(
    blocks: &mut [Block],
    mut visit: impl FnMut(&mut [Inline]) -> Result<(), E>,
) -> Result<(), E> {
    enum Node<'a> {
        Block(&'a mut Block),
        Item(&'a mut ListItem),
        Inlines(&'a mut [Inline]),
    }
    let mut todo = Vec::new();
    for block in blocks {
        let mut next = Some(Node::Block(block));
        while let Some(node) = next.take().or_else(|| todo.pop()) {
            match node {
                Node::Block(block) => match block {
                    Block::Paragraph { inline, .. }
                    | Block::Heading { inline, .. }
                    | Block::Bullet { inline, .. }
                    | Block::FootnoteDef { inline, .. } => next = Some(Node::Inlines(inline)),
                    Block::Quote { children, .. } | Block::Custom { children, .. } => {
                        todo.extend(children.iter_mut().map(Node::Block));
                    }
                    Block::List { items, .. } => todo.extend(items.iter_mut().map(Node::Item)),
                    Block::Table { header, rows, .. } => {
                        for row in header.iter_mut().chain(rows) {
                            todo.extend(row.iter_mut().map(|cell| Node::Inlines(cell)));
                        }
                    }
                    _ => {}
                },
                Node::Item(item) => {
                    if !item.name.is_empty() {
                        todo.push(Node::Inlines(&mut item.name));
                    }
                    todo.extend(item.content.iter_mut().map(Node::Block));
                    todo.extend(item.items.iter_mut().map(Node::Item));
                }
                Node::Inlines(inlines) => {
                    visit(inlines)?;
                    for inline in inlines {
                        match inline {
                            Inline::Emphasis { children, .. }
                            | Inline::Subscript { children, .. }
                            | Inline::Superscript { children, .. }
                            | Inline::Tag { children, .. }
                                if !children.is_empty() =>
                            {
                                todo.push(Node::Inlines(children));
                            }
                            Inline::Link { label, .. } if !label.is_empty() => {
                                todo.push(Node::Inlines(label));
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

enum LabelPart<'a> {
    Text(&'a str),
    Inlines(&'a [Inline]),
    Url(&'a Url, &'a str),
}

/// How each inline kind becomes label text: the mark written first, then the field with its text (a string as it is,
/// inlines read in turn), then the URL read when that field is empty. This one list makes the Rust reader and the
/// window's table ([`window_vocabulary`]). A kind that is not listed has no text.
macro_rules! label_parts {
    ($($kind:ident $key:literal $mark:literal $field:ident $part:ident $(else $url:ident $full:ident)?,)*) => {
        fn label_part(inline: &Inline) -> (&'static str, LabelPart<'_>) {
            match inline {
                $($(Inline::$kind { $field, $url, $full, .. } if $field.is_empty() => ($mark, LabelPart::Url($url, $full)),)?
                Inline::$kind { $field, .. } => ($mark, LabelPart::$part($field)),)*
                _ => ("", LabelPart::Text("")),
            }
        }
        const LABEL_FIELDS: &[(&str, &[&str])] = &[$(($key, &[$mark, stringify!($field) $(, stringify!($url))?])),*];
    };
}
label_parts! {
    Plain "plain" "" text Text,
    Code "code" "" text Text,
    Verbatim "verbatim" "" text Text,
    Target "target" "" text Text,
    NestedLink "nested_link" "" content Text,
    Entity "entity" "" unicode Text,
    Latex "latex" "" body Text,
    Hiccup "hiccup" "" v Text,
    Emphasis "emphasis" "" children Inlines,
    Subscript "subscript" "" children Inlines,
    Superscript "superscript" "" children Inlines,
    Tag "tag" "#" children Inlines,
    Link "link" "" label Inlines else url full,
}

/// How label text spells what its kinds leave open: whether marks are written, whether a block reference has
/// text, and whether an unlabelled URL shows its whole destination or only the part after the scheme.
const SPELLINGS: [(bool, bool, bool); 3] = [
    (false, true, false),
    (true, false, true),
    (true, true, true),
];
/// Names and tab summaries.
const BARE: usize = 0;
/// Search text.
const SEARCH: usize = 1;
/// Labels as the window draws them.
const DRAWN: usize = 2;

fn emit_inline_text<const SPELLING: usize>(
    inlines: &[Inline],
    out: &mut String,
    full_dest: &mut impl FnMut(&Url, &str, &mut String),
) {
    let (marks, block_refs, full_url) = SPELLINGS[SPELLING];
    for inline in inlines {
        match inline {
            Inline::Link { url, .. } if !block_refs && matches!(url, Url::BlockRef { .. }) => {
                continue
            }
            _ => {}
        }
        let (mark, part) = label_part(inline);
        if marks {
            out.push_str(mark);
        }
        match part {
            LabelPart::Text(text) => out.push_str(text),
            LabelPart::Inlines(inlines) => emit_inline_text::<SPELLING>(inlines, out, full_dest),
            LabelPart::Url(url, full) => match url {
                Url::PageRef { v }
                | Url::BlockRef { v }
                | Url::Search { v }
                | Url::File { v }
                | Url::EmbedData { v } => out.push_str(v),
                Url::Complex { .. } if full_url => full_dest(url, full, out),
                Url::Complex { link, .. } => out.push_str(link.as_deref().unwrap_or_default()),
            },
        }
    }
}

pub(crate) fn bare_inline_text(inlines: &[Inline], out: &mut String) {
    emit_inline_text::<BARE>(inlines, out, &mut |_, _, _| {});
}

/// Flatten a block tree into whitespace-collapsed search plain text, sharing the
/// one label-text rule ([`SEARCH`]); an unlabelled URL goes to `complex_dest`.
pub fn flatten_search_blocks(
    blocks: &[Block],
    mut complex_dest: impl FnMut(&Url, &str, &mut String),
) -> String {
    fn walk(blocks: &[Block], out: &mut String, dest: &mut impl FnMut(&Url, &str, &mut String)) {
        for b in blocks {
            match b {
                Block::Paragraph { inline, .. }
                | Block::Bullet { inline, .. }
                | Block::Heading { inline, .. }
                | Block::FootnoteDef { inline, .. } => {
                    out.push(' ');
                    emit_inline_text::<SEARCH>(inline, out, dest);
                }
                Block::List { items, .. } => {
                    let mut stack: Vec<&ListItem> = items.iter().rev().collect();
                    while let Some(it) = stack.pop() {
                        if !it.name.is_empty() {
                            out.push(' ');
                            emit_inline_text::<SEARCH>(&it.name, out, dest);
                        }
                        walk(&it.content, out, dest);
                        stack.extend(it.items.iter().rev());
                    }
                }
                Block::Src { code: s, .. }
                | Block::Example { code: s, .. }
                | Block::DisplayedMath { text: s, .. }
                | Block::LatexEnv { content: s, .. } => {
                    out.push(' ');
                    out.push_str(s);
                }
                Block::Quote { children, .. } | Block::Custom { children, .. } => {
                    walk(children, out, dest);
                }
                Block::Table { header, rows, .. } => {
                    for cell in header.iter().flatten().chain(rows.iter().flatten()) {
                        out.push(' ');
                        emit_inline_text::<SEARCH>(cell, out, dest);
                    }
                }
                _ => {}
            }
        }
    }
    let mut out = String::new();
    walk(blocks, &mut out, &mut complex_dest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Dispatch for a parser-tokenized macro name. Built-ins take precedence over
/// configuration. Static output admits only literal video for network media.
/// O(name bytes).
pub fn builtin_macro(name: &str, static_site: bool) -> Option<&'static str> {
    if tine_base::macro_names::is_query_macro_name(name.trim_end_matches('}')) {
        return Some("query");
    }
    // Exact names, as Logseq compares them.
    Some(match name {
        "embed" => "embed",
        "youtube-timestamp" => "youtube-timestamp",
        "video" => "video",
        "youtube" | "vimeo" | "bilibili" if !static_site => "video",
        "tweet" | "twitter" => "tweet",
        "img" => "img",
        "cloze" => "cloze",
        "zotero-imported-file" | "zotero-linked-file" => "zotero",
        "namespace" => "namespace",
        _ => return None,
    })
}

/// The picture, width, height and class of an `{{img}}` macro: the parser's
/// comma arguments; a single one is split at spaces (Tine's form). O(bytes).
pub fn img_args(args: &[String]) -> Vec<String> {
    match args {
        [one] => one.split_whitespace().map(String::from).collect(),
        _ => args.to_vec(),
    }
}

const YT: &str = "youtube.com";
const SHORT: &str = "youtu.be/";
const VIMEO: &str = "vimeo.com";
const BILI: &str = "bilibili.com";

/// Borrowed YouTube id for static video export (`watch`, `youtu.be/`, `/embed/`).
/// Expects a trimmed macro argument; keeps empty ids and repeated-token cuts.
pub fn static_youtube_id(u: &str) -> Option<&str> {
    if let Some(i) = u.as_bytes().windows(2).position(|s| s == b"v=") {
        if u.contains(YT) {
            return u[i + 2..].split("v=").next()?.split(['&', '#']).next();
        }
    }
    let rest = u.split(SHORT).nth(1).or_else(|| {
        let mut h = u
            .match_indices(YT)
            .filter(|&(i, _)| u[i + YT.len()..].starts_with("/embed/"));
        let s = h.next()?.0 + YT.len() + 7;
        Some(h.next().map_or(&u[s..], |(e, _)| &u[s..e]))
    })?;
    rest.split(['?', '&', '#']).next()
}

/// Definitions the window shares, for `wasm_window_constants`: `video`, URL insertion and iframe frames; `labels`, how
/// each inline kind becomes label text and the window's two spellings. Both spellings show block references.
pub fn window_vocabulary() -> serde_json::Value {
    let e = |s: &str| s.replace('.', r"\.");
    let spelling = |s: usize| serde_json::json!({"marks": SPELLINGS[s].0, "full": SPELLINGS[s].2});
    let fields: std::collections::BTreeMap<_, _> = LABEL_FIELDS.iter().copied().collect();
    let labels =
        serde_json::json!({"fields": fields, "bare": spelling(BARE), "drawn": spelling(DRAWN)});
    let video = serde_json::json!({
        "insert": format!(r"^(?:(?:https?:)?//)?(?:(?:www.)?(?:{BILI}/|loom.com/(?:share|embed)/|(?:player.)?{VIMEO}/)|(?:(?:www|m).)?(?:{YT}/|{SHORT}|y2u.be/|youtube-nocookie.com/))[\w-]\S*$"),
        "frames": [
            ["youtube", format!(r"(?:{}/(?:watch\?v=|embed/)|{})", e(YT), e(SHORT)), r"[\w-]{11}", "", format!("https://www.{YT}/embed/"), "?enablejsapi=1"],
            ["vimeo", format!("{}/", e(VIMEO)), r"\d+", "", format!("https://player.{VIMEO}/video/"), ""],
            ["bilibili", format!("{}/video/", e(BILI)), "BV[0-9A-Za-z]+", "i", format!("https://player.{BILI}/player.html?bvid="), "&high_quality=1"],
        ]
    });
    serde_json::json!({"video": video, "labels": labels})
}

#[cfg(test)]
mod tests {
    use lsdoc::ast::{Block, Inline, Projection, Url};

    #[test]
    fn a_macro_is_built_in_by_its_exact_name() {
        assert_eq!(super::builtin_macro("embed", false), Some("embed"));
        for name in ["Embed", "embed-x", "embed((x))", "IMG"] {
            assert_eq!(super::builtin_macro(name, false), None, "{name}");
        }
        assert_eq!(super::builtin_macro("youtube", true), None);
        assert_eq!(super::builtin_macro("video", true), Some("video"));
    }

    #[test]
    fn an_image_macro_reads_its_comma_arguments() {
        let parts = |args: &[&str]| {
            let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
            super::img_args(&args).join("|")
        };
        assert_eq!(parts(&["a b.png", "200"]), "a b.png|200");
        assert_eq!(parts(&["a.png 100 80"]), "a.png|100|80");
        assert_eq!(parts(&[]), "");
    }

    /// The read's tree; these tests look at nodes, not positions.
    fn parse_block(raw: &str, is_org: bool) -> Vec<Block> {
        std::mem::take(super::parse_block(raw, is_org).tree_mut())
    }

    fn parse_projection(raw: &str, is_org: bool) -> Projection {
        let (mut text, refs) = super::parse_projection(raw, is_org);
        Projection {
            blocks: std::mem::take(text.tree_mut()),
            refs,
        }
    }

    #[test]
    fn marker_and_priority_break_out_onto_the_bullet() {
        let blocks = parse_block("TODO [#A] do the thing", false);
        match &blocks[0] {
            Block::Bullet {
                marker,
                priority,
                inline,
                ..
            } => {
                assert_eq!(marker.as_deref(), Some("TODO"));
                assert_eq!(priority.as_deref(), Some("A"));
                // the marker/priority are NOT left in the rendered inline text
                assert!(
                    matches!(inline.first(), Some(Inline::Plain { text, .. }) if text == "do the thing")
                );
            }
            other => panic!("expected bullet, got {other:?}"),
        }
    }

    #[test]
    fn heading_block_keeps_its_level_in_size() {
        // The v0.1.1 fix: a `##`-style heading block carries `size` on the bullet.
        let blocks = parse_block("## A heading", false);
        match &blocks[0] {
            Block::Bullet { size, .. } => assert_eq!(*size, Some(2)),
            other => panic!("expected bullet, got {other:?}"),
        }
    }

    #[test]
    fn inline_refs_and_image_survive() {
        let blocks = parse_block("see [[Page]] and ![alt](a.png){:width 50%}", false);
        let Block::Bullet { inline, .. } = &blocks[0] else {
            panic!("expected bullet")
        };
        // page ref present
        assert!(inline
            .iter()
            .any(|s| matches!(s, Inline::Link { url: Url::PageRef { v }, .. } if v == "Page")));
        // image flagged + metadata carried
        assert!(inline.iter().any(|s| matches!(s, Inline::Link { image, metadata, .. } if *image && metadata == "{:width 50%}")));
    }

    #[test]
    fn block_opener_splits_into_a_sibling() {
        // v0.1.1: `- ---` splits into [empty bullet, hr] rather than literal "---".
        let blocks = parse_block("---", false);
        assert!(
            blocks.iter().any(|b| matches!(b, Block::Hr { .. })),
            "expected an Hr sibling: {blocks:?}"
        );
    }

    #[test]
    fn org_uses_the_star_pattern() {
        let blocks = parse_block("DONE finished", true);
        match &blocks[0] {
            Block::Bullet { marker, .. } => assert_eq!(marker.as_deref(), Some("DONE")),
            other => panic!("expected bullet, got {other:?}"),
        }
    }

    #[test]
    fn leading_inline_code_property_lookalike_stays_code() {
        let projection = parse_projection("`tine.view:: [[Inside]] grid` and [[Outside]]", false);
        assert!(
            projection
                .blocks
                .iter()
                .all(|block| !matches!(block, Block::Properties { .. })),
            "an inline-code span must not become block metadata: {:?}",
            projection.blocks
        );
        let Block::Bullet { inline, .. } = &projection.blocks[0] else {
            panic!("expected a bullet: {:?}", projection.blocks)
        };
        assert!(inline
            .iter()
            .any(|node| matches!(node, Inline::Code { text, .. } if text == "tine.view:: [[Inside]] grid")));
        assert_eq!(projection.refs.page, vec!["Outside"]);
    }

    #[test]
    fn leading_code_guard_is_narrow_and_supports_backtick_runs() {
        let ordinary = parse_projection("tine.view:: grid", false);
        assert!(ordinary
            .blocks
            .iter()
            .any(|block| matches!(block, Block::Properties { .. })));

        let double = parse_projection("``a:: b`` tail", false);
        let Block::Bullet { inline, .. } = &double.blocks[0] else {
            panic!("expected a bullet: {:?}", double.blocks)
        };
        assert!(inline
            .iter()
            .any(|node| matches!(node, Inline::Code { text, .. } if text == "a:: b")));
        assert!(double
            .blocks
            .iter()
            .all(|block| !matches!(block, Block::Properties { .. })));
    }

    #[test]
    fn line_leading_code_guard_covers_continuations_and_multiline_spans() {
        let later = parse_projection("body\n`tine.view:: [[Inside]] grid` and [[Outside]]", false);
        assert!(later
            .blocks
            .iter()
            .all(|block| !matches!(block, Block::Properties { .. })));
        assert_eq!(later.refs.page, vec!["Outside"]);
        assert!(later.blocks.iter().any(|block| match block {
            Block::Paragraph { inline, .. } => inline.iter().any(
                |node| matches!(node, Inline::Code { text, .. } if text == "tine.view:: [[Inside]] grid"),
            ),
            _ => false,
        }));

        let after_property = parse_projection("real:: x\n`tine.view:: grid`", false);
        assert!(after_property.blocks.iter().any(
            |block| matches!(block, Block::Properties { props, .. } if props.iter().any(|prop| prop.0 == "real" && prop.1 == "x")),
        ));
        assert!(after_property.blocks.iter().any(|block| match block {
            Block::Paragraph { inline, .. } => inline.iter().any(
                |node| matches!(node, Inline::Code { text, .. } if text == "tine.view:: grid"),
            ),
            _ => false,
        }));

        let multiline = parse_projection("`a:: b\ncontinued` tail", false);
        let Block::Bullet { inline, .. } = &multiline.blocks[0] else {
            panic!("expected a bullet: {:?}", multiline.blocks)
        };
        assert!(inline
            .iter()
            .any(|node| matches!(node, Inline::Code { text, .. } if text == "a:: b\ncontinued"),));
        assert!(multiline
            .blocks
            .iter()
            .all(|block| !matches!(block, Block::Properties { .. })));
    }

    #[test]
    fn line_leading_code_guard_is_collision_proof_and_keeps_utf8_spans() {
        let raw = "`a:: ;; é:: 中` tail";
        let projection = parse_projection(raw, false);
        let Block::Bullet { inline, .. } = &projection.blocks[0] else {
            panic!("expected a bullet: {:?}", projection.blocks)
        };
        assert!(inline.iter().any(|node| matches!(
            node,
            Inline::Code { text, span: Some(lsdoc::ast::Span(2, 19)) }
                if text == "a:: ;; é:: 中"
        )));
    }

    #[test]
    fn multiline_guard_handles_other_tick_runs_and_does_not_leak_fence_state() {
        let double = parse_projection("``a:: b\ncontinued`` tail", false);
        let Block::Bullet { inline, .. } = &double.blocks[0] else {
            panic!("expected a bullet: {:?}", double.blocks)
        };
        assert!(inline
            .iter()
            .any(|node| matches!(node, Inline::Code { text, .. } if text == "a:: b\ncontinued"),));

        let nested_ticks = parse_projection("`a:: b\n``inside``\ncontinued` tail", false);
        let Block::Bullet { inline, .. } = &nested_ticks.blocks[0] else {
            panic!("expected a bullet: {:?}", nested_ticks.blocks)
        };
        assert!(inline.iter().any(|node| matches!(
            node,
            Inline::Code { text, .. } if text == "a:: b\n``inside``\ncontinued"
        )));

        let fence_like = parse_projection("`a:: b\n```inside\ncontinued` tail\n`x:: y`", false);
        assert!(fence_like.blocks.iter().all(
            |block| !matches!(block, Block::Properties { props, .. } if props.iter().any(|prop| prop.0.contains('`'))),
        ));
        assert!(fence_like.blocks.iter().any(|block| match block {
            Block::Paragraph { inline, .. } => inline
                .iter()
                .any(|node| matches!(node, Inline::Code { text, .. } if text == "x:: y")),
            _ => false,
        }));
    }

    #[test]
    fn static_youtube_id_matches_legacy_across_104976_fragment_concatenations() {
        fn legacy_youtube_id(url: &str) -> Option<String> {
            let u = url.trim();
            if let Some(rest) = u.split("v=").nth(1) {
                if u.contains("youtube.com") {
                    return Some(rest.split(['&', '#']).next().unwrap_or(rest).to_string());
                }
            }
            if let Some(rest) = u.split("youtu.be/").nth(1) {
                return Some(
                    rest.split(['?', '&', '#'])
                        .next()
                        .unwrap_or(rest)
                        .to_string(),
                );
            }
            if let Some(rest) = u.split("youtube.com/embed/").nth(1) {
                return Some(
                    rest.split(['?', '&', '#'])
                        .next()
                        .unwrap_or(rest)
                        .to_string(),
                );
            }
            None
        }

        let frags = [
            "",
            "https://",
            "youtube.com",
            "youtu.be/",
            "/embed/",
            "watch?v=",
            "v=",
            "dQw4w9WgXcQ",
            "&",
            "#",
            "?",
            "/",
            "a b",
            "🦀",
            "YOUTUBE.COM",
            "not",
            "x",
            "=",
        ];
        let mut checked = 0usize;
        for a in frags {
            for b in frags {
                for c in frags {
                    for d in frags {
                        let raw = format!("{a}{b}{c}{d}");
                        let trimmed = raw.trim();
                        assert_eq!(
                            super::static_youtube_id(trimmed),
                            legacy_youtube_id(trimmed).as_deref(),
                            "mismatch on {trimmed:?}"
                        );
                        checked += 1;
                    }
                }
            }
        }
        assert_eq!(checked, 104_976);
    }

    #[test]
    fn window_vocabulary_exports_ordered_frames_and_insert_pattern() {
        let v = &super::window_vocabulary()["video"];
        assert!(v["insert"].as_str().unwrap().contains("youtube.com/"));
        let frames = v["frames"].as_array().unwrap();
        let kinds: Vec<&str> = frames.iter().map(|f| f[0].as_str().unwrap()).collect();
        assert_eq!(kinds, ["youtube", "vimeo", "bilibili"]);
    }

    /// The window applies the table to the serialized tree, so read that tree here by the table alone.
    #[test]
    fn window_label_table_reads_the_serialized_tree_as_the_flattener_does() {
        use serde_json::Value;
        fn read(nodes: &[Value], fields: &Value, spelling: &Value, out: &mut String) {
            for node in nodes {
                let kind = node["k"].as_str().unwrap();
                let Some(steps) = fields.get(kind) else {
                    continue;
                };
                if spelling["marks"] == true {
                    out.push_str(steps[0].as_str().unwrap());
                }
                match &node[steps[1].as_str().unwrap()] {
                    Value::String(text) => out.push_str(text),
                    Value::Array(inlines) if !inlines.is_empty() => {
                        read(inlines, fields, spelling, out)
                    }
                    _ => {
                        let url = &node[steps[2].as_str().unwrap_or_default()];
                        out.push_str(
                            url["v"]
                                .as_str()
                                .or(url["link"].as_str())
                                .unwrap_or_default(),
                        );
                    }
                }
            }
        }
        let labels = &super::window_vocabulary()["labels"];
        let mut kinds = std::collections::BTreeSet::new();
        for (text, org) in [
            ("a `c` **b *i ~~s~~*** #t #[[n t]] [l **x**](P) [[Q]] ((6512f0a2-1111-4111-8111-111111111111))", false),
            ("https://a.test/x [e](https://a.test) [[a [[b]] c]] $x^2$ \\Delta {{m a}} [:b \"h\"] <b>r</b> [^1]", false),
            ("a@b.test @@html: s@@ <2026-01-02 Fri> one\\\ntwo", false),
            ("=v= ~c~ /i/ a_{s} b^{p} <<target>> [[P][l =v=]] [[file:a.org]] [[Q]] #t \\alpha $y$", true),
        ] {
            let mut blocks = parse_block(text, org);
            let _: Result<(), ()> = super::walk_inlines_mut(&mut blocks, |inlines| {
                let json = serde_json::to_value(&*inlines).unwrap();
                let nodes = json.as_array().unwrap();
                kinds.extend(nodes.iter().map(|n| n["k"].as_str().unwrap().to_owned()));
                // The window formats a whole destination itself; both sides write the link part here.
                let mut dest = |url: &Url, _: &str, out: &mut String| {
                    if let Url::Complex { link, .. } = url {
                        out.push_str(link.as_deref().unwrap_or_default());
                    }
                };
                let (mut bare, mut drawn) = (String::new(), String::new());
                super::emit_inline_text::<{ super::BARE }>(inlines, &mut bare, &mut dest);
                super::emit_inline_text::<{ super::DRAWN }>(inlines, &mut drawn, &mut dest);
                for (name, flat) in [("bare", bare), ("drawn", drawn)] {
                    let mut table = String::new();
                    read(nodes, &labels["fields"], &labels[name], &mut table);
                    assert_eq!(table, flat, "{name} {text}");
                }
                Ok(())
            });
        }
        for (kind, _) in super::LABEL_FIELDS {
            assert!(kinds.contains(*kind), "no sample of {kind} in {kinds:?}");
        }
    }

    #[test]
    fn walk_inlines_mut_visits_nested_containers_and_flat_blocks() {
        let mut flat = parse_block("plain `a:: b` text", false);
        let mut runs = 0usize;
        let _: Result<(), std::convert::Infallible> =
            super::walk_inlines_mut(&mut flat, |inlines| {
                runs += 1;
                assert!(!inlines.is_empty());
                Ok(())
            });
        assert_eq!(runs, 1);

        let mut rich = parse_block(
            "top **bold #t [lbl](https://a.test)**\n> quote _it_\n| h1 | h2 |\n| --- | --- |\n| c1 | c2 |",
            false,
        );
        let mut seen = Vec::new();
        let _: Result<(), std::convert::Infallible> =
            super::walk_inlines_mut(&mut rich, |inlines| {
                for n in inlines {
                    if let Inline::Plain { text, .. } = n {
                        seen.push(text.clone());
                    }
                }
                Ok(())
            });
        for needle in ["bold ", "t", "lbl", "it", "h1", "c2"] {
            assert!(
                seen.iter().any(|s| s.contains(needle)),
                "missing {needle:?} in {seen:?}"
            );
        }
    }

    #[test]
    fn flatten_search_blocks_skips_labelled_block_ref_and_delegates_complex() {
        let parsed = parse_block(
            "see #tag [shown](((6512f0a2-1111-4111-8111-111111111111))) ((6512f0a2-1111-4111-8111-111111111111)) https://a.test/x",
            false,
        );
        let flat = super::flatten_search_blocks(&parsed, |url, _full, out| {
            if let Url::Complex {
                protocol: Some(p),
                link: Some(l),
            } = url
            {
                out.push_str(p);
                out.push_str("://");
                out.push_str(l);
            }
        });
        assert_eq!(flat, "see #tag https://a.test/x");
    }
}
