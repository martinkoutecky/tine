//! The text a block shows, as pieces in order, each with the stored bytes it comes
//! from and whether the window draws those bytes as they are. Joined, with each
//! generated piece filled by the window, the pieces are the block's shown text.

use crate::callout::callout_lead;
use crate::render_facets::is_render_hidden_prop;
use lsdoc::ast::{Block, Inline, ListItem, Span, Url};
use serde::Serialize;
use serde_json::{json, Value};
use std::ops::Range;
use tine_text::{BlockText, Format, Positions};

/// What the shown text includes, as Copy names it.
#[derive(Clone, Copy, Debug, Default)]
pub struct ShownOptions {
    pub strip_links: bool,
    pub remove_tags: bool,
    pub remove_properties: bool,
}

/// How a piece's text stands to the file and to the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Class {
    /// The text is its source bytes, of a kind the window draws character for character.
    Literal,
    /// Drawn, not as its source bytes.
    Drawn,
    /// Counted in the shown text, not drawn by the window.
    Undrawn,
}

/// The node a piece comes from: `Markup` is a node's syntax, `Separator` a line or cell break.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Plain,
    Code,
    Target,
    Tag,
    PageRef,
    Link,
    BlockRef,
    NestedLink,
    Macro,
    Latex,
    Timestamp,
    Footnote,
    Email,
    Entity,
    Hiccup,
    Html,
    CodeBlock,
    Property,
    Markup,
    Separator,
}

/// A piece the window fills (timestamp, block ref, macro, latex, URL): the node as JSON.
#[derive(Clone, Debug)]
pub struct Generated(Value);

impl Generated {
    pub fn node(&self) -> &Value {
        &self.0
    }
}

/// One piece of shown text.
#[derive(Clone, Debug)]
pub struct Piece {
    kind: Kind,
    class: Class,
    source: Range<usize>,
    text: Option<String>,
    generated: Option<Generated>,
    /// What follows each line break of a filled text (a list item's indent).
    nl: String,
    /// The plain node, property row, raw HTML fragment and link it belongs to.
    run: u32,
    row: Option<[u32; 2]>,
    html: Option<u32>,
    link: Option<u32>,
}

impl Piece {
    pub fn kind(&self) -> Kind {
        self.kind
    }
    pub fn class(&self) -> Class {
        self.class
    }
    /// The stored bytes of the block text it comes from; empty for a separator.
    pub fn source(&self) -> Range<usize> {
        self.source.clone()
    }
    /// Its text; `None` for a generated piece.
    pub fn text(&self) -> Option<&str> {
        self.text.as_deref()
    }
    pub fn generated(&self) -> Option<&Generated> {
        self.generated.as_ref()
    }
}

/// A block's shown text: top-level blocks with lines, each a run of pieces.
pub struct ShownText {
    blocks: Vec<(bool, Range<usize>)>,
    pieces: Vec<Piece>,
    html: Vec<String>,
    links: Vec<Value>,
}

impl ShownText {
    pub fn pieces(&self) -> &[Piece] {
        &self.pieces
    }

    /// The pieces as JSON with sources in UTF-16 units of `raw`, and per top-level
    /// block whether it is inline flow and its pieces. One pass over `raw`.
    pub fn json_utf16(&self, raw: &str) -> String {
        let mut at = vec![0u32; raw.len() + 1];
        let mut u = 0;
        for (i, c) in raw.char_indices() {
            at[i..i + c.len_utf8()].fill(u);
            u += c.len_utf16() as u32;
        }
        at[raw.len()] = u;
        let pieces: Vec<Value> = self.pieces.iter().map(|p| json!({
            "k": p.kind, "c": p.class, "s": [at[p.source.start], at[p.source.end]], "t": p.text,
            "g": p.generated.as_ref().map(|g| &g.0), "nl": p.nl, "run": p.run, "row": p.row, "h": p.html, "m": p.link,
        })).collect();
        let blocks: Vec<_> = self
            .blocks
            .iter()
            .map(|(f, r)| (f, r.start, r.end))
            .collect();
        json!({ "blocks": blocks, "pieces": pieces, "html": self.html, "links": self.links })
            .to_string()
    }
}

