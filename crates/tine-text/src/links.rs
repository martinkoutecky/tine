//! Links, macros, Hiccup payloads and structural quote/directive markers a
//! parsed block or inline run holds. Callers outside `tine-text` ask this walk
//! instead of traversing `lsdoc`'s AST directly.

use lsdoc::ast::{Block, Inline, Url};

use crate::bound;

/// The target of a parsed inline link, independent of `lsdoc::ast::Url`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkUrl {
    PageRef(String),
    BlockRef(String),
    Search(String),
    File(String),
    EmbedData(String),
    Complex {
        protocol: Option<String>,
        link: Option<String>,
    },
}

impl From<&Url> for LinkUrl {
    fn from(url: &Url) -> Self {
        match url {
            Url::PageRef { v } => Self::PageRef(v.clone()),
            Url::BlockRef { v } => Self::BlockRef(v.clone()),
            Url::Search { v } => Self::Search(v.clone()),
            Url::File { v } => Self::File(v.clone()),
            Url::EmbedData { v } => Self::EmbedData(v.clone()),
            Url::Complex { protocol, link } => Self::Complex {
                protocol: protocol.clone(),
                link: link.clone(),
            },
        }
    }
}

/// One inline link node collected from parsed text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineLink {
    pub url: LinkUrl,
    pub full: String,
    pub image: bool,
    pub has_label: bool,
}

/// One inline macro invocation collected from parsed text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineMacro {
    pub name: String,
    pub args: Vec<String>,
}

/// The links, macros, Hiccup payloads and structural quote/directive markers
/// a parsed block or inline run holds. Built only by [`inline_links`] and
/// [`block_links`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BlockLinks {
    links: Vec<InlineLink>,
    macros: Vec<InlineMacro>,
    hiccups: Vec<String>,
    sole_link: bool,
    starts_with_quote: bool,
    ends_with_quote: bool,
    has_top_level_directive: bool,
}

impl BlockLinks {
    pub fn links(&self) -> &[InlineLink] {
        &self.links
    }
    pub fn macros(&self) -> &[InlineMacro] {
        &self.macros
    }
    pub fn hiccups(&self) -> &[String] {
        &self.hiccups
    }
    /// The `Search` or `File` URL text when the parsed inline run is a single
    /// link node and nothing else.
    pub fn sole_file_or_search_link(&self) -> Option<&str> {
        let first = self.sole_link.then(|| self.links.first()).flatten()?;
        match &first.url {
            LinkUrl::Search(v) | LinkUrl::File(v) => Some(v.as_str()),
            _ => None,
        }
    }
    pub fn starts_with_quote(&self) -> bool {
        self.starts_with_quote
    }
    pub fn ends_with_quote(&self) -> bool {
        self.ends_with_quote
    }
    pub fn has_top_level_directive(&self) -> bool {
        self.has_top_level_directive
    }

    fn push_inline(&mut self, node: &Inline, recurse: bool) {
        match node {
            Inline::Link {
                url,
                full,
                label,
                image,
                ..
            } => {
                self.links.push(InlineLink {
                    url: url.into(),
                    full: full.clone(),
                    image: *image,
                    has_label: !label.is_empty(),
                });
                if recurse {
                    self.collect_inlines(label);
                }
            }
            Inline::Macro { name, args, .. } => self.macros.push(InlineMacro {
                name: name.clone(),
                args: args.clone(),
            }),
            Inline::Hiccup { v, .. } => self.hiccups.push(v.clone()),
            Inline::Emphasis { children, .. }
            | Inline::Subscript { children, .. }
            | Inline::Superscript { children, .. }
            | Inline::Tag { children, .. }
                if recurse =>
            {
                self.collect_inlines(children)
            }
            Inline::Fnref { definition, .. } => self.collect_inlines(definition),
            _ => (),
        }
    }

    fn collect_inlines(&mut self, nodes: &[Inline]) {
        for node in nodes {
            self.push_inline(node, true);
        }
    }
}

/// Walk `text` parsed as inline markup under Tine's depth bound.
pub fn inline_links(text: &str, org: bool) -> Option<BlockLinks> {
    let nodes = bound::parse_inline_bounded(text, if org { "org" } else { "md" })?;
    let mut out = BlockLinks {
        sole_link: matches!(nodes.as_slice(), [Inline::Link { .. }]),
        ..BlockLinks::default()
    };
    out.collect_inlines(&nodes);
    Some(out)
}

