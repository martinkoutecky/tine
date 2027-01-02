//! Where the parts the parser recognised are in the source.
//!
//! [`crate::parse_with_source_parts`] returns the blocks of [`crate::parse`] with one more
//! field filled on the nodes that have parts: `head` on `Heading` / `Bullet`,
//! `checkbox_span` on `ListItem`, `planning` on planning `Timestamp`s and `literal` on the
//! delimited literals and `#+BEGIN_X` containers. Each holds byte ranges of the **input
//! given to the parser**, and the recogniser sets it as it accepts the node, only while the
//! parser reads the top level of that input ([`Origin`]): the root block sequence, the
//! lines of root blocks and the inline content read from those lines. Every parse of a
//! body or of rebuilt text (container bodies, `>` quotes, list-item content, drawer and
//! property rewrites, de-indented or CRLF-rewritten text) reads without one, so no node
//! inside carries parts. An absent part means unknown.

use crate::projection::Span;

/// The source bytes of a planning stamp (an `Inline::Timestamp` of kind `Scheduled`,
/// `Deadline` or `Closed`): `keyword` is the keyword with its colon (`SCHEDULED:`),
/// `timestamp` the stamp with both brackets. The bytes between them are parser spaces.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlanningParts {
    pub keyword: Span,
    pub timestamp: Span,
}

/// The source bytes of an accepted delimited literal: fenced code, a `#+BEGIN_X` block
/// (`Src`, `Example`, `Export`, `CommentBlock`, `Custom` and the `#+BEGIN_QUOTE` form of
/// `Quote`) or display math.
///
/// Between the parts lie only named gaps: the opener line's indentation before `opener`,
/// the opener line's terminator between `info` and `body`, and the closer line's terminator
/// plus the blank lines the node span folds after `closer`. Display math has no `info` and
/// its parts abut: `$$`, the body, `$$`. Every delimited literal with parts is closed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LiteralParts {
    /// The opener token: the three fence bytes, `#+BEGIN_NAME`, or `$$`.
    pub opener: Span,
    /// The rest of the opener line through its text end (`None` for display math).
    pub info: Option<Span>,
    /// The body: for line-delimited forms every physical line between the opener's
    /// terminator and the closer line, breaks included; for math the bytes between `$$`s.
    pub body: Span,
    /// The closer: the whole closer line through its text end (indentation and any suffix
    /// the closer accepts included), or the closing `$$`.
    pub closer: Span,
}

/// The source bytes of the parts of an accepted heading or outline head (`Heading`,
/// `Bullet`).
///
/// `heading_prefix` is the accepted ATX `#` run (also after a Markdown `-`) or the Org
/// headline `*` run; a plain Markdown `-` has none (its outline prefix is
/// [`crate::OutlineHeader::structural_prefix`]). `marker` is the task keyword, `priority`
/// the whole `[#X]` token. `title` is the text the title's inline parse read, Org
/// trailing `:tags:` included; it is empty (at the parser's title boundary) when the
/// title is empty or the rest of the line became another node. A head whose span covers
/// text glued to its priority that the parser drops (`# [#A]x` before `---`) has an empty
/// title at the priority's end; the dropped text after it is in no part.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeadParts {
    pub heading_prefix: Option<Span>,
    pub marker: Option<Span>,
    pub priority: Option<Span>,
    pub title: Span,
}

/// Present exactly while the parser reads the top level of its input; `base` is the input
/// offset of the text's position 0 (past any front matter).
#[derive(Clone, Copy)]
pub(crate) struct Origin {
    pub(crate) base: usize,
}

impl Origin {
    /// A span of the text being read, in input coordinates.
    pub(crate) fn span(self, s: Span) -> Span {
        Span(s.0 + self.base, s.1 + self.base)
    }

    pub(crate) fn literal(self, parts: LiteralParts) -> Box<LiteralParts> {
        Box::new(LiteralParts {
            opener: self.span(parts.opener),
            info: parts.info.map(|s| self.span(s)),
            body: self.span(parts.body),
            closer: self.span(parts.closer),
        })
    }

    pub(crate) fn head(self, parts: HeadParts) -> Box<HeadParts> {
        Box::new(HeadParts {
            heading_prefix: parts.heading_prefix.map(|s| self.span(s)),
            marker: parts.marker.map(|s| self.span(s)),
            priority: parts.priority.map(|s| self.span(s)),
            title: self.span(parts.title),
        })
    }
}