/// The text the block `raw` shows, as one titled read gives it (rows a final quote
/// swallowed left out, as the window leaves them). O(block bytes).
pub fn shown(raw: &str, format: Format, options: ShownOptions) -> ShownText {
    let mut text = BlockText::titled(raw, format);
    if format == Format::Markdown {
        tine_outline::block_regions::strip_swallowed_rows(raw, &mut text);
    }
    let hide = tine_query::query_macro_extents(raw);
    let mut w = Walk {
        raw,
        pos: text.positions(),
        o: options,
        org: format == Format::Org,
        pieces: Vec::new(),
        hide: hide.into_iter().map(|e| e.start..e.end).collect(),
        nl: String::new(),
        at: 0,
        runs: 0,
        run: 0,
        groups: 0,
        undrawn: 0,
        row: None,
        html_at: None,
        link: None,
        html: Vec::new(),
        links: Vec::new(),
    };
    let mut blocks = Vec::new();
    for b in text.tree() {
        let start = w.pieces.len();
        if w.block(b) {
            let flow = matches!(
                b,
                Block::Paragraph { .. } | Block::Heading { .. } | Block::Bullet { .. }
            );
            blocks.push((flow, start..w.pieces.len()));
        }
    }
    ShownText {
        blocks,
        pieces: w.pieces,
        html: w.html,
        links: w.links,
    }
}

struct Walk<'a> {
    raw: &'a str,
    pos: Positions,
    o: ShownOptions,
    org: bool,
    pieces: Vec<Piece>,
    /// Source ranges the window does not draw (query macros, a callout's lead).
    hide: Vec<Range<usize>>,
    nl: String,
    at: usize,
    runs: u32,
    run: u32,
    groups: u32,
    undrawn: u32,
    row: Option<[u32; 2]>,
    html_at: Option<u32>,
    link: Option<u32>,
    html: Vec<String>,
    links: Vec<Value>,
}

