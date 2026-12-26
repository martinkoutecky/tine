//! Parsed link, macro, Hiccup and block-structure queries over `lsdoc`'s AST.
//! Callers outside `tine-text` ask here instead of walking `lsdoc`'s tree.

use lsdoc::ast::{Block, Inline, Url};
use tine_base::edn::{parse as parse_edn, Edn};

use crate::bound;
use crate::editor_text::{is_js_whitespace, js_trim};
use crate::render::{builtin_macro, img_args};

pub(crate) struct PageLinkRun(std::ops::Range<usize>);

impl PageLinkRun {
    pub(crate) fn at(self, start: usize) -> std::ops::Range<usize> {
        start + self.0.start..start + self.0.end
    }
}

/// The name run of an accepted page link node (`[[x]]`, Org `[[x][label]]`,
/// Markdown `[label]([[x]])`), relative to the node. O(node bytes).
pub(crate) fn page_link_run(node: &str, org: bool) -> Option<PageLinkRun> {
    if node.len() < 4 {
        return None;
    }
    if org {
        return Some(PageLinkRun(2..node.find("][").unwrap_or(node.len() - 2)));
    }
    if node.starts_with("[[") {
        return Some(PageLinkRun(2..node.len() - 2));
    }
    let split = node.rfind("](")?;
    let target = node.get(split + 2..node.len() - 1)?;
    let lead = target.len() - target.trim_start().len();
    let start = split + 2 + lead + 2;
    Some(PageLinkRun(
        start..start + target.trim().len().checked_sub(4)?,
    ))
}

/// What one bullet of the Favorites page stands for.
#[derive(Debug, PartialEq, Eq)]
pub enum FavoriteRow {
    /// The page its text names.
    Page(String),
    /// The block with this id.
    Block(String),
    Label,
}

impl crate::DocBlock {
    /// The page this bullet of the Favorites page stands for ([`favorite_row`]).
    pub fn favorite_page(&self) -> Option<String> {
        match favorite_row(self.raw(), self.is_org()) {
            FavoriteRow::Page(name) => Some(name),
            _ => None,
        }
    }
}

impl FavoriteRow {
    /// The row as the window reads it: `[[` and the name, `((` and the id, or
    /// nothing for a label.
    pub fn marked(self) -> String {
        let (mark, text) = match self {
            Self::Page(name) => ("[[", name),
            Self::Block(id) => ("((", id),
            Self::Label => return String::new(),
        };
        [mark, &text].concat()
    }
}

/// Read a Favorites bullet: a favorite when its text is exactly one unlabeled
/// link (its own properties, such as `id::`, aside), so `[[a]b]]` names page
/// "a]b" while asset links, code and `TODO` or heading bullets are labels. The
/// one answer for the sidebar and a published site. One parse, O(row bytes),
/// for a row that could hold a link.
pub fn favorite_row(raw: &str, org: bool) -> FavoriteRow {
    if !raw.contains("[[") && !raw.contains("((") {
        return FavoriteRow::Label;
    }
    let text = crate::render::parse_block(raw, org);
    let [Block::Bullet {
        size: None,
        inline,
        marker: None,
        priority: None,
        htags,
        ..
    }, rest @ ..] = text.tree()
    else {
        return FavoriteRow::Label;
    };
    if !htags.is_empty() || !(rest.iter()).all(|block| matches!(block, Block::Properties { .. })) {
        return FavoriteRow::Label;
    }
    let mut parts = inline
        .iter()
        .filter(|part| !matches!(part, Inline::Plain { text, .. } if js_trim(text).is_empty()));
    let (
        Some(Inline::Link {
            url,
            label,
            image: false,
            ..
        }),
        None,
    ) = (parts.next(), parts.next())
    else {
        return FavoriteRow::Label;
    };
    let (kind, value) = match url {
        _ if !label.is_empty() => return FavoriteRow::Label,
        Url::BlockRef { v } => return FavoriteRow::Block(v.clone()),
        Url::PageRef { v } => ("page_ref", v),
        Url::Search { v } => ("search", v),
        _ => return FavoriteRow::Label,
    };
    let name = crate::block_regions::reference_target_name(kind, value, "", org);
    match name.as_deref().map(js_trim) {
        Some(name) if !name.is_empty() => FavoriteRow::Page(name.to_owned()),
        _ => FavoriteRow::Label,
    }
}

