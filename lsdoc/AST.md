# lsdoc AST — the render contract

This maps **every renderable construct → its AST variant + exact payload fields**, so a
consumer (Tine) can render exhaustively from the AST alone and extract refs, with no
re-parsing of `full`/raw text. It is the renderer's checklist and the proof that the
mldoc-vs-projection delta is closed: every field here is gated 0-diff against
pinned latest `mldoc@1.5.9` (`harness/run.mjs`), except the explicitly-marked
derived/excluded ones.

The types live in [`src/projection.rs`](src/projection.rs) (`lsdoc::ast`); the JS mirror
that proves parity is [`harness/lib/normalize.mjs`](harness/lib/normalize.mjs). Both
Markdown and Org produce the **same** AST.

The stable document-root source-outline projection is intentionally separate
from this render AST and its incidental block spans. See [`OUTLINE.md`](OUTLINE.md)
for its parser-owned header kinds and exact storage-oriented byte ranges.

## Serde encoding (the wire contract)

- A parse is `Projection { blocks: Block[], refs: Refs }`. The render path wants `blocks`;
  the index path wants `refs` (see `lsdoc::refs`).
- Enums are **internally tagged**; the discriminant key differs per enum:
  - `Block` → **`"kind"`**, `Inline` → **`"k"`**, `Url` → **`"type"`**.
- **Omitted = default.** Every `Option`/`bool false`/empty-`Vec`/empty-`String` field is
  omitted (`skip_serializing_if`) unless explicitly noted. A consumer must treat an absent
  key as the default (`None` / `false` / `[]` / `""`). Exception: `table.aligns` is always
  serialized, including `[]` when there is no dropped markdown separator row.
- `span` (block byte-offset `[start,end]`) is emitted but is **out of the render contract**
  (excluded from the oracle diff; Tine renders read-only). Inline nodes carry `span` too
  (total, since v0.3.0 — see **Inline spans** in Notes); block and inline spans are both
  oracle-excluded.
- `blocks_to_json_mapped(blocks, map)` writes this JSON with every position it carries
  replaced by `map(position)`: both ends of each `span` and the source offset (the middle
  number) of each `span_map` segment. Nothing else differs; `blocks_to_json` is the
  identity map.
- **Delimiter parts are Rust-only.** `Block::Properties.drawers` / `.entries`,
  `Block::Directive.line` / `.key` / `.value_span` and `Block::Drawer.open` / `.close` are
  `#[serde(skip)]`: they never appear in this JSON. See `projection.rs` for the byte rules.
  A part is present only where it slices the source exactly: on top-level blocks and on
  blocks inside quote and `#+BEGIN_X` bodies, at any depth. Blocks inside list-item content
  have their `span` in the source too, but their parts are empty (`[]` / `None`). Parts are also empty on the legacy
  fallback path and on front-matter directives. Read empty parts as "unknown".
