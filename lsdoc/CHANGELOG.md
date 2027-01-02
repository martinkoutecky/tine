# Changelog

Releases before 0.5.12 are described in their release commits and in `DIVERGENCES.md`.

## [Unreleased]

### Added
- `standing(input, format, at, read, begun) -> Vec<Standing>`: the things with an opening and a closing sign
  that a place stands in, the outermost first, also those that nothing closes yet; `Standing::closes` is the
  line that would close one. `walk` meets every block and every inline part in source order.

### Changed
- What stands in an Org `>` quote that also holds a drawer has its `span`, and its parts, in the source, as
  in every other quote; before, they were relative to the quote's body.
- The `span` of a block inside list-item content is its place in the source, as in quotes and `#+BEGIN_X`
  bodies; before, it was relative to the item's own content.
- A timestamp with a time, a repetition and a warning (`<2026-07-07 Tue 14:00 +1w -3d>`) is a date; before,
  as in mldoc, it was text. Intentional divergence from mldoc: D53 in `DIVERGENCES.md`.

## [0.5.19]

### Changed
- Markdown: a line whose first character after its leading blanks is a backtick is never a
  property line. `` `a:: b` tail `` is text that opens with a code span; before, as in mldoc, it was
  the property `` `a `` and its text vanished from the block. ` ```x:: y ` opens a fence when a
  closer follows. This holds for `parse`, `refs`, `parse_outline` and `markdown_property_line`
  alike. Org is unchanged. Intentional divergence from mldoc: D52 in `DIVERGENCES.md`.

## [0.5.17]

### Added
- `ast::DestinationSpan` and `Inline::Link.dest_span: Option<DestinationSpan>` (`#[serde(skip)]`,
  Rust-only; the JSON wire projection and differential gate are unchanged). `d.span() -> ast::Span`
  returns the half-open UTF-8 byte range of an accepted Markdown or Org link's raw destination
  payload in the same source frame as the link's `span`. Preserves raw escapes, scheme, colon,
  slash count, percent escapes and `file:` prefix; excludes image `!`, labels, syntax delimiters,
  accepted CommonMark title and `{:...}` metadata. Empty accepted destinations yield a real
  zero-length `Some` range; `None` means unknown (synthetic, span-cleared or deserialized).
  Follows both offset walkers, the `source_map` envelope remap (independently of mapped label
  children) and span clearing; unremapped local list/body frames (such as an Org `>` quote
  holding a drawer) stay local alongside `span` with no inferred document offset.

### Changed
- Breaking for Rust consumers (the public JSON wire is unchanged):
  - `Inline::Link` adds `dest_span: Option<DestinationSpan>` (required in struct expressions and
    exhaustive patterns; add `..` or the field). Derived `PartialEq` includes `dest_span`, so a
    parsed link with `dest_span: Some(_)` compares unequal to a JSON round-tripped copy.
  - `Inline::Link.title` changes from `Option<String>` to `Option<Box<String>>` to keep
    `std::mem::size_of::<Inline>()` at 176 bytes on x86-64 (one heap allocation only when a
    CommonMark title is present; serde encoding and HTML output are unchanged).

## [0.5.16]

### Added
- `markdown_property_line(line)`: the key and value byte ranges of one Markdown `key:: value`
  line as the block parser accepts it (the value trimmed as the parser trims it), or `None`.
- `refs_without_property_page_refs(blocks, format)`: the references
  `parse_format_without_property_page_refs` reports, computed over a tree already parsed, so
  one `parse_with_source_parts` read serves both.

## [0.5.15]

### Changed
- `parse_with_source_parts`: a root head whose priority token is directly followed by text
  the parser drops because the next line starts a block (`# [#A]x` before `---` or
  `#+TITLE:`) now has its head parts: the heading prefix, marker and priority at their
  bytes, and an empty title at the priority's end. The dropped text stays in the span and
  in no part. The tree is otherwise unchanged.

## [0.5.14]

### Added
- `blocks_to_json_mapped(blocks, map)`: the JSON of `blocks_to_json` with every position
  written as `map(position)` — both ends of each `span` and the source offset of each
  `span_map` segment. `blocks_to_json` is its identity case; its bytes are unchanged.
