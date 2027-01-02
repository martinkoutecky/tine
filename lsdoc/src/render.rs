//! Canonical AST→HTML renderer (M3 render contract).
//!
//! [`render_html`] turns an [`crate::ast::Block`] tree into the **static structural
//! skeleton** the Logseq frontend / Tine's static export both conform to: tags,
//! class names, nesting — and a `data-*` hook + RAW payload for everything that is
//! runtime/consumer-dependent (ref resolution, asset URLs, KaTeX/highlight/emoji,
//! macros, checkbox-toggle, iframe-trust). lsdoc owns **structure + classes +
//! `data-*` + (only) timestamp formatting**; it never resolves refs/assets/math/
//! macros, and it never emits untrusted HTML — `raw_html`/`inline_html` carry the
//! ESCAPED original in `data-raw` for the consumer to (re-)trust.
//!
//! Two in-render bonuses lsdoc *can* own (and does here): callout detection straight
//! from the AST (`Custom` callout blocks + a `Quote` whose first paragraph leads with
//! `[!TYPE]`), and Org timestamp formatting (it owns the date parse).
//!
//! The renderer is exhaustive: the `match` over every [`Block`] / [`Inline`] variant
//! has **no wildcard arm**, so a future AST variant is a compile error, not silent
//! empty output.

use crate::projection::{Align, Block, Inline, ListItem, Property, Url};
use serde_json::Value;
use std::collections::HashMap;

/// Source format of the block tree being rendered. Drives only inline re-parsing of
/// property values (markdown vs org); the skeleton is otherwise format-agnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Md,
    Org,
}

/// Options for [`render_html`]. Minimal by design (no Tine-specific knobs).
#[derive(Debug, Clone, Copy)]
pub struct RenderOpts {
    pub format: Format,
}

impl RenderOpts {
    fn fmt_str(&self) -> &'static str {
        match self.format {
            Format::Md => "md",
            Format::Org => "org",
        }
    }
}

/// Consumer callbacks for the runtime-dependent leaves of [`render_html_with`].
/// Default methods emit the canonical `data-*` skeleton returned by [`render_html`].
/// Label-bearing hooks are split into open/close pairs so the default path writes
/// directly to `out` without allocating intermediate strings.
pub trait RenderHooks {
    fn code_block(&mut self, lang: &str, code: &str, out: &mut String) {
        out.push_str("<pre class=\"code-block\"><code class=\"hljs\"");
        push_attr(out, "data-lang", lang);
        out.push('>');
        esc_text(code, out);
        out.push_str("</code></pre>");
    }

    fn math(&mut self, tex: &str, display: bool, out: &mut String) {
        out.push_str(if display {
            "<span class=\"math math-display\""
        } else {
            "<span class=\"math\""
        });
        push_attr(out, "data-tex", tex);
        out.push_str("></span>");
    }

    fn raw_html(&mut self, raw: &str, out: &mut String) {
        out.push_str("<span class=\"raw-html\"");
        push_attr(out, "data-raw", raw);
        out.push_str("></span>");
    }

    /// Invoked right after valid Hiccup HTML is appended to `out` starting at `start`.
    fn hiccup_rendered(&mut self, _out: &mut String, _start: usize) {}

    /// Open a page reference and return the closing tag passed to [`Self::page_ref_close`].
    /// When `has_label` is `false`, the hook also emits the default text (`[[page]]` in
    /// the canonical skeleton); when `true`, the renderer emits the label inlines next.
    fn page_ref_open(&mut self, page: &str, has_label: bool, out: &mut String) -> &'static str {
        out.push_str("<a class=\"page-ref\"");
        push_attr(out, "data-page", page);
        out.push('>');
        if !has_label {
            out.push_str("[[");
            esc_text(page, out);
            out.push_str("]]");
        }
        "</a>"
    }

    fn page_ref_close(&mut self, close: &'static str, out: &mut String) {
        out.push_str(close);
    }

    fn tag(&mut self, name: &str, out: &mut String) {
        out.push_str("<a class=\"tag\"");
        push_attr(out, "data-page", name);
        out.push_str(">#");
        esc_text(name, out);
        out.push_str("</a>");
    }

    fn block_ref(&mut self, id: &str, label: Option<&str>, out: &mut String) {
        out.push_str("<span class=\"block-ref\"");
        push_attr(out, "data-block", id);
        out.push('>');
        match label {
            Some(text) => esc_text(text, out),
            None => {
                let short: String = id.chars().take(8).collect();
                out.push_str("((");
                esc_text(&short, out);
                out.push_str("))");
            }
        }
        out.push_str("</span>");
    }

    fn macro_call(&mut self, name: &str, args: &[String], out: &mut String) {
        let json = serde_json::to_string(args).unwrap_or_else(|_| "[]".to_string());
        out.push_str("<span class=\"macro\"");
        push_attr(out, "data-macro", name);
        push_attr(out, "data-args", &json);
        out.push_str("></span>");
    }

    fn image(&mut self, dest: &str, alt: &str, metadata: &str, out: &mut String) {
        out.push_str("<img class=\"inline-image\"");
        push_attr(out, "data-asset", dest);
        push_attr(out, "alt", alt);
        if !metadata.is_empty() {
            push_attr(out, "data-metadata", metadata);
        }
        out.push('>');
    }

    fn media(&mut self, kind: &str, dest: &str, metadata: &str, out: &mut String) {
        if kind == "video" {
            out.push_str("<video class=\"media-embed\" controls");
        } else {
            out.push_str("<audio class=\"media-embed media-audio\" controls");
        }
        push_attr(out, "data-asset", dest);
        if !metadata.is_empty() {
            push_attr(out, "data-metadata", metadata);
        }
        out.push_str(if kind == "video" {
            "></video>"
        } else {
            "></audio>"
        });
    }

    /// Open an external link (including PDF links and `mailto:` emails) and return
    /// the closing tag passed to [`Self::external_link_close`]. The renderer writes
    /// the link's label directly into `out` between the two calls.
    fn external_link_open(&mut self, href: &str, pdf: bool, out: &mut String) -> &'static str {
        out.push_str(if pdf {
            "<a class=\"external-link pdf-link\""
        } else {
            "<a class=\"external-link\""
        });
        push_attr(out, "href", href);
        out.push('>');
        "</a>"
    }

    fn external_link_close(&mut self, close: &'static str, out: &mut String) {
        out.push_str(close);
    }

    fn export_snippet(&mut self, name: &str, content: &str, out: &mut String) {
        if name == "html" {
            out.push_str(content);
        }
    }
}