- **Source parts (v0.5.14, Rust-only).** `lsdoc::parse_with_source_parts` returns the same
  blocks as `parse` with their source parts filled; `parse` leaves them `None`. Each is a
  `#[serde(skip)]` field of the node it describes, behind one pointer: `head`
  (`HeadParts`: `heading_prefix`, `marker`, `priority`, `title`) on `heading` / `bullet`;
  `checkbox_span` on a list item; `planning` (`PlanningParts`: `keyword`, `timestamp`) on
  accepted `SCHEDULED:` / `DEADLINE:` / `CLOSED:` timestamps; `literal` (`LiteralParts`:
  `opener`, `info`, `body`, `closer`) on `src`, `example`, `export`, `comment_block`,
  `displayed_math`, `custom` and the `#+BEGIN_QUOTE` form of `quote`. Every position is a
  byte range of the input given to the parser. Parts exist only at the top level of the
  input: root blocks, the lines of root blocks (a root container's opener and closer, the
  item lines of a root list) and the inline content read from them. Nothing inside a
  container, a `>` quote, list-item content, or text the parser rebuilt (drawer and
  property rewrites, de-indented or CRLF-rewritten text) carries a part. Absent means
  unknown; a consumer must handle absence. A part is promised only for these shapes (both
  formats unless named), with these line endings:

  | Shape | LF | CRLF | bare CR | end of input |
  |---|---|---|---|---|
  | root head (Markdown heading or bullet, Org headline) | yes | yes | yes | yes |
  | fence, `#+BEGIN_SRC` / `EXAMPLE` / `EXPORT` / `COMMENT`, `#+BEGIN_X` container: root, or after a root `- ` / `## ` (Markdown) or `* ` (Org) | yes | yes | no such block | yes |
  | display math: root, or after those prefixes | yes | yes | yes | yes |
  | checkbox of a top-level item of a root list | yes | yes | no such list | yes |
  | planning line directly under a root head or in a root paragraph, all of whose lines end this way (rule below) | yes | absent | absent | yes |
  | planning stamp in a root heading title | yes | yes | yes | yes |

  For a planning line the line endings in this table are not the whole rule. The rule is:
  the stamp has its part exactly when the span of the paragraph it is read in contains no
  CR byte. Which lines the parser puts into that paragraph (a later line, the break after
  the head above) is the parser's reading; look at the paragraph's span. A root head whose
  priority token is directly followed by text that the parser drops, because the next
  line starts a block (`# [#A]x` before `---` or `#+TITLE:`), keeps its parts: its span
  covers that text, which lies after the empty title (at the priority's end) and is in no
  part. See `src/source_parts.rs` for each part's byte rule.
- **Link destination span (v0.5.17, Rust-only).** `Inline::Link.dest_span: Option<DestinationSpan>`
  is `#[serde(skip)]`: it never appears in this JSON and deserializes as `None`.
  `d.span() -> Span` returns the half-open UTF-8 byte range of an accepted link's raw
  destination payload in the same source frame as the link's `span` (`whole.0 <= lo <= hi <= whole.1`
  for a known frame). It keeps raw escapes, scheme, colon, slash count, percent escapes,
  and Org's `file:` prefix, and excludes image `!`, labels, syntax delimiters, accepted
  CommonMark titles, and trailing `{:...}` metadata. An empty accepted destination yields
  a real zero-length `Some` range; `None` means unknown (synthetic, span-cleared, or
  deserialized). Inside folded constructs (`>` quotes, `#+BEGIN_X` bodies, list-item
  content), `source_map` remaps `dest_span` to the contiguous source envelope (not
  necessarily a verbatim slice when transformed or discontinuous). Where a container keeps
  child spans local rather than remapping them to the document (local list/body frames), `dest_span` remains in that
  local frame alongside `span` with no inferred document offset. In the Rust AST, `Inline::Link.title` is `Option<Box<String>>` so
  `Inline` stays 176 bytes on x86-64 (wire encoding unchanged); derived `PartialEq`
  compares `dest_span`, so a parsed link with `dest_span: Some(_)` compares unequal to a
  JSON round-tripped copy.

---

## Block (`"kind"`)

| `kind` | Always-present fields | Optional fields | Construct |
|---|---|---|---|
| `paragraph` | `inline: Inline[]` | `span` | a text paragraph |
| `heading` | `level: u32`, `size: u32\|null`, `inline: Inline[]` | `marker`, `priority`, `htags: string[]`, `span` | ATX `#…`/setext heading; org `*` headline with a `#`-level (md). `size` = setext/ATX size |
| `bullet` | `level: u32`, `inline: Inline[]` | `size: u32`, `marker`, `priority`, `htags: string[]`, `span` | outline bullet (md `-`) / org headline (`*`) — mldoc `Heading{unordered}`. `size` = heading level when the body is an ATX heading (`- ## T` → 2), else absent |
| `list` | `items: ListItem[]` | `span` | `*`/`+`/`N.` (md) and `-`/`+`/`N.` (org) list |
| `src` | `lang: string`, `code: string` | `span` | fenced/`#+BEGIN_SRC` code block. `lang` may be `""` |
| `quote` | `children: Block[]` | `span` | `>` blockquote / `#+BEGIN_QUOTE` |
| `custom` | `name: string`, `children: Block[]` | `span` | `#+BEGIN_X … #+END_X`, X≠QUOTE (NOTE/TIP/WARNING/…) |
| `export` | `name: string`, `content: string` | `options: string[]`, `span` | `#+BEGIN_EXPORT … #+END_EXPORT` (not rendered) |
| `comment_block` | `content: string` | `span` | `#+BEGIN_COMMENT … #+END_COMMENT` (not rendered) |
| `raw_html` | `text: string` | `span` | block-level raw HTML |
| `displayed_math` | `text: string` | `span` | block `$$…$$` (mldoc `Displayed_Math`) |
| `drawer` | `name: string` | `span` | org `:NAME: … :END:` (content opaque — name only) |
| `directive` | `name: string`, `value: string` | `span` | org `#+KEY: value` |
| `comment` | `text: string` | `span` | org `# text` comment line (not rendered) |
| `example` | `code: string` | `span` | org `#+BEGIN_EXAMPLE` / fixed-width `:` lines |
| `latex_env` | `name: string`, `content: string` | `span` | `\begin{X}…\end{X}` (name lowercased) |
| `properties` | `props: [string, string][]` | `span` | `key:: value` block / org `:PROPERTIES:` |
| `hr` | — | `span` | horizontal rule |
| `table` | `header: Inline[][] \| null`, `rows: Inline[][][]`, `aligns: ("left"\|"center"\|"right"\|null)[]` | `span` | table. `aligns` is always serialized; see Notes |
| `footnote_def` | `name: string`, `inline: Inline[]` | `span` | `[^id]: body` / org `[fn:id] body` |
| `hiccup` | `v: string` | `span` | block-level Clojure-hiccup vector `[:tag …]` occupying a whole line (mldoc `Hiccup`). `v` = the RAW bracket text verbatim (children NOT parsed). md + org |
| `block:Results` | — | `span` | mldoc `Results` marker in regular-list item content (`#+RESULTS:`); not rendered |