/// Walk `text` parsed as block markup under Tine's depth bound.
pub fn block_links(text: &str, org: bool) -> Option<BlockLinks> {
    let mut parsed = bound::parse_text_bounded(text, if org { "org" } else { "md" })?;
    let is_quote = |block: Option<&Block>| matches!(block, Some(Block::Quote { .. }));
    let mut out = BlockLinks {
        sole_link: matches!(
            parsed.blocks.as_slice(),
            [Block::Paragraph { inline, .. }] if matches!(inline.as_slice(), [Inline::Link { .. }])
        ),
        starts_with_quote: is_quote(parsed.blocks.first()),
        ends_with_quote: is_quote(parsed.blocks.last()),
        has_top_level_directive: parsed
            .blocks
            .iter()
            .any(|b| matches!(b, Block::Directive { .. })),
        ..BlockLinks::default()
    };
    let _: Result<(), std::convert::Infallible> =
        crate::render::walk_inlines_mut(&mut parsed.blocks, |inlines| {
            inlines.iter().for_each(|n| out.push_inline(n, false));
            Ok(())
        });
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lsdoc::ast::{Block, Inline, Url};

    /// Old inline walk kept in the test only to check exact parity over the corpus.
    #[derive(Debug, Default, PartialEq, Eq)]
    struct OldInline {
        links: Vec<(LinkUrl, String, bool, bool)>,
        macros: Vec<(String, Vec<String>)>,
        hiccups: Vec<String>,
        sole_file_or_search: Option<String>,
    }

    fn old_walk_inlines(nodes: &[Inline], out: &mut OldInline) {
        for node in nodes {
            match node {
                Inline::Link {
                    url,
                    full,
                    label,
                    image,
                    ..
                } => {
                    out.links
                        .push((url.into(), full.clone(), *image, !label.is_empty()));
                    old_walk_inlines(label, out);
                }
                Inline::Macro { name, args, .. } => out.macros.push((name.clone(), args.clone())),
                Inline::Hiccup { v, .. } => out.hiccups.push(v.clone()),
                Inline::Emphasis { children, .. }
                | Inline::Subscript { children, .. }
                | Inline::Superscript { children, .. }
                | Inline::Tag { children, .. } => old_walk_inlines(children, out),
                Inline::Fnref { definition, .. } => old_walk_inlines(definition, out),
                _ => (),
            }
        }
    }

    fn old_inline(text: &str, org: bool) -> Option<OldInline> {
        let nodes = bound::parse_inline_bounded(text, if org { "org" } else { "md" })?;
        let mut out = OldInline {
            sole_file_or_search: match nodes.as_slice() {
                [Inline::Link {
                    url: Url::Search { v } | Url::File { v },
                    ..
                }] => Some(v.clone()),
                _ => None,
            },
            ..OldInline::default()
        };
        old_walk_inlines(&nodes, &mut out);
        Some(out)
    }

    #[derive(Debug, PartialEq, Eq)]
    struct OldBlock {
        starts_with_quote: bool,
        ends_with_quote: bool,
        has_top_level_directive: bool,
    }

    fn old_block(text: &str, org: bool) -> Option<OldBlock> {
        let parsed = bound::parse_text_bounded(text, if org { "org" } else { "md" })?;
        let is_quote = |b: Option<&Block>| matches!(b, Some(Block::Quote { .. }));
        Some(OldBlock {
            starts_with_quote: is_quote(parsed.blocks.first()),
            ends_with_quote: is_quote(parsed.blocks.last()),
            has_top_level_directive: parsed
                .blocks
                .iter()
                .any(|b| matches!(b, Block::Directive { .. })),
        })
    }

    #[test]
    fn block_links_matches_old_walks_across_corpus() {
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
                let got = inline_links(text, org);
                let want = old_inline(text, org);
                match (got, want) {
                    (None, None) => (),
                    (Some(got), Some(want)) => {
                        let got_links: Vec<_> = got
                            .links()
                            .iter()
                            .map(|l| (l.url.clone(), l.full.clone(), l.image, l.has_label))
                            .collect();
                        let got_macros: Vec<_> = got
                            .macros()
                            .iter()
                            .map(|m| (m.name.clone(), m.args.clone()))
                            .collect();
                        assert_eq!(got_links, want.links, "links org={org} text={text:?}");
                        assert_eq!(got_macros, want.macros, "macros org={org} text={text:?}");
                        assert_eq!(
                            got.hiccups(),
                            want.hiccups.as_slice(),
                            "hiccups org={org} text={text:?}"
                        );
                        assert_eq!(
                            got.sole_file_or_search_link(),
                            want.sole_file_or_search.as_deref(),
                            "sole link org={org} text={text:?}"
                        );
                    }
                    (got, want) => {
                        panic!("inline mismatch org={org} text={text:?}: {got:?} vs {want:?}")
                    }
                }

                let got = block_links(text, org);
                let want = old_block(text, org);
                match (got, want) {
                    (None, None) => (),
                    (Some(got), Some(want)) => {
                        assert_eq!(
                            (
                                got.starts_with_quote(),
                                got.ends_with_quote(),
                                got.has_top_level_directive(),
                            ),
                            (
                                want.starts_with_quote,
                                want.ends_with_quote,
                                want.has_top_level_directive,
                            ),
                            "block flags org={org} text={text:?}"
                        );
                    }
                    (got, want) => {
                        panic!("block mismatch org={org} text={text:?}: {got:?} vs {want:?}")
                    }
                }
            }
            assert_eq!(
                crate::page_header::is_markdown_property_line(text),
                lsdoc::markdown_property_line(text).is_some(),
                "markdown_property_line text={text:?}"
            );
        }
    }
}