struct DefaultHooks;
impl RenderHooks for DefaultHooks {}

/// Render a block tree to the canonical HTML skeleton (see module docs).
pub fn render_html(blocks: &[Block], opts: &RenderOpts) -> String {
    render_html_with(blocks, opts, &mut DefaultHooks)
}

/// Render a block tree to HTML, delegating consumer-specific leaves to `hooks`.
pub fn render_html_with<H: RenderHooks>(
    blocks: &[Block],
    opts: &RenderOpts,
    hooks: &mut H,
) -> String {
    let mut r = Renderer {
        out: String::new(),
        opts: *opts,
        property_value_html: HashMap::new(),
        hooks,
    };
    r.blocks(blocks);
    r.out
}

// ===========================================================================
// Escaping — the security boundary. Every interpolated value routes through one of
// these two helpers. Text escapes `& < >`; attributes also escape `" '`.
// ===========================================================================

/// Append `s` HTML-escaped for **text** content (`& < >`).
fn esc_text(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
}

/// Append `s` HTML-escaped for an **attribute** value (`& < > " '`).
fn esc_attr(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
}

/// Append ` name="value"` with `value` attribute-escaped.
fn push_attr(out: &mut String, name: &str, value: &str) {
    out.push(' ');
    out.push_str(name);
    out.push_str("=\"");
    esc_attr(value, out);
    out.push('"');
}

// ===========================================================================

/// Org `#+BEGIN_X` callout block names that map to a `.callout` skeleton (the rest
/// render their children bare). Matches the frontend's `CALLOUT_TYPES`.
const CALLOUT_TYPES: &[&str] = &["note", "tip", "important", "caution", "warning", "pinned"];

struct Renderer<'a, H: RenderHooks> {
    out: String,
    opts: RenderOpts,
    property_value_html: HashMap<String, String>,
    hooks: &'a mut H,
}

/// A `paragraph`/`bullet`/`heading` — an inline-flow block. Consecutive inline-flow
/// blocks are `<br>`-joined (the frontend's `renderBlocks` line-stacked look).
fn is_inline_flow(b: &Block) -> bool {
    matches!(
        b,
        Block::Paragraph { .. } | Block::Bullet { .. } | Block::Heading { .. }
    )
}