/// One item yielded by [`walk_inline_refs`]: a link `(value, image, has_label)`,
/// an `img` macro argument, a widening candidate `(text, basename)`, or a string
/// decoded from an escaped Hiccup vector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InlineRef<'a> {
    Page(&'a str, bool, bool),
    Search(&'a str, bool, bool),
    Plain(&'a str, bool, bool),
    Complex(Option<&'a str>, Option<&'a str>, &'a str, bool, bool),
    ImgMacro(&'a str),
    Widen(&'a str, bool),
    HiccupStr(&'a str),
}

/// Parse `text` as inline Markdown or Org under Tine's depth bound and walk its
/// links, `img` macros and (when `widen` is true) widening candidates and
/// escaped Hiccup strings in one pass.
pub fn walk_inline_refs(text: &str, org: bool, widen: bool, mut f: impl FnMut(InlineRef<'_>)) {
    fn edn_strs(form: &Edn, f: &mut impl FnMut(InlineRef<'_>)) {
        match form {
            Edn::Str(s) => f(InlineRef::HiccupStr(s)),
            Edn::Vec(xs) | Edn::Set(xs) | Edn::List(xs) => xs.iter().for_each(|x| edn_strs(x, f)),
            Edn::Map(ps) => ps.iter().for_each(|(k, v)| {
                edn_strs(k, f);
                edn_strs(v, f);
            }),
            Edn::Tagged(_, x) => edn_strs(x, f),
            _ => (),
        }
    }
    fn walk(nodes: &[Inline], widen: bool, f: &mut impl FnMut(InlineRef<'_>)) {
        for node in nodes {
            match node {
                Inline::Link {
                    url,
                    full,
                    label,
                    image,
                    ..
                } => {
                    let (img, lbl) = (*image, !label.is_empty());
                    let (item, wide) = match url {
                        Url::PageRef { v } => {
                            (Some(InlineRef::Page(v, img, lbl)), Some((v.as_str(), true)))
                        }
                        Url::Search { v } => (
                            Some(InlineRef::Search(v, img, lbl)),
                            Some((v.as_str(), true)),
                        ),
                        Url::File { v } => (
                            Some(InlineRef::Plain(v, img, lbl)),
                            Some((v.as_str(), true)),
                        ),
                        Url::EmbedData { v } => (Some(InlineRef::Plain(v, img, lbl)), None),
                        Url::Complex { protocol, link } => {
                            let (p, l) = (protocol.as_deref(), link.as_deref());
                            let file = p.is_some_and(|p| p.eq_ignore_ascii_case("file"));
                            (
                                Some(InlineRef::Complex(p, l, full, img, lbl)),
                                l.map(|l| (l, file)),
                            )
                        }
                        Url::BlockRef { .. } => (None, None),
                    };
                    if let Some(item) = item {
                        f(item);
                    }
                    if let (true, Some((s, b))) = (widen, wide) {
                        f(InlineRef::Widen(s, b));
                    }
                    walk(label, widen, f);
                }
                Inline::Macro { name, args, .. } => {
                    if builtin_macro(name, false) == Some("img") {
                        f(InlineRef::ImgMacro(
                            img_args(args).first().map_or("", String::as_str),
                        ));
                    }
                    if widen {
                        // The reader joins the arguments with `, ` and splits
                        // the first piece off at ECMAScript's `\s` (U+FEFF
                        // too); the owner splits at Rust's whitespace (U+0085
                        // too).
                        let joined = args.join(", ");
                        for arg in args.iter().map(String::as_str).chain([joined.as_str()]) {
                            f(InlineRef::Widen(arg.trim(), true));
                            f(InlineRef::Widen(js_trim(arg), true));
                            let reader = arg.split(is_js_whitespace).filter(|p| !p.is_empty());
                            for piece in arg.split_whitespace().chain(reader) {
                                f(InlineRef::Widen(piece, true));
                            }
                        }
                    }
                }
                // The live reader reads a vector's strings with their escapes
                // (`\uXXXX`); the EDN reader decodes them alike.
                Inline::Hiccup { v, .. } if widen && v.contains("\\u") => {
                    if let Some(form) = parse_edn(v) {
                        edn_strs(&form, f);
                    }
                }
                Inline::Emphasis { children, .. }
                | Inline::Subscript { children, .. }
                | Inline::Superscript { children, .. }
                | Inline::Tag { children, .. } => walk(children, widen, f),
                Inline::Fnref { definition, .. } => walk(definition, widen, f),
                _ => (),
            }
        }
    }
    if let Some(nodes) = bound::parse_inline_bounded(text, if org { "org" } else { "md" }) {
        walk(&nodes, widen, &mut f);
    }
}

/// The target when `text` parses as a single `File` or `Search` inline link.
pub fn sole_file_or_search_link(text: &str, org: bool) -> Option<String> {
    match bound::parse_inline_bounded(text, if org { "org" } else { "md" })?.as_slice() {
        [Inline::Link {
            url: Url::Search { v } | Url::File { v },
            ..
        }] => Some(v.clone()),
        _ => None,
    }
}

/// Whether `text`'s parsed block sequence starts or ends with a quote block.
pub fn quote_edges(text: &str, org: bool) -> (bool, bool) {
    let Some(parsed) = bound::parse_text_bounded(text, if org { "org" } else { "md" }) else {
        return (false, false);
    };
    let q = |b: Option<&Block>| matches!(b, Some(Block::Quote { .. }));
    (q(parsed.blocks.first()), q(parsed.blocks.last()))
}

/// Whether `text`'s parsed block sequence holds a top-level directive (`None`
/// when parsing exceeds Tine's depth bound).
pub fn has_top_level_directive(text: &str, org: bool) -> Option<bool> {
    let parsed = bound::parse_text_bounded(text, if org { "org" } else { "md" })?;
    Some(
        parsed
            .blocks
            .iter()
            .any(|b| matches!(b, Block::Directive { .. })),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use lsdoc::ast::{Block, Inline, Url};

    #[derive(Debug, Default, PartialEq, Eq)]
    struct OldWalk {
        refs: Vec<String>,
        widened: Vec<(String, bool)>,
        hiccup_strs: Vec<String>,
    }

    fn old_edn_strs(form: &Edn, out: &mut Vec<String>) {
        match form {
            Edn::Str(s) => out.push(s.clone()),
            Edn::Vec(xs) | Edn::Set(xs) | Edn::List(xs) => {
                xs.iter().for_each(|x| old_edn_strs(x, out))
            }
            Edn::Map(ps) => ps.iter().for_each(|(k, v)| {
                old_edn_strs(k, out);
                old_edn_strs(v, out);
            }),
            Edn::Tagged(_, x) => old_edn_strs(x, out),
            _ => (),
        }
    }

    fn old_walk_inlines(nodes: &[Inline], out: &mut OldWalk) {
        for node in nodes {
            match node {
                Inline::Link {
                    url,
                    full,
                    label,
                    image,
                    ..
                } => {
                    let has_label = !label.is_empty();
                    match url {
                        Url::PageRef { v } => {
                            out.refs.push(format!("page:{v}:{image}:{has_label}"));
                            out.widened.push((v.clone(), true));
                        }
                        Url::Search { v } => {
                            out.refs.push(format!("search:{v}:{image}:{has_label}"));
                            out.widened.push((v.clone(), true));
                        }
                        Url::File { v } => {
                            out.refs.push(format!("plain:{v}:{image}:{has_label}"));
                            out.widened.push((v.clone(), true));
                        }
                        Url::EmbedData { v } => {
                            out.refs.push(format!("plain:{v}:{image}:{has_label}"));
                        }
                        Url::Complex { protocol, link } => {
                            out.refs.push(format!(
                                "complex:{protocol:?}:{link:?}:{full}:{image}:{has_label}"
                            ));
                            if let Some(l) = link {
                                let file = protocol
                                    .as_deref()
                                    .is_some_and(|p| p.eq_ignore_ascii_case("file"));
                                out.widened.push((l.clone(), file));
                            }
                        }
                        Url::BlockRef { .. } => (),
                    }
                    old_walk_inlines(label, out);
                }
                Inline::Macro { name, args, .. } => {
                    if builtin_macro(name, false) == Some("img") {
                        out.refs.push(format!(
                            "img:{}",
                            img_args(args).first().map_or("", String::as_str)
                        ));
                    }
                    let joined = args.join(", ");
                    for arg in args.iter().map(String::as_str).chain([joined.as_str()]) {
                        out.widened.push((arg.trim().to_owned(), true));
                        out.widened.push((js_trim(arg).to_owned(), true));
                        let reader = arg.split(is_js_whitespace).filter(|p| !p.is_empty());
                        for piece in arg.split_whitespace().chain(reader) {
                            out.widened.push((piece.to_owned(), true));
                        }
                    }
                }
                Inline::Hiccup { v, .. } if v.contains("\\u") => {
                    if let Some(form) = parse_edn(v) {
                        old_edn_strs(&form, &mut out.hiccup_strs);
                    }
                }
                Inline::Emphasis { children, .. }
                | Inline::Subscript { children, .. }
                | Inline::Superscript { children, .. }
                | Inline::Tag { children, .. } => old_walk_inlines(children, out),
                Inline::Fnref { definition, .. } => old_walk_inlines(definition, out),
                _ => (),
            }
        }
    }

    #[test]
    fn link_walks_match_old_walks_across_corpus() {
        let table: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/local-target-cases.json"))
                .unwrap();
        let opening: serde_json::Value =
            serde_json::from_str(include_str!("reference_evidence/og_opening_refs.json")).unwrap();
        let mut corpus: Vec<String> = table["rows"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|row| row["source"].as_str().map(str::to_owned))
            .collect();
        corpus.extend(
            opening
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|row| row["input"].as_str().map(str::to_owned)),
        );
        corpus.extend(
            [
                "",
                "plain text",
                "[label with [[nested]] and ![img](../assets/a.png)](../assets/b.pdf)",
                "*[bold link](https://example.com)* #[[tag]] {{img ../assets/pic.png, 300}}",
                "{{pdf ../assets/doc.pdf}} [:img {:src \"../assets/\\u0061.png\"}]",
                "[label](../assets/a.pdf) trailing text",
                "[[../assets/a.pdf][Paper]]",
                "> quoted opening\n\nbody",
                "body\n> trailing quote",
                "> leading\n\nmiddle\n\n> trailing",
                "#+TITLE: Example\nbody",
                "#+BEGIN_QUOTE\n#+TITLE: Quoted\n#+END_QUOTE",
                "title:: Page Name",
                &format!("{}deep", "> ".repeat(140)),
            ]
            .into_iter()
            .map(str::to_owned),
        );

        for text in &corpus {
            for org in [false, true] {
                let mut got = OldWalk::default();
                walk_inline_refs(text, org, true, |r| match r {
                    InlineRef::Page(v, img, lbl) => got.refs.push(format!("page:{v}:{img}:{lbl}")),
                    InlineRef::Search(v, img, lbl) => {
                        got.refs.push(format!("search:{v}:{img}:{lbl}"))
                    }
                    InlineRef::Plain(v, img, lbl) => {
                        got.refs.push(format!("plain:{v}:{img}:{lbl}"))
                    }
                    InlineRef::Complex(p, l, full, img, lbl) => got.refs.push(format!(
                        "complex:{:?}:{:?}:{full}:{img}:{lbl}",
                        p.map(str::to_owned),
                        l.map(str::to_owned)
                    )),
                    InlineRef::ImgMacro(arg) => got.refs.push(format!("img:{arg}")),
                    InlineRef::Widen(c, b) => got.widened.push((c.to_owned(), b)),
                    InlineRef::HiccupStr(s) => got.hiccup_strs.push(s.to_owned()),
                });
                let mut want = OldWalk::default();
                let fmt = if org { "org" } else { "md" };
                let nodes = bound::parse_inline_bounded(text, fmt);
                if let Some(nodes) = &nodes {
                    old_walk_inlines(nodes, &mut want);
                }
                assert_eq!(got, want, "walk org={org} text={text:?}");

                let want_sole = nodes.as_deref().and_then(|ns| match ns {
                    [Inline::Link {
                        url: Url::Search { v } | Url::File { v },
                        ..
                    }] => Some(v.clone()),
                    _ => None,
                });
                assert_eq!(
                    sole_file_or_search_link(text, org),
                    want_sole,
                    "sole org={org} text={text:?}"
                );

                let parsed = bound::parse_text_bounded(text, fmt);
                let is_quote = |b: Option<&Block>| matches!(b, Some(Block::Quote { .. }));
                let want_quotes = parsed.as_ref().map_or((false, false), |p| {
                    (is_quote(p.blocks.first()), is_quote(p.blocks.last()))
                });
                assert_eq!(
                    quote_edges(text, org),
                    want_quotes,
                    "quotes org={org} text={text:?}"
                );

                let want_dir = parsed.as_ref().map(|p| {
                    p.blocks
                        .iter()
                        .any(|b| matches!(b, Block::Directive { .. }))
                });
                assert_eq!(
                    has_top_level_directive(text, org),
                    want_dir,
                    "directive org={org} text={text:?}"
                );
            }
            assert_eq!(
                crate::page_header::markdown_property_line(text).is_some(),
                lsdoc::markdown_property_line(text).is_some(),
                "markdown_property_line text={text:?}"
            );
        }
    }
}