`marker` = task marker (`TODO`/`DOING`/`DONE`/…). `priority` = org `[#A]` → `"A"`.
`htags` = org headline `:tag1:tag2:`.

### ListItem (an element of `list.items`)

| Field | Type | Notes |
|---|---|---|
| `ordered` | `bool` | always present |
| `number` | `u32?` | present for `N.` items |
| `indent` | `u32` | always present; leading-whitespace columns |
| `content` | `Block[]` | the item body (usually one `paragraph`) |
| `items` | `ListItem[]` | nested child items (always present, may be `[]`) |
| `name` | `Inline[]?` | markdown definition-list term (`term\n: def`); absent otherwise |
| `checkbox` | `bool?` | `[ ]`→`false`, `[x]`/`[X]`→`true`; absent = no checkbox |

---

## Inline (`"k"`)

| `k` | Fields | Construct |
|---|---|---|
| `plain` | `text: string` | literal text |
| `code` | `text: string` | `` `code` `` / org `~code~` |
| `verbatim` | `text: string` | org `=verbatim=` |
| `break` | — | soft line break (`keep_line_break`) |
| `hardbreak` | — | hard break (trailing `\` / two spaces) |
| `emphasis` | `emph: string`, `children: Inline[]` | see **emph vocabulary** below |
| `subscript` | `children: Inline[]` | org `_{x}` / `a_b` |
| `superscript` | `children: Inline[]` | org `^{x}` / `a^b` |
| `link` | `url: Url`, `full: string`, **opt** `label: Inline[]`, `image: bool`, `metadata: string`, `title: string` | links, images, page/block refs, autolinks — see **Link** |
| `nested_link` | `content: string` | Logseq `[[a [[b]] c]]` (raw inner kept) |
| `target` | `text: string` | org dedicated/radio target `<<name>>` |
| `tag` | `children: Inline[]` | `#tag` / `#[[bracket tag]]` |
| `macro` | `name: string`, `args: string[]` | `{{name arg1, arg2}}` (incl. `{{embed …}}`, `{{query …}}`) |
| `export_snippet` | `name: string`, `content: string` | `@@name: content@@`; render exposes only `name == "html"` as raw HTML |
| `latex` | `mode: string`, `body: string` | `mode` ∈ {`"Inline"`, `"Displayed"`}; `$x$` / `$$x$$` / `\(x\)` / `\[x\]` |
| `timestamp` | `ts: string`, `date: Value` | `ts` ∈ {`"Date"`,`"Range"`,`"Scheduled"`,`"Deadline"`,`"Closed"`,`"Clock"`}; `date` = opaque (see below) |
| `cookie` | `kind: string`, `value: number`, **opt** `total: number` | statistics cookie; `kind` ∈ {`"Absolute"`,`"Percent"`}; `total` only for absolute cookies |
| `fnref` | `name: string` | footnote reference `[^id]` / `[fn:id]`; inline definitions are parsed by mldoc but projection-invisible |
| `inline_html` | `text: string` | inline raw HTML `<span>…` |
| `email` | `text: Value` | `<a@b.com>` autolink; `text` opaque (see below) |
| `entity` | `name, latex, html, ascii, unicode: string`, `latex_mathp: bool` | LaTeX entity `\Delta` → resolved record (see `src/entities.rs`) |
| `hiccup` | `v: string` | inline Clojure-hiccup vector `[:tag …]` mixed with text (mldoc `Inline_Hiccup`). `v` = the RAW bracket text verbatim (children NOT parsed) |

### Link (`k:"link"`) — the render-critical fields

| Field | Present when | Meaning |
|---|---|---|
| `url` | always | the destination — a `Url` (below) |
| `full` | always | the raw source text of the link (incl. leading `!`/metadata) |
| `label` | non-empty | the rendered label (inline children). Absent for bare refs |
| `image` | `true` only | `![…](…)` image. **Derived** from `full`'s leading `!` (mldoc has no native bit); md only |
| `metadata` | non-empty | raw Logseq media dims `{:width … :height …}` (braces incl.) |
| `title` | present | CommonMark `[l](u "title")` — raw inner (no quotes, not unescaped) |

A renderer decides "image vs link" from `image` (no need to sniff `full`); sizes the image
from `metadata`; shows `title` as a tooltip; renders the destination from `url`.
In Rust, `Inline::Link` also carries the `#[serde(skip)]` `dest_span: Option<DestinationSpan>`
field (see **Link destination span** above) and stores `title` as `Option<Box<String>>`.

### Url (`"type"`)

| `type` | Fields | Source |
|---|---|---|
| `page_ref` | `v: string` | `[[Page]]` |
| `block_ref` | `v: string` | `((uuid))` |
| `search` | `v: string` | a bare/relative destination (no protocol) — incl. most image paths |
| `file` | `v: string` | org `file:…` |
| `complex` | `protocol: string?`, `link: string?` | `proto://…` (http(s), etc.) |

---

## Vocabularies (exact strings)

- **`emphasis.emph`**: `"Bold"`, `"Italic"`, `"Strike_through"`, `"Highlight"`, `"Underline"`.
  (md emits Bold/Italic/Strike_through/Highlight; org adds Underline. `~~`→Strike_through;
  md `^^…^^` / `==…==` and org `_…_` map as Logseq does.) Nesting: `***x***` →
  `Italic[Bold[x]]`.
- **`latex.mode`**: `"Inline"` | `"Displayed"`.
- **`timestamp.ts`**: `"Date"` | `"Range"` | `"Scheduled"` | `"Deadline"` | `"Closed"` | `"Clock"`.

### Opaque `Value` payloads

`timestamp.date` and `email.text` are passed through as **mldoc's raw JSON** (not re-shaped),
so they are render-complete without lsdoc committing to a sub-schema:

- `timestamp.date` — for a single date: `{date:{year,month,day}, wday, active, time?:{hour,min},
  repetition?}`; for `ts:"Range"`: `{start:{…}, stop:{…}}`; for `ts:"Clock"`:
  `["Started",{…}]` or `["Stopped",{start:{…},stop:{…}}]`. SCHEDULED/DEADLINE/CLOSED/CLOCK and
  date ranges all flow through here (the `ts` tag distinguishes), so heading-level planner badges
  render from the `Timestamp` inline — there is no separate heading-meta field.
- `email.text` — mldoc's address record.

A consumer that needs a typed view of these should mirror the shapes above but may treat them
as opaque for display.

---

## Notes / deliberate gaps (render-relevant, NOT carried — see DECISIONS.md §"Render-level parity")

- **Table column alignment is carried in `table.aligns`.** For Markdown tables with a dropped
  separator row, `aligns` has one entry per separator cell: `"left"`, `"center"`, `"right"`,
  or `null` for an unaligned column. `[]` means no dropped markdown separator row, including
  no-separator tables, header+separator-only tables where the separator remains visible body
  content, and Org tables. Consumers map column `i` to `aligns[i]`; a missing index is
  unaligned. mldoc 1.5.7 discards alignment, so this lsdoc-only field is excluded from the
  oracle diff like `span`.
- **Clojure-hiccup `[:tag …]`** (mldoc `Hiccup` / `Inline_Hiccup`) IS carried — as the
  `hiccup` block + inline variants above. `v` is the raw bracket text verbatim (mldoc does
  NOT parse the children; no refs are extracted from it). The bundled HTML renderer applies
  an OG-style safe reader at render time, emits allowlisted hiccup markup, and declines unsafe
  tags, event attributes, and script URL attributes without changing this wire representation.
  Recognition matches mldoc exactly: `[:` + an HTML-element name from mldoc's 110-tag
  allowlist (case-insensitive) + a keyword boundary (`]`/space/tab/`.`/`#`) + a string-aware,
  `[:`-nested balanced `]`. A whole-line vector → a `hiccup` block (the remainder past the
  `]` re-enters block parsing); a vector mixed with text → an inline `hiccup`.
- **Inline spans.** Since v0.3.0 every inline node carries a **total** `span` (byte
  `[start,end)` into the block body — the same convention as block `span`). Nodes parsed in
  place get their full source extent (delimiters included); nodes inside folded constructs
  (`>`-quote bodies, `#+BEGIN` bodies, list-item content) get the **envelope** — the
  contiguous `[min origin, max origin end)` over the source bytes they were rebuilt from.
  Additionally, a `plain` node whose `text` is not a verbatim slice of `block_body[span]`
  (transformed plains: escape collapse, CR normalization, unknown-entity fallback, synthetic
  labels; or multi-segment folded origins) carries `span_map: [[text_off, src_off, len], …]`
  mapping `text` bytes back to block-body bytes. Like block `span`, both `span` and `span_map`
  are lsdoc-only and excluded from the oracle diff. Source-rewriting features (media-resize,
  checkbox toggle) operate on the block's raw text, not the AST.
- Dropped mldoc internals with no render impact: `Heading.anchor`/`meta`,
  `Footnote_Reference.id` and inline `definition`, `Nested_link.children` (use `content`),
  `Src.options`/`pos_meta`.