impl<H: RenderHooks> Renderer<'_, H> {
    /// Render a list of blocks, `<br>`-joining consecutive inline-flow blocks.
    fn blocks(&mut self, bs: &[Block]) {
        for (i, b) in bs.iter().enumerate() {
            if i > 0 && is_inline_flow(b) && is_inline_flow(&bs[i - 1]) {
                self.out.push_str("<br>");
            }
            self.block(b);
        }
    }

    fn block(&mut self, b: &Block) {
        match b {
            // Inline-flow bodies. A `paragraph` is a bare inline run. A `bullet`'s
            // marker/priority/htags are consumer outline chrome, but its `size` (a
            // block-authored heading, `- ## x`, the COMMON heading form in a bulleted
            // graph) IS rendered like a `heading` — the AST field exists for exactly this.
            Block::Paragraph { inline, .. } => self.inlines(inline),
            Block::Bullet { inline, size, .. } => match size {
                Some(s) => self.heading_text(*s, inline),
                None => self.inlines(inline),
            },
            Block::Heading {
                level,
                size,
                inline,
                ..
            } => {
                // Displayed heading level = the ATX/setext `size` (1–6); the AST `level`
                // is mldoc's outline nesting (always 1 for a standalone `#`-heading), so
                // `### x` has level=1, size=3. The catalog confirms the rendered level is
                // the size, not `level` (which the contract's `h{level}` shorthand glosses).
                self.heading_text(size.unwrap_or(*level), inline);
            }
            Block::List { items, .. } => {
                let mut cb = 0usize;
                self.list(items, &mut cb);
            }
            // Code: lsdoc does NOT highlight — escaped raw code + `data-lang`; the
            // consumer runs highlight.js. `example` has no language.
            Block::Src { lang, code, .. } => self.code_block(lang, code),
            Block::Example { code, .. } => self.code_block("", code),
            Block::Quote { children, .. } => self.quote(children),
            Block::Custom { name, children, .. } => self.custom(name, children),
            Block::Properties { props, .. } => self.properties(props),
            Block::Table {
                header,
                rows,
                aligns,
                ..
            } => self.table(header.as_deref(), rows, aligns.as_slice()),
            Block::Hr { .. } => self.out.push_str("<hr class=\"md-hr\">"),
            // Block-level math: empty element + raw tex hook (consumer renders KaTeX).
            Block::DisplayedMath { text, .. } => self.math_block(text),
            Block::LatexEnv { name, content, .. } => {
                self.math_block(&format!("\\begin{{{name}}}{content}\\end{{{name}}}"));
            }
            // raw HTML is never emitted live — escaped original in `data-raw`.
            Block::RawHtml { text, .. } => self.raw_html(text),
            Block::FootnoteDef { name, inline, .. } => {
                self.out
                    .push_str("<div class=\"footnote-def\"><sup class=\"footnote-ref\">");
                esc_text(name, &mut self.out);
                self.out.push_str("</sup> ");
                self.inlines(inline);
                self.out.push_str("</div>");
            }
            Block::Hiccup { v, .. } => {
                let start = self.out.len();
                if render_hiccup(v, &mut self.out) {
                    self.hooks.hiccup_rendered(&mut self.out, start);
                } else {
                    self.out.push_str("<span class=\"ast-hiccup\">");
                    esc_text(v, &mut self.out);
                    self.out.push_str("</span>");
                }
            }
            // Not rendered (match the frontend): org drawers / `#+KEY:` keywords /
            // `# comment` lines / export-comment blocks.
            Block::Drawer { .. }
            | Block::Directive { .. }
            | Block::Comment { .. }
            | Block::Export { .. }
            | Block::CommentBlock { .. }
            | Block::Results { .. } => {}
        }
    }

    /// A heading body: wrap in `heading-text h{h}` when `h ∈ 1..=6` (the frontend's
    /// `headingLevel` range, `facets.ts`), else a bare inline run — there is no CSS for
    /// `h7+` and the frontend emits no wrapper above 6. Shared by `Heading` and
    /// block-authored bullet headings (`- ## x`).
    fn heading_text(&mut self, h: u32, inline: &[Inline]) {
        if (1..=6).contains(&h) {
            self.out.push_str("<span class=\"heading-text h");
            self.out.push_str(&h.to_string());
            self.out.push_str("\">");
            self.inlines(inline);
            self.out.push_str("</span>");
        } else {
            self.inlines(inline);
        }
    }

    fn code_block(&mut self, lang: &str, code: &str) {
        self.hooks.code_block(lang, code, &mut self.out);
    }

    fn math_block(&mut self, tex: &str) {
        self.hooks.math(tex, true, &mut self.out);
    }

    fn raw_html(&mut self, text: &str) {
        self.hooks.raw_html(text, &mut self.out);
    }

    fn properties(&mut self, props: &[Property]) {
        if props.is_empty() {
            return;
        }
        self.out.push_str("<span class=\"block-properties\">");
        for Property(k, v, _) in props {
            self.out
                .push_str("<span class=\"block-property\"><span class=\"block-property-key\">");
            esc_text(k, &mut self.out);
            self.out
                .push_str("</span> <span class=\"block-property-val\">");
            self.property_value(v);
            self.out.push_str("</span></span>");
        }
        self.out.push_str("</span>");
    }

    fn property_value(&mut self, value: &str) {
        if let Some(html) = self.property_value_html.get(value) {
            // scan-owner: (o) render-local property cache replay — append one cached
            // fragment for one emitted property value.
            self.out.push_str(html);
            return;
        }
        // Property values are inline markup — render via lsdoc's own (format-aware)
        // inline parser. The rendered fragment is cached for this render pass only; the
        // serialized AST stays the mldoc-compatible `[key, value]` pair.
        let inlines = crate::inline(value, self.opts.fmt_str());
        let mut nested = Renderer {
            out: String::new(),
            opts: self.opts,
            property_value_html: HashMap::new(),
            hooks: self.hooks,
        };
        nested.inlines(&inlines);
        // scan-owner: (o) render-local property cache miss — materialize one rendered
        // fragment and one cache key per distinct property value in this render pass.
        self.out.push_str(&nested.out);
        self.property_value_html
            .insert(value.to_string(), nested.out);
    }

    fn table(
        &mut self,
        header: Option<&[Vec<Inline>]>,
        rows: &[Vec<Vec<Inline>>],
        aligns: &[Option<Align>],
    ) {
        let align_attr = |out: &mut String, col: usize| match aligns.get(col).copied().flatten() {
            Some(Align::Center) => push_attr(out, "data-align", "center"),
            Some(Align::Right) => push_attr(out, "data-align", "right"),
            Some(Align::Left) | None => {}
        };
        self.out.push_str("<table class=\"md-table\">");
        if let Some(h) = header {
            self.out.push_str("<thead><tr>");
            for (col, cell) in h.iter().enumerate() {
                self.out.push_str("<th");
                align_attr(&mut self.out, col);
                self.out.push('>');
                self.inlines(cell);
                self.out.push_str("</th>");
            }
            self.out.push_str("</tr></thead>");
        }
        self.out.push_str("<tbody>");
        for row in rows {
            self.out.push_str("<tr>");
            for (col, cell) in row.iter().enumerate() {
                self.out.push_str("<td");
                align_attr(&mut self.out, col);
                self.out.push('>');
                self.inlines(cell);
                self.out.push_str("</td>");
            }
            self.out.push_str("</tr>");
        }
        self.out.push_str("</tbody></table>");
    }

    /// A `> [!TYPE]`-callout or a plain blockquote (detected from the AST, never by
    /// re-parsing a string: we inspect the first child paragraph's first plain inline).
    fn quote(&mut self, children: &[Block]) {
        let callout = match children.first() {
            Some(Block::Paragraph { inline, .. }) => match inline.first() {
                Some(Inline::Plain { text, .. }) => {
                    parse_callout_lead(text).map(|(ty, title)| (ty, title, inline))
                }
                _ => None,
            },
            _ => None,
        };
        if let Some((ty, title_text, lead_inline)) = callout {
            // Split the lead paragraph at the FIRST soft break: everything before it (the
            // `[!TYPE]` text remainder + any inline markup on the title line) is the TITLE;
            // everything after begins the BODY. (Previously only `[!TYPE]`'s first plain
            // segment was the title, so `[!NOTE] Heads **up**` spilled `**up**` into the body.)
            let break_idx = lead_inline[1..]
                .iter()
                .position(|n| matches!(n, Inline::Break { .. }))
                .map(|p| p + 1);
            let (title_markup, body_inlines): (&[Inline], &[Inline]) = match break_idx {
                Some(k) => (&lead_inline[1..k], &lead_inline[k + 1..]),
                None => (&lead_inline[1..], &[]),
            };
            self.open_callout_title(&ty);
            if title_text.is_empty() && title_markup.is_empty() {
                esc_text(&ty.to_uppercase(), &mut self.out);
            } else {
                esc_text(&title_text, &mut self.out);
                self.inlines(title_markup);
            }
            self.out.push_str("</div><div class=\"callout-body\">");
            // Body rendered IN PLACE — NOT via `children[1..].cloned()` (deep-cloning the
            // subtree once per nesting level → O(n^2) on nested callouts). The body inlines
            // are a bare inline run (the lead paragraph's tail after the title break); the
            // remaining children follow with the same `<br>`-join `blocks()` applies (the lead
            // paragraph, when present, is the preceding inline-flow block).
            let lead_is_para = !body_inlines.is_empty();
            if lead_is_para {
                self.inlines(body_inlines);
            }
            let tail = &children[1..];
            for (i, b) in tail.iter().enumerate() {
                let prev_inline_flow = if i == 0 {
                    lead_is_para
                } else {
                    is_inline_flow(&tail[i - 1])
                };
                if prev_inline_flow && is_inline_flow(b) {
                    self.out.push_str("<br>");
                }
                self.block(b);
            }
            self.out.push_str("</div></div>");
        } else {
            self.out.push_str("<blockquote class=\"md-quote\">");
            self.blocks(children);
            self.out.push_str("</blockquote>");
        }
    }

    fn custom(&mut self, name: &str, children: &[Block]) {
        let ty = name.to_ascii_lowercase();
        if CALLOUT_TYPES.contains(&ty.as_str()) {
            self.open_callout(&ty, &ty.to_uppercase());
            if !children.is_empty() {
                self.out.push_str("<div class=\"callout-body\">");
                self.blocks(children);
                self.out.push_str("</div>");
            }
            self.out.push_str("</div>");
        } else if ty == "quote" {
            self.out.push_str("<blockquote class=\"md-quote\">");
            self.blocks(children);
            self.out.push_str("</blockquote>");
        } else {
            // Unknown custom block: no wrapper, children rendered as-is (catalog #8).
            self.blocks(children);
        }
    }

    /// `<div class="callout callout-{ty}"><div class="callout-title">{title}</div>` —
    /// the shared open for Quote `[!TYPE]` and Custom callouts. Caller closes the body.
    /// Emit `<div class="callout callout-{ty}"><div class="callout-title">` — the caller
    /// renders the title content (text and/or inlines) then closes `</div>`.
    fn open_callout_title(&mut self, ty: &str) {
        self.out.push_str("<div class=\"callout callout-");
        esc_attr(ty, &mut self.out);
        self.out.push_str("\"><div class=\"callout-title\">");
    }

    /// A callout with a plain-text title (Custom callouts; `quote()`'s inline-title path
    /// opens it directly via `open_callout_title`).
    fn open_callout(&mut self, ty: &str, title: &str) {
        self.open_callout_title(ty);
        esc_text(title, &mut self.out);
        self.out.push_str("</div>");
    }

    /// A list (`md-list`/`md-list-item`); `cb` is the running depth-first checkbox
    /// ordinal for the whole list block (matches the frontend's per-list `cbItems`).
    fn list(&mut self, items: &[ListItem], cb: &mut usize) {
        let ordered = items.first().map(|i| i.ordered).unwrap_or(false);
        self.out.push_str(if ordered {
            "<ol class=\"md-list\">"
        } else {
            "<ul class=\"md-list\">"
        });
        for item in items {
            self.out.push_str("<li class=\"md-list-item");
            if item.checkbox.is_some() {
                self.out.push_str(" has-checkbox");
            }
            if !item.name.is_empty() {
                self.out.push_str(" has-term");
            }
            self.out.push_str("\">");
            if let Some(checked) = item.checkbox {
                self.out.push_str(if checked {
                    "<span class=\"block-checkbox checked\""
                } else {
                    "<span class=\"block-checkbox\""
                });
                push_attr(&mut self.out, "data-cb-index", &cb.to_string());
                self.out.push_str("></span> ");
                *cb += 1;
            }
            // Markdown definition-list term (`term\n: def`) — the item's label, rendered
            // (inline) before its definition body. Empty for ordinary list items.
            if !item.name.is_empty() {
                self.out.push_str("<span class=\"md-list-term\">");
                self.inlines(&item.name);
                self.out.push_str("</span> ");
            }
            self.blocks(&item.content);
            if !item.items.is_empty() {
                self.list(&item.items, cb);
            }
            self.out.push_str("</li>");
        }
        self.out.push_str(if ordered { "</ol>" } else { "</ul>" });
    }

    // ---- inline ----------------------------------------------------------

    fn inlines(&mut self, is: &[Inline]) {
        for i in is {
            self.inline(i);
        }
    }

    fn inline(&mut self, i: &Inline) {
        match i {
            Inline::Plain { text, .. } => esc_text(text, &mut self.out),
            Inline::Code { text, .. } | Inline::Verbatim { text, .. } => {
                self.out.push_str("<code class=\"inline-code\">");
                esc_text(text, &mut self.out);
                self.out.push_str("</code>");
            }
            Inline::Break { .. } | Inline::HardBreak { .. } => self.out.push_str("<br>"),
            Inline::Emphasis { emph, children, .. } => {
                let tag = match emph.as_str() {
                    "Bold" => Some("strong"),
                    "Italic" => Some("em"),
                    "Strike_through" => Some("del"),
                    "Highlight" => Some("mark"),
                    "Underline" => Some("u"),
                    _ => None, // unknown emphasis: render children bare (frontend parity)
                };
                if let Some(t) = tag {
                    self.out.push('<');
                    self.out.push_str(t);
                    self.out.push('>');
                    self.inlines(children);
                    self.out.push_str("</");
                    self.out.push_str(t);
                    self.out.push('>');
                } else {
                    self.inlines(children);
                }
            }
            Inline::Subscript { children, .. } => {
                self.out.push_str("<sub>");
                self.inlines(children);
                self.out.push_str("</sub>");
            }
            Inline::Superscript { children, .. } => {
                self.out.push_str("<sup>");
                self.inlines(children);
                self.out.push_str("</sup>");
            }
            Inline::Link {
                url,
                label,
                image,
                metadata,
                ..
            } => self.link(url, label, *image, metadata),
            Inline::NestedLink { content, .. } => {
                // Logseq `[[a [[b]] c]]` — routed as a page ref (catalog), inner kept raw.
                let close = self.hooks.page_ref_open(content, false, &mut self.out);
                self.hooks.page_ref_close(close, &mut self.out);
            }
            Inline::Target { text, .. } => {
                self.out.push_str("<span class=\"org-target\">");
                esc_text(text, &mut self.out);
                self.out.push_str("</span>");
            }
            Inline::Tag { children, .. } => {
                let name = flatten_text(children);
                self.hooks.tag(&name, &mut self.out);
            }
            Inline::Macro { name, args, .. } => {
                self.hooks.macro_call(name, args, &mut self.out);
            }
            Inline::ExportSnippet { name, content, .. } => {
                self.hooks.export_snippet(name, content, &mut self.out);
            }
            Inline::Latex { mode, body, .. } => {
                self.hooks.math(body, mode == "Displayed", &mut self.out);
            }
            Inline::Timestamp { ts, date, .. } => self.timestamp(ts, date),
            Inline::Cookie {
                kind, value, total, ..
            } => esc_text(&cookie_text(kind, *value, *total), &mut self.out),
            Inline::Fnref { name, .. } => {
                self.out.push_str("<sup class=\"footnote-ref\">");
                esc_text(name, &mut self.out);
                self.out.push_str("</sup>");
            }
            Inline::InlineHtml { text, .. } => self.raw_html(text),
            Inline::Email { text, .. } => {
                let addr = email_addr(text);
                let close =
                    self.hooks
                        .external_link_open(&format!("mailto:{addr}"), false, &mut self.out);
                esc_text(&addr, &mut self.out);
                self.hooks.external_link_close(close, &mut self.out);
            }
            Inline::Entity { unicode, .. } => esc_text(unicode, &mut self.out),
            Inline::Hiccup { v, .. } => {
                let start = self.out.len();
                if render_hiccup(v, &mut self.out) {
                    self.hooks.hiccup_rendered(&mut self.out, start);
                } else {
                    esc_text(v, &mut self.out);
                }
            }
        }
    }

    fn link(&mut self, url: &Url, label: &[Inline], image: bool, metadata: &str) {
        match url {
            Url::PageRef { v } => {
                let close = self
                    .hooks
                    .page_ref_open(v, !label.is_empty(), &mut self.out);
                if !label.is_empty() {
                    self.inlines(label);
                }
                self.hooks.page_ref_close(close, &mut self.out);
            }
            Url::BlockRef { v } => {
                let flat = (!label.is_empty()).then(|| flatten_text(label));
                self.hooks.block_ref(v, flat.as_deref(), &mut self.out);
            }
            _ => {
                let dest = url_dest(url);
                if image {
                    self.image(&dest, label, metadata);
                } else if dest.to_ascii_lowercase().ends_with(".pdf") {
                    let filename = dest.rsplit('/').next().unwrap_or(&dest);
                    let label_str = if label.is_empty() {
                        filename.to_string()
                    } else {
                        flatten_text(label)
                    };
                    let label_str = if label_str.is_empty() {
                        filename.to_string()
                    } else {
                        label_str
                    };
                    let close = self.hooks.external_link_open(&dest, true, &mut self.out);
                    self.out.push_str("\u{1F4C4} ");
                    esc_text(&label_str, &mut self.out);
                    self.hooks.external_link_close(close, &mut self.out);
                } else {
                    let close = self.hooks.external_link_open(&dest, false, &mut self.out);
                    if label.is_empty() {
                        esc_text(&dest, &mut self.out);
                    } else {
                        self.inlines(label);
                    }
                    self.hooks.external_link_close(close, &mut self.out);
                }
            }
        }
    }

    fn image(&mut self, dest: &str, label: &[Inline], metadata: &str) {
        let alt = if label.is_empty() {
            String::new()
        } else {
            flatten_text(label)
        };
        match media_kind(dest) {
            Some("video") => {
                self.out.push_str("<span class=\"media-embed-wrap\">");
                self.hooks.media("video", dest, metadata, &mut self.out);
                self.out.push_str("</span>");
            }
            Some("audio") => {
                self.out
                    .push_str("<span class=\"media-embed-wrap media-audio-wrap\">");
                self.hooks.media("audio", dest, metadata, &mut self.out);
                self.out.push_str("</span>");
            }
            // image or unknown extension → an <img> (frontend AssetImage).
            _ => {
                self.out.push_str("<span class=\"inline-image-wrap\">");
                self.hooks.image(dest, &alt, metadata, &mut self.out);
                self.out.push_str("</span>");
            }
        }
    }

    fn timestamp(&mut self, ts: &str, date: &Value) {
        let (active, text) = if ts == "Clock" {
            fmt_clock_timestamp(date)
        } else if ts == "Range" && date.get("start").is_some() && date.get("stop").is_some() {
            fmt_timestamp_range(date)
        } else {
            let active = date.get("active").and_then(Value::as_bool).unwrap_or(true);
            (active, fmt_ts_point(date))
        };
        let cls = if active {
            "org-timestamp"
        } else {
            "org-timestamp inactive"
        };
        let (open, close) = if active { ("<", ">") } else { ("[", "]") };
        self.out.push_str("<span class=\"");
        self.out.push_str(cls);
        self.out.push_str("\">");
        esc_text(&format!("{open}{text}{close}"), &mut self.out);
        self.out.push_str("</span>");
    }
}