impl Walk<'_> {
    fn src(&self, span: &Option<Span>) -> Range<usize> {
        span.map_or(self.at..self.at, |s| self.pos.covers(s))
    }

    fn make(&mut self, kind: Kind, class: Class, source: Range<usize>, text: &str) -> Piece {
        let hidden = self.undrawn > 0
            || self.hide.iter().any(|r| {
                r.start < source.end && source.start < r.end
                    || source.is_empty() && r.contains(&source.start)
            });
        if !source.is_empty() {
            self.at = source.end;
        }
        Piece {
            kind,
            class: if hidden { Class::Undrawn } else { class },
            source,
            text: Some(text.to_string()),
            generated: None,
            nl: String::new(),
            run: self.run,
            row: self.row,
            html: self.html_at,
            link: self.link,
        }
    }

    /// A piece; `Literal` only when its text is its source bytes, cut where a hidden range starts or ends.
    fn push(&mut self, kind: Kind, class: Class, src: Range<usize>, text: &str) {
        let text = if self.nl.is_empty() {
            text.to_string()
        } else {
            text.replace('\n', &format!("\n{}", self.nl))
        };
        let raw = self.raw;
        let literal = class == Class::Literal && raw.get(src.clone()) == Some(text.as_str());
        if literal && text.is_empty() {
            return;
        }
        let cut = self.hide.iter().find(|r| {
            r.start < src.end && src.start < r.end && (src.start < r.start || r.end < src.end)
        });
        if let (true, Some(r)) = (literal && self.undrawn == 0, cut.cloned()) {
            let (a, b) = (r.start.max(src.start), r.end.min(src.end));
            for (s, e) in [(src.start, a), (a, b), (b, src.end)] {
                self.push(kind, Class::Literal, s..e, raw.get(s..e).unwrap_or(""));
            }
            return;
        }
        let class = if class == Class::Literal && !literal {
            Class::Drawn
        } else {
            class
        };
        let p = self.make(kind, class, src, &text);
        self.pieces.push(p);
    }

    fn sep(&mut self, text: &str) {
        let at = self.at;
        self.push(Kind::Separator, Class::Drawn, at..at, text);
    }

    fn generated(&mut self, kind: Kind, n: &Inline, span: &Option<Span>) {
        let src = self.src(span);
        let mut p = self.make(kind, Class::Drawn, src, "");
        p.text = None;
        p.generated = Some(Generated(serde_json::to_value(n).unwrap_or_default()));
        p.nl = self.nl.clone();
        self.pieces.push(p);
    }

    /// `src` as markup `open`, literal `inner`, markup `close` when its bytes are exactly
    /// that; the markup shows `shown`. False (nothing pushed) otherwise.
    fn wrapped(
        &mut self,
        kind: Kind,
        src: Range<usize>,
        (open, close): (&str, &str),
        inner: &str,
        shown: (&str, &str),
    ) -> bool {
        let raw = self.raw;
        let (a, b) = (src.start + open.len(), src.start + open.len() + inner.len());
        let exact = raw.get(src.start..a) == Some(open)
            && raw.get(a..b) == Some(inner)
            && raw.get(b..src.end) == Some(close);
        if exact {
            self.push(Kind::Markup, Class::Drawn, src.start..a, shown.0);
            self.push(kind, Class::Literal, a..b, inner);
            self.push(Kind::Markup, Class::Drawn, b..src.end, shown.1);
        }
        exact
    }

    /// Children inside `src`; the bytes around them are markup with no text.
    fn around(&mut self, src: Range<usize>, children: &[Inline]) {
        let mark = self.pieces.len();
        self.inlines(children);
        let inner = self.pieces[mark..]
            .iter()
            .map(|p| p.source.clone())
            .filter(|r| !r.is_empty());
        let (a, b) = inner.fold((src.end, src.start), |(a, b), r| {
            (a.min(r.start), b.max(r.end))
        });
        let (a, b) = if a <= b {
            (a.max(src.start), b.min(src.end).max(a.max(src.start)))
        } else {
            (src.start, src.start)
        };
        let open = self.make(Kind::Markup, Class::Drawn, src.start..a, "");
        self.pieces.insert(mark, open);
        let close = self.make(Kind::Markup, Class::Drawn, b..src.end.max(b), "");
        self.pieces.push(close);
    }

    fn inlines(&mut self, nodes: &[Inline]) {
        for n in nodes {
            self.inline(n);
        }
    }

    fn inline(&mut self, n: &Inline) {
        match n {
            Inline::Plain {
                text,
                span,
                span_map,
            } => {
                self.runs += 1;
                let saved = std::mem::replace(&mut self.run, self.runs);
                let src = self.src(span);
                let (mut t, mut s) = (0, src.start);
                for m in span_map.iter().flatten() {
                    let at = self.pos.cover(m.1);
                    if let (Some(gap), Some(seg)) = (text.get(t..m.0), text.get(m.0..m.0 + m.2)) {
                        self.push(Kind::Plain, Class::Literal, s..at, gap);
                        // The character a dropped backslash escapes is drawn, not copied.
                        let raw_gap = self.raw.get(s..at).unwrap_or("");
                        let esc = if raw_gap.ends_with('\\') && raw_gap != gap {
                            seg.chars().next().map_or(0, char::len_utf8)
                        } else {
                            0
                        };
                        if esc > 0 {
                            self.push(Kind::Plain, Class::Drawn, at..at + esc, &seg[..esc]);
                        }
                        self.push(Kind::Plain, Class::Literal, at + esc..at + m.2, &seg[esc..]);
                        (t, s) = (m.0 + m.2, at + m.2);
                    }
                }
                self.push(Kind::Plain, Class::Literal, s..src.end.max(s), &text[t..]);
                self.run = saved;
            }
            Inline::Code { text, span } | Inline::Verbatim { text, span } => {
                let src = self.src(span);
                let d = src.len().saturating_sub(text.len()) / 2;
                let raw = self.raw;
                let open = raw.get(src.start..src.start + d).unwrap_or("");
                let close = raw.get(src.end.saturating_sub(d)..src.end).unwrap_or("");
                if !self.wrapped(Kind::Code, src.clone(), (open, close), text, ("", "")) {
                    self.push(Kind::Code, Class::Drawn, src, text);
                }
            }
            Inline::Target { text, span } => {
                let src = self.src(span);
                if !self.wrapped(Kind::Target, src.clone(), ("<<", ">>"), text, ("", "")) {
                    self.push(Kind::Target, Class::Drawn, src, text);
                }
            }
            Inline::Break { span } | Inline::HardBreak { span } => {
                let src = self.src(span);
                self.push(Kind::Separator, Class::Drawn, src, "\n");
            }
            Inline::Emphasis { children, span, .. }
            | Inline::Subscript { children, span }
            | Inline::Superscript { children, span } => self.around(self.src(span), children),
            Inline::Tag { children, span } if !self.o.remove_tags => {
                let src = self.src(span);
                let hash = (src.start + 1).min(src.end);
                self.push(Kind::Tag, Class::Literal, src.start..hash, "#");
                self.around(hash..src.end, children);
            }
            Inline::Link {
                url,
                label,
                image,
                span,
                ..
            } => self.link(n, url, label, *image, span),
            Inline::NestedLink { content, span } => {
                let text = if self.o.strip_links {
                    content.clone()
                } else {
                    format!("[[{content}]]")
                };
                self.push(Kind::NestedLink, Class::Drawn, self.src(span), &text);
            }
            Inline::Macro { span, .. } => self.generated(Kind::Macro, n, span),
            Inline::Latex { span, .. } => self.generated(Kind::Latex, n, span),
            Inline::Timestamp { span, planning, .. } => {
                let planned = planning.is_some() as u32;
                self.undrawn += planned;
                self.generated(Kind::Timestamp, n, span);
                self.undrawn -= planned;
            }
            Inline::Fnref { name, span, .. } => {
                let src = self.src(span);
                if !self.wrapped(Kind::Footnote, src.clone(), ("[^", "]"), name, ("[", "]"))
                    && !self.wrapped(Kind::Footnote, src.clone(), ("[fn:", "]"), name, ("[", "]"))
                {
                    self.push(Kind::Footnote, Class::Drawn, src, &format!("[{name}]"));
                }
            }
            Inline::InlineHtml { text, span } => self.raw_html(text, self.src(span)),
            Inline::Email { text, span } => {
                let text = match text {
                    Value::String(s) => s.clone(),
                    v => match (v["local_part"].as_str(), v["domain"].as_str()) {
                        (Some(l), Some(d)) if !l.is_empty() && !d.is_empty() => format!("{l}@{d}"),
                        _ => String::new(),
                    },
                };
                let src = self.src(span);
                if !self.wrapped(Kind::Email, src.clone(), ("<", ">"), &text, ("", "")) {
                    self.push(Kind::Email, Class::Literal, src, &text);
                }
            }
            Inline::Entity { unicode, span, .. } => {
                self.push(Kind::Entity, Class::Drawn, self.src(span), unicode)
            }
            Inline::Hiccup { v, span } => self.push(Kind::Hiccup, Class::Drawn, self.src(span), v),
            Inline::Tag { .. } | Inline::Cookie { .. } | Inline::ExportSnippet { .. } => {}
        }
    }

    /// A link shows its label, or with none its page name, block ref or destination.
    /// A media link's label (or destination) is not drawn as text.
    fn link(&mut self, n: &Inline, url: &Url, label: &[Inline], image: bool, span: &Option<Span>) {
        let src = self.src(span);
        let saved = self.link.replace(self.links.len() as u32);
        self.links.push(serde_json::to_value(n).unwrap_or_default());
        self.undrawn += image as u32;
        let mark = self.pieces.len();
        self.around(src.clone(), label);
        let labelled = self.pieces[mark..]
            .iter()
            .any(|p| p.generated.is_some() || p.text.as_ref().is_some_and(|t| !t.is_empty()));
        if !labelled {
            self.pieces.truncate(mark);
            match url {
                Url::PageRef { v } => {
                    let shown = if self.o.strip_links {
                        ("", "")
                    } else {
                        ("[[", "]]")
                    };
                    if !self.wrapped(Kind::PageRef, src.clone(), ("[[", "]]"), v, shown) {
                        self.push(
                            Kind::PageRef,
                            Class::Drawn,
                            src,
                            &format!("{}{v}{}", shown.0, shown.1),
                        );
                    }
                }
                Url::BlockRef { .. } => self.generated(Kind::BlockRef, n, span),
                _ => self.generated(Kind::Link, n, span),
            }
        }
        self.undrawn -= image as u32;
        self.link = saved;
    }

    /// Lines of `blocks`, one after another; false when none has a line.
    fn blocks(&mut self, blocks: &[Block]) -> bool {
        let mut any = false;
        for b in blocks {
            let mark = self.pieces.len();
            if any {
                self.sep("\n");
            }
            if self.block(b) {
                any = true;
            } else {
                self.pieces.truncate(mark);
            }
        }
        any
    }

    /// The block's lines; false (and nothing kept) when it has none.
    fn block(&mut self, b: &Block) -> bool {
        match b {
            Block::Paragraph { inline, .. } => self.inlines(inline),
            Block::Heading {
                inline,
                marker,
                priority,
                head,
                ..
            }
            | Block::Bullet {
                inline,
                marker,
                priority,
                head,
                ..
            } => {
                let head = head.as_deref();
                if let Some(m) = marker {
                    let src = self.src(&head.and_then(|h| h.marker));
                    self.push(Kind::Markup, Class::Undrawn, src, &format!("{m} "));
                }
                if let Some(p) = priority {
                    let src = self.src(&head.and_then(|h| h.priority));
                    self.push(Kind::Markup, Class::Undrawn, src, &format!("[#{p}] "));
                }
                self.inlines(inline);
            }
            Block::List { items, .. } => {
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        self.sep("\n");
                    }
                    self.item(item, 0, i);
                }
                return !items.is_empty();
            }
            Block::Src { code, literal, .. } | Block::Example { code, literal, .. } => {
                let text = code.strip_suffix('\n').unwrap_or(code);
                let src = match literal {
                    Some(l) => self.pos.covers(l.body),
                    None => self.at..self.at,
                };
                let end = (src.start + text.len()).min(src.end);
                self.push(Kind::CodeBlock, Class::Literal, src.start..end, text);
            }
            Block::Quote { children, .. } => {
                if let Some(Block::Paragraph { inline, .. }) = children.first() {
                    if let Some(Inline::Plain {
                        text,
                        span: Some(s),
                        ..
                    }) = inline.first()
                    {
                        if let Some(lead) = callout_lead(text) {
                            let a = self.pos.cover(s.0);
                            let exact = self.raw.get(a..a + lead.title) == text.get(..lead.title);
                            self.hide.push(
                                a..if exact {
                                    a + lead.title
                                } else {
                                    self.pos.cover(s.1)
                                },
                            );
                        }
                    }
                }
                return self.blocks(children);
            }
            Block::Custom { name, children, .. } => {
                let query = name.eq_ignore_ascii_case("query") as u32;
                self.undrawn += query;
                let any = self.blocks(children);
                self.undrawn -= query;
                return any;
            }
            Block::Properties { props, entries, .. } => {
                if self.o.remove_properties {
                    return false;
                }
                let g = self.groups;
                self.groups += 1;
                let mut any = false;
                for (i, p) in props.iter().enumerate() {
                    if is_render_hidden_prop(&p.0, &[]) {
                        continue;
                    }
                    if any {
                        self.sep("\n");
                    }
                    any = true;
                    self.row = Some([g, i as u32]);
                    let entry = entries.get(i).filter(|_| entries.len() == props.len());
                    let spans = entry.map(|e| (self.pos.covers(e.key), self.pos.covers(e.value)));
                    match spans.filter(|(_, v)| self.raw.get(v.clone()) == Some(p.1.as_str())) {
                        Some((k, v)) => {
                            self.push(
                                Kind::Property,
                                Class::Drawn,
                                k.start..v.start,
                                &format!("{}:: ", p.0),
                            );
                            self.value(v);
                        }
                        None => self.sep(&format!("{}:: {}", p.0, p.1)),
                    }
                    self.row = None;
                }
                return any;
            }
            Block::Hr { span } => self.push(Kind::Markup, Class::Drawn, self.src(span), "---"),
            Block::Table { header, rows, .. } => {
                let mut any = false;
                for row in header.iter().chain(rows) {
                    if any {
                        self.sep("\n");
                    }
                    any = true;
                    for (j, cell) in row.iter().enumerate() {
                        if j > 0 {
                            self.sep(" | ");
                        }
                        self.inlines(cell);
                    }
                }
                return any;
            }
            Block::DisplayedMath { text, span, .. } => self.push(
                Kind::Latex,
                Class::Drawn,
                self.src(span),
                &format!("$$\n{text}\n$$"),
            ),
            Block::LatexEnv {
                name,
                content,
                span,
            } => {
                let content = content.strip_suffix('\n').unwrap_or(content);
                let text = format!("\\begin{{{name}}}\n{content}\n\\end{{{name}}}");
                self.push(Kind::Latex, Class::Drawn, self.src(span), &text);
            }
            Block::RawHtml { text, span } => self.raw_html(text, self.src(span)),
            Block::FootnoteDef { name, inline, span } => {
                let src = self.src(span);
                let to = |n: usize| src.start..(src.start + n + name.len()).min(src.end);
                if !self.wrapped(Kind::Footnote, to(4), ("[^", "]:"), name, ("[", "] "))
                    && !self.wrapped(Kind::Footnote, to(5), ("[fn:", "]"), name, ("[", "] "))
                {
                    self.sep(&format!("[{name}] "));
                }
                self.inlines(inline);
            }
            Block::Hiccup { v, span } => self.push(Kind::Hiccup, Class::Drawn, self.src(span), v),
            _ => return false,
        }
        true
    }

    fn item(&mut self, item: &ListItem, depth: usize, index: usize) {
        let pad = "  ".repeat(depth);
        let bullet = match (item.ordered, item.number) {
            (false, _) => "- ".to_string(),
            (true, n) => format!("{}. ", n.unwrap_or(index as u32 + 1)),
        };
        self.sep(&format!("{pad}{bullet}"));
        let outer = self.nl.len();
        self.nl.push_str(&pad);
        self.nl.push_str("  ");
        if !item.name.is_empty() {
            self.inlines(&item.name);
            self.sep(": ");
        }
        self.blocks(&item.content);
        self.nl.truncate(outer);
        for (i, child) in item.items.iter().enumerate() {
            self.sep("\n");
            self.item(child, depth + 1, i);
        }
    }

    /// A property value as written: the bytes body text would draw as they are are
    /// literal (a bare URL a link piece), every other run drawn.
    fn value(&mut self, v: Range<usize>) {
        let raw = self.raw;
        let mut at = v.start;
        let fmt = if self.org { "org" } else { "md" };
        // What would be literal in body text: plain runs, a bare URL, a link label's plain runs.
        let plain = |n: &Inline| match n {
            Inline::Plain {
                text,
                span: Some(s),
                ..
            } if raw.get(v.start + s.0..v.start + s.1) == Some(text) => {
                Some((Kind::Plain, v.start + s.0..v.start + s.1, None))
            }
            _ => None,
        };
        let mut lits = Vec::new();
        for n in tine_text::bound::parse_inline_bounded(&raw[v.clone()], fmt).unwrap_or_default() {
            match &n {
                Inline::Link {
                    label,
                    url: Url::Complex { .. },
                    span: Some(s),
                    ..
                } if label.is_empty() => {
                    lits.push((
                        Kind::Link,
                        v.start + s.0..v.start + s.1,
                        Some(self.links.len() as u32),
                    ));
                    self.links
                        .push(serde_json::to_value(&n).unwrap_or_default());
                }
                Inline::Link {
                    label,
                    url: Url::PageRef { v: name },
                    span: Some(s),
                    image: false,
                    ..
                } if label.is_empty() => {
                    let a = v.start + s.0 + 2;
                    if raw.get(a - 2..a) == Some("[[") && raw.get(a..a + name.len()) == Some(name) {
                        lits.push((Kind::PageRef, a..a + name.len(), None));
                    }
                }
                Inline::Link {
                    label,
                    image: false,
                    ..
                } => lits.extend(label.iter().filter_map(plain)),
                _ => lits.extend(plain(&n)),
            }
        }
        for (kind, r, link) in lits {
            if r.start < at || r.end > v.end {
                continue;
            }
            self.push(
                Kind::Property,
                Class::Drawn,
                at..r.start,
                raw.get(at..r.start).unwrap_or(""),
            );
            self.link = link;
            self.push(kind, Class::Literal, r.clone(), &raw[r.clone()]);
            self.link = None;
            at = r.end;
        }
        self.push(Kind::Property, Class::Drawn, at..v.end, &raw[at..v.end]);
    }

    /// Raw HTML: text between tags literal, tags and comments undrawn.
    fn raw_html(&mut self, text: &str, src: Range<usize>) {
        if self.raw.get(src.clone()) != Some(text) || !self.nl.is_empty() && text.contains('\n') {
            return self.push(Kind::Html, Class::Drawn, src, text);
        }
        self.html_at = Some(self.html.len() as u32);
        self.html.push(text.to_string());
        let b = text.as_bytes();
        let mut i = 0;
        while i < b.len() {
            let tag = b[i] == b'<'
                && b.get(i + 1)
                    .is_some_and(|c| c.is_ascii_alphabetic() || b"/!".contains(c));
            let end = if text[i..].starts_with("<!--") {
                text[i..].find("-->").map_or(b.len(), |e| i + e + 3)
            } else if tag {
                tag_end(b, i)
            } else {
                b[i + 1..]
                    .iter()
                    .position(|&c| c == b'<')
                    .map_or(b.len(), |e| i + 1 + e)
            };
            let class = if tag { Class::Undrawn } else { Class::Literal };
            self.push(
                Kind::Html,
                class,
                src.start + i..src.start + end,
                &text[i..end],
            );
            i = end;
        }
        self.html_at = None;
    }
}

/// Past the `>` closing the tag that opens at `i`, quotes respected.
fn tag_end(b: &[u8], i: usize) -> usize {
    let mut quote = 0;
    for (j, &c) in b.iter().enumerate().skip(i) {
        if quote != 0 {
            quote = if c == quote { 0 } else { quote };
        } else if c == b'"' || c == b'\'' {
            quote = c;
        } else if c == b'>' {
            return j + 1;
        }
    }
    b.len()
}