- `parse_with_source_parts(input, format)`: the blocks of `parse` with their source parts
  filled, each a `#[serde(skip)]` field of the node it describes; `parse` leaves them
  `None`. The JSON projection and the differential gate are unchanged.
  - `Heading.head` / `Bullet.head` (`HeadParts`): the heading prefix (`#` run or `*` run),
    the accepted task marker and priority tokens, and the title extent (empty at the tail
    start when a same-line tail follows) of a heading or bullet.
  - `ListItem.checkbox_span`: the `[ ]` / `[x]` / `[X]` token.
  - `Inline::Timestamp.planning` (`PlanningParts`): keyword and timestamp of an accepted
    `SCHEDULED:` / `DEADLINE:` / `CLOSED:` stamp; never on a range or clock.
  - `literal` (`LiteralParts`: opener, info, body, closer) on `Src`, `Example`, `Export`,
    `CommentBlock`, `DisplayedMath`, `Custom` and the `#+BEGIN_QUOTE` form of `Quote`.
  Parts exist only at the top level of the input: nothing inside a container, a `>`
  quote, list-item content or text the parser rebuilt carries one. Absent means unknown;
  a consumer must handle absence. A part is promised only for these shapes, in Markdown
  and Org unless named:
  - a root head (Markdown heading or bullet, Org headline): with LF, CRLF, bare CR or the
    end of input after it, except a head whose priority token is directly followed by
    text that the parser drops because the next line starts a block (`# [#A]x` before
    `---` or `#+TITLE:`): its span covers that text, so it has no part;
  - a fence, a `#+BEGIN_SRC` / `EXAMPLE` / `EXPORT` / `COMMENT` block or a `#+BEGIN_X`
    container, as a root block or after a root `- ` or `## ` (Markdown) or `* ` (Org): with
    LF, CRLF or the end of input ending its lines (a bare CR ends no such line);
  - display math, as a root block or after those prefixes: with any of the four;
  - the checkbox of a top-level item of a root list: LF, CRLF or the end of input (a bare
    CR ends no list item);
  - a planning line directly under a root head or in a root paragraph: exactly when the
    span of the paragraph it is read in contains no CR byte;
  - a planning stamp in a root heading title: with any of the four.
- Breaking for Rust consumers: the new fields are required in struct expressions and in
  patterns that name every field (add `..` or the field):
  - `Block::Heading` and `Block::Bullet`: `head`;
  - `Block::Src`, `Block::Example`, `Block::Export`, `Block::CommentBlock` and
    `Block::DisplayedMath`: `literal`;
  - `Block::Quote` and `Block::Custom`: `literal`;
  - `ListItem`: `checkbox_span`;
  - `Inline::Timestamp`: `planning`.

## [0.5.13]

### Added
- Delimiter spans on property and drawer blocks, all `#[serde(skip)]` so the JSON projection is
  unchanged by them: `Block::Properties` carries `drawers` (`DrawerSpan { open, close }` per
  folded `:PROPERTIES:` drawer) and `entries` (`EntrySpan { line, key, value, syntax }` per
  property, `syntax` one of `Drawer`, `Markdown`, `Directive`); `Block::Directive` carries
  `line`, `key` and `value_span`; `Block::Drawer` carries `open` and `close`. Lines end at LF,
  CRLF or a bare CR. `open` and an entry `line` include their terminator; `close` covers the
  closer's leading spaces, `:END:` and its terminator when the drawer took it, and never a
  same-line tail (mldoc gives every tail its own paragraph). A folded blank line belongs to no
  part. Parts are present only where they slice the source exactly: on top-level blocks and
  inside quote and `#+BEGIN_X` bodies. Blocks inside list-item content have item-relative
  spans that no enclosing remap places in the source, so their parts are empty, as on the
  legacy fallback path; so are the children of an Org `>` quote whose body holds a drawer
  (they keep quote-body-local spans). Every fold path records parts only for what it accepts, checked by a
  debug assertion and by `tests/drawer_spans.rs`, which slices every non-empty part at every
  depth over every harness input.
- Harness: `drawer-spans-probe.json` (from `drawer-spans-probe.gen.mjs`), 1042 property-drawer
  delimiter inputs (175 shapes × md/org × LF/CRLF/CR, bare-CR only where the input has a
  line break), appended to the block and Org corpora.