#[derive(Debug)]
enum HiccupValue {
    Vector(Vec<HiccupValue>),
    Map(Vec<(HiccupValue, HiccupValue)>),
    String(String),
    Atom(String),
}

struct HiccupReader<'a> {
    bytes: &'a [u8],
    pos: usize,
    depth: usize,
}

impl<'a> HiccupReader<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            bytes: input.as_bytes(),
            pos: 0,
            depth: 0,
        }
    }

    fn finish(mut self) -> Option<HiccupValue> {
        let value = self.value()?;
        self.space();
        (self.pos == self.bytes.len()).then_some(value)
    }

    fn space(&mut self) {
        while self
            .bytes
            .get(self.pos)
            .is_some_and(|b| b.is_ascii_whitespace() || *b == b',')
        {
            self.pos += 1;
        }
    }

    fn value(&mut self) -> Option<HiccupValue> {
        self.space();
        match self.bytes.get(self.pos).copied()? {
            b'[' => self.collection(b']', HiccupValue::Vector),
            b'{' => {
                if self.depth >= 256 {
                    return None;
                }
                self.depth += 1;
                self.pos += 1;
                let mut entries = Vec::new();
                loop {
                    self.space();
                    if self.bytes.get(self.pos) == Some(&b'}') {
                        self.pos += 1;
                        self.depth -= 1;
                        return Some(HiccupValue::Map(entries));
                    }
                    let key = self.value()?;
                    let value = self.value()?;
                    entries.push((key, value));
                }
            }
            b'"' => self.string().map(HiccupValue::String),
            b']' | b'}' => None,
            _ => self.atom().map(HiccupValue::Atom),
        }
    }

    fn collection(
        &mut self,
        close: u8,
        wrap: fn(Vec<HiccupValue>) -> HiccupValue,
    ) -> Option<HiccupValue> {
        if self.depth >= 256 {
            return None;
        }
        self.depth += 1;
        self.pos += 1;
        let mut values = Vec::new();
        loop {
            self.space();
            if self.bytes.get(self.pos) == Some(&close) {
                self.pos += 1;
                self.depth -= 1;
                return Some(wrap(values));
            }
            values.push(self.value()?);
        }
    }

    fn string(&mut self) -> Option<String> {
        self.pos += 1;
        let mut out = String::new();
        while let Some(&byte) = self.bytes.get(self.pos) {
            self.pos += 1;
            match byte {
                b'"' => return Some(out),
                b'\\' => {
                    let escaped = *self.bytes.get(self.pos)?;
                    self.pos += 1;
                    out.push(match escaped {
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'b' => '\u{0008}',
                        b'f' => '\u{000c}',
                        b'"' => '"',
                        b'\\' => '\\',
                        _ => return None,
                    });
                }
                b if b.is_ascii() => out.push(b as char),
                _ => {
                    let start = self.pos - 1;
                    let text = std::str::from_utf8(&self.bytes[start..]).ok()?;
                    let ch = text.chars().next()?;
                    out.push(ch);
                    self.pos = start + ch.len_utf8();
                }
            }
        }
        None
    }

    fn atom(&mut self) -> Option<String> {
        let start = self.pos;
        while self.bytes.get(self.pos).is_some_and(|b| {
            !b.is_ascii_whitespace() && !matches!(*b, b',' | b'[' | b']' | b'{' | b'}' | b'"')
        }) {
            self.pos += 1;
        }
        (self.pos > start).then(|| {
            std::str::from_utf8(&self.bytes[start..self.pos])
                .ok()
                .map(str::to_owned)
        })?
    }
}

fn render_hiccup(input: &str, out: &mut String) -> bool {
    let Some(value) = HiccupReader::new(input).finish() else {
        return false;
    };
    let checkpoint = out.len();
    if render_hiccup_value(&value, out) {
        true
    } else {
        out.truncate(checkpoint);
        false
    }
}

fn render_hiccup_value(value: &HiccupValue, out: &mut String) -> bool {
    let HiccupValue::Vector(items) = value else {
        return false;
    };
    let Some(HiccupValue::Atom(selector)) = items.first() else {
        return false;
    };
    let Some((tag, selector_id, selector_classes)) = hiccup_selector(selector) else {
        return false;
    };
    if hiccup_unsafe_tag(tag) {
        return false;
    }

    let mut child_start = 1usize;
    let attrs = match items.get(1) {
        Some(HiccupValue::Map(attrs)) => {
            child_start = 2;
            Some(attrs)
        }
        _ => None,
    };
    let map_id = attrs.and_then(|attrs| {
        attrs.iter().find_map(|(key, value)| {
            (hiccup_attr_name(key)? == "id")
                .then(|| hiccup_scalar(value))
                .flatten()
        })
    });

    out.push('<');
    out.push_str(tag);
    if let Some(id) = map_id.or(selector_id) {
        push_attr(out, "id", id);
    }
    let mut classes = selector_classes.join(" ");
    if let Some(attrs) = attrs {
        for (key, value) in attrs {
            let Some(name) = hiccup_attr_name(key) else {
                continue;
            };
            let Some(value) = hiccup_scalar(value) else {
                continue;
            };
            if name == "class" {
                if !classes.is_empty() && !value.is_empty() {
                    classes.push(' ');
                }
                classes.push_str(value);
                continue;
            }
            if name == "id" {
                continue;
            }
            if !hiccup_safe_attr(name, value) {
                continue;
            }
            push_attr(out, name, value);
        }
    }
    if !classes.is_empty() {
        push_attr(out, "class", &classes);
    }
    out.push('>');

    if hiccup_void_tag(tag) {
        return items.len() == child_start;
    }
    for child in &items[child_start..] {
        match child {
            HiccupValue::Vector(_) => {
                if !render_hiccup_value(child, out) {
                    return false;
                }
            }
            HiccupValue::String(text) => esc_text(text, out),
            HiccupValue::Atom(atom) if atom == "nil" => {}
            HiccupValue::Atom(atom) => esc_text(atom, out),
            HiccupValue::Map(_) => return false,
        }
    }
    out.push_str("</");
    out.push_str(tag);
    out.push('>');
    true
}