### Fixed
The fold of property drawers now follows mldoc's `many1 (parse1 <|> parse2)`: after `:END:` the
next item may start on the same line, a drawer takes its line end only when `:END:` ends the
line, and the first byte no item accepts ends the node. Changed projections (each in md and
org, LF and CRLF, unless noted; the bare-CR variants were already right):
- `:END::PROPERTIES:` and `:END:  :PROPERTIES:` (Org; Markdown was right): the two drawers, and
  a third after a second shared line, fold into one node instead of one node each.
- `:END:` followed by a tail (` rest`, a blank, a tab) before a later directive, Markdown row
  or drawer, with or without a blank line between: the node ends at `:END:`, the tail is a
  paragraph (or a heading, `:END: # h` / `:END:* h`, which the outline now reports) and the
  later construct is its own block. The node no longer absorbs it.
- A clean `:END:` line followed by a later drawer that closes with a tail, with `:END:` and a
  bare CR, or with `:END:#+x: y` / `:END:k:: v`: the later drawer folds into the first node
  instead of standing alone.
- A clean `:END:` line followed by a later drawer whose body holds a non-property line (Org):
  the first node keeps only its own properties; the later drawer stays a generic drawer and no
  longer leaks its properties into the first node.
- Markdown `k:: v` followed by a drawer that closes with a tail, a blank or a bare CR: the row
  and the drawer form one node.
- `:END:#+a b: c` (a directive name with a space): a separate directive, not a folded property.
- The same families after a heading, and in Org list items and `#+BEGIN_QUOTE` bodies, where
  mldoc has no drawer parser: consecutive `:` lines, a closer's tail and an adjacent drawer
  included, form one fixed-width example instead of examples split around the tail.
- Org quote, `#+BEGIN_X` and list-item bodies (mldoc's block- and list-content parsers have no
  drawer parser): a `:PROPERTIES:` line there is never read as a property drawer, from any
  position (line start, after a `#+key:` line, after a same-line raw-HTML tail), only as a
  fixed-width line. Org only, LF and CRLF:
  - an empty whole-line drawer (`:PROPERTIES:\n:END:`) is fixed-width text, not a paragraph;
  - a blank line after a drawer and before ordinary text is no longer in the paragraph; it
    ends the example;
  - `<div>x</div>:PROPERTIES:` … `:END: rest`: the run includes the closer line's tail;
  - `#+BEGIN_::` followed by a drawer: the drawer lines are fixed-width text.
- Org quote and `#+BEGIN_X` bodies: two colon runs separated by a blank line (`: a\n\n: b`,
  `> : a\n>\n> : b`) are two examples, not one. Before, adjacent examples were merged even
  when a blank line separated them.
- Span only, Org quote and `#+BEGIN_X` bodies: an example followed by a blank line now spans
  that blank line, as a top-level example does (for a drawer before a blank line and then a
  colon line, a drawer or a `:LOGBOOK:`).
- Span only, Org `>` quotes: a `:PROPERTIES:` drawer that fails as a property drawer (a
  non-property body line) no longer becomes a generic drawer there, so the quote's children
  carry source spans (`[2,15)` for `> :PROPERTIES:\n`) instead of body-relative ones
  (`[0,13)`), as in any quote without a drawer.
- Span only: a shared `:END::PROPERTIES:` whose second drawer is rejected now starts the generic
  drawer at the second `:PROPERTIES:`, not at the start of the line.
- Span only: a drawer after a same-line marker (`- :PROPERTIES:` with a non-property body line,
  Markdown) starts at its opener, not at the start of the line.

## [0.5.12]

### Added
- `property_references(value, format)`: mldoc's `Property.property_references` (Logseq's
  `getReferences`), the whole-value inline parse with macros disabled that decides a property
  value's references. Spans index the value. A value without `{{` reads exactly as `inline`.
- `parse_format_without_property_page_refs(input, format)`: `parse_format` whose `refs.page`
  leaves out property-value page references (block references stay), for a consumer that reads
  property values with `property_references` itself.
- Harness: `propgate.mjs`, a property-reference gate against mldoc `getReferences`, one oracle
  process per value, over `corpus.property.json` (165 values × md, org); part of `run.mjs`.

### Unchanged
- Every existing entry point returns what it did in 0.5.11. The gate's three known
  differences are D51 in `DIVERGENCES.md`.