fn hiccup_selector(selector: &str) -> Option<(&str, Option<&str>, Vec<&str>)> {
    let selector = selector.strip_prefix(':')?;
    let tag_end = selector.find(['.', '#']).unwrap_or(selector.len());
    let tag = &selector[..tag_end];
    if !crate::inline::is_known_html_tag(tag) {
        return None;
    }
    let mut id = None;
    let mut classes = Vec::new();
    let mut rest = &selector[tag_end..];
    while !rest.is_empty() {
        let marker = rest.as_bytes()[0];
        rest = &rest[1..];
        let end = rest.find(['.', '#']).unwrap_or(rest.len());
        let value = &rest[..end];
        if value.is_empty() {
            return None;
        }
        if marker == b'#' {
            id = Some(value);
        } else {
            classes.push(value);
        }
        rest = &rest[end..];
    }
    Some((tag, id, classes))
}

fn hiccup_attr_name(value: &HiccupValue) -> Option<&str> {
    match value {
        HiccupValue::Atom(name) => Some(name.strip_prefix(':').unwrap_or(name)),
        HiccupValue::String(name) => Some(name),
        _ => None,
    }
}

fn hiccup_scalar(value: &HiccupValue) -> Option<&str> {
    match value {
        HiccupValue::Atom(value) | HiccupValue::String(value) => Some(value),
        _ => None,
    }
}

fn hiccup_safe_attr(name: &str, value: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if name.is_empty()
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b':' | b'.'))
        || lower.starts_with("on")
        || matches!(
            lower.as_str(),
            "srcdoc" | "formaction" | "dangerouslysetinnerhtml"
        )
    {
        return false;
    }
    if matches!(lower.as_str(), "href" | "src" | "action" | "xlink:href") {
        let value = value.trim_start().to_ascii_lowercase();
        if let Some(colon) = value.find(':') {
            let first_path_delimiter = value.find(['/', '?', '#']).unwrap_or(value.len());
            if colon < first_path_delimiter {
                return matches!(
                    &value[..colon],
                    "http" | "https" | "mailto" | "tel" | "file"
                );
            }
        }
    }
    true
}

fn hiccup_unsafe_tag(tag: &str) -> bool {
    matches!(
        tag.to_ascii_lowercase().as_str(),
        "script" | "style" | "iframe" | "object" | "embed" | "template" | "base" | "link" | "meta"
    )
}

fn hiccup_void_tag(tag: &str) -> bool {
    matches!(
        tag.to_ascii_lowercase().as_str(),
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "keygen"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

fn fmt_clock_timestamp(date: &Value) -> (bool, String) {
    match (date.get(0).and_then(Value::as_str), date.get(1)) {
        (Some("Started"), Some(point)) => {
            let active = point.get("active").and_then(Value::as_bool).unwrap_or(true);
            (active, fmt_ts_point(point))
        }
        (Some("Stopped"), Some(range)) => fmt_timestamp_range(range),
        _ => (true, fmt_ts_point(date)),
    }
}

fn fmt_timestamp_range(date: &Value) -> (bool, String) {
    let (Some(start), Some(stop)) = (date.get("start"), date.get("stop")) else {
        return (true, fmt_ts_point(date));
    };
    let active = start.get("active").and_then(Value::as_bool).unwrap_or(true);
    (
        active,
        format!("{}--{}", fmt_ts_point(start), fmt_ts_point(stop)),
    )
}

// ===========================================================================
// Free helpers
// ===========================================================================

/// `[!TYPE] title…` → `(type_lowercased, title_left_trimmed)`, or `None` if the leading
/// plain text isn't a GitHub-callout marker. Mirrors the frontend regex
/// `^\[!(\w+)\]\s*(.*)$` but reads the already-parsed Plain node (no re-parse).
fn parse_callout_lead(text: &str) -> Option<(String, String)> {
    let rest = text.strip_prefix("[!")?;
    let close = rest.find(']')?;
    let ty = &rest[..close];
    if ty.is_empty() || !ty.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return None;
    }
    // Left-trim only (mirror the frontend regex `\[!\w+\]\s*(.*)`): keep a trailing space
    // before any inline markup on the title line so `[!NOTE] Heads **up**` joins as
    // "Heads <strong>up</strong>", not "Heads<strong>up</strong>".
    let title = rest[close + 1..].trim_start().to_string();
    Some((ty.to_ascii_lowercase(), title))
}

/// The destination string of a link/image `url` (mirrors the frontend `urlDest`).
fn url_dest(url: &Url) -> String {
    match url {
        Url::PageRef { v }
        | Url::BlockRef { v }
        | Url::Search { v }
        | Url::File { v }
        | Url::EmbedData { v } => v.clone(),
        Url::Complex { protocol, link } => match (protocol, link) {
            (Some(p), Some(l)) => format!("{p}://{l}"),
            (_, l) => l.clone().unwrap_or_default(),
        },
    }
}

/// Flatten an inline run to plain text (tag names, block-ref / image / pdf labels) —
/// mirrors the frontend `astText`. Render-only nodes (break, macro, timestamp, email,
/// inline_html, fnref) contribute nothing, exactly as `astText` omits them.
fn flatten_text(inlines: &[Inline]) -> String {
    let mut out = String::new();
    flatten_into(inlines, &mut out);
    out
}

fn flatten_into(inlines: &[Inline], out: &mut String) {
    for s in inlines {
        match s {
            Inline::Plain { text, .. }
            | Inline::Code { text, .. }
            | Inline::Verbatim { text, .. } => out.push_str(text),
            Inline::Emphasis { children, .. }
            | Inline::Subscript { children, .. }
            | Inline::Superscript { children, .. } => {
                flatten_into(children, out);
            }
            Inline::Tag { children, .. } => {
                out.push('#');
                flatten_into(children, out);
            }
            Inline::Link { url, label, .. } => {
                if label.is_empty() {
                    out.push_str(&url_dest(url));
                } else {
                    flatten_into(label, out);
                }
            }
            Inline::NestedLink { content, .. } => out.push_str(content),
            Inline::Target { text, .. } => out.push_str(text),
            Inline::Entity { unicode, .. } => out.push_str(unicode),
            Inline::Latex { body, .. } => out.push_str(body),
            Inline::Cookie {
                kind, value, total, ..
            } => out.push_str(&cookie_text(kind, *value, *total)),
            Inline::Hiccup { v, .. } => out.push_str(v),
            // Not part of `astText`: contribute no text.
            Inline::Break { .. }
            | Inline::HardBreak { .. }
            | Inline::Macro { .. }
            | Inline::ExportSnippet { .. }
            | Inline::Timestamp { .. }
            | Inline::Fnref { .. }
            | Inline::InlineHtml { .. }
            | Inline::Email { .. } => {}
        }
    }
}

fn cookie_text(kind: &str, value: i64, total: Option<i64>) -> String {
    if kind == "Absolute" {
        format!("[{}/{}]", value, total.unwrap_or_default())
    } else {
        format!("[{}%]", value)
    }
}

/// Reconstruct an email address from mldoc's opaque address record (`{local_part,
/// domain}` object, or a bare string). Mirrors the frontend `renderEmail`.
fn email_addr(v: &Value) -> String {
    if let Some(s) = v.as_str() {
        return s.to_string();
    }
    if let Some(o) = v.as_object() {
        if let (Some(lp), Some(dom)) = (
            o.get("local_part").and_then(Value::as_str),
            o.get("domain").and_then(Value::as_str),
        ) {
            return format!("{lp}@{dom}");
        }
    }
    String::new()
}

/// Format a single timestamp point `{date:{year,month,day}, wday?, time?}` →
/// `year-MM-dd[ wday][ HH:mm]`. Mirrors the frontend `fmtTsPoint`.
fn fmt_ts_point(p: &Value) -> String {
    let g = |k: &str| {
        p.get("date")
            .and_then(|d| d.get(k))
            .and_then(Value::as_i64)
            .unwrap_or(0)
    };
    let mut s = format!("{}-{:02}-{:02}", g("year"), g("month"), g("day"));
    if let Some(w) = p.get("wday").and_then(Value::as_str) {
        if !w.is_empty() {
            s.push(' ');
            s.push_str(w);
        }
    }
    if let Some(t) = p.get("time").filter(|t| t.is_object()) {
        let h = t.get("hour").and_then(Value::as_i64).unwrap_or(0);
        let mi = t.get("min").and_then(Value::as_i64).unwrap_or(0);
        s.push_str(&format!(" {h:02}:{mi:02}"));
    }
    s
}

/// Lowercased extension (no dot) of a filename/URL, ignoring a `?`/`#` tail.
fn ext_of(s: &str) -> String {
    let q = s.split(['?', '#']).next().unwrap_or(s);
    match q.rfind('.') {
        Some(i) => q[i + 1..].to_ascii_lowercase(),
        None => String::new(),
    }
}

/// `"image"`/`"video"`/`"audio"`/`None` for a destination — the extension sets Tine
/// shares between insert + render (`src/media.ts`).
fn media_kind(s: &str) -> Option<&'static str> {
    const IMAGE: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "avif"];
    const VIDEO: &[&str] = &["mp4", "webm", "mov", "flv", "avi", "mkv", "m4v", "ogv"];
    const AUDIO: &[&str] = &[
        "mp3", "ogg", "oga", "wav", "m4a", "flac", "wma", "aac", "opus", "mpeg",
    ];
    let e = ext_of(s);
    if IMAGE.contains(&e.as_str()) {
        Some("image")
    } else if VIDEO.contains(&e.as_str()) {
        Some("video")
    } else if AUDIO.contains(&e.as_str()) {
        Some("audio")
    } else {
        None
    }
}
